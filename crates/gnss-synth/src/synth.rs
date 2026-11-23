//! Sample-rate synthesis: per-sample NCO, C/A code, data bits, noise, AGC and
//! int16 quantization.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result};
use gnss_core::ca::CA_CHIPS;

use crate::plan::Channel;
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
    let mut out = BufWriter::with_capacity(1 << 20, file);
    let mut rng = Rng::new(seed);

    let mut ibuf = vec![0f64; samples_per_ms];
    let mut qbuf = vec![0f64; samples_per_ms];
    let mut bytes = vec![0u8; samples_per_ms * 4];
    let mut clipped_samples = 0u64;
    let mut max_abs = 0i64;
    let mut written = 0u64;

    for k in 0..n_ms {
        let n = (total_samples - written).min(samples_per_ms as u64) as usize;
        let ib = &mut ibuf[..n];
        let qb = &mut qbuf[..n];
        ib.fill(0.0);
        qb.fill(0.0);

        for ch in channels {
            let step = &ch.steps[k];
            let amp = ch.amplitude * step.bit_sign;
            // Per-sample phase increment.  Only the fractional part matters
            // for the phasor, but the full increment was built from the
            // light-time difference, so the Doppler is preserved.
            let delta = (step.dphase / samples_per_ms as f64).rem_euclid(std::f64::consts::TAU);
            let (sd, cd) = delta.sin_cos();
            let (si, co) = step.phase0.sin_cos();
            let (mut zr, mut zi) = (co, si);
            let inv_spm = 1.0 / samples_per_ms as f64;
            for s in 0..n {
                let frac = s as f64 * inv_spm;
                let code_phase = step.code0 + step.code_span * frac;
                let idx = (code_phase.floor() as i64).rem_euclid(CA_CHIPS as i64) as usize;
                let v = amp * ch.code[idx] as f64;
                ib[s] += v * zr;
                qb[s] += v * zi;
                let nr = zr * cd - zi * sd;
                zi = zr * sd + zi * cd;
                zr = nr;
            }
        }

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
            let o = s * 4;
            bytes[o..o + 2].copy_from_slice(&(vi as i16).to_le_bytes());
            bytes[o + 2..o + 4].copy_from_slice(&(vq as i16).to_le_bytes());
        }
        out.write_all(&bytes[..n * 4])?;
        written += n as u64;

        if k % 50 == 0 || k + 1 == n_ms {
            progress(written as f64 / total_samples as f64);
        }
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
