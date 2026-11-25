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

use crate::plan::{Channel, Subcarrier};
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

/// Milliseconds rendered per work unit.  100 ms at 5 Msps is a 2 MB block.
const BLOCK_MS: usize = 100;
/// Cap the worker count so a live TX still has CPU headroom.
const MAX_WORKERS: usize = 12;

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

/// Render one block of milliseconds into its own byte buffer.
fn render_block(
    channels: &[Channel],
    block_index: usize,
    samples_per_ms: usize,
    total_samples: u64,
    seed: u64,
    scale: f64,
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
        let n = (n_block - produced).min(samples_per_ms);
        let ib = &mut ibuf[..n];
        let qb = &mut qbuf[..n];
        ib.fill(0.0);
        qb.fill(0.0);

        for ch in channels {
            let Some(step) = ch.steps.get(k) else {
                continue;
            };
            let signed_amp = ch.amplitude * step.bit_sign;
            // Per-sample phase increment.  Only the fractional part matters
            // for the phasor, but the full increment was built from the
            // light-time difference, so the Doppler is preserved.
            let delta = (step.dphase / samples_per_ms as f64).rem_euclid(std::f64::consts::TAU);
            let (sd, cd) = delta.sin_cos();
            let (si, co) = step.phase0.sin_cos();
            let (mut zr, mut zi) = (co, si);
            for s in 0..n {
                let frac = s as f64 * inv_spm;
                let code_phase = step.code0 + step.code_span * frac;
                let idx = (code_phase.floor() as i64).rem_euclid(ch.code_len as i64) as usize;
                // Some signals (L2C) carry data on one chip parity only; the
                // other slots stay data-free.
                let amp = match ch.data_chip_parity {
                    Some(parity) if idx as u8 & 1 != parity => ch.amplitude,
                    _ => signed_amp,
                };
                let base = amp * ch.code[idx] as f64;
                // The sub-carrier is locked to the code chip grid, not to the
                // millisecond grid; using the continuous code phase keeps the
                // BOC/CBOC waveform aligned as the code phase drifts.
                //
                // QMBOC is a complex sub-carrier: the BOC(6,1) part is in
                // phase quadrature with the BOC(1,1) part, so the pilot
                // component contributes to both I and Q of the baseband.
                // With the pilot at +90 deg, `a - j*b` maps b onto +I and a
                // onto +Q, matching ICD eq. (4-11).
                let (vr, vi) = match ch.subcarrier {
                    Subcarrier::None => (base, 0.0),
                    Subcarrier::Boc11 => (base * boc_sign(code_phase, 1.0), 0.0),
                    Subcarrier::CbocB => (
                        base * (E1_ALPHA * boc_sign(code_phase, 1.0)
                            + E1_BETA * boc_sign(code_phase, 6.0)),
                        0.0,
                    ),
                    Subcarrier::CbocC => (
                        base * (E1_ALPHA * boc_sign(code_phase, 1.0)
                            - E1_BETA * boc_sign(code_phase, 6.0)),
                        0.0,
                    ),
                    Subcarrier::Tmboc => {
                        // TMBOC(6,1,4/33): BOC(6,1) on chips 0, 4, 6 and 29 of
                        // every 33-chip block, BOC(1,1) elsewhere.  The pattern
                        // is locked to the (continuous) code chip index.
                        let ratio = if matches!(idx % 33, 0 | 4 | 6 | 29) {
                            6.0
                        } else {
                            1.0
                        };
                        (base * boc_sign(code_phase, ratio), 0.0)
                    }
                    Subcarrier::Qmboc => (
                        base * QMBOC_BOC11 * boc_sign(code_phase, 1.0),
                        -base * QMBOC_BOC61 * boc_sign(code_phase, 6.0),
                    ),
                };
                ib[s] += vr * zr - vi * zi;
                qb[s] += vr * zi + vi * zr;
                let nr = zr * cd - zi * sd;
                zi = zr * sd + zi * cd;
                zr = nr;
            }
        }

        // Independent noise stream per millisecond keeps blocks reproducible.
        let mut rng = Rng::new(seed ^ (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        for s in 0..n {
            let (ni, nq) = rng.gaussian_pair();
            let raw_i = (ib[s] + ni) * scale;
            let raw_q = (qb[s] + nq) * scale;
            let vi = raw_i.round().clamp(i16::MIN as f64, i16::MAX as f64) as i64;
            let vq = raw_q.round().clamp(i16::MIN as f64, i16::MAX as f64) as i64;
            if (raw_i.round() as i64) != vi || (raw_q.round() as i64) != vq {
                clipped_samples += 1;
            }
            max_abs = max_abs.max(vi.abs()).max(vq.abs());
            let o = produced * 4 + s * 4;
            bytes[o..o + 2].copy_from_slice(&(vi as i16).to_le_bytes());
            bytes[o + 2..o + 4].copy_from_slice(&(vq as i16).to_le_bytes());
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

    let file =
        File::create(path).with_context(|| format!("cannot create IQ file {}", path.display()))?;
    let mut out = BufWriter::with_capacity(8 << 20, file);

    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, MAX_WORKERS);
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
                        render_block(channels, block, samples_per_ms, total_samples, seed, scale)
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
