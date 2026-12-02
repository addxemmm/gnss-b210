//! Sample-rate synthesis: per-sample NCO, C/A code, data bits, noise, AGC and
//! int16 quantization.
//!
//! The ms grid is independent: every millisecond carries its own code phase,
//! carrier phase and data bit in [`MsStep`].  We therefore render blocks of
//! milliseconds in parallel on all available cores and write them in order.
//! Noise is seeded per millisecond so the output does not depend on thread
//! scheduling.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result};
use gnss_core::galileo::{E1_ALPHA, E1_BETA};

use crate::plan::{Channel, MsStep, Subcarrier};
use crate::rng::Rng;

/// Statistics from the generation pass.
#[derive(Clone, Debug)]
pub struct SynthStats {
    pub samples: u64,
    pub scale: f64,
    pub noise_rms_lsb: f64,
    pub signal_rms_lsb: f64,
    pub max_abs: i64,
    pub clipped_samples: u64,
}

/// Closed-open outage window `[start_s, end_s)` in seconds during which RF
/// signal components are suppressed while thermal noise continues at steady RMS.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutageWindow {
    pub start_s: f64,
    pub end_s: f64,
}

impl OutageWindow {
    pub fn contains_time(&self, t_s: f64) -> bool {
        t_s >= self.start_s && t_s < self.end_s
    }
}

/// Milliseconds rendered per work unit.  100 ms at 5 Msps is a 2 MB block.
const BLOCK_MS: usize = 100;
/// Cap the worker count so a live TX still has CPU headroom.
const MAX_WORKERS: usize = 20;

struct BlockStats {
    bytes: Vec<u8>,
    samples: u64,
    max_abs: i64,
    clipped: u64,
}

/// Sign of `sin(2*pi*ratio*code_phase)`: one BOC sub-carrier half-period is
/// positive, the next is negative.  `ratio` is the sub-carrier rate divided by
/// the code chip rate (1 for BOC(1,1), 6 for BOC(6,1)).
#[inline]
fn boc_sign(code_phase_chips: f64, ratio: f64) -> f64 {
    let x = code_phase_chips * ratio;
    let frac = x - x.floor();
    if frac < 0.5 {
        1.0
    } else {
        -1.0
    }
}

/// `sqrt(29/33)`: BOC(1,1) amplitude of the unit-power QMBOC(6,1,4/33)
/// pilot sub-carrier (29/33 of the pilot power).
const QMBOC_BOC11: f64 = 0.937_436_866_561_092;
/// `sqrt(4/33)`: BOC(6,1) amplitude of the unit-power QMBOC(6,1,4/33)
/// pilot sub-carrier (4/33 of the pilot power).
const QMBOC_BOC61: f64 = 0.348_155_311_911_395_7;

/// Accumulate one millisecond of a single channel into `(ib, qb)`.
///
/// Dispatching by subcarrier/gating outside this generic helper lets the
/// compiler monomorphize each modulation into a tight loop with incremental
/// code-phase tracking and no per-sample `rem_euclid` calls.
#[inline(always)]
fn accumulate_channel<F>(
    ib: &mut [f64],
    qb: &mut [f64],
    code: &[i8],
    step: &MsStep,
    amplitude: f64,
    inv_spm: f64,
    mut modulate: F,
) where
    F: FnMut(usize, f64, f64) -> (f64, f64),
{
    let n = ib.len();
    let code_len = code.len();
    if code_len == 0 || n == 0 {
        return;
    }
    let code_len_f = code_len as f64;
    let code_step = step.code_span * inv_spm;
    let mut cp = step.code0.rem_euclid(code_len_f);
    if cp >= code_len_f {
        cp -= code_len_f;
    }

    // Per-sample phase increment.  Only the fractional part matters for the
    // phasor, but the full increment was built from the light-time difference,
    // so the Doppler is preserved.
    let delta = (step.dphase * inv_spm).rem_euclid(std::f64::consts::TAU);
    let (sd, cd) = delta.sin_cos();
    let (si, co) = step.phase0.sin_cos();
    let (mut zr, mut zi) = (co, si);
    let signed_amp = amplitude * step.bit_sign;

    for s in 0..n {
        let mut idx = cp as usize;
        if idx >= code_len {
            idx %= code_len;
        }
        let chip = code[idx] as f64;
        let (vr, vi) = modulate(idx, cp, chip * signed_amp);
        ib[s] += vr * zr - vi * zi;
        qb[s] += vr * zi + vi * zr;
        let nr = zr * cd - zi * sd;
        zi = zr * sd + zi * cd;
        zr = nr;

        cp += code_step;
        if cp >= code_len_f {
            cp -= code_len_f;
            if cp >= code_len_f {
                cp = cp.rem_euclid(code_len_f);
            }
        } else if cp < 0.0 {
            cp += code_len_f;
            if cp < 0.0 {
                cp = cp.rem_euclid(code_len_f);
            }
        }
    }
}

