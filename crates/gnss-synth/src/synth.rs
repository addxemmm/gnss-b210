//! Sample-rate synthesis: per-sample NCO, C/A code, data bits, noise, AGC and
//! int16 quantization.
//!
//! The ms grid is independent: every millisecond carries its own code phase,
//! carrier phase and data bit in [`MsStep`].  We therefore render blocks of
//! milliseconds in parallel on all available cores.  Inside a millisecond the
//! code/carrier state is carried in `f32` and sub-carriers come from a 12-step
//! per-chip lookup table; the `f64` [`MsStep`] boundary values re-seed that
//! state every millisecond, so nothing drifts over long runs.
//!
//! Each worker owns its scratch buffers and (on Unix) writes its block straight
//! to the final file offset, so synthesis and disk/tmpfs I/O overlap.  Noise is
//! seeded per millisecond, so the output does not depend on thread scheduling.

use std::fs::File;
#[cfg(not(unix))]
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender, SyncSender};

use anyhow::{anyhow, Context, Result};
use gnss_core::galileo::{E1_ALPHA, E1_BETA};

use crate::impairments::{Impairments, JammerKind, JammerSpec, MultipathSelector};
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

/// Sub-carrier samples per code chip: BOC(6,1) flips every half sub-chip.
const SUB_STEPS: usize = 12;

/// `sc(1.023 MHz)` sign per 1/12-chip step.
const SUB_BOC11: [f32; SUB_STEPS] = [
    1.0, 1.0, 1.0, 1.0, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0, -1.0, -1.0,
];
/// `sc(6.138 MHz)` sign per 1/12-chip step.
const SUB_BOC61: [f32; SUB_STEPS] = [
    1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0,
];

/// `sqrt(29/33)`: BOC(1,1) amplitude of the unit-power QMBOC(6,1,4/33)
/// pilot sub-carrier (29/33 of the pilot power).
const QMBOC_BOC11: f64 = 0.937_436_866_561_092;
/// `sqrt(4/33)`: BOC(6,1) amplitude of the unit-power QMBOC(6,1,4/33)
/// pilot sub-carrier (4/33 of the pilot power).
const QMBOC_BOC61: f64 = 0.348_155_311_911_395_7;

const fn scaled(table: [f32; SUB_STEPS], factor: f32) -> [f32; SUB_STEPS] {
    let mut out = [0.0f32; SUB_STEPS];
    let mut i = 0;
    while i < SUB_STEPS {
        out[i] = table[i] * factor;
        i += 1;
    }
    out
}

/// `alpha*sc(1) + s*beta*sc(6)`: composite sub-carrier per sub-chip step.
const fn combined(alpha: f32, beta: f32, sign: f32) -> [f32; SUB_STEPS] {
    let mut out = [0.0f32; SUB_STEPS];
    let mut i = 0;
    while i < SUB_STEPS {
        out[i] = alpha * SUB_BOC11[i] + sign * beta * SUB_BOC61[i];
        i += 1;
    }
    out
}

const SUB_CBOC_B: [f32; SUB_STEPS] = combined(E1_ALPHA as f32, E1_BETA as f32, 1.0);
const SUB_CBOC_C: [f32; SUB_STEPS] = combined(E1_ALPHA as f32, E1_BETA as f32, -1.0);
/// In-phase (BOC(1,1)) weights of QMBOC.
const SUB_QMBOC_I: [f32; SUB_STEPS] = scaled(SUB_BOC11, QMBOC_BOC11 as f32);
/// Quadrature (BOC(6,1)) weights of QMBOC, sign folded in.
const SUB_QMBOC_Q: [f32; SUB_STEPS] = scaled(SUB_BOC61, -(QMBOC_BOC61 as f32));

/// Per-worker scratch buffers; reused for every block the worker renders.
struct Scratch {
    ibuf: Vec<f32>,
    qbuf: Vec<f32>,
    bytes: Vec<u8>,
    samples: u64,
    max_abs: i64,
    clipped: u64,
}

impl Scratch {
    fn new(samples_per_ms: usize) -> Self {
        Self {
            ibuf: vec![0.0; samples_per_ms],
            qbuf: vec![0.0; samples_per_ms],
            bytes: Vec::new(),
            samples: 0,
            max_abs: 0,
            clipped: 0,
        }
    }
}

