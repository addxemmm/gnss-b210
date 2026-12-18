//! Signal synthesis: per-millisecond interpolation, NCO, noise, AGC and
//! quantization, plus the truth/SigMF/manifest side products.

mod config;
pub mod impairments;
mod manifest;
pub mod output;
pub mod plan;
pub mod rng;
pub mod synth;
pub mod trajectory;

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use gnss_core::atmo::AtmoConfig;

pub use crate::config::{
    SatelliteSummary, SimConfig, SimSummary, WIDEBAND_CENTRE_HZ, WIDEBAND_MIN_FS,
    WIDEBAND_OFFSET_HZ,
};
pub use crate::impairments::{
    ElevCn0Model, HorizonProfile, Impairments, JammerKind, JammerSpec, MaskSector, MultipathConfig,
    MultipathSelector, SvId, SvImpairment,
};
use crate::plan::{
    build_beidou_b1c_channels, build_beidou_b2a_channels, build_beidou_b2b_channels,
    build_beidou_b2i_channels, build_beidou_channels, build_channels, build_galileo_channels,
    build_galileo_e5a_channels, build_galileo_e5b_channels, build_glonass_channels,
    build_glonass_g2_channels, build_gps_l1c_channels, build_gps_l2c_channels,
    build_gps_l5_channels, build_qzss_channels, replan_with_baseband_offset, select_channels,
    truth_rows,
};
pub use crate::synth::OutageWindow;
pub use crate::trajectory::SpoofRamp;