/// Render one block of milliseconds into its own byte buffer.
fn render_block(
    channels: &[Channel],
    block_index: usize,
    samples_per_ms: usize,
    total_samples: u64,
    seed: u64,
    scale: f64,
    outage_windows: &[OutageWindow],
) -> Result<BlockStats> {
    let block_samples_total = (BLOCK_MS * samples_per_ms) as u64;
    let first_sample = block_index as u64 * block_samples_total;
    if first_sample >= total_samples {
        return Ok(BlockStats {
            bytes: Vec::new(),
            samples: 0,
            max_abs: 0,
            clipped: 0,
        });
    }
    let n_block = (total_samples - first_sample).min(block_samples_total) as usize;
    let mut bytes = vec![0u8; n_block * 4];
    let mut ibuf = vec![0f64; samples_per_ms];
    let mut qbuf = vec![0f64; samples_per_ms];

    let first_ms = block_index * BLOCK_MS;
    let block_ms_count = n_block.div_ceil(samples_per_ms);
    let inv_spm = 1.0 / samples_per_ms as f64;
    let mut clipped_samples = 0u64;
    let mut max_abs = 0i64;
    let mut produced = 0usize;

    for local_ms in 0..block_ms_count {
        let k = first_ms + local_ms;
        let t_ms_s = k as f64 * 1e-3;
        let in_outage = outage_windows.iter().any(|w| w.contains_time(t_ms_s));
        let n = (n_block - produced).min(samples_per_ms);
        let ib = &mut ibuf[..n];
        let qb = &mut qbuf[..n];
        ib.fill(0.0);
        qb.fill(0.0);

        if !in_outage {
            for ch in channels {
                let Some(step) = ch.steps.get(k) else {
                    continue;
                };
                let code = &ch.code[..ch.code_len];
                let amp = ch.amplitude;
                match (ch.subcarrier, ch.data_chip_parity) {
                    // Some signals (L2C) carry data on one chip parity only; the
                    // other slots stay data-free.
                    (Subcarrier::None, Some(parity)) => {
                        let sign = step.bit_sign;
                        accumulate_channel(ib, qb, code, step, amp, inv_spm, |idx, _, base| {
                            let v = if (idx as u8 & 1) == parity {
                                base
                            } else {
                                base * sign
                            };
                            (v, 0.0)
                        });
                    }
                    (Subcarrier::None, None) => {
                        accumulate_channel(ib, qb, code, step, amp, inv_spm, |_, _, base| {
                            (base, 0.0)
                        });
                    }
                    // Sub-carriers stay locked to the continuous code chip grid
                    // rather than resetting at millisecond boundaries.
                    (Subcarrier::Boc11, _) => {
                        accumulate_channel(ib, qb, code, step, amp, inv_spm, |_, cp, base| {
                            (base * boc_sign(cp, 1.0), 0.0)
                        });
                    }
                    (Subcarrier::CbocB, _) => {
                        accumulate_channel(ib, qb, code, step, amp, inv_spm, |_, cp, base| {
                            (
                                base * (E1_ALPHA * boc_sign(cp, 1.0) + E1_BETA * boc_sign(cp, 6.0)),
                                0.0,
                            )
                        });
                    }
                    (Subcarrier::CbocC, _) => {
                        accumulate_channel(ib, qb, code, step, amp, inv_spm, |_, cp, base| {
                            (
                                base * (E1_ALPHA * boc_sign(cp, 1.0) - E1_BETA * boc_sign(cp, 6.0)),
                                0.0,
                            )
                        });
                    }
                    (Subcarrier::Tmboc, _) => {
                        // TMBOC(6,1,4/33): BOC(6,1) on chips 0, 4, 6 and 29 of
                        // every 33-chip block, BOC(1,1) elsewhere.
                        accumulate_channel(ib, qb, code, step, amp, inv_spm, |idx, cp, base| {
                            let ratio = if matches!(idx % 33, 0 | 4 | 6 | 29) {
                                6.0
                            } else {
                                1.0
                            };
                            (base * boc_sign(cp, ratio), 0.0)
                        });
                    }
                    (Subcarrier::Qmboc, _) => {
                        // QMBOC is complex: BOC(6,1) sits in quadrature with
                        // BOC(1,1), matching ICD eq. (4-11).
                        accumulate_channel(ib, qb, code, step, amp, inv_spm, |_, cp, base| {
                            (
                                base * QMBOC_BOC11 * boc_sign(cp, 1.0),
                                -base * QMBOC_BOC61 * boc_sign(cp, 6.0),
                            )
                        });
                    }
                }
            }
        }

        // Independent noise stream per millisecond keeps blocks reproducible.
        let mut rng = Rng::new(seed ^ (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let out_slice = &mut bytes[produced * 4..(produced + n) * 4];
        let (out_chunks, _) = out_slice.as_chunks_mut::<4>();
        for ((&iv, &qv), dst) in ib.iter().zip(qb.iter()).zip(out_chunks) {
            let (ni, nq) = rng.gaussian_pair();
            let raw_i = (iv + ni) * scale;
            let raw_q = (qv + nq) * scale;
            let ri = raw_i.round();
            let rq = raw_q.round();
            let vi = ri.clamp(i16::MIN as f64, i16::MAX as f64) as i64;
            let vq = rq.clamp(i16::MIN as f64, i16::MAX as f64) as i64;
            if (ri as i64) != vi || (rq as i64) != vq {
                clipped_samples += 1;
            }
            max_abs = max_abs.max(vi.abs()).max(vq.abs());
            let [i0, i1] = (vi as i16).to_le_bytes();
            let [q0, q1] = (vq as i16).to_le_bytes();
            *dst = [i0, i1, q0, q1];
        }
        produced += n;
    }

    Ok(BlockStats {
        bytes,
        samples: n_block as u64,
        max_abs,
        clipped: clipped_samples,
    })
}

/// Generate interleaved little-endian int16 I/Q into `path`.
pub fn generate_iq(
    path: &Path,
    channels: &[Channel],
    total_samples: u64,
    sample_rate: f64,
    seed: u64,
    agc_target_rms: f64,
    progress: impl FnMut(f64),
) -> Result<SynthStats> {
    generate_iq_with_outages(
        path,
        channels,
        total_samples,
        sample_rate,
        seed,
        agc_target_rms,
        &[],
        progress,
    )
}

/// Generate interleaved little-endian int16 I/Q into `path`, suppressing signal
/// components during each closed-open `outage_windows` interval while leaving
/// thermal noise continuous.
#[allow(clippy::too_many_arguments)]
pub fn generate_iq_with_outages(
    path: &Path,
    channels: &[Channel],
    total_samples: u64,
    sample_rate: f64,
    seed: u64,
    agc_target_rms: f64,
    outage_windows: &[OutageWindow],
    progress: impl FnMut(f64),
) -> Result<SynthStats> {
    generate_iq_with_outages_reusing(
        path,
        channels,
        total_samples,
        sample_rate,
        seed,
        agc_target_rms,
        outage_windows,
        false,
        progress,
    )
}

/// Same as [`generate_iq_with_outages`] but optionally reuses an existing file
/// in place (`reuse_out`), which avoids a fresh tmpfs page allocation for every
/// live chunk.
#[allow(clippy::too_many_arguments)]
pub fn generate_iq_with_outages_reusing(
    path: &Path,
    channels: &[Channel],
    total_samples: u64,
    sample_rate: f64,
    seed: u64,
    agc_target_rms: f64,
    outage_windows: &[OutageWindow],
    reuse_out: bool,
    mut progress: impl FnMut(f64),
) -> Result<SynthStats> {
    let samples_per_ms = (sample_rate / 1000.0).round() as usize;
    if samples_per_ms == 0 {
        anyhow::bail!("sample rate must be at least 1 kSps");
    }
    let n_ms = total_samples.div_ceil(samples_per_ms as u64) as usize;

    // Simple AGC: choose one fixed gain so the composite in-phase RMS hits the
    // target.  Clipping is counted and reported in the manifest.
    let signal_power: f64 = channels.iter().map(|c| c.amplitude * c.amplitude).sum();
    let in_phase_var = 1.0 + 0.5 * signal_power;
    let scale = agc_target_rms / in_phase_var.sqrt();
    let noise_rms_lsb = scale;
    let signal_rms_lsb = scale * (0.5 * signal_power).sqrt();

    let file = if reuse_out {
        // Live chunk recycling: keep the inode (and its tmpfs pages) and just
        // resize/overwrite.  O_TRUNC would free the pages and force the kernel
        // to allocate them again while the USRP is transmitting, which showed
        // up as USB3 TX underflows at 20.46 Msps.
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .with_context(|| format!("cannot open IQ file for reuse {}", path.display()))?
    } else {
        File::create(path).with_context(|| format!("cannot create IQ file {}", path.display()))?
    };
    let total_bytes = (n_ms as u64) * (samples_per_ms as u64) * 4;
    file.set_len(total_bytes)
        .with_context(|| format!("cannot size IQ file {}", path.display()))?;
    let mut out = BufWriter::with_capacity(8 << 20, file);

    let env_cap = std::env::var("GNSS_SYNTH_THREADS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(MAX_WORKERS);
    // Live TX chunks are written to tmpfs (/dev/shm).  Keep four cores free
    // for UHD while still generating 20.46 Msps faster than real time.  More
    // workers than this measurably increased 20.46 Msps TX underflows (the
    // USB3 path is sensitive to CPU contention), so cap at 12.
    let live_cap = if path.starts_with("/dev/shm") {
        std::thread::available_parallelism()
            .map(|n| n.get().saturating_sub(2).clamp(4, 12))
            .unwrap_or(4)
    } else {
        MAX_WORKERS
    };
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, MAX_WORKERS.min(env_cap).min(live_cap));
    let n_blocks = n_ms.div_ceil(BLOCK_MS);

    let mut written = 0u64;
    let mut clipped_samples = 0u64;
    let mut max_abs = 0i64;

    for batch_start in (0..n_blocks).step_by(workers) {
        let batch_end = (batch_start + workers).min(n_blocks);
        let results: Vec<Result<BlockStats>> = std::thread::scope(|scope| {
            let handles: Vec<_> = (batch_start..batch_end)
                .map(|block| {
                    scope.spawn(move || {
                        render_block(
                            channels,
                            block,
                            samples_per_ms,
                            total_samples,
                            seed,
                            scale,
                            outage_windows,
                        )
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| match handle.join() {
                    Ok(result) => result,
                    Err(_) => anyhow::bail!("synthesis worker panicked"),
                })
                .collect()
        });

        for result in results {
            let stats = result?;
            out.write_all(&stats.bytes)?;
            written += stats.samples;
            clipped_samples += stats.clipped;
            max_abs = max_abs.max(stats.max_abs);
        }
        progress(written as f64 / total_samples as f64);
    }

    out.flush()?;
    Ok(SynthStats {
        samples: written,
        scale,
        noise_rms_lsb,
        signal_rms_lsb,
        max_abs,
        clipped_samples,
    })
}