/// Accumulate one millisecond of a single channel into `(ib, qb)`.
///
/// Dispatching by subcarrier/gating outside this generic helper lets the
/// compiler monomorphize each modulation into a tight loop with incremental
/// code-phase tracking and no per-sample `rem_euclid`/`floor` calls.  `modulate`
/// receives the chip index, the 1/12-chip sub-carrier step and the signed chip
/// amplitude.
#[inline(always)]
fn accumulate_channel<F>(
    ib: &mut [f32],
    qb: &mut [f32],
    code: &[i8],
    step: &MsStep,
    amplitude: f32,
    inv_spm: f64,
    mut modulate: F,
) where
    F: FnMut(usize, usize, f32) -> (f32, f32),
{
    let n = ib.len();
    let code_len = code.len();
    if code_len == 0 || n == 0 {
        return;
    }

    // Integer chip index plus the fractional chip position, both carried in
    // `f32` for the duration of this millisecond.  The advance is split into a
    // whole-chip part (usually 0) and a fraction so the index stays exact.
    let code_len_f = code.len() as f64;
    let advance = (step.code_span * inv_spm).rem_euclid(code_len_f);
    let whole = advance.floor();
    let step_chips = whole as usize;
    let step_frac = (advance - whole) as f32;

    let start = step.code0.rem_euclid(code_len_f);
    let start_floor = start.floor();
    let mut idx = (start_floor as usize) % code_len;
    let mut frac = (start - start_floor) as f32;
    // `start - start_floor` can round up to 1.0 in f32; fold that chip.
    if frac >= 1.0 {
        frac = 0.0;
        idx += 1;
        if idx == code_len {
            idx = 0;
        }
    }

    // Per-sample carrier increment.  Only the fractional part matters for the
    // phasor, but the full increment was built from the light-time difference,
    // so the Doppler is preserved.
    let delta = (step.dphase * inv_spm).rem_euclid(std::f64::consts::TAU) as f32;
    let (sd, cd) = delta.sin_cos();
    let (si, co) = (step.phase0 as f32).sin_cos();
    let (mut zr, mut zi) = (co, si);
    let signed_amp = amplitude * step.bit_sign as f32;

    for s in 0..n {
        let chip = code[idx] as f32;
        // `frac` is in [0, 1), so the product is < 12; clamp guards the
        // rounding case where it lands exactly on 12.
        let sub = ((frac * SUB_STEPS as f32) as usize).min(SUB_STEPS - 1);
        let (vr, vi) = modulate(idx, sub, chip * signed_amp);
        ib[s] += vr * zr - vi * zi;
        qb[s] += vr * zi + vi * zr;

        let nr = zr * cd - zi * sd;
        zi = zr * sd + zi * cd;
        zr = nr;

        frac += step_frac;
        let carry = (frac >= 1.0) as usize;
        if carry == 1 {
            frac -= 1.0;
        }
        let mut next = idx + step_chips + carry;
        while next >= code_len {
            next -= code_len;
        }
        idx = next;
    }
}

/// Accumulate one millisecond of `ch` using its configured modulation.
///
/// Dispatching by subcarrier/gating outside [`accumulate_channel`] lets the
/// compiler monomorphize each modulation into the tight incremental loop.
#[inline(always)]
fn accumulate_modulated(
    ib: &mut [f32],
    qb: &mut [f32],
    ch: &Channel,
    step: &MsStep,
    amplitude: f32,
    inv_spm: f64,
) {
    let code = &ch.code[..ch.code_len];
    match (ch.subcarrier, ch.data_chip_parity) {
        // Some signals (L2C) carry data on one chip parity only; the
        // other slots stay data-free.
        (Subcarrier::None, Some(parity)) => {
            let sign = step.bit_sign as f32;
            accumulate_channel(ib, qb, code, step, amplitude, inv_spm, |idx, _, base| {
                let v = if (idx as u8 & 1) == parity {
                    base
                } else {
                    base * sign
                };
                (v, 0.0)
            });
        }
        (Subcarrier::None, None) => {
            accumulate_channel(ib, qb, code, step, amplitude, inv_spm, |_, _, base| {
                (base, 0.0)
            });
        }
        // Sub-carriers stay locked to the continuous code chip grid
        // rather than resetting at millisecond boundaries.
        (Subcarrier::Boc11, _) => {
            accumulate_channel(ib, qb, code, step, amplitude, inv_spm, |_, sub, base| {
                (base * SUB_BOC11[sub], 0.0)
            });
        }
        (Subcarrier::CbocB, _) => {
            accumulate_channel(ib, qb, code, step, amplitude, inv_spm, |_, sub, base| {
                (base * SUB_CBOC_B[sub], 0.0)
            });
        }
        (Subcarrier::CbocC, _) => {
            accumulate_channel(ib, qb, code, step, amplitude, inv_spm, |_, sub, base| {
                (base * SUB_CBOC_C[sub], 0.0)
            });
        }
        (Subcarrier::Tmboc, _) => {
            // TMBOC(6,1,4/33): BOC(6,1) on chips 0, 4, 6 and 29 of
            // every 33-chip block, BOC(1,1) elsewhere.
            accumulate_channel(ib, qb, code, step, amplitude, inv_spm, |idx, sub, base| {
                let table = if matches!(idx % 33, 0 | 4 | 6 | 29) {
                    &SUB_BOC61
                } else {
                    &SUB_BOC11
                };
                (base * table[sub], 0.0)
            });
        }
        (Subcarrier::Qmboc, _) => {
            // QMBOC is complex: BOC(6,1) sits in quadrature with
            // BOC(1,1), matching ICD eq. (4-11).
            accumulate_channel(ib, qb, code, step, amplitude, inv_spm, |_, sub, base| {
                (base * SUB_QMBOC_I[sub], base * SUB_QMBOC_Q[sub])
            });
        }
    }
}