pub fn run(cfg: &SimConfig, mut progress: impl FnMut(&str, f64)) -> Result<SimSummary> {
    if cfg.duration <= 0.0 || !cfg.duration.is_finite() {
        bail!("--duration must be a positive number of seconds");
    }
    if cfg.sample_rate < 2_046_000.0 {
        bail!(
            "--fs must be at least 2.046 Msps to represent the C/A main lobe, got {:.0}",
            cfg.sample_rate
        );
    }
    if (cfg.galileo_e5b
        || cfg.galileo_e5a
        || cfg.gps_l5
        || (cfg.beidou && cfg.beidou_b3i)
        || cfg.beidou_b2a
        || cfg.beidou_b2b)
        && cfg.sample_rate < 20_460_000.0
    {
        bail!(
            "--fs must be at least 20.46 Msps for BPSK(10) L5/E5a/E5b/B3I/B2a/B2b, got {:.0}",
            cfg.sample_rate
        );
    }
    if cfg.gps_l2c && cfg.sample_rate < 2_046_000.0 {
        bail!(
            "--fs must be at least 2.046 Msps for BPSK(1) L2C, got {:.0}",
            cfg.sample_rate
        );
    }
    if cfg.gps_l1c && cfg.sample_rate < 2_046_000.0 {
        bail!(
            "--fs must be at least 2.046 Msps for BOC(1,1) L1C, got {:.0}",
            cfg.sample_rate
        );
    }
    if cfg.beidou_b1c && cfg.sample_rate < 2_046_000.0 {
        bail!(
            "--fs must be at least 2.046 Msps for BOC(1,1) B1C, got {:.0}",
            cfg.sample_rate
        );
    }
    if cfg.beidou_b2i && cfg.sample_rate < 4_092_000.0 {
        bail!(
            "--fs must be at least 4.092 Msps for BPSK(2) BeiDou B2I, got {:.0}",
            cfg.sample_rate
        );
    }
    if cfg.glonass && cfg.sample_rate < 10_000_000.0 {
        bail!(
            "--fs must be at least 10 Msps for the GLONASS L1 FDMA spread (14 channels, 1602 MHz centre), got {:.0}",
            cfg.sample_rate
        );
    }
    if cfg.glonass_g2 && cfg.sample_rate < 10_000_000.0 {
        bail!(
            "--fs must be at least 10 Msps for the GLONASS G2 FDMA spread (14 channels, 1246 MHz centre), got {:.0}",
            cfg.sample_rate
        );
    }
    let spm_f = cfg.sample_rate / 1000.0;
    if (spm_f - spm_f.round()).abs() > 1e-9 {
        bail!(
            "--fs must be an integer multiple of 1000 Hz (samples per ms), got {:.0}",
            cfg.sample_rate
        );
    }
    if cfg.agc_target_rms <= 0.0 {
        bail!("AGC target RMS must be positive");
    }
    if !(0.0..=90.0).contains(&cfg.digital_atten_db) {
        bail!("--tx-backoff-db must be within 0..90 dB");
    }
    if cfg.rx.description() == "csv" && cfg.rx.last_time() + 1e-9 < cfg.duration {
        bail!(
            "trajectory ends at {:.3} s but --duration is {:.1} s",
            cfg.rx.last_time(),
            cfg.duration
        );
    }
    if let Some(ramp) = &cfg.spoof_ramp {
        ramp.validate()?;
    }
    let rx_path = cfg.rx.with_spoof_ramp(cfg.spoof_ramp);

    if cfg.beidou_b3i && !cfg.beidou {
        bail!("--beidou-b3i requires --beidou");
    }
    if cfg.with_gps && (!(cfg.qzss || cfg.galileo) || cfg.no_gps) {
        bail!("--with-gps is only supported as a same-frequency option on 1575.42 MHz with --galileo or --qzss (and without --no-gps)");
    }
    for w in &cfg.outage_windows {
        if !(w.start_s.is_finite() && w.end_s.is_finite())
            || w.start_s < 0.0
            || w.end_s <= w.start_s
        {
            bail!(
                "invalid outage window {}:{} (must satisfy 0 <= start < end)",
                w.start_s,
                w.end_s
            );
        }
    }
    cfg.impairments.validate(cfg.sample_rate)?;
    let active_signals: Vec<&str> = [
        (cfg.galileo, "--galileo"),
        (cfg.galileo_e5a, "--galileo-e5a"),
        (cfg.galileo_e5b, "--galileo-e5b"),
        (cfg.gps_l5, "--gps-l5"),
        (cfg.gps_l2c, "--gps-l2c"),
        (cfg.gps_l1c, "--gps-l1c"),
        (cfg.glonass, "--glonass"),
        (cfg.glonass_g2, "--glonass-g2"),
        (cfg.qzss, "--qzss"),
        (cfg.beidou, "--beidou"),
        (cfg.beidou_b2i, "--beidou-b2i"),
        (cfg.beidou_b2a, "--beidou-b2a"),
        (cfg.beidou_b1c, "--beidou-b1c"),
        (cfg.beidou_b2b, "--beidou-b2b"),
    ]
    .into_iter()
    .filter_map(|(enabled, name)| enabled.then_some(name))
    .collect();
    let only_l1_combo = active_signals.len() == 2 && cfg.galileo && cfg.qzss;
    let wideband_combo = cfg.wideband_b1i_l1
        && cfg.beidou
        && cfg.galileo
        && cfg.with_gps
        && active_signals.len() == 2;
    if cfg.wideband_b1i_l1 && !wideband_combo {
        bail!(
            "--wideband-b1i-l1 requires --beidou --galileo --with-gps (B1I + GPS L1 + Galileo E1)"
        );
    }
    if active_signals.len() > 1 && !only_l1_combo && !wideband_combo {
        bail!(
            "{} cannot be combined with {}; simulate one signal at a time (or GPS L1 + Galileo E1 + QZSS L1 on 1575.42 MHz, or --wideband-b1i-l1)",
            active_signals[0],
            active_signals[1]
        );
    }

    std::fs::create_dir_all(&cfg.out_dir)
        .with_context(|| format!("cannot create output directory {}", cfg.out_dir.display()))?;

    progress("selecting satellites", 0.0);
    let gps_setups = if cfg.no_gps
        || cfg.gps_l5
        || cfg.gps_l2c
        || cfg.beidou_b2i
        || cfg.beidou_b2a
        || cfg.beidou_b1c
        || cfg.beidou_b2b
        || cfg.gps_l1c
        || cfg.glonass
        || cfg.glonass_g2
        || (cfg.qzss && !cfg.galileo && !cfg.with_gps)
    {
        Vec::new()
    } else {
        match select_channels(
            &cfg.nav,
            cfg.start,
            &rx_path,
            cfg.elevation_mask_deg,
            cfg.max_satellites,
            cfg.cn0_dbhz,
        ) {
            Ok(setups) => setups,
            Err(_)
                if cfg.galileo
                    || cfg.galileo_e5a
                    || cfg.galileo_e5b
                    || cfg.beidou
                    || cfg.beidou_b2i
                    || cfg.beidou_b2a
                    || cfg.beidou_b1c
                    || cfg.beidou_b2b
                    || cfg.glonass
                    || cfg.glonass_g2 =>
            {
                Vec::new()
            }
            Err(err) => return Err(err),
        }
    };

    let atmo = AtmoConfig {
        iono: cfg.iono_model,
        tropo: cfg.tropo_model,
        iono_params: cfg.nav.iono,
    };

    progress("planning per-ms signal phases", 0.02);
    let mut channels = build_channels(
        gps_setups,
        &cfg.nav,
        cfg.start,
        &rx_path,
        cfg.duration,
        cfg.sample_rate,
        cfg.leap_seconds,
        atmo,
    )?;
    if cfg.qzss {
        progress("adding QZSS L1 C/A channels", 0.05);
        let qzss = build_qzss_channels(
            &cfg.nav,
            cfg.start,
            &rx_path,
            cfg.duration,
            cfg.sample_rate,
            cfg.leap_seconds,
            cfg.elevation_mask_deg,
            cfg.max_satellites,
            cfg.cn0_dbhz,
            cfg.qzss_ignore_health,
            atmo,
        )?;
        if qzss.is_empty() {
            bail!(
                "no healthy QZSS satellites above {:.1} deg elevation at the start time",
                cfg.elevation_mask_deg
            );
        }
        channels.extend(qzss);
    }
    if cfg.gps_l1c {
        progress("adding GPS L1C channels", 0.05);
        let l1c = build_gps_l1c_channels(
            &cfg.nav,
            cfg.start,
            &rx_path,
            cfg.duration,
            cfg.sample_rate,
            cfg.leap_seconds,
            cfg.elevation_mask_deg,
            cfg.max_satellites,
            cfg.cn0_dbhz,
            atmo,
        )?;
        if l1c.is_empty() {
            bail!(
                "no healthy GPS satellites above {:.1} deg elevation at the start time",
                cfg.elevation_mask_deg
            );
        }
        channels.extend(l1c);
    }
    if cfg.gps_l5 {
        progress("adding GPS L5 channels", 0.05);
        let l5 = build_gps_l5_channels(
            &cfg.nav,
            cfg.start,
            &rx_path,
            cfg.duration,
            cfg.sample_rate,
            cfg.leap_seconds,
            cfg.elevation_mask_deg,
            cfg.max_satellites,
            cfg.cn0_dbhz,
            atmo,
        )?;
        if l5.is_empty() {
            bail!(
                "no healthy GPS satellites above {:.1} deg elevation at the start time",
                cfg.elevation_mask_deg
            );
        }
        channels.extend(l5);
    }
    if cfg.gps_l2c {
        progress("adding GPS L2C channels", 0.05);
        let l2c = build_gps_l2c_channels(
            &cfg.nav,
            cfg.start,
            &rx_path,
            cfg.duration,
            cfg.sample_rate,
            cfg.leap_seconds,
            cfg.elevation_mask_deg,
            cfg.max_satellites,
            cfg.cn0_dbhz,
            atmo,
        )?;
        if l2c.is_empty() {
            bail!(
                "no healthy GPS satellites above {:.1} deg elevation at the start time",
                cfg.elevation_mask_deg
            );
        }
        channels.extend(l2c);
    }
    if cfg.galileo {
        progress("adding Galileo E1 channels", 0.05);
        let gal = build_galileo_channels(
            &cfg.nav,
            cfg.start,
            &rx_path,
            cfg.duration,
            cfg.sample_rate,
            cfg.leap_seconds,
            cfg.elevation_mask_deg,
            cfg.galileo_max_satellites,
            cfg.cn0_dbhz,
            cfg.gal_simple_clock,
            atmo,
        );
        channels.extend(gal);
    }
    if cfg.galileo_e5b {
        progress("adding Galileo E5b channels", 0.05);
        let gal = build_galileo_e5b_channels(
            &cfg.nav,
            cfg.start,
            &rx_path,
            cfg.duration,
            cfg.sample_rate,
            cfg.leap_seconds,
            cfg.elevation_mask_deg,
            cfg.galileo_max_satellites,
            cfg.cn0_dbhz,
            cfg.gal_simple_clock,
            atmo,
        );
        if gal.is_empty() {
            bail!(
                "no healthy Galileo satellites above {:.1} deg elevation at the start time",
                cfg.elevation_mask_deg
            );
        }
        channels.extend(gal);
    }
    if cfg.galileo_e5a {
        progress("adding Galileo E5a channels", 0.05);
        let gal = build_galileo_e5a_channels(
            &cfg.nav,
            cfg.start,
            &rx_path,
            cfg.duration,
            cfg.sample_rate,
            cfg.leap_seconds,
            cfg.elevation_mask_deg,
            cfg.galileo_max_satellites,
            cfg.cn0_dbhz,
            cfg.gal_simple_clock,
            atmo,
        );
        if gal.is_empty() {
            bail!(
                "no healthy Galileo satellites above {:.1} deg elevation at the start time",
                cfg.elevation_mask_deg
            );
        }
        channels.extend(gal);
    }
    if cfg.beidou {
        let label = if cfg.beidou_b3i { "B3I" } else { "B1I" };
        progress(&format!("adding BeiDou {label} channels"), 0.07);
        let bds = build_beidou_channels(
            &cfg.nav,
            cfg.start,
            &rx_path,
            cfg.duration,
            cfg.sample_rate,
            cfg.elevation_mask_deg,
            cfg.beidou_max_satellites,
            cfg.cn0_dbhz,
            cfg.beidou_b3i,
            atmo,
        );
        if bds.is_empty() {
            bail!(
                "no healthy BeiDou MEO/IGSO satellites above {:.1} deg elevation at the start time",
                cfg.elevation_mask_deg
            );
        }
        channels.extend(bds);
    }
    if cfg.beidou_b2i {
        progress("adding BeiDou B2I channels", 0.07);
        let bds = build_beidou_b2i_channels(
            &cfg.nav,
            cfg.start,
            &rx_path,
            cfg.duration,
            cfg.sample_rate,
            cfg.elevation_mask_deg,
            cfg.beidou_max_satellites,
            cfg.cn0_dbhz,
            atmo,
        );
        if bds.is_empty() {
            bail!(
                "no healthy BeiDou MEO/IGSO satellites above {:.1} deg elevation at the start time",
                cfg.elevation_mask_deg
            );
        }
        channels.extend(bds);
    }
    if cfg.beidou_b2a {
        progress("adding BeiDou B2a channels", 0.07);
        let bds = build_beidou_b2a_channels(
            &cfg.nav,
            cfg.start,
            &rx_path,
            cfg.duration,
            cfg.sample_rate,
            cfg.elevation_mask_deg,
            cfg.beidou_max_satellites,
            cfg.cn0_dbhz,
            atmo,
        );
        if bds.is_empty() {
            bail!(
                "no healthy BeiDou MEO/IGSO satellites above {:.1} deg elevation at the start time",
                cfg.elevation_mask_deg
            );
        }
        channels.extend(bds);
    }
    if cfg.beidou_b1c {
        progress("adding BeiDou B1C channels", 0.07);
        let bds = build_beidou_b1c_channels(
            &cfg.nav,
            cfg.start,
            &rx_path,
            cfg.duration,
            cfg.sample_rate,
            cfg.leap_seconds,
            cfg.elevation_mask_deg,
            cfg.beidou_max_satellites,
            cfg.cn0_dbhz,
            atmo,
        );
        if bds.is_empty() {
            bail!(
                "no healthy BeiDou MEO/IGSO satellites above {:.1} deg elevation at the start time",
                cfg.elevation_mask_deg
            );
        }
        channels.extend(bds);
    }
    if cfg.beidou_b2b {
        progress("adding BeiDou B2b channels", 0.07);
        let bds = build_beidou_b2b_channels(
            &cfg.nav,
            cfg.start,
            &rx_path,
            cfg.duration,
            cfg.sample_rate,
            cfg.leap_seconds,
            cfg.elevation_mask_deg,
            cfg.beidou_max_satellites,
            cfg.cn0_dbhz,
            atmo,
        );
        if bds.is_empty() {
            bail!(
                "no healthy BeiDou MEO/IGSO satellites with a B2b code (PRN 6..58) above {:.1} deg elevation at the start time",
                cfg.elevation_mask_deg
            );
        }
        channels.extend(bds);
    }
    if cfg.glonass {
        progress("adding GLONASS G1 channels", 0.07);
        let glo = build_glonass_channels(
            &cfg.nav,
            cfg.start,
            &rx_path,
            cfg.duration,
            cfg.sample_rate,
            cfg.leap_seconds,
            cfg.elevation_mask_deg,
            cfg.max_satellites,
            cfg.cn0_dbhz,
            atmo,
        );
        if glo.is_empty() {
            bail!(
                "no healthy GLONASS satellites above {:.1} deg elevation at the start time",
                cfg.elevation_mask_deg
            );
        }
        channels.extend(glo);
    }
    if cfg.glonass_g2 {
        progress("adding GLONASS G2 channels", 0.07);
        let glo = build_glonass_g2_channels(
            &cfg.nav,
            cfg.start,
            &rx_path,
            cfg.duration,
            cfg.sample_rate,
            cfg.leap_seconds,
            cfg.elevation_mask_deg,
            cfg.max_satellites,
            cfg.cn0_dbhz,
            atmo,
        );
        if glo.is_empty() {
            bail!(
                "no healthy GLONASS satellites above {:.1} deg elevation at the start time",
                cfg.elevation_mask_deg
            );
        }
        channels.extend(glo);
    }
    if channels.is_empty() {
        bail!("no satellites selected for any enabled constellation");
    }
    if cfg.wideband_b1i_l1 {
        if (cfg.rf_freq - WIDEBAND_CENTRE_HZ).abs() > 1.0 {
            bail!(
                "--wideband-b1i-l1 requires --freq {:.0} Hz (got {:.0})",
                WIDEBAND_CENTRE_HZ,
                cfg.rf_freq
            );
        }
        if cfg.sample_rate < WIDEBAND_MIN_FS {
            bail!(
                "--wideband-b1i-l1 requires --fs >= {:.0} Hz (got {:.0})",
                WIDEBAND_MIN_FS,
                cfg.sample_rate
            );
        }
        for channel in &mut channels {
            let n_ms = channel.steps.len();
            replan_with_baseband_offset(
                channel,
                channel.carrier_hz - cfg.rf_freq,
                cfg.start,
                &rx_path,
                n_ms,
            );
        }
    }

    // Optional elevation-dependent C/N0 and azimuth sector masking.  This is a
    // no-op (and costs nothing) when both are off.
    let sv_impairments = impairments::apply_channel_impairments(
        &mut channels,
        &cfg.impairments,
        cfg.start.absolute(),
        &rx_path,
    );

    let samples_per_ms = spm_f.round() as u64;
    let total_samples = (cfg.duration * cfg.sample_rate).round() as u64;
    let n_ms = total_samples.div_ceil(samples_per_ms);

    progress("writing truth", 0.10);
    let rows = truth_rows(
        &channels,
        cfg.start,
        cfg.duration,
        &rx_path,
        0.1,
        cfg.leap_seconds,
    );
    let truth_path = cfg.out_dir.join("truth.csv");
    output::write_truth_csv(&truth_path, &rows)?;

    progress("synthesizing IQ", 0.12);
    let iq_path = cfg.out_dir.join("rf.iq");
    let stats = synth::generate_iq_with_impairments(
        &iq_path,
        &channels,
        total_samples,
        cfg.sample_rate,
        cfg.seed,
        cfg.agc_target_rms * 10f64.powf(-cfg.digital_atten_db / 20.0),
        &cfg.outage_windows,
        cfg.reuse_out,
        &cfg.impairments,
        |f| {
            progress("synthesizing IQ", 0.12 + 0.80 * f.clamp(0.0, 1.0));
        },
    )?;

    let utc_start = gnss_core::time::format_utc(&cfg.start, cfg.leap_seconds);
    let has_gps = channels.iter().any(|c| c.system.as_str() == "GPS");
    let (constellation, signal_label) = manifest::metadata_labels(cfg, has_gps);
    let sigmf_path = cfg.out_dir.join("rf.sigmf-meta");
    manifest::write_sigmf(&sigmf_path, cfg, &utc_start, constellation, signal_label)?;

    let sat_summaries: Vec<SatelliteSummary> = channels
        .iter()
        .map(|c| SatelliteSummary {
            system: c.system.as_str(),
            signal: c.signal,
            prn: c.setup.prn,
            az: c.setup.az,
            el: c.setup.el,
            range: c.setup.range,
            range_rate: c.setup.range_rate,
            doppler: c.setup.doppler,
            cn0: c.setup.cn0_dbhz,
            toe: c.setup.eph.toe,
            iode: c.setup.eph.iode,
            is_pilot: c.is_pilot,
            freq_channel: c.glonass_eph.as_ref().map(|g| g.freq),
        })
        .collect();

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let manifest_path = cfg.out_dir.join("manifest.json");
    manifest::write_manifest(
        &manifest_path,
        &manifest::ManifestInputs {
            cfg,
            iq_path: &iq_path,
            truth_path: &truth_path,
            sigmf_path: &sigmf_path,
            truth_rows: rows.len(),
            total_samples,
            samples_per_ms,
            n_ms,
            satellites: &sat_summaries,
            sv_impairments: &sv_impairments,
            stats: &stats,
            generated_unix: now,
        },
    )?;

    progress("done", 1.0);
    let iq_bytes = output::file_size(&iq_path);
    Ok(SimSummary {
        iq_path,
        iq_bytes,
        truth_path,
        truth_rows: rows.len(),
        sigmf_path,
        manifest_path,
        samples: stats.samples,
        satellites: sat_summaries,
        scale: stats.scale,
        clipped_samples: stats.clipped_samples,
        max_abs: stats.max_abs,
    })
}

/// Convenience for the CLI: file name of the generated IQ stream.
pub fn iq_file_name() -> &'static str {
    "rf.iq"
}

/// Convenience for the CLI: default output directory.
pub fn default_out_dir() -> PathBuf {
    Path::new("out").to_path_buf()
}

#[cfg(test)]
mod tests;