/// Inject all jammers active in this millisecond into `(ib, qb)`.
///
/// CW tones and band noise derive their phase from the absolute sample time, so
/// the result is independent of block and millisecond partitioning.  The noise
/// stream has its own seed, leaving the thermal-noise stream bit-identical.
fn inject_jammers(
    ib: &mut [f32],
    qb: &mut [f32],
    jammers: &[JammerSpec],
    signal_power: f64,
    global_start_sample: u64,
    sample_rate: f64,
    seed: u64,
) {
    let n = ib.len();
    if jammers.is_empty() || n == 0 {
        return;
    }
    let t0 = global_start_sample as f64 / sample_rate;
    let t_end = (global_start_sample + n as u64) as f64 / sample_rate;
    let mut rng = Rng::new(
        seed ^ 0x4A41_4D4D_4552_0001 ^ global_start_sample.wrapping_mul(0x9E37_79B9_7F4A_7C15),
    );
    for spec in jammers {
        if spec.start_s >= t_end || spec.end_s <= t0 {
            continue;
        }
        let power = spec.complex_power(signal_power);
        if !power.is_finite() || power <= 0.0 {
            continue;
        }
        let dphi = std::f64::consts::TAU * spec.offset_hz / sample_rate;
        let (sd, cd) = dphi.sin_cos();
        // (sin, cos) at the start of the millisecond.  The absolute start time
        // keeps the phase continuous across milliseconds and blocks.
        let (mut sr, mut cr) = (std::f64::consts::TAU * spec.offset_hz * t0).sin_cos();
        let whole_ms = spec.start_s <= t0 && spec.end_s >= t_end;
        match spec.kind {
            JammerKind::Cw => {
                let amp = power.sqrt() as f32;
                for s in 0..n {
                    let active = whole_ms
                        || spec.active_at((global_start_sample + s as u64) as f64 / sample_rate);
                    if active {
                        ib[s] += amp * cr as f32;
                        qb[s] += amp * sr as f32;
                    }
                    let next_cos = cr * cd - sr * sd;
                    sr = sr * cd + cr * sd;
                    cr = next_cos;
                }
            }
            JammerKind::Band => {
                // Complex AWGN with per-component sigma^2 = P/2, so the total
                // complex power is P.  A complex rotation by offset_hz shifts
                // the (wideband) noise around that frequency.
                let sigma = (power / 2.0).sqrt() as f32;
                for s in 0..n {
                    let (ni, nq) = rng.gaussian_pair();
                    let active = whole_ms
                        || spec.active_at((global_start_sample + s as u64) as f64 / sample_rate);
                    if active {
                        let (fr, fi) = (ni as f32, nq as f32);
                        ib[s] += sigma * (fr * cr as f32 - fi * sr as f32);
                        qb[s] += sigma * (fr * sr as f32 + fi * cr as f32);
                    }
                    let next_cos = cr * cd - sr * sd;
                    sr = sr * cd + cr * sd;
                    cr = next_cos;
                }
            }
        }
    }
}

/// Render one block of milliseconds into `scratch`, returning its statistics.
#[allow(clippy::too_many_arguments)]
fn render_block(
    channels: &[Channel],
    block_index: usize,
    samples_per_ms: usize,
    sample_rate: f64,
    total_samples: u64,
    seed: u64,
    scale: f32,
    outage_windows: &[OutageWindow],
    impairments: &Impairments,
    signal_power: f64,
    scratch: &mut Scratch,
) -> Result<()> {
    let block_samples_total = (BLOCK_MS * samples_per_ms) as u64;
    let first_sample = block_index as u64 * block_samples_total;
    debug_assert!(first_sample < total_samples);
    if first_sample >= total_samples {
        scratch.samples = 0;
        scratch.max_abs = 0;
        scratch.clipped = 0;
        return Ok(());
    }
    let n_block = (total_samples - first_sample).min(block_samples_total) as usize;
    scratch.bytes.resize(n_block * 4, 0);
    scratch.samples = n_block as u64;
    scratch.max_abs = 0;
    scratch.clipped = 0;

    let first_ms = block_index * BLOCK_MS;
    let block_ms_count = n_block.div_ceil(samples_per_ms);
    let inv_spm = 1.0 / samples_per_ms as f64;
    let mut produced = 0usize;

    for local_ms in 0..block_ms_count {
        let k = first_ms + local_ms;
        let t_ms_s = k as f64 * 1e-3;
        let in_outage = outage_windows.iter().any(|w| w.contains_time(t_ms_s));
        let n = (n_block - produced).min(samples_per_ms);

        {
            let ib = &mut scratch.ibuf[..n];
            let qb = &mut scratch.qbuf[..n];
            ib.fill(0.0);
            qb.fill(0.0);

            if !in_outage {
                for ch in channels {
                    let Some(step) = ch.steps.get(k) else {
                        continue;
                    };
                    // `amp_scale` is exactly 1.0 unless an elevation/mask
                    // impairment was applied, so the baseline float path is
                    // unchanged (multiplying by 1.0 is exact).
                    let amp = if step.amp_scale == 1.0 {
                        ch.amplitude as f32
                    } else {
                        (ch.amplitude * step.amp_scale as f64) as f32
                    };
                    if amp == 0.0 {
                        continue;
                    }
                    accumulate_modulated(ib, qb, ch, step, amp, inv_spm);

                    if let Some(mp) = &impairments.multipath {
                        // `mp_scale` is 1.0 unless `--multipath-sv` selected a
                        // subset of channels; `!= 0.0` keeps the baseline
                        // arithmetic bit-identical for the default `all` case.
                        if step.mp_scale != 0.0 {
                            let echo_amp =
                                (ch.amplitude * mp.gain_linear() * step.amp_scale as f64) as f32;
                            if echo_amp > 0.0 {
                                // Delayed, attenuated and slowly drifting replica.
                                // The code phase is shifted back by the echo delay
                                // (the echo arrives later) while the chip advance is
                                // unchanged; the extra Doppler rides on `dphase`.
                                let mut echo = *step;
                                echo.code0 =
                                    (step.code0 - mp.delay_chips).rem_euclid(ch.code_len as f64);
                                echo.dphase =
                                    step.dphase + std::f64::consts::TAU * mp.dopp_hz * 1e-3;
                                echo.phase0 = (step.phase0 + std::f64::consts::FRAC_PI_2)
                                    .rem_euclid(std::f64::consts::TAU);
                                accumulate_modulated(ib, qb, ch, &echo, echo_amp, inv_spm);
                            }
                        }
                    }
                }
            }

            // Jammers are independent of the outage windows and of the signal
            // accumulation order: they use their own deterministic streams.
            inject_jammers(
                ib,
                qb,
                &impairments.jammers,
                signal_power,
                first_sample + produced as u64,
                sample_rate,
                seed,
            );
        }

        // Independent noise stream per millisecond keeps blocks reproducible.
        let mut rng = Rng::new(seed ^ (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let out_slice = &mut scratch.bytes[produced * 4..(produced + n) * 4];
        let (out_chunks, _) = out_slice.as_chunks_mut::<4>();
        let mut clipped = 0u64;
        let mut max_abs = 0i64;
        for ((&iv, &qv), dst) in scratch.ibuf[..n]
            .iter()
            .zip(&scratch.qbuf[..n])
            .zip(out_chunks)
        {
            let (ni, nq) = rng.gaussian_pair();
            let ri = ((iv + ni as f32) * scale).round();
            let rq = ((qv + nq as f32) * scale).round();
            let ci = ri.clamp(i16::MIN as f32, i16::MAX as f32);
            let cq = rq.clamp(i16::MIN as f32, i16::MAX as f32);
            if ci != ri || cq != rq {
                clipped += 1;
            }
            let vi = ci as i16;
            let vq = cq as i16;
            max_abs = max_abs.max((vi as i64).abs()).max((vq as i64).abs());
            let [i0, i1] = vi.to_le_bytes();
            let [q0, q1] = vq.to_le_bytes();
            *dst = [i0, i1, q0, q1];
        }
        scratch.clipped += clipped;
        scratch.max_abs = scratch.max_abs.max(max_abs);
        produced += n;
    }

    Ok(())
}

#[cfg(unix)]
fn write_block_at(file: &File, bytes: &[u8], offset: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(file, bytes, offset)
}

/// One finished block, reported by a worker.
struct WorkerDone {
    slot: usize,
    /// Only the non-Unix path writes on the main thread, in block order.
    #[allow(dead_code)]
    block: usize,
    #[allow(dead_code)]
    offset: u64,
    samples: u64,
    max_abs: i64,
    clipped: u64,
    #[allow(dead_code)]
    bytes: Option<Vec<u8>>,
}

enum WorkerMsg {
    Done(WorkerDone),
    Failed { slot: usize, message: String },
}

#[allow(clippy::too_many_arguments)]
fn worker_loop(
    slot: usize,
    jobs: Receiver<Option<usize>>,
    results: Sender<WorkerMsg>,
    channels: &[Channel],
    samples_per_ms: usize,
    sample_rate: f64,
    total_samples: u64,
    seed: u64,
    scale: f32,
    outage_windows: &[OutageWindow],
    impairments: &Impairments,
    signal_power: f64,
    file: &File,
) {
    let mut scratch = Scratch::new(samples_per_ms);
    while let Some(block) = jobs.recv().ok().flatten() {
        let offset = block as u64 * (BLOCK_MS * samples_per_ms) as u64 * 4;
        // A panic aborts the process in release (panic = "abort"); in debug
        // builds it is reported instead of wedging the pool.
        let rendered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            render_block(
                channels,
                block,
                samples_per_ms,
                sample_rate,
                total_samples,
                seed,
                scale,
                outage_windows,
                impairments,
                signal_power,
                &mut scratch,
            )
        }));
        let message = match rendered {
            Err(_) => WorkerMsg::Failed {
                slot,
                message: format!("synthesis worker panicked on block {block}"),
            },
            Ok(Err(err)) => WorkerMsg::Failed {
                slot,
                message: format!("render block {block}: {err}"),
            },
            Ok(Ok(())) => {
                #[cfg(unix)]
                {
                    let len = scratch.samples as usize * 4;
                    match write_block_at(file, &scratch.bytes[..len], offset) {
                        Ok(()) => WorkerMsg::Done(WorkerDone {
                            slot,
                            block,
                            offset,
                            samples: scratch.samples,
                            max_abs: scratch.max_abs,
                            clipped: scratch.clipped,
                            bytes: None,
                        }),
                        Err(err) => WorkerMsg::Failed {
                            slot,
                            message: format!("write block {block} at {offset}: {err}"),
                        },
                    }
                }
                #[cfg(not(unix))]
                {
                    let _ = (file, offset);
                    WorkerMsg::Done(WorkerDone {
                        slot,
                        block,
                        offset,
                        samples: scratch.samples,
                        max_abs: scratch.max_abs,
                        clipped: scratch.clipped,
                        bytes: Some(std::mem::take(&mut scratch.bytes)),
                    })
                }
            }
        };
        if results.send(message).is_err() {
            break;
        }
    }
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
    progress: impl FnMut(f64),
) -> Result<SynthStats> {
    generate_iq_with_impairments(
        path,
        channels,
        total_samples,
        sample_rate,
        seed,
        agc_target_rms,
        outage_windows,
        reuse_out,
        &Impairments::default(),
        progress,
    )
}

/// Same as [`generate_iq_with_outages_reusing`] plus optional physical-channel
/// (elevation/mask gains already baked into [`MsStep::amp_scale`]), two-ray
/// multipath and RF jammer impairments.
#[allow(clippy::too_many_arguments)]
pub fn generate_iq_with_impairments(
    path: &Path,
    channels: &[Channel],
    total_samples: u64,
    sample_rate: f64,
    seed: u64,
    agc_target_rms: f64,
    outage_windows: &[OutageWindow],
    reuse_out: bool,
    impairments: &Impairments,
    mut progress: impl FnMut(f64),
) -> Result<SynthStats> {
    let samples_per_ms = (sample_rate / 1000.0).round() as usize;
    if samples_per_ms == 0 {
        anyhow::bail!("sample rate must be at least 1 kSps");
    }
    let n_ms = total_samples.div_ceil(samples_per_ms as u64) as usize;

    // Simple AGC: choose one fixed gain so the composite in-phase RMS hits the
    // target.  Clipping is counted and reported in the manifest.  The echo of
    // the two-ray model and any jammer (worst case: every window open) add to
    // the power budget so int16 quantization does not saturate.
    let mut signal_power: f64 = channels.iter().map(|c| c.amplitude * c.amplitude).sum();
    if let Some(mp) = &impairments.multipath {
        let echo = mp.gain_linear();
        match &mp.selector {
            MultipathSelector::All => signal_power *= 1.0 + echo * echo,
            _ => {
                // Weight each channel by the fraction of milliseconds that
                // actually carry the echo (set by apply_channel_impairments).
                let targeted: f64 = channels
                    .iter()
                    .map(|c| {
                        let total = c.steps.len();
                        if total == 0 {
                            0.0
                        } else {
                            let active = c.steps.iter().filter(|step| step.mp_scale != 0.0).count();
                            c.amplitude * c.amplitude * (active as f64 / total as f64)
                        }
                    })
                    .sum();
                signal_power += targeted * echo * echo;
            }
        }
    }
    let jammer_power = impairments.worst_case_jammer_power(signal_power);
    let in_phase_var = if jammer_power > 0.0 {
        1.0 + 0.5 * signal_power + 0.5 * jammer_power
    } else {
        1.0 + 0.5 * signal_power
    };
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

    std::thread::scope(|scope| -> Result<()> {
        let (result_tx, result_rx) = channel::<WorkerMsg>();
        let mut job_txs: Vec<SyncSender<Option<usize>>> = Vec::with_capacity(workers);
        let file = &file;
        for slot in 0..workers {
            let (tx, rx) = sync_channel::<Option<usize>>(0);
            job_txs.push(tx);
            let results = result_tx.clone();
            scope.spawn(move || {
                worker_loop(
                    slot,
                    rx,
                    results,
                    channels,
                    samples_per_ms,
                    sample_rate,
                    total_samples,
                    seed,
                    scale as f32,
                    outage_windows,
                    impairments,
                    signal_power,
                    file,
                )
            });
        }
        drop(result_tx);

        // Feed one block per worker, then hand each worker the next block as
        // soon as it reports the previous one.  This keeps at most `workers`
        // blocks in flight (bounded memory) and keeps the pool persistent.
        let mut next_block = 0usize;
        let mut inflight = 0usize;
        let mut completed = 0usize;
        let mut failure: Option<anyhow::Error> = None;
        for tx in &job_txs {
            let job = if next_block < n_blocks {
                let job = Some(next_block);
                next_block += 1;
                inflight += 1;
                job
            } else {
                None
            };
            if tx.send(job).is_err() {
                failure.get_or_insert_with(|| anyhow!("synthesis worker stopped unexpectedly"));
                inflight = inflight.saturating_sub(1);
            }
        }

        // Non-Unix platforms write on the main thread, in block order.
        #[cfg(not(unix))]
        let mut out = BufWriter::with_capacity(8 << 20, file);
        #[cfg(not(unix))]
        let mut pending: std::collections::BTreeMap<usize, Vec<u8>> =
            std::collections::BTreeMap::new();
        #[cfg(not(unix))]
        let mut next_write = 0usize;

        while inflight > 0 {
            let message = match result_rx.recv() {
                Ok(message) => message,
                Err(_) => {
                    failure.get_or_insert_with(|| anyhow!("synthesis worker exited early"));
                    break;
                }
            };
            inflight -= 1;
            let slot = match &message {
                WorkerMsg::Done(done) => done.slot,
                WorkerMsg::Failed { slot, .. } => *slot,
            };
            match message {
                WorkerMsg::Failed { message, .. } => {
                    failure.get_or_insert_with(|| anyhow!(message));
                }
                WorkerMsg::Done(done) => {
                    if failure.is_none() {
                        written += done.samples;
                        clipped_samples += done.clipped;
                        max_abs = max_abs.max(done.max_abs);
                        completed += 1;
                        #[cfg(not(unix))]
                        if let Some(bytes) = done.bytes {
                            pending.insert(done.block, bytes);
                            while let Some(bytes) = pending.remove(&next_write) {
                                if let Err(err) = out.write_all(&bytes) {
                                    failure.get_or_insert_with(|| {
                                        anyhow!("cannot write IQ block {next_write}: {err}")
                                    });
                                    break;
                                }
                                next_write += 1;
                            }
                        }
                        if completed.is_multiple_of(workers) {
                            progress(written as f64 / total_samples as f64);
                        }
                    }
                }
            }

            let job = if failure.is_some() || next_block >= n_blocks {
                None
            } else {
                let job = Some(next_block);
                next_block += 1;
                job
            };
            if job_txs[slot].send(job).is_err() {
                failure.get_or_insert_with(|| anyhow!("synthesis worker stopped unexpectedly"));
            } else if job.is_some() && failure.is_none() {
                inflight += 1;
            }
        }

        #[cfg(not(unix))]
        out.flush()?;
        if let Some(err) = failure {
            return Err(err);
        }
        Ok(())
    })?;

    if total_samples > 0 {
        progress(written as f64 / total_samples as f64);
    }

    Ok(SynthStats {
        samples: written,
        scale,
        noise_rms_lsb,
        signal_rms_lsb,
        max_abs,
        clipped_samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every 1/12-chip sub-carrier step must carry the same sign the continuous
    /// `sin(2*pi*ratio*code_phase)` formula gives inside that step.
    #[test]
    #[allow(clippy::needless_range_loop)]
    fn subcarrier_tables_match_continuous_signs() {
        for j in 0..SUB_STEPS {
            let frac = (j as f64 + 0.5) / SUB_STEPS as f64;
            let want11 = if frac < 0.5 { 1.0f32 } else { -1.0 };
            let x = frac * 6.0;
            let want61 = if x - x.floor() < 0.5 { 1.0f32 } else { -1.0 };
            assert_eq!(SUB_BOC11[j], want11, "BOC(1,1) sub-step {j}");
            assert_eq!(SUB_BOC61[j], want61, "BOC(6,1) sub-step {j}");
            assert_eq!(
                SUB_CBOC_B[j],
                E1_ALPHA as f32 * want11 + E1_BETA as f32 * want61
            );
            assert_eq!(
                SUB_CBOC_C[j],
                E1_ALPHA as f32 * want11 - E1_BETA as f32 * want61
            );
            assert_eq!(SUB_QMBOC_I[j], QMBOC_BOC11 as f32 * want11);
            assert_eq!(SUB_QMBOC_Q[j], -(QMBOC_BOC61 as f32) * want61);
        }
    }

    const BENCH_RINEX_GPS: &str = "\
     2              NAVIGATION DATA                         RINEX VERSION / TYPE
CCRINEXN V1.6.0 UX  CDDIS               02-JAN-22 18:31     PGM / RUN BY / DATE
IGS BROADCAST EPHEMERIS FILE                                COMMENT
    0.1211D-07 -0.7451D-08 -0.5960D-07  0.1192D-06          ION ALPHA
    0.1167D+06 -0.2458D+06 -0.6554D+05  0.1114D+07          ION BETA
    0.279396772385D-08 0.799360577730D-14   147456     2191 DELTA-UTC: A0,A1,T,W
    18                                                      LEAP SECONDS
                                                            END OF HEADER
 1 22  1  1  0  0  0.0 0.469126738608D-03-0.100044417195D-10 0.000000000000D+00
    0.390000000000D+02-0.141125000000D+03 0.398838041777D-08-0.624294238235D+00
   -0.736303627491D-05 0.112181392033D-01 0.469572842121D-05 0.515367499542D+04
    0.518400000000D+06-0.316649675369D-07-0.103661124009D+01 0.195577740669D-06
    0.986418769490D+00 0.299750000000D+03 0.884087601569D+00-0.813355308085D-08
   -0.377872882780D-09 0.100000000000D+01 0.219000000000D+04 0.000000000000D+00
    0.200000000000D+01 0.000000000000D+00 0.512227416039D-08 0.390000000000D+02
    0.511218000000D+06 0.400000000000D+01 0.000000000000D+00 0.000000000000D+00
";

    const BENCH_RINEX_BDS: &str = "\
     3.04           NAVIGATION DATA     M                   RINEX VERSION / TYPE
BCEmerge            test                20250606 005005 GMT PGM / RUN BY / DATE
BDSA   2.4214e-08  1.2666e-07 -1.1325e-06  1.7881e-06       IONOSPHERIC CORR
BDSB   1.1674e+05 -1.6384e+05  2.0316e+06 -1.7695e+06       IONOSPHERIC CORR
                                                            END OF HEADER
C19 2025 06 05 00 00 00-9.510626550764e-04 2.678746113816e-12 0.000000000000e+00
     1.000000000000e+00-5.000000000000e-01 3.671224349802e-09-1.654736970140e+00
    -1.448206603527e-07 9.597035823390e-04 6.367918103933e-06 5.282626733780e+03
     3.456000000000e+05 1.443549990654e-08-3.039956879389e+00-4.004687070847e-08
     9.839670621548e-01 2.451562500000e+02-5.793013325115e-01-6.745280968027e-09
     3.267993267894e-10 0.000000000000e+00 1.013000000000e+03 0.000000000000e+00
     2.000000000000e+00 0.000000000000e+00 1.030000000000e-08 1.030000000000e-08
     3.456000000000e+05 1.000000000000e+00
";

    /// Release-mode throughput gate for a wideband B1I + GPS L1 plan.
    ///
    /// Run with `cargo test -p gnss-synth --release -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn bench_wideband_throughput() {
        use crate::plan::{
            build_beidou_channels, build_channels, replan_with_baseband_offset, select_channels,
        };
        use crate::trajectory::RxPath;
        use gnss_core::atmo::AtmoConfig;
        use gnss_core::rinex::RinexNav;
        use gnss_core::time::from_gps_civil;

        const DURATION_S: f64 = 1.0;
        const FS: f64 = 20_460_000.0;
        const OFFSET_HZ: f64 = 7_161_000.0;

        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let bds = RinexNav::parse_str(BENCH_RINEX_BDS).unwrap();
        let bds_start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
        let mut b1i = build_beidou_channels(
            &bds,
            bds_start,
            &path,
            DURATION_S,
            FS,
            -90.0,
            1,
            45.0,
            false,
            AtmoConfig::default(),
        );
        assert!(!b1i.is_empty(), "no BeiDou B1I satellite selected");

        let gps = RinexNav::parse_str(BENCH_RINEX_GPS).unwrap();
        let gps_start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let setups = select_channels(&gps, gps_start, &path, -90.0, 1, 45.0).unwrap();
        let mut gps_l1 = build_channels(
            setups,
            &gps,
            gps_start,
            &path,
            DURATION_S,
            FS,
            18,
            AtmoConfig::default(),
        )
        .unwrap();
        assert!(!gps_l1.is_empty(), "no GPS L1 C/A satellite selected");

        let n_ms_bds = b1i[0].steps.len();
        replan_with_baseband_offset(&mut b1i[0], -OFFSET_HZ, bds_start, &path, n_ms_bds);
        let n_ms_gps = gps_l1[0].steps.len();
        replan_with_baseband_offset(&mut gps_l1[0], OFFSET_HZ, gps_start, &path, n_ms_gps);

        let mut channels = b1i;
        channels.extend(gps_l1);
        let total_samples = (DURATION_S * FS).round() as u64;
        let file = std::env::temp_dir().join("gnss_synth_bench_wideband.iq");

        let start = std::time::Instant::now();
        let stats = generate_iq_with_impairments(
            &file,
            &channels,
            total_samples,
            FS,
            7,
            3000.0,
            &[],
            false,
            &crate::impairments::Impairments::default(),
            |_| {},
        )
        .unwrap();
        let elapsed_s = start.elapsed().as_secs_f64();
        let elapsed_s = elapsed_s.max(f64::EPSILON);
        let msps = stats.samples as f64 / elapsed_s / 1e6;
        let realtime_ratio = (stats.samples as f64 / FS) / elapsed_s;
        println!(
            "bench_wideband_throughput: {} channels, {} samples @ {:.2} Msps -> {:.3} s elapsed, {:.2} Msps, {:.2}x realtime",
            channels.len(),
            stats.samples,
            FS / 1e6,
            elapsed_s,
            msps,
            realtime_ratio
        );
        let _ = std::fs::remove_file(&file);
    }
}
