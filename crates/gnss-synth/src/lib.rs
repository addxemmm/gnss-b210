//! Signal synthesis: per-millisecond interpolation, NCO, noise, AGC and
//! quantization, plus the truth/SigMF/manifest side products.

pub mod impairments;
pub mod output;
pub mod plan;
pub mod rng;
pub mod synth;
pub mod trajectory;

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use gnss_core::atmo::{AtmoConfig, IonoModel, TropoModel};
use gnss_core::rinex::RinexNav;
use gnss_core::time::GpsTime;
use serde_json::json;

pub use crate::impairments::{
    ElevCn0Model, Impairments, JammerKind, JammerSpec, MaskSector, MultipathConfig, SvImpairment,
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
use crate::trajectory::RxPath;

/// Wideband B1I + L1/E1 composite capture centre (Hz).
pub const WIDEBAND_CENTRE_HZ: f64 = 1_568_259_000.0;
/// Minimum sample rate for the 14.322 MHz B1I↔L1/E1 separation.
pub const WIDEBAND_MIN_FS: f64 = 20_460_000.0;
/// Baseband offset of each group from the wideband centre (Hz).
pub const WIDEBAND_OFFSET_HZ: f64 = 7_161_000.0;

/// All inputs needed to generate one scenario.
pub struct SimConfig {
    pub nav: RinexNav,
    /// Original `--rinex` path (for the manifest).
    pub rinex_path: String,
    pub start: GpsTime,
    /// Original UTC start string (for the manifest).
    pub start_utc: String,
    pub duration: f64,
    pub sample_rate: f64,
    pub rf_freq: f64,
    pub out_dir: PathBuf,
    pub rx: RxPath,
    pub cn0_dbhz: f64,
    pub elevation_mask_deg: f64,
    pub max_satellites: usize,
    /// Write into an existing rf.iq in place (live chunk recycling).  The file
    /// is resized, never truncated, so tmpfs does not have to allocate a fresh
    /// 2.4 GB of pages for every chunk while the USRP is transmitting.
    pub reuse_out: bool,
    /// Also transmit Galileo E1-B/E1-C.
    pub galileo: bool,
    /// Also transmit Galileo E5b-I/E5b-Q (reuses the I/NAV message).
    pub galileo_e5b: bool,
    /// Also transmit Galileo E5a-I/E5a-Q (F/NAV, 1176.45 MHz).
    pub galileo_e5a: bool,
    /// Transmit GPS L5 I5/Q5 (CNAV, 1176.45 MHz) instead of L1 C/A.
    pub gps_l5: bool,
    /// Transmit GPS L2C CM/CL (CNAV, 1227.60 MHz) instead of L1 C/A.
    pub gps_l2c: bool,
    /// Transmit GPS L1C (L1C-D + L1C-P, CNAV-2, 1575.42 MHz) instead of L1 C/A.
    pub gps_l1c: bool,
    /// Transmit GLONASS G1 C/A (FDMA, 1602 MHz centre) instead of GPS L1 C/A.
    pub glonass: bool,
    /// Transmit GLONASS G2 C/A (FDMA, 1246 MHz centre) instead of GPS L1 C/A.
    pub glonass_g2: bool,
    /// Transmit QZSS L1 C/A (GPS-compatible code, QZSS ephemeris).
    pub qzss: bool,
    /// Select QZSS satellites even when L1 C/A health bit 0 is set (bench diagnostics).
    pub qzss_ignore_health: bool,
    /// Diagnostic same-frequency option: combine GPS L1 C/A with QZSS L1 C/A.
    pub with_gps: bool,
    /// Suppress GPS L1 C/A (used for Galileo-only scenarios).
    pub no_gps: bool,
    /// Broadcast/generate zero Galileo clock and group delay (diagnostic).
    pub gal_simple_clock: bool,
    pub galileo_max_satellites: usize,
    /// Also transmit BeiDou B1I (D1, MEO/IGSO).
    pub beidou: bool,
    /// Wideband 56 MHz mode: B1I at -7.161 MHz and GPS/GAL at +7.161 MHz
    /// around a 1568.259 MHz centre, in one IQ stream.
    pub wideband_b1i_l1: bool,
    /// Use B3I instead of B1I for the BeiDou channel.
    pub beidou_b3i: bool,
    /// Transmit BeiDou B2I (D1/NH20, 1207.14 MHz, 4.092 Msps).
    pub beidou_b2i: bool,
    /// Transmit BeiDou B2a (B-CNAV2, 1176.45 MHz, 20.46 Msps).
    pub beidou_b2a: bool,
    /// Transmit BeiDou B1C (B-CNAV1, 1575.42 MHz, BOC/QMBOC).
    pub beidou_b1c: bool,
    /// Transmit BeiDou B2b (B-CNAV3, 1207.14 MHz, 20.46 Msps).
    pub beidou_b2b: bool,
    pub beidou_max_satellites: usize,
    pub seed: u64,
    pub agc_target_rms: f64,
    /// Digital back-off applied before quantization (dB).  Lets a close-range
    /// receiver avoid front-end saturation without external attenuators.
    pub digital_atten_db: f64,
    pub leap_seconds: i32,
    /// Optional ionospheric delay model (default off).
    pub iono_model: IonoModel,
    /// Optional tropospheric delay model (default off).
    pub tropo_model: TropoModel,
    /// Optional closed-open `[start_s, end_s)` RF outage windows.
    pub outage_windows: Vec<OutageWindow>,
    /// Optional physical-channel and RF impairments (all off by default).
    pub impairments: Impairments,
}

/// Summary of a completed run.
#[derive(Debug)]
pub struct SimSummary {
    pub iq_path: PathBuf,
    pub iq_bytes: u64,
    pub truth_path: PathBuf,
    pub truth_rows: usize,
    pub sigmf_path: PathBuf,
    pub manifest_path: PathBuf,
    pub samples: u64,
    pub satellites: Vec<SatelliteSummary>,
    pub scale: f64,
    pub clipped_samples: u64,
    pub max_abs: i64,
}

#[derive(Clone, Debug)]
pub struct SatelliteSummary {
    pub system: &'static str,
    pub signal: &'static str,
    pub prn: u8,
    pub az: f64,
    pub el: f64,
    pub range: f64,
    pub range_rate: f64,
    pub doppler: f64,
    pub cn0: f64,
    pub toe: GpsTime,
    pub iode: u16,
    /// True for pilot components (L1C-P, E1-C, E5-Q, L5Q).
    pub is_pilot: bool,
    /// GLONASS FDMA frequency-channel number (k), when applicable.
    pub freq_channel: Option<i8>,
}

/// Run the complete generation pipeline.
/// `(constellation, signal)` labels written to SIGMF/metadata.
///
/// Wideband must be decided before the single-system branches: `cfg.beidou`
/// is also true for the composite and would otherwise mislabel it as B1I.
fn metadata_labels(cfg: &SimConfig, has_gps: bool) -> (&'static str, &'static str) {
    if cfg.wideband_b1i_l1 {
        ("BDS+GPS+Galileo", "B1I+L1 C/A+E1")
    } else if cfg.beidou_b2b {
        ("BeiDou", "B2b")
    } else if cfg.beidou_b2i {
        ("BeiDou", "B2I")
    } else if cfg.beidou_b2a {
        ("BeiDou", "B2a")
    } else if cfg.beidou_b1c {
        ("BeiDou", "B1C")
    } else if cfg.beidou_b3i {
        ("BeiDou", "B3I")
    } else if cfg.beidou {
        ("BeiDou", "B1I")
    } else if cfg.gps_l5 {
        ("GPS", "L5")
    } else if cfg.gps_l2c {
        ("GPS", "L2C")
    } else if cfg.gps_l1c {
        ("GPS", "L1C")
    } else if cfg.glonass_g2 {
        ("GLONASS", "G2 C/A")
    } else if cfg.glonass {
        ("GLONASS", "G1 C/A")
    } else if cfg.galileo && cfg.qzss && has_gps {
        ("GPS+Galileo+QZSS", "L1 C/A+E1")
    } else if cfg.galileo && cfg.qzss {
        ("Galileo+QZSS", "E1+L1 C/A")
    } else if cfg.galileo && has_gps {
        ("GPS+Galileo", "L1 C/A+E1")
    } else if cfg.qzss && cfg.with_gps {
        ("GPS+QZSS", "L1 C/A")
    } else if cfg.qzss {
        ("QZSS", "L1 C/A")
    } else if cfg.galileo_e5a {
        ("Galileo", "E5a")
    } else if cfg.galileo_e5b {
        ("Galileo", "E5b")
    } else if cfg.galileo {
        ("Galileo", "E1")
    } else {
        ("GPS", "L1 C/A")
    }
}

/// Ionospheric coefficients advertised in the manifest: the active broadcast
/// set, or zeros when the model is disabled.
fn params_for_manifest(cfg: &SimConfig) -> gnss_core::rinex::IonoParams {
    if cfg.iono_model == IonoModel::Klobuchar {
        AtmoConfig {
            iono: cfg.iono_model,
            tropo: cfg.tropo_model,
            iono_params: cfg.nav.iono,
        }
        .effective_iono_params()
    } else {
        gnss_core::rinex::IonoParams::default()
    }
}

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
            &cfg.rx,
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
        &cfg.rx,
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
            &cfg.rx,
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
            &cfg.rx,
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
            &cfg.rx,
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
            &cfg.rx,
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
            &cfg.rx,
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
            &cfg.rx,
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
            &cfg.rx,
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
            &cfg.rx,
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
            &cfg.rx,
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
            &cfg.rx,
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
            &cfg.rx,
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
            &cfg.rx,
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
            &cfg.rx,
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
            &cfg.rx,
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
                &cfg.rx,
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
        &cfg.rx,
    );

    let samples_per_ms = spm_f.round() as u64;
    let total_samples = (cfg.duration * cfg.sample_rate).round() as u64;
    let n_ms = total_samples.div_ceil(samples_per_ms);

    progress("writing truth", 0.10);
    let rows = truth_rows(
        &channels,
        cfg.start,
        cfg.duration,
        &cfg.rx,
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
    let (constellation, signal_label) = metadata_labels(cfg, has_gps);
    let sigmf_path = cfg.out_dir.join("rf.sigmf-meta");
    let sigmf = output::sigmf_value(&output::SigMfParams {
        sample_rate: cfg.sample_rate,
        rf_freq: cfg.rf_freq,
        week: cfg.start.week,
        tow_at_sample0: cfg.start.tow,
        leap_seconds: cfg.leap_seconds,
        utc_start: &utc_start,
        duration_s: cfg.duration,
        datatype: "ci16_le",
        data_file: "rf.iq",
        constellation,
        signal: signal_label,
    });
    output::write_json(&sigmf_path, &sigmf)?;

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
    let (lat, lon, alt) = cfg.rx.start_lla();
    let manifest_iono = params_for_manifest(cfg);
    let impairment_json = json!({
        "elev_cn0_model": cfg.impairments.elev_cn0_model.as_str(),
        "mask_sectors": cfg.impairments.mask_sectors.iter().map(|s| json!({
            "az1_deg": s.az1_deg,
            "az2_deg": s.az2_deg,
            "min_elev_deg": s.min_elev_deg,
            "wrap_around": s.az1_deg > s.az2_deg
        })).collect::<Vec<_>>(),
        "multipath": cfg.impairments.multipath.map(|m| json!({
            "delay_chips": m.delay_chips,
            "atten_db": m.atten_db,
            "dopp_hz": m.dopp_hz,
            "echo_gain_linear": m.gain_linear()
        })),
        "jammers": cfg.impairments.jammers.iter().map(|j| json!({
            "kind": j.kind.as_str(),
            "offset_hz": j.offset_hz,
            "jsr_db": j.jsr_db,
            "start_s": j.start_s,
            "end_s": j.end_s
        })).collect::<Vec<_>>(),
        "satellites": sv_impairments.iter().map(|s| json!({
            "system": s.system,
            "signal": s.signal,
            "prn": s.prn,
            "total_ms": s.total_ms,
            "masked_ms": s.masked_ms,
            "visible_fraction": if s.total_ms > 0 {
                (s.total_ms - s.masked_ms) as f64 / s.total_ms as f64
            } else { 0.0 },
            "min_elev_deg": s.min_elev_deg,
            "max_elev_deg": s.max_elev_deg,
            "mean_gain_db": s.mean_gain_db
        })).collect::<Vec<_>>()
    });
    let manifest = json!({
        "schema": "gnss-sim/manifest/v1",
        "generator": {
            "name": "gnss-sim",
            "version": env!("CARGO_PKG_VERSION"),
            "clean_room": true
        },
        "generated_utc": output::unix_to_utc(now),
        "inputs": {
            "rinex": cfg.rinex_path,
            "start_utc": cfg.start_utc,
            "start_gps": {"week": cfg.start.week, "tow": cfg.start.tow},
            "duration_s": cfg.duration,
            "sample_rate": cfg.sample_rate,
            "rf_frequency": cfg.rf_freq,
            "receiver": {
                "mode": cfg.rx.description(),
                "start_lat": lat,
                "start_lon": lon,
                "start_alt": alt,
                "trajectory_end_s": cfg.rx.last_time()
            },
            "cn0_dbhz": cfg.cn0_dbhz,
            "elevation_mask_deg": cfg.elevation_mask_deg,
            "max_satellites": cfg.max_satellites,
            "galileo": cfg.galileo,
            "galileo_e5a": cfg.galileo_e5a,
            "galileo_e5b": cfg.galileo_e5b,
            "gps_l5": cfg.gps_l5,
            "gps_l2c": cfg.gps_l2c,
            "gps_l1c": cfg.gps_l1c,
            "glonass": cfg.glonass,
            "glonass_g2": cfg.glonass_g2,
            "qzss": cfg.qzss,
            "with_gps": cfg.with_gps,
            "galileo_max_satellites": cfg.galileo_max_satellites,
            "beidou": cfg.beidou,
            "beidou_b3i": cfg.beidou_b3i,
            "beidou_b2i": cfg.beidou_b2i,
            "beidou_b2a": cfg.beidou_b2a,
            "beidou_b1c": cfg.beidou_b1c,
            "beidou_b2b": cfg.beidou_b2b,
            "beidou_max_satellites": cfg.beidou_max_satellites,
            "no_gps": cfg.no_gps,
            "gal_simple_clock": cfg.gal_simple_clock,
            "noise_seed": cfg.seed,
            "agc_target_rms_lsb": cfg.agc_target_rms,
            "digital_atten_db": cfg.digital_atten_db,
            "outage_windows": cfg.outage_windows.iter().map(|w| json!({
                "start_s": w.start_s,
                "end_s": w.end_s,
            })).collect::<Vec<_>>()
        },
        "timing": {
            "leap_seconds": cfg.leap_seconds,
            "samples": total_samples,
            "samples_per_ms": samples_per_ms,
            "milliseconds": n_ms,
            "truth_interval_s": 0.1
        },
        "atmosphere": {
            "iono": cfg.iono_model.as_str(),
            "tropo": cfg.tropo_model.as_str(),
            "iono_alpha": manifest_iono.alpha,
            "iono_beta": manifest_iono.beta
        },
        "satellites": sat_summaries.iter().map(|s| json!({
            "system": s.system,
            "signal": s.signal,
            "prn": s.prn,
            "az_deg": s.az,
            "el_deg": s.el,
            "range_m": s.range,
            "range_rate_mps": s.range_rate,
            "doppler_hz": s.doppler,
            "cn0_dbhz": s.cn0,
            "toe_gps": {"week": s.toe.week, "tow": s.toe.tow},
            "iode": s.iode,
            "is_pilot": s.is_pilot,
            "freq_channel": s.freq_channel
        })).collect::<Vec<_>>(),
        "outputs": {
            "rf_iq": {
                "file": "rf.iq",
                "datatype": "ci16_le",
                "bytes": output::file_size(&iq_path),
                "samples": stats.samples
            },
            "truth_csv": {
                "file": "truth.csv",
                "rows": rows.len(),
                "bytes": output::file_size(&truth_path)
            },
            "sigmf_meta": {
                "file": "rf.sigmf-meta",
                "bytes": output::file_size(&sigmf_path)
            }
        },
        "agc": {
            "scale": stats.scale,
            "noise_rms_lsb": stats.noise_rms_lsb,
            "signal_rms_lsb": stats.signal_rms_lsb,
            "max_abs": stats.max_abs,
            "clipped_samples": stats.clipped_samples,
            "clipped_fraction": if stats.samples > 0 {
                stats.clipped_samples as f64 / stats.samples as f64
            } else { 0.0 }
        },
        "impairments": impairment_json,
        "models": {
            "ephemeris": "broadcast (IS-GPS-200 Table 20-IV; GLONASS PZ-90 state vector with RK4)",
            "satellite_clock": "af0/af1/af2 + relativistic + TGD (GPS); -tau_n + gamma*dt (GLONASS)",
            "sagnac": true,
            "ionosphere": match cfg.iono_model {
                IonoModel::Off => "none (0 m)",
                IonoModel::Klobuchar => "Klobuchar (IS-GPS-200, broadcast alpha/beta scaled by carrier)",
            },
            "troposphere": match cfg.tropo_model {
                TropoModel::Off => "none (0 m)",
                TropoModel::Saastamoinen => "Saastamoinen (standard atmosphere, 70% RH)",
            },
            "multipath": match cfg.impairments.multipath {
                Some(mp) => format!(
                    "two-ray specular (delay {:.3} chips, {:.1} dB attenuation, {:.2} Hz echo Doppler)",
                    mp.delay_chips, mp.atten_db, mp.dopp_hz
                ),
                None => "none".to_string(),
            },
            "data_message": "GPS LNAV subframes 1-3; GPS CNAV MT10/11/30/33 (L5, L2C); GPS CNAV-2 subframes 2-3 (L1C); Galileo I/NAV words 1-6 (E1/E5b); Galileo F/NAV pages 1-6 (E5a); BeiDou D1 subframes 1-3 (B1I/B2I/B3I); BeiDou B-CNAV1 subframes 2-3 with BCH/LDPC/CRC (B1C); BeiDou B-CNAV2 MT10/11/30-34/40 (B2a); BeiDou B-CNAV3 MT10/30/40 (B2b); GLONASS GNAV strings 1-5 (G1/G2, almanac 6-15 zero-filled)"
        }
    });
    let manifest_path = cfg.out_dir.join("manifest.json");
    output::write_json(&manifest_path, &manifest)?;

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
mod tests {
    use super::*;
    use crate::plan::{select_channels, Channel, ChannelSetup};
    use crate::trajectory::RxPath;
    use gnss_core::ca::ca_code;
    use gnss_core::orbit::solve_geometry;
    use gnss_core::rinex::RinexNav;
    use gnss_core::time::from_gps_civil;

    const SAMPLE_RINEX: &str = "\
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

    fn sample_setup() -> (RinexNav, ChannelSetup) {
        let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
        let eph = nav.ephemerides[0].clone();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let rx = gnss_core::coords::lla_to_ecef(31.2304, 121.4737, 10.0);
        let g = solve_geometry(&eph, rx, start.absolute(), (31.2304, 121.4737));
        let setup = ChannelSetup {
            prn: eph.prn,
            eph,
            az: g.az,
            el: g.el,
            range: g.range,
            range_rate: g.range_rate,
            doppler: gnss_core::doppler_from_delay_rate(g.delay_rate),
            cn0_dbhz: 45.0,
        };
        (nav, setup)
    }

    #[derive(Clone, Copy)]
    struct Complex {
        re: f64,
        im: f64,
    }
    impl Complex {
        fn mul(self, o: Complex) -> Complex {
            Complex {
                re: self.re * o.re - self.im * o.im,
                im: self.re * o.im + self.im * o.re,
            }
        }
        fn norm(&self) -> f64 {
            (self.re * self.re + self.im * self.im).sqrt()
        }
    }

    #[test]
    fn generates_nonzero_iq_and_has_a_correlation_peak() {
        let (nav, setup) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        // 1.023 Msps makes exactly one sample per C/A chip; this also exercises
        // the per-ms interpolation boundary.
        let fs = 1_023_000.0;
        let duration = 0.002;
        let channels = build_channels(
            vec![setup],
            &nav,
            start,
            &path,
            duration,
            fs,
            18,
            AtmoConfig::default(),
        )
        .unwrap();
        assert_eq!(channels.len(), 1);
        assert_eq!(channels[0].steps.len(), 2);
        let total = (duration * fs).round() as u64;
        let file = std::env::temp_dir().join("gnss_synth_iq_test.bin");
        let stats =
            crate::synth::generate_iq(&file, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
        assert_eq!(stats.samples, total);
        assert_eq!(std::fs::metadata(&file).unwrap().len(), total * 4);
        assert_eq!(stats.clipped_samples, 0);

        let bytes = std::fs::read(&file).unwrap();
        let sample = |i: usize| -> (f64, f64) {
            let o = i * 4;
            (
                i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64,
                i16::from_le_bytes([bytes[o + 2], bytes[o + 3]]) as f64,
            )
        };

        // At least some non-zero energy.
        let rms: f64 = (0..1023)
            .map(|i| {
                let (a, b) = sample(i);
                (a * a + b * b).sqrt()
            })
            .sum::<f64>()
            / 1023.0;
        assert!(rms > 500.0, "rms {rms}");

        // Correlate the first millisecond with a locally reconstructed replica
        // built from the published C/A code and the planned code/carrier phase.
        let ch = &channels[0];
        let st = &ch.steps[0];
        let spm = 1023usize;
        let mut acc = Complex { re: 0.0, im: 0.0 };
        let mut wrong = Complex { re: 0.0, im: 0.0 };
        let wrong_code = ca_code(2).unwrap();
        for s in 0..spm {
            let frac = s as f64 / spm as f64;
            let idx = ((st.code0 + st.code_span * frac).floor() as i64).rem_euclid(1023) as usize;
            let ph = st.phase0 + s as f64 * (st.dphase / spm as f64);
            let (sp, cp) = ph.sin_cos();
            let (i, q) = sample(s);
            let iq = Complex { re: i, im: q };
            let derot = Complex { re: cp, im: -sp };
            let replica = ch.code[idx] as f64 * st.bit_sign;
            let wrong_replica = wrong_code[idx] as f64 * st.bit_sign;
            let a = iq.mul(derot);
            acc.re += a.re * replica;
            acc.im += a.im * replica;
            wrong.re += a.re * wrong_replica;
            wrong.im += a.im * wrong_replica;
        }
        // Expected amplitude ~ A * N; noise contributes ~sqrt(N).
        let expected = ch.amplitude * spm as f64 * stats.scale;
        assert!(
            acc.norm() > 0.4 * expected,
            "peak {} expected {}",
            acc.norm(),
            expected
        );
        assert!(
            wrong.norm() < 0.25 * acc.norm(),
            "wrong PRN peak {} vs {}",
            wrong.norm(),
            acc.norm()
        );
        std::fs::remove_file(&file).ok();
    }

    #[test]
    fn plan_matches_doppler_and_code_sign() {
        let (nav, setup) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let channels = build_channels(
            vec![setup],
            &nav,
            start,
            &path,
            0.01,
            5_000_000.0,
            18,
            AtmoConfig::default(),
        )
        .unwrap();
        let ch = &channels[0];
        let st = &ch.steps[0];

        let rx = gnss_core::coords::lla_to_ecef(31.2304, 121.4737, 10.0);
        let g0 = solve_geometry(&ch.setup.eph, rx, start.absolute(), (31.2304, 121.4737));
        let g1 = solve_geometry(
            &ch.setup.eph,
            rx,
            start.absolute() + 1e-3,
            (31.2304, 121.4737),
        );
        let truth_dop = gnss_core::doppler_from_delay_rate(g0.delay_rate);
        let implied_dop = st.dphase / (std::f64::consts::TAU * 1e-3);
        assert!(
            (implied_dop - truth_dop).abs() < 1.0,
            "implied Doppler {implied_dop} vs truth {truth_dop}"
        );

        let expected_code0 = (-gnss_core::ca::CA_CHIP_RATE * g0.delay).rem_euclid(1023.0);
        let dc = (st.code0 - expected_code0).abs();
        assert!(dc < 1e-6 || (dc - 1023.0).abs() < 1e-6);
        let expected_span = gnss_core::ca::CA_CHIP_RATE * (1e-3 - (g1.delay - g0.delay));
        assert!((st.code_span - expected_span).abs() < 1e-6);
    }

    #[test]
    fn synthetic_tone_frequency_is_correct() {
        let (nav, setup) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let mut channels = build_channels(
            vec![setup],
            &nav,
            start,
            &path,
            0.010,
            5_000_000.0,
            18,
            AtmoConfig::default(),
        )
        .unwrap();
        let ch = &mut channels[0];
        ch.code = vec![1i8; 1023];
        ch.amplitude = 10.0;
        let dp = std::f64::consts::TAU * 814.0 * 1e-3;
        for k in 0..ch.steps.len() {
            let ph = (k as f64 * dp).rem_euclid(std::f64::consts::TAU);
            ch.steps[k].phase0 = ph;
            ch.steps[k].code0 = 0.0;
            ch.steps[k].code_span = 1023.0;
            ch.steps[k].bit_sign = 1.0;
            ch.steps[k].dphase = dp;
        }

        let file = std::env::temp_dir().join("gnss_synth_tone.bin");
        crate::synth::generate_iq(&file, &channels, 5000 * 10, 5_000_000.0, 1, 3000.0, |_| {})
            .unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let n = 5000 * 10;
        let power = |freq: f64| -> f64 {
            let mut re = 0.0;
            let mut im = 0.0;
            for i in 0..n {
                let o = i * 4;
                let x = i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64;
                let y = i16::from_le_bytes([bytes[o + 2], bytes[o + 3]]) as f64;
                let ph = std::f64::consts::TAU * freq * i as f64 / 5_000_000.0;
                let (s, c) = ph.sin_cos();
                re += x * c + y * s;
                im += -x * s + y * c;
            }
            re * re + im * im
        };
        let p814 = power(814.0);
        let p1189 = power(1189.0);
        assert!(
            p814 > 100.0 * p1189,
            "814 Hz power {p814:.3e} vs 1189 Hz {p1189:.3e}"
        );
        std::fs::remove_file(&file).ok();
    }

    #[test]
    fn gps_l5_iq_has_a_correlation_peak() {
        use crate::plan::build_gps_l5_channels;
        let (nav, _) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 20_460_000.0;
        let duration = 0.002;
        let channels = build_gps_l5_channels(
            &nav,
            start,
            &path,
            duration,
            fs,
            18,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        )
        .unwrap();
        assert_eq!(channels.len(), 2);
        let total = (duration * fs).round() as u64;
        let file = std::env::temp_dir().join("gnss_synth_l5_iq_test.bin");
        let stats =
            crate::synth::generate_iq(&file, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
        assert_eq!(stats.samples, total);

        let bytes = std::fs::read(&file).unwrap();
        let sample = |i: usize| -> (f64, f64) {
            let o = i * 4;
            (
                i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64,
                i16::from_le_bytes([bytes[o + 2], bytes[o + 3]]) as f64,
            )
        };
        let ch = &channels[0];
        let st = &ch.steps[0];
        let spm = 20_460usize;
        let mut acc = Complex { re: 0.0, im: 0.0 };
        for s in 0..spm {
            let frac = s as f64 / spm as f64;
            let idx = ((st.code0 + st.code_span * frac).floor() as i64)
                .rem_euclid(ch.code_len as i64) as usize;
            let ph = st.phase0 + s as f64 * (st.dphase / spm as f64);
            let (sp, cp) = ph.sin_cos();
            let (i, q) = sample(s);
            let iq = Complex { re: i, im: q };
            let derot = Complex { re: cp, im: -sp };
            let replica = ch.code[idx] as f64 * st.bit_sign;
            let a = iq.mul(derot);
            acc.re += a.re * replica;
            acc.im += a.im * replica;
        }
        let expected = ch.amplitude * spm as f64 * stats.scale;
        assert!(
            acc.norm() > 0.4 * expected,
            "peak {} expected {}",
            acc.norm(),
            expected
        );
        std::fs::remove_file(&file).ok();
    }

    #[test]
    fn truth_rows_are_consistent() {
        let (nav, setup) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let channels = build_channels(
            vec![setup],
            &nav,
            start,
            &path,
            0.3,
            1_023_000.0,
            18,
            AtmoConfig::default(),
        )
        .unwrap();
        let rows = truth_rows(&channels, start, 0.3, &path, 0.1, 18);
        assert_eq!(rows.len(), 4);
        for r in &rows {
            assert!((r.range_m - 31.0e6).abs() < 2.0e6);
            assert!((-90.0..=90.0).contains(&r.el_deg));
            assert!(r.doppler_hz.abs() < 6000.0);
            assert_eq!(r.vel_enu, [0.0, 0.0, 0.0]);
            assert_eq!(r.iono_m, 0.0);
            assert_eq!(r.tropo_m, 0.0);
        }
        // Times advance by 0.1 s.
        assert!((rows[1].elapsed_s - 0.1).abs() < 1e-12);
        assert!((rows[1].tow - rows[0].tow - 0.1).abs() < 1e-6);
    }

    #[test]
    fn selection_respects_elevation_mask() {
        let (nav, _) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        // PRN 1 is below the horizon for this site; a high mask must fail.
        let err = select_channels(&nav, start, &path, 80.0, 12, 45.0).unwrap_err();
        assert!(err.to_string().contains("no healthy GPS satellites"));
        // With a permissive mask it is selected.
        let setups = select_channels(&nav, start, &path, -90.0, 12, 45.0).unwrap();
        assert_eq!(setups.len(), 1);
        assert_eq!(setups[0].prn, 1);
    }

    #[test]
    fn rejects_bad_sample_rate() {
        let (nav, _) = sample_setup();
        let cfg = SimConfig {
            nav,
            rinex_path: "test.n".into(),
            start: from_gps_civil(2022, 1, 1, 0, 0, 18.0),
            start_utc: "2022-01-01T00:00:00Z".into(),
            duration: 0.01,
            sample_rate: 2_500_001.0,
            rf_freq: 1_575_420_000.0,
            out_dir: std::env::temp_dir().join("gnss_synth_bad_fs"),
            rx: RxPath::static_lla(31.2304, 121.4737, 10.0),
            cn0_dbhz: 45.0,
            elevation_mask_deg: -90.0,
            max_satellites: 1,
            reuse_out: false,
            galileo: false,
            galileo_e5a: false,
            galileo_e5b: false,
            gps_l5: false,
            gps_l2c: false,
            gps_l1c: false,
            glonass: false,
            glonass_g2: false,
            qzss: false,
            qzss_ignore_health: false,
            with_gps: false,
            no_gps: false,
            gal_simple_clock: false,
            galileo_max_satellites: 0,
            beidou: false,
            wideband_b1i_l1: false,
            beidou_b3i: false,
            beidou_b2i: false,
            beidou_b2a: false,
            beidou_b1c: false,
            beidou_b2b: false,
            beidou_max_satellites: 0,
            seed: 1,
            agc_target_rms: 3000.0,
            digital_atten_db: 0.0,
            leap_seconds: 18,
            iono_model: gnss_core::atmo::IonoModel::Off,
            tropo_model: gnss_core::atmo::TropoModel::Off,
            outage_windows: Vec::new(),
            impairments: Impairments::default(),
        };
        let err = run(&cfg, |_, _| {}).unwrap_err();
        assert!(err.to_string().contains("multiple of 1000"));
    }

    #[test]
    fn per_chip_data_gating_applies_the_sign_to_cm_slots_only() {
        let (nav, setup) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 2_046_000.0;
        let mut ch = build_channels(
            vec![setup],
            &nav,
            start,
            &path,
            0.002,
            fs,
            18,
            AtmoConfig::default(),
        )
        .unwrap()
        .remove(0);
        // Flat code, flat carrier, and a negative data sign on even slots.
        ch.code = vec![1i8; 1023];
        ch.code_len = 1023;
        ch.chip_rate = 1_023_000.0;
        ch.data_chip_parity = Some(0);
        ch.amplitude = 100.0;
        for st in &mut ch.steps {
            st.code0 = 0.0;
            st.code_span = 1023.0;
            st.phase0 = 0.0;
            st.dphase = 0.0;
            st.bit_sign = -1.0;
        }
        let channels = vec![ch];
        let total = 2 * 2046u64;
        let file = std::env::temp_dir().join("gnss_synth_gating_test.bin");
        let stats =
            crate::synth::generate_iq(&file, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let sample_i = |i: usize| -> f64 {
            let o = i * 4;
            i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64
        };
        // Two samples per chip slot; average even and odd chip slots.
        let mut even = 0.0;
        let mut odd = 0.0;
        let mut even_n = 0.0;
        let mut odd_n = 0.0;
        for chip in 0..1023usize {
            let a = sample_i(2 * chip);
            let b = sample_i(2 * chip + 1);
            if chip.is_multiple_of(2) {
                even += a + b;
                even_n += 2.0;
            } else {
                odd += a + b;
                odd_n += 2.0;
            }
        }
        even /= even_n;
        odd /= odd_n;
        let expected = 100.0 * stats.scale;
        assert!(
            even < -0.5 * expected,
            "even (CM) slots should carry the -1 data sign, got {even}"
        );
        assert!(
            odd > 0.5 * expected,
            "odd (CL) slots must stay data-free, got {odd}"
        );
        std::fs::remove_file(&file).ok();
    }

    #[test]
    fn gps_l1c_iq_has_a_data_correlation_peak() {
        use crate::plan::build_gps_l1c_channels;
        let (nav, _) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 5_000_000.0;
        let duration = 0.002;
        let channels = build_gps_l1c_channels(
            &nav,
            start,
            &path,
            duration,
            fs,
            18,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        )
        .unwrap();
        assert_eq!(channels.len(), 2);
        let total = (duration * fs).round() as u64;
        let file = std::env::temp_dir().join("gnss_synth_l1c_iq_test.bin");
        let stats =
            crate::synth::generate_iq(&file, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
        assert_eq!(stats.samples, total);

        let bytes = std::fs::read(&file).unwrap();
        let sample = |i: usize| -> (f64, f64) {
            let o = i * 4;
            (
                i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64,
                i16::from_le_bytes([bytes[o + 2], bytes[o + 3]]) as f64,
            )
        };
        let ch = &channels[0];
        // Correlate the second millisecond so the 10 ms code period and the
        // continuous code-phase plan are both exercised.
        let st = &ch.steps[1];
        let spm = 5000usize;
        let mut acc = Complex { re: 0.0, im: 0.0 };
        for s in 0..spm {
            let frac = s as f64 / spm as f64;
            let code_phase = st.code0 + st.code_span * frac;
            let idx = (code_phase.floor() as i64).rem_euclid(ch.code_len as i64) as usize;
            let ph = st.phase0 + s as f64 * (st.dphase / spm as f64);
            let (sp, cp) = ph.sin_cos();
            let (i, q) = sample(spm + s);
            let iq = Complex { re: i, im: q };
            let derot = Complex { re: cp, im: -sp };
            // BOC(1,1) on the continuous code phase, matching the synthesizer.
            let frac_chip = code_phase - code_phase.floor();
            let sub = if frac_chip < 0.5 { 1.0 } else { -1.0 };
            let replica = ch.code[idx] as f64 * st.bit_sign * sub;
            let a = iq.mul(derot);
            acc.re += a.re * replica;
            acc.im += a.im * replica;
        }
        let expected = ch.amplitude * spm as f64 * stats.scale;
        assert!(
            acc.norm() > 0.4 * expected,
            "peak {} expected {}",
            acc.norm(),
            expected
        );
        // The recovered I-phase sign must match the planned CNAV-2 symbol.
        assert!(
            acc.re * st.bit_sign > 0.0,
            "data sign mismatch: corr {:.1} bit_sign {:.0}",
            acc.re,
            st.bit_sign
        );
        std::fs::remove_file(&file).ok();
    }

    #[test]
    fn tmboc_uses_six_subcarrier_half_periods_on_selected_chips() {
        // Chip 0 of each 33-chip block uses BOC(6,1); chip 1 uses BOC(1,1).
        use crate::plan::build_gps_l1c_channels;
        let (nav, _) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 20_460_000.0;
        let mut channels = build_gps_l1c_channels(
            &nav,
            start,
            &path,
            0.001,
            fs,
            18,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        )
        .unwrap();
        let mut pilot = channels.remove(1);
        assert_eq!(pilot.subcarrier, crate::plan::Subcarrier::Tmboc);
        pilot.code = vec![1i8; pilot.code_len];
        pilot.amplitude = 10.0;
        for step in &mut pilot.steps {
            step.code0 = 0.0;
            step.code_span = 1023.0;
            step.phase0 = 0.0;
            step.dphase = 0.0;
            step.bit_sign = 1.0;
        }
        let channels = vec![pilot];
        let file = std::env::temp_dir().join("gnss_synth_l1c_tmboc_test.bin");
        let total = 20_460u64;
        crate::synth::generate_iq(&file, &channels, total, fs, 1, 3000.0, |_| {}).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let sample_i = |i: usize| -> f64 {
            let o = i * 4;
            i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64
        };
        let changes = |from: usize, to: usize| -> usize {
            (from + 1..to)
                .filter(|&i| (sample_i(i) > 0.0) != (sample_i(i - 1) > 0.0))
                .count()
        };
        // 20 samples per chip at 20.46 Msps.
        let boc6 = changes(0, 20);
        let boc1 = changes(20, 40);
        assert!(boc6 >= 6, "BOC(6,1) chip had only {boc6} sign changes");
        assert_eq!(boc1, 1, "BOC(1,1) chip had {boc1} sign changes");
        std::fs::remove_file(&file).ok();
    }

    #[test]
    fn gps_l2c_iq_has_a_composite_correlation_peak() {
        use crate::plan::build_gps_l2c_channels;
        let (nav, _) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 2_046_000.0;
        let duration = 0.020;
        let channels = build_gps_l2c_channels(
            &nav,
            start,
            &path,
            duration,
            fs,
            18,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        )
        .unwrap();
        assert_eq!(channels.len(), 1);
        let total = (duration * fs).round() as u64;
        let file = std::env::temp_dir().join("gnss_synth_l2c_iq_test.bin");
        let stats =
            crate::synth::generate_iq(&file, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
        assert_eq!(stats.samples, total);

        let bytes = std::fs::read(&file).unwrap();
        let sample = |i: usize| -> (f64, f64) {
            let o = i * 4;
            (
                i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64,
                i16::from_le_bytes([bytes[o + 2], bytes[o + 3]]) as f64,
            )
        };
        let ch = &channels[0];
        let st = &ch.steps[0];
        let spm = 2046usize;
        let mut acc = Complex { re: 0.0, im: 0.0 };
        for s in 0..spm {
            let frac = s as f64 / spm as f64;
            let idx = ((st.code0 + st.code_span * frac).floor() as i64)
                .rem_euclid(ch.code_len as i64) as usize;
            let ph = st.phase0 + s as f64 * (st.dphase / spm as f64);
            let (sp, cp) = ph.sin_cos();
            let (i, q) = sample(s);
            let iq = Complex { re: i, im: q };
            let derot = Complex { re: cp, im: -sp };
            // Replica: data sign on CM (even) slots only.
            let data = if idx.is_multiple_of(2) {
                st.bit_sign
            } else {
                1.0
            };
            let replica = ch.code[idx] as f64 * data;
            let a = iq.mul(derot);
            acc.re += a.re * replica;
            acc.im += a.im * replica;
        }
        let expected = ch.amplitude * spm as f64 * stats.scale;
        assert!(
            acc.norm() > 0.4 * expected,
            "peak {} expected {}",
            acc.norm(),
            expected
        );
        std::fs::remove_file(&file).ok();
    }

    #[test]
    fn wideband_offsets_land_in_ms_steps() {
        use crate::plan::{build_beidou_channels, build_channels, replan_with_baseband_offset};

        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 20_460_000.0;
        let bds = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
        let bstart = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
        let mut b1i = build_beidou_channels(
            &bds,
            bstart,
            &path,
            0.04,
            fs,
            -90.0,
            1,
            45.0,
            false,
            AtmoConfig::default(),
        );
        let (gnav, setup) = sample_setup();
        let gstart = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let mut gps = build_channels(
            vec![setup],
            &gnav,
            gstart,
            &path,
            0.04,
            fs,
            18,
            AtmoConfig::default(),
        )
        .unwrap();
        assert!(!b1i.is_empty() && !gps.is_empty());

        for (channel, offset, start) in [
            (&mut b1i[0], -7_161_000.0, bstart),
            (&mut gps[0], 7_161_000.0, gstart),
        ] {
            let n_ms = channel.steps.len();
            replan_with_baseband_offset(channel, offset, start, &path, n_ms);
            assert!((channel.baseband_offset_hz - offset).abs() < 1.0);
            let estimated_hz = channel.steps[0].dphase / (std::f64::consts::TAU * 1.0e-3);
            assert!(
                (estimated_hz - offset).abs() < 6_000.0,
                "offset {offset} estimated {estimated_hz}"
            );
        }
    }

    #[test]
    fn per_system_retime_aligns_gps_gal_bds_grids() {
        let gps = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
        let gal = RinexNav::parse_str(SAMPLE_RINEX_GAL).unwrap();
        let bds = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
        let mut nav = gps.clone();
        nav.galileo = gal.galileo;
        nav.beidou = bds.beidou;
        let anchor = from_gps_civil(2026, 12, 1, 0, 0, 3.0);

        for (gps_lsb, bds_lsb) in [(16.0, 8.0), (300.0, 300.0)] {
            let out = nav.retimed_per_system(anchor, gps_lsb, bds_lsb);
            let g = &out.ephemerides[0];
            assert!(
                g.toe.tow.rem_euclid(gps_lsb) < 1e-9,
                "GPS toe {} on {} s grid",
                g.toe.tow,
                gps_lsb
            );
            let e = &out.galileo[0];
            assert!(e.toe.tow.rem_euclid(60.0) < 1e-9, "GAL toe {}", e.toe.tow);
            let b = &out.beidou[0];
            assert!(
                (b.toe.tow - 14.0).rem_euclid(bds_lsb) < 1e-9,
                "BDS toe {} on {} s BDT grid",
                b.toe.tow,
                bds_lsb
            );
        }
    }

    #[test]
    fn wideband_metadata_labels_composite() {
        let (nav, _) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let mut cfg = base_cfg(
            nav,
            start,
            "2022-01-01T00:00:00Z",
            std::env::temp_dir().join("gnss_synth_meta_label"),
        );
        cfg.wideband_b1i_l1 = true;
        cfg.beidou = true;
        cfg.galileo = true;
        cfg.with_gps = true;
        assert_eq!(
            metadata_labels(&cfg, true),
            ("BDS+GPS+Galileo", "B1I+L1 C/A+E1")
        );
        cfg.wideband_b1i_l1 = false;
        assert_eq!(metadata_labels(&cfg, true), ("BeiDou", "B1I"));
    }

    #[allow(clippy::too_many_arguments)]
    fn correlation_at(
        bytes: &[u8],
        channel: &Channel,
        spm: usize,
        fs: f64,
        external_shift_hz: f64,
        doppler_hz: f64,
        code_shift: i64,
        blocks: usize,
    ) -> f64 {
        let mut total = 0.0;
        for ms in 0..blocks {
            let st = &channel.steps[ms];
            let mut re = 0.0;
            let mut im = 0.0;
            for s in 0..spm {
                let sample_index = ms * spm + s;
                let o = sample_index * 4;
                let i = i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64;
                let q = i16::from_le_bytes([bytes[o + 2], bytes[o + 3]]) as f64;
                let t = sample_index as f64 / fs;
                let phase = std::f64::consts::TAU * (external_shift_hz + doppler_hz) * t;
                let (sp, cp) = phase.sin_cos();
                let dr = i * cp + q * sp;
                let di = q * cp - i * sp;
                let frac = s as f64 / spm as f64;
                let idx = ((st.code0 + st.code_span * frac).floor() as i64 + code_shift)
                    .rem_euclid(channel.code_len as i64) as usize;
                let code = channel.code[idx] as f64;
                re += dr * code;
                im += di * code;
            }
            total += (re * re + im * im).sqrt();
        }
        total
    }

    /// Peak-to-noise ratio of a channel at `external_shift_hz`.
    ///
    /// The numerator is the best correlation over a Doppler grid, so the null
    /// estimate must be the best-over-the-same-grid value for shifted codes.
    /// Comparing a max-of-17 scan against single-bin shifted correlations
    /// underestimates the null spread and made this metric flap when the noise
    /// realization changed.
    fn correlation_z(
        bytes: &[u8],
        channel: &Channel,
        spm: usize,
        fs: f64,
        external_shift_hz: f64,
    ) -> f64 {
        let dopplers: Vec<f64> = (-6_000..=6_000).step_by(750).map(|d| d as f64).collect();
        let mut best_peak = 0.0f64;
        for &dop in &dopplers {
            let peak = correlation_at(bytes, channel, spm, fs, external_shift_hz, dop, 0, 10);
            best_peak = best_peak.max(peak);
        }
        let mut noise = Vec::new();
        for k in 1..=8 {
            let mut peak = 0.0f64;
            for &dop in &dopplers {
                peak = peak.max(correlation_at(
                    bytes,
                    channel,
                    spm,
                    fs,
                    external_shift_hz,
                    dop,
                    k * 97,
                    10,
                ));
            }
            noise.push(peak);
        }
        let mean = noise.iter().sum::<f64>() / noise.len() as f64;
        let var = noise.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / noise.len() as f64;
        (best_peak - mean) / var.sqrt().max(1e-9)
    }

    #[test]
    fn wideband_iq_correlation_peaks_at_group_offsets() {
        use crate::plan::{build_beidou_channels, build_channels, replan_with_baseband_offset};

        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 20_460_000.0;
        let spm = (fs / 1000.0) as usize;
        let bds = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
        let bstart = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
        let mut b1i = build_beidou_channels(
            &bds,
            bstart,
            &path,
            0.01,
            fs,
            -90.0,
            1,
            45.0,
            false,
            AtmoConfig::default(),
        );
        let (gnav, setup) = sample_setup();
        let gstart = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let mut gps = build_channels(
            vec![setup],
            &gnav,
            gstart,
            &path,
            0.01,
            fs,
            18,
            AtmoConfig::default(),
        )
        .unwrap();
        let n_ms = b1i[0].steps.len();
        replan_with_baseband_offset(&mut b1i[0], -7_161_000.0, bstart, &path, n_ms);
        let n_ms_gps = gps[0].steps.len();
        replan_with_baseband_offset(&mut gps[0], 7_161_000.0, gstart, &path, n_ms_gps);
        let mut channels = b1i;
        channels.extend(gps);

        let file = std::env::temp_dir().join("gnss_synth_wideband_corr.iq");
        let total = (0.01 * fs).round() as u64;
        crate::synth::generate_iq(&file, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
        let bytes = std::fs::read(&file).unwrap();

        let b1i_z = correlation_z(&bytes, &channels[0], spm, fs, -7_161_000.0);
        let gps_z = correlation_z(&bytes, &channels[1], spm, fs, 7_161_000.0);
        let b1i_zero = correlation_z(&bytes, &channels[0], spm, fs, 0.0);
        let gps_zero = correlation_z(&bytes, &channels[1], spm, fs, 0.0);
        assert!(b1i_z > 5.0, "B1I z after +7.161 MHz = {b1i_z}");
        assert!(gps_z > 5.0, "GPS z after -7.161 MHz = {gps_z}");
        assert!(b1i_zero < 3.5, "B1I z at 0 Hz = {b1i_zero}");
        assert!(gps_zero < 3.5, "GPS z at 0 Hz = {gps_zero}");
        std::fs::remove_file(&file).ok();
    }

    fn correlation_peak(channels: &[Channel], total: u64, fs: f64, spm: usize, file_name: &str) {
        let file = std::env::temp_dir().join(file_name);
        let stats =
            crate::synth::generate_iq(&file, channels, total, fs, 7, 3000.0, |_| {}).unwrap();
        assert_eq!(stats.samples, total);

        let bytes = std::fs::read(&file).unwrap();
        let sample = |i: usize| -> (f64, f64) {
            let o = i * 4;
            (
                i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64,
                i16::from_le_bytes([bytes[o + 2], bytes[o + 3]]) as f64,
            )
        };
        let ch = &channels[0];
        let st = &ch.steps[0];
        let mut acc = Complex { re: 0.0, im: 0.0 };
        for s in 0..spm {
            let frac = s as f64 / spm as f64;
            let idx = ((st.code0 + st.code_span * frac).floor() as i64)
                .rem_euclid(ch.code_len as i64) as usize;
            let ph = st.phase0 + s as f64 * (st.dphase / spm as f64);
            let (sp, cp) = ph.sin_cos();
            let (i, q) = sample(s);
            let iq = Complex { re: i, im: q };
            let derot = Complex { re: cp, im: -sp };
            let replica = ch.code[idx] as f64 * st.bit_sign;
            let a = iq.mul(derot);
            acc.re += a.re * replica;
            acc.im += a.im * replica;
        }
        let expected = ch.amplitude * spm as f64 * stats.scale;
        assert!(
            acc.norm() > 0.4 * expected,
            "peak {} expected {}",
            acc.norm(),
            expected
        );
        std::fs::remove_file(&file).ok();
    }

    const SAMPLE_RINEX_BDS: &str = "\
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

    const SAMPLE_RINEX_GAL: &str = "\
     3.04           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE
                                                            END OF HEADER
E02 2022 01 01 00 00 00 1.234000000000E-04 0.000000000000E+00 0.000000000000E+00
     1.000000000000E+01 1.800000000000E+01 4.100000000000E-09-1.000000000000E+00
    -2.000000000000E-06 1.121813920330E-02 4.695728421210E-06 5.153674995420E+03
     5.184000000000E+05-3.166496753690E-08-1.036611240090E+00 1.955777406690E-06
     9.864187694900E-01 2.997500000000E+02 8.840876015690E-01-8.133553080850E-09
    -3.778728827800E-10 1.000000000000E+00 2.190000000000E+03 0.000000000000E+00
     2.000000000000E-01 0.000000000000E+00 5.122274160390E-09 0.000000000000E+00
     0.000000000000E+00 0.000000000000E+00 0.000000000000E+00 0.000000000000E+00
";

    #[test]
    fn beidou_b2a_iq_has_a_data_correlation_peak() {
        use crate::plan::build_beidou_b2a_channels;
        let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
        let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 20_460_000.0;
        let duration = 0.002;
        let channels = build_beidou_b2a_channels(
            &nav,
            start,
            &path,
            duration,
            fs,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        );
        assert_eq!(channels.len(), 2);
        let total = (duration * fs).round() as u64;
        correlation_peak(&channels, total, fs, 20_460, "gnss_synth_b2a_iq_test.bin");
    }

    #[test]
    fn beidou_b1c_iq_has_a_data_correlation_peak() {
        use crate::plan::build_beidou_b1c_channels;
        let nav_bds = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
        let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 5_000_000.0;
        let duration = 0.002;
        let channels = build_beidou_b1c_channels(
            &nav_bds,
            start,
            &path,
            duration,
            fs,
            18,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        );
        assert_eq!(channels.len(), 2);
        let total = (duration * fs).round() as u64;
        let file = std::env::temp_dir().join("gnss_synth_b1c_iq_test.bin");
        let stats =
            crate::synth::generate_iq(&file, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let sample = |i: usize| -> (f64, f64) {
            let o = i * 4;
            (
                i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64,
                i16::from_le_bytes([bytes[o + 2], bytes[o + 3]]) as f64,
            )
        };
        let ch = &channels[0];
        let st = &ch.steps[1];
        let spm = 5000usize;
        let mut acc = Complex { re: 0.0, im: 0.0 };
        for s in 0..spm {
            let frac = s as f64 / spm as f64;
            let code_phase = st.code0 + st.code_span * frac;
            let idx = (code_phase.floor() as i64).rem_euclid(ch.code_len as i64) as usize;
            let ph = st.phase0 + s as f64 * (st.dphase / spm as f64);
            let (sp, cp) = ph.sin_cos();
            let (i, q) = sample(spm + s);
            let iq = Complex { re: i, im: q };
            let derot = Complex { re: cp, im: -sp };
            let frac_chip = code_phase - code_phase.floor();
            let sub = if frac_chip < 0.5 { 1.0 } else { -1.0 };
            let replica = ch.code[idx] as f64 * sub;
            let a = iq.mul(derot);
            acc.re += a.re * replica;
            acc.im += a.im * replica;
        }
        let expected = ch.amplitude * spm as f64 * stats.scale;
        assert!(
            acc.norm() > 0.4 * expected,
            "peak {} expected {}",
            acc.norm(),
            expected
        );
        assert!(
            acc.re * st.bit_sign > 0.0,
            "data sign mismatch: corr {:.1} bit_sign {:.0}",
            acc.re,
            st.bit_sign
        );
        std::fs::remove_file(&file).ok();
    }

    #[test]
    fn qmboc_puts_boc6_on_the_in_phase_axis_and_boc1_on_quadrature() {
        use crate::plan::build_beidou_b1c_channels;
        let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
        let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 20_460_000.0;
        let mut channels = build_beidou_b1c_channels(
            &nav,
            start,
            &path,
            0.001,
            fs,
            18,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        );
        let mut pilot = channels.remove(1);
        assert_eq!(pilot.subcarrier, crate::plan::Subcarrier::Qmboc);
        pilot.code = vec![1i8; pilot.code_len];
        pilot.amplitude = 10.0;
        for step in &mut pilot.steps {
            step.code0 = 0.0;
            step.code_span = 1023.0;
            // Keep the planned quadrature offset; only reset the geometry.
            step.phase0 = std::f64::consts::FRAC_PI_2;
            step.dphase = 0.0;
            step.bit_sign = 1.0;
        }
        let file = std::env::temp_dir().join("gnss_synth_b1c_qmboc_test.bin");
        crate::synth::generate_iq(&file, &[pilot], 20_460, fs, 1, 3000.0, |_| {}).unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let component = |i: usize, q: bool| -> f64 {
            let o = i * 4 + if q { 2 } else { 0 };
            i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64
        };
        let changes = |q: bool, from: usize, to: usize| -> usize {
            (from + 1..to)
                .filter(|&i| (component(i, q) > 0.0) != (component(i - 1, q) > 0.0))
                .count()
        };
        // 20 samples per chip at 20.46 Msps.  The BOC(6,1) half-period is
        // shorter than a sample, so count sign changes over a 20-sample chip
        // in I (BOC(6,1), phase 0) and Q (BOC(1,1), phase 90 deg).
        let i_changes = changes(false, 0, 20);
        let q_changes = changes(true, 0, 20);
        assert!(
            i_changes >= 6,
            "BOC(6,1) on I had only {i_changes} sign changes"
        );
        assert!(
            (1..=3).contains(&q_changes),
            "BOC(1,1) on Q had {q_changes} sign changes"
        );
        std::fs::remove_file(&file).ok();
    }

    #[test]
    fn beidou_b2b_iq_has_a_data_correlation_peak() {
        use crate::plan::build_beidou_b2b_channels;
        let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
        let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 20_460_000.0;
        let duration = 0.002;
        let channels = build_beidou_b2b_channels(
            &nav,
            start,
            &path,
            duration,
            fs,
            18,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        );
        assert_eq!(channels.len(), 1);
        let total = (duration * fs).round() as u64;
        correlation_peak(&channels, total, fs, 20_460, "gnss_synth_b2b_iq_test.bin");
    }

    #[test]
    fn glonass_iq_has_an_fdma_correlation_peak() {
        use crate::plan::build_glonass_channels;
        const GLO: &str = "\
     3.05           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE
BNC 2.13.9          rtproc              20241124 065301 UTC PGM / RUN BY / DATE
                                                            COMMENT
    18                                                      LEAP SECONDS
                                                            END OF HEADER
R01 2024 01 10 23 45 00  .742636620998E-04  .909494701773E-12  .344160000000E+06
      .236480644531E+05  .103614330292E+01  .279396772385E-08  .000000000000E+00
     -.567299414063E+04 -.241332054138E+00  .931322574615E-09  .100000000000E+01
     -.768567578125E+04  .336600685120E+01  .372529029846E-08  .000000000000E+00
";
        let nav = RinexNav::parse_str(GLO).unwrap();
        let start = gnss_core::time::utc_str_to_gps("2024-01-10T23:45:00Z", 18).unwrap();
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 10_000_000.0;
        let duration = 0.002;
        let channels = build_glonass_channels(
            &nav,
            start,
            &path,
            duration,
            fs,
            18,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        );
        assert_eq!(channels.len(), 1);
        let total = (duration * fs).round() as u64;
        correlation_peak(&channels, total, fs, 10_000, "gnss_synth_glo_iq_test.bin");
    }

    #[test]
    fn wideband_offsets_are_symmetric_around_centre() {
        let b1i = gnss_core::beidou::B1I_CARRIER - WIDEBAND_CENTRE_HZ;
        let l1 = gnss_core::rinex::F_L1 - WIDEBAND_CENTRE_HZ;
        assert!((b1i + WIDEBAND_OFFSET_HZ).abs() < 1.0, "b1i offset {b1i}");
        assert!((l1 - WIDEBAND_OFFSET_HZ).abs() < 1.0, "l1 offset {l1}");
        const {
            assert!(WIDEBAND_MIN_FS >= 2.0 * WIDEBAND_OFFSET_HZ);
        }
    }

    fn base_cfg(nav: RinexNav, start: GpsTime, start_utc: &str, out_dir: PathBuf) -> SimConfig {
        SimConfig {
            nav,
            rinex_path: "test.rnx".into(),
            start,
            start_utc: start_utc.into(),
            duration: 0.01,
            sample_rate: 2_500_000.0,
            rf_freq: 1_575_420_000.0,
            out_dir,
            reuse_out: false,
            rx: RxPath::static_lla(31.2304, 121.4737, 10.0),
            cn0_dbhz: 45.0,
            elevation_mask_deg: -90.0,
            max_satellites: 12,
            galileo: false,
            galileo_e5a: false,
            galileo_e5b: false,
            gps_l5: false,
            gps_l2c: false,
            gps_l1c: false,
            glonass: false,
            glonass_g2: false,
            qzss: false,
            qzss_ignore_health: false,
            with_gps: false,
            no_gps: false,
            gal_simple_clock: false,
            galileo_max_satellites: 0,
            beidou: false,
            wideband_b1i_l1: false,
            beidou_b3i: false,
            beidou_b2i: false,
            beidou_b2a: false,
            beidou_b1c: false,
            beidou_b2b: false,
            beidou_max_satellites: 0,
            seed: 1,
            agc_target_rms: 3000.0,
            digital_atten_db: 0.0,
            leap_seconds: 18,
            iono_model: gnss_core::atmo::IonoModel::Off,
            tropo_model: gnss_core::atmo::TropoModel::Off,
            outage_windows: Vec::new(),
            impairments: Impairments::default(),
        }
    }

    #[test]
    fn glonass_run_sets_glonass_sigmf_metadata() {
        const GLO: &str = "\
     3.05           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE
BNC 2.13.9          rtproc              20241124 065301 UTC PGM / RUN BY / DATE
                                                            COMMENT
    18                                                      LEAP SECONDS
                                                            END OF HEADER
R01 2024 01 10 23 45 00  .742636620998E-04  .909494701773E-12  .344160000000E+06
      .236480644531E+05  .103614330292E+01  .279396772385E-08  .000000000000E+00
     -.567299414063E+04 -.241332054138E+00  .931322574615E-09  .100000000000E+01
     -.768567578125E+04  .336600685120E+01  .372529029846E-08  .000000000000E+00
";
        let nav = RinexNav::parse_str(GLO).unwrap();
        let start = gnss_core::time::utc_str_to_gps("2024-01-10T23:45:00Z", 18).unwrap();
        let out_dir = std::env::temp_dir().join("gnss_synth_glo_sigmf_test");
        let _ = std::fs::remove_dir_all(&out_dir);
        let mut cfg = base_cfg(nav, start, "2024-01-10T23:45:00Z", out_dir.clone());
        cfg.sample_rate = 10_000_000.0;
        cfg.rf_freq = 1_602_000_000.0;
        cfg.glonass = true;
        let summary = run(&cfg, |_, _| {}).unwrap();
        let meta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&summary.sigmf_path).unwrap()).unwrap();
        assert_eq!(meta["global"]["gnss:constellation"], "GLONASS");
        assert_eq!(meta["global"]["gnss:signal"], "G1 C/A");
        let _ = std::fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn atmosphere_manifest_and_truth_follow_the_models() {
        let (nav, _) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let out_off = std::env::temp_dir().join("gnss_synth_atmo_off");
        let out_on = std::env::temp_dir().join("gnss_synth_atmo_on");
        let _ = std::fs::remove_dir_all(&out_off);
        let _ = std::fs::remove_dir_all(&out_on);

        let cfg_off = base_cfg(nav.clone(), start, "2022-01-01T00:00:00Z", out_off.clone());
        let off = run(&cfg_off, |_, _| {}).unwrap();
        let m_off: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&off.manifest_path).unwrap()).unwrap();
        assert_eq!(m_off["atmosphere"]["iono"], "off");
        assert_eq!(m_off["atmosphere"]["tropo"], "off");
        assert_eq!(m_off["atmosphere"]["iono_alpha"][0], 0.0);
        assert_eq!(m_off["atmosphere"]["iono_beta"][0], 0.0);
        let truth_off = std::fs::read_to_string(&off.truth_path).unwrap();
        assert!(truth_off.lines().skip(1).all(|l| l.ends_with(",0.0,0.0")));

        let mut cfg_on = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_on.clone());
        cfg_on.iono_model = gnss_core::atmo::IonoModel::Klobuchar;
        cfg_on.tropo_model = gnss_core::atmo::TropoModel::Saastamoinen;
        let on = run(&cfg_on, |_, _| {}).unwrap();
        let m_on: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&on.manifest_path).unwrap()).unwrap();
        assert_eq!(m_on["atmosphere"]["iono"], "klobuchar");
        assert_eq!(m_on["atmosphere"]["tropo"], "saastamoinen");
        // SAMPLE_RINEX carries ION ALPHA 0.1211e-7, so the RINEX set is used.
        let alpha0 = m_on["atmosphere"]["iono_alpha"][0].as_f64().unwrap();
        assert!((alpha0 - 0.1211e-7).abs() < 1e-18);
        let truth_on = std::fs::read_to_string(&on.truth_path).unwrap();
        for line in truth_on.lines().skip(1) {
            let mut fields = line.rsplitn(3, ',');
            let tropo: f64 = fields.next().unwrap().parse().unwrap();
            let iono: f64 = fields.next().unwrap().parse().unwrap();
            assert!(iono > 0.0, "iono_m {iono}");
            assert!(tropo > 0.0, "tropo_m {tropo}");
        }
        let _ = std::fs::remove_dir_all(&out_off);
        let _ = std::fs::remove_dir_all(&out_on);
    }

    #[test]
    fn qzss_with_gps_combines_gps_and_qzss_on_l1() {
        let (mut nav, setup) = sample_setup();
        let mut qz = setup.eph.clone();
        qz.prn = 2;
        qz.health = 0;
        nav.qzss.push(qz);
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let out_dir_combo = std::env::temp_dir().join("gnss_synth_qzss_gps_combo");
        let out_dir_solo = std::env::temp_dir().join("gnss_synth_qzss_solo");
        let _ = std::fs::remove_dir_all(&out_dir_combo);
        let _ = std::fs::remove_dir_all(&out_dir_solo);

        let mut cfg = base_cfg(
            nav.clone(),
            start,
            "2022-01-01T00:00:00Z",
            out_dir_combo.clone(),
        );
        cfg.qzss = true;
        cfg.with_gps = true;
        let combo = run(&cfg, |_, _| {}).unwrap();
        let truth_combo = std::fs::read_to_string(&combo.truth_path).unwrap();
        assert!(truth_combo.contains("GPS,L1 C/A,1"));
        assert!(truth_combo.contains("QZSS,L1 C/A,194"));
        let meta_combo: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&combo.sigmf_path).unwrap()).unwrap();
        assert_eq!(meta_combo["global"]["gnss:constellation"], "GPS+QZSS");
        assert_eq!(meta_combo["global"]["gnss:signal"], "L1 C/A");

        let mut cfg_solo = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_dir_solo.clone());
        cfg_solo.qzss = true;
        let solo = run(&cfg_solo, |_, _| {}).unwrap();
        let truth_solo = std::fs::read_to_string(&solo.truth_path).unwrap();
        assert!(!truth_solo.contains("GPS,L1 C/A"));
        assert!(truth_solo.contains("QZSS,L1 C/A,194"));
        let meta_solo: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&solo.sigmf_path).unwrap()).unwrap();
        assert_eq!(meta_solo["global"]["gnss:constellation"], "QZSS");

        let _ = std::fs::remove_dir_all(&out_dir_combo);
        let _ = std::fs::remove_dir_all(&out_dir_solo);
    }

    #[test]
    fn with_gps_requires_qzss_and_gps_enabled() {
        let (nav, _) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let out_dir = std::env::temp_dir().join("gnss_synth_with_gps_err");

        let mut cfg = base_cfg(nav.clone(), start, "2022-01-01T00:00:00Z", out_dir.clone());
        cfg.with_gps = true;
        assert!(run(&cfg, |_, _| {}).is_err());

        let mut cfg_no_gps = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_dir);
        cfg_no_gps.qzss = true;
        cfg_no_gps.with_gps = true;
        cfg_no_gps.no_gps = true;
        assert!(run(&cfg_no_gps, |_, _| {}).is_err());
    }

    #[test]
    fn glonass_g2_iq_has_fdma_peak_and_sigmf_metadata() {
        use crate::plan::build_glonass_g2_channels;
        const GLO: &str = "\
     3.05           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE
BNC 2.13.9          rtproc              20241124 065301 UTC PGM / RUN BY / DATE
                                                            COMMENT
    18                                                      LEAP SECONDS
                                                            END OF HEADER
R01 2024 01 10 23 45 00  .742636620998E-04  .909494701773E-12  .344160000000E+06
      .236480644531E+05  .103614330292E+01  .279396772385E-08  .000000000000E+00
     -.567299414063E+04 -.241332054138E+00  .931322574615E-09  .100000000000E+01
     -.768567578125E+04  .336600685120E+01  .372529029846E-08  .000000000000E+00
";
        let nav = RinexNav::parse_str(GLO).unwrap();
        let start = gnss_core::time::utc_str_to_gps("2024-01-10T23:45:00Z", 18).unwrap();
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 10_000_000.0;
        let duration = 0.002;
        let channels = build_glonass_g2_channels(
            &nav,
            start,
            &path,
            duration,
            fs,
            18,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        );
        assert_eq!(channels.len(), 1);
        let total = (duration * fs).round() as u64;
        correlation_peak(
            &channels,
            total,
            fs,
            10_000,
            "gnss_synth_glo_g2_iq_test.bin",
        );

        let out_dir = std::env::temp_dir().join("gnss_synth_glo_g2_sigmf_test");
        let _ = std::fs::remove_dir_all(&out_dir);
        let mut cfg = base_cfg(nav, start, "2024-01-10T23:45:00Z", out_dir.clone());
        cfg.sample_rate = 10_000_000.0;
        cfg.rf_freq = gnss_core::glonass::GLONASS_L2_FREQ_HZ;
        cfg.glonass_g2 = true;
        let summary = run(&cfg, |_, _| {}).unwrap();
        let meta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&summary.sigmf_path).unwrap()).unwrap();
        assert_eq!(meta["global"]["gnss:constellation"], "GLONASS");
        assert_eq!(meta["global"]["gnss:signal"], "G2 C/A");

        // Rejects sample rate below 10 Msps.
        cfg.sample_rate = 5_000_000.0;
        assert!(run(&cfg, |_, _| {}).is_err());

        // Rejects combining with another system.
        cfg.sample_rate = 10_000_000.0;
        cfg.glonass = true;
        assert!(run(&cfg, |_, _| {}).is_err());
        let _ = std::fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn beidou_b2i_iq_has_peak_sigmf_and_fs_guard() {
        use crate::plan::build_beidou_b2i_channels;
        let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
        let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 4_092_000.0;
        let duration = 0.002;
        let channels = build_beidou_b2i_channels(
            &nav,
            start,
            &path,
            duration,
            fs,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        );
        assert_eq!(channels.len(), 1);
        let total = (duration * fs).round() as u64;
        correlation_peak(&channels, total, fs, 4092, "gnss_synth_b2i_iq_test.bin");

        let out_dir = std::env::temp_dir().join("gnss_synth_b2i_sigmf_test");
        let _ = std::fs::remove_dir_all(&out_dir);
        let mut cfg = base_cfg(nav, start, "2025-06-05T00:00:00Z", out_dir.clone());
        cfg.sample_rate = fs;
        cfg.rf_freq = gnss_core::beidou::B2I_CARRIER;
        cfg.beidou_b2i = true;
        cfg.beidou_max_satellites = 1;
        let summary = run(&cfg, |_, _| {}).unwrap();
        let meta: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&summary.sigmf_path).unwrap()).unwrap();
        assert_eq!(meta["global"]["gnss:constellation"], "BeiDou");
        assert_eq!(meta["global"]["gnss:signal"], "B2I");

        // Rejects sample rate below 4.092 Msps.
        cfg.sample_rate = 2_500_000.0;
        assert!(run(&cfg, |_, _| {}).is_err());

        // Rejects combining with another system.
        cfg.sample_rate = fs;
        cfg.beidou = true;
        assert!(run(&cfg, |_, _| {}).is_err());
        let _ = std::fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn gps_galileo_qzss_composite_on_l1() {
        let gal_rinex = SAMPLE_RINEX_GAL;
        let (gps_nav, setup) = sample_setup();
        let mut nav = RinexNav::parse_str(gal_rinex).unwrap();
        nav.ephemerides = gps_nav.ephemerides;
        let mut qz = setup.eph.clone();
        qz.prn = 2;
        qz.health = 0;
        nav.qzss.push(qz);

        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let out_dual = std::env::temp_dir().join("gnss_synth_m71_gps_gal");
        let out_tri = std::env::temp_dir().join("gnss_synth_m71_gps_gal_qz");
        let _ = std::fs::remove_dir_all(&out_dual);
        let _ = std::fs::remove_dir_all(&out_tri);

        let mut cfg_dual = base_cfg(nav.clone(), start, "2022-01-01T00:00:00Z", out_dual.clone());
        cfg_dual.sample_rate = 5_000_000.0;
        cfg_dual.galileo = true;
        cfg_dual.with_gps = true;
        cfg_dual.galileo_max_satellites = 4;
        let dual = run(&cfg_dual, |_, _| {}).unwrap();
        assert_eq!(dual.clipped_samples, 0);
        let truth_dual = std::fs::read_to_string(&dual.truth_path).unwrap();
        assert!(truth_dual.contains("GPS,L1 C/A"));
        assert!(truth_dual.contains("Galileo,E1"));
        let meta_dual: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&dual.sigmf_path).unwrap()).unwrap();
        assert_eq!(meta_dual["global"]["gnss:constellation"], "GPS+Galileo");

        let mut cfg_tri = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_tri.clone());
        cfg_tri.sample_rate = 5_000_000.0;
        cfg_tri.galileo = true;
        cfg_tri.qzss = true;
        cfg_tri.with_gps = true;
        cfg_tri.galileo_max_satellites = 4;
        let tri = run(&cfg_tri, |_, _| {}).unwrap();
        assert_eq!(tri.clipped_samples, 0);
        let truth_tri = std::fs::read_to_string(&tri.truth_path).unwrap();
        assert!(truth_tri.contains("GPS,L1 C/A"));
        assert!(truth_tri.contains("Galileo,E1"));
        assert!(truth_tri.contains("QZSS,L1 C/A"));
        let meta_tri: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&tri.sigmf_path).unwrap()).unwrap();
        assert_eq!(meta_tri["global"]["gnss:constellation"], "GPS+Galileo+QZSS");

        let _ = std::fs::remove_dir_all(&out_dual);
        let _ = std::fs::remove_dir_all(&out_tri);
    }

    #[test]
    fn outage_window_suppresses_signal_and_resumes_phase_continuity() {
        let (nav, _) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let out_ref = std::env::temp_dir().join("gnss_synth_m81_outage_ref");
        let out_cut = std::env::temp_dir().join("gnss_synth_m81_outage_cut");
        let _ = std::fs::remove_dir_all(&out_ref);
        let _ = std::fs::remove_dir_all(&out_cut);

        let mut cfg_ref = base_cfg(nav.clone(), start, "2022-01-01T00:00:00Z", out_ref.clone());
        cfg_ref.cn0_dbhz = 55.0; // high C/N0 so outage vs active difference is unmistakable
        let ref_sum = run(&cfg_ref, |_, _| {}).unwrap();

        let mut cfg_cut = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_cut.clone());
        cfg_cut.cn0_dbhz = 55.0;
        cfg_cut.outage_windows = vec![OutageWindow {
            start_s: 0.002,
            end_s: 0.006,
        }];
        let cut_sum = run(&cfg_cut, |_, _| {}).unwrap();

        let bytes_ref = std::fs::read(&ref_sum.iq_path).unwrap();
        let bytes_cut = std::fs::read(&cut_sum.iq_path).unwrap();
        assert_eq!(bytes_ref.len(), bytes_cut.len());

        let spm_bytes = 2500 * 4;
        // Pre-outage [0..2 ms) and post-outage [6..10 ms) are bit-exact with phase/noise continuity.
        assert_eq!(&bytes_ref[..2 * spm_bytes], &bytes_cut[..2 * spm_bytes]);
        assert_eq!(&bytes_ref[6 * spm_bytes..], &bytes_cut[6 * spm_bytes..]);
        // Inside outage [2..6 ms), signal energy is zeroed while thermal noise stays active.
        assert_ne!(
            &bytes_ref[2 * spm_bytes..6 * spm_bytes],
            &bytes_cut[2 * spm_bytes..6 * spm_bytes]
        );
        let max_outage_i: i16 = bytes_cut[2 * spm_bytes..6 * spm_bytes]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes([c[0], c[1]]).abs())
            .max()
            .unwrap_or(0);
        assert!(
            max_outage_i > 100,
            "thermal noise must remain during outage"
        );

        let _ = std::fs::remove_dir_all(&out_ref);
        let _ = std::fs::remove_dir_all(&out_cut);
    }

    // ---------------------------------------------------------------- M15-2
    fn iq_pairs(path: &Path) -> Vec<(f64, f64)> {
        let bytes = std::fs::read(path).unwrap();
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| {
                (
                    i16::from_le_bytes([c[0], c[1]]) as f64,
                    i16::from_le_bytes([c[2], c[3]]) as f64,
                )
            })
            .collect()
    }

    /// Coherent correlation of one millisecond against a delayed replica.
    #[allow(clippy::needless_range_loop)]
    fn correlate_shift(
        samples: &[(f64, f64)],
        ch: &Channel,
        step: &crate::plan::MsStep,
        code_shift_chips: f64,
        extra_phase: f64,
        spm: usize,
    ) -> f64 {
        let mut re = 0.0f64;
        let mut im = 0.0f64;
        for s in 0..spm {
            let frac = s as f64 / spm as f64;
            let idx = ((step.code0 - code_shift_chips + step.code_span * frac).floor() as i64)
                .rem_euclid(ch.code_len as i64) as usize;
            let ph = step.phase0 + extra_phase + s as f64 * (step.dphase / spm as f64);
            let (sp, cp) = ph.sin_cos();
            let (i, q) = samples[s];
            let derot_re = i * cp + q * sp;
            let derot_im = q * cp - i * sp;
            let replica = ch.code[idx] as f64 * step.bit_sign;
            re += derot_re * replica;
            im += derot_im * replica;
        }
        (re * re + im * im).sqrt()
    }

    /// Coherent amplitude of a complex tone at `offset_hz` over `n` samples.
    fn tone_amplitude(
        samples: &[(f64, f64)],
        offset_hz: f64,
        start_sample: usize,
        n: usize,
        fs: f64,
    ) -> f64 {
        let mut re = 0.0f64;
        let mut im = 0.0f64;
        for s in 0..n {
            let t = (start_sample + s) as f64 / fs;
            let ph = std::f64::consts::TAU * offset_hz * t;
            let (sp, cp) = ph.sin_cos();
            let (i, q) = samples[start_sample + s];
            re += i * cp + q * sp;
            im += q * cp - i * sp;
        }
        (re * re + im * im).sqrt() / n as f64
    }

    #[test]
    fn impairments_off_are_bit_identical_and_keep_manifest_keys() {
        let (nav, setup) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 2_046_000.0;
        let duration = 0.004;
        let channels = build_channels(
            vec![setup],
            &nav,
            start,
            &path,
            duration,
            fs,
            18,
            AtmoConfig::default(),
        )
        .unwrap();
        assert!(channels[0].steps.iter().all(|s| s.amp_scale == 1.0));

        let total = (duration * fs).round() as u64;
        let file_old = std::env::temp_dir().join("gnss_synth_m15_baseline_old.bin");
        let file_new = std::env::temp_dir().join("gnss_synth_m15_baseline_new.bin");
        let stats_old =
            crate::synth::generate_iq(&file_old, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
        let stats_new = crate::synth::generate_iq_with_impairments(
            &file_new,
            &channels,
            total,
            fs,
            7,
            3000.0,
            &[],
            false,
            &Impairments::default(),
            |_| {},
        )
        .unwrap();
        assert_eq!(
            std::fs::read(&file_old).unwrap(),
            std::fs::read(&file_new).unwrap()
        );
        assert_eq!(stats_old.scale.to_bits(), stats_new.scale.to_bits());
        assert_eq!(stats_old.max_abs, stats_new.max_abs);

        // A default run still writes every pre-existing manifest key.
        let out_dir = std::env::temp_dir().join("gnss_synth_m15_manifest_keys");
        let _ = std::fs::remove_dir_all(&out_dir);
        let mut cfg = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_dir.clone());
        cfg.sample_rate = fs;
        let summary = run(&cfg, |_, _| {}).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&summary.manifest_path).unwrap())
                .unwrap();
        for key in [
            "schema",
            "generator",
            "inputs",
            "timing",
            "atmosphere",
            "satellites",
            "outputs",
            "agc",
            "models",
            "impairments",
        ] {
            assert!(manifest.get(key).is_some(), "missing manifest key {key}");
        }
        assert_eq!(manifest["impairments"]["elev_cn0_model"], "off");
        assert_eq!(
            manifest["impairments"]["multipath"],
            serde_json::Value::Null
        );
        assert_eq!(
            manifest["impairments"]["jammers"].as_array().unwrap().len(),
            0
        );
        let _ = std::fs::remove_dir_all(&out_dir);
        let _ = std::fs::remove_file(&file_old);
        let _ = std::fs::remove_file(&file_new);
    }

    #[test]
    fn hemisphere_gain_is_applied_per_millisecond() {
        let (nav, setup) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let mut channels = build_channels(
            vec![setup],
            &nav,
            start,
            &path,
            0.002,
            2_046_000.0,
            18,
            AtmoConfig::default(),
        )
        .unwrap();
        let el = channels[0].setup.el;
        let imp = Impairments {
            elev_cn0_model: ElevCn0Model::Hemisphere,
            ..Impairments::default()
        };
        let report = crate::impairments::apply_channel_impairments(
            &mut channels,
            &imp,
            start.absolute(),
            &path,
        );
        let expected = ElevCn0Model::Hemisphere.gain_linear(el);
        assert!(expected < 1.0);
        assert!(channels[0]
            .steps
            .iter()
            .all(|s| (s.amp_scale - expected as f32).abs() < 1e-7));
        assert_eq!(report.len(), 1);
        assert_eq!(report[0].masked_ms, 0);
        let mean_db = report[0].mean_gain_db.unwrap();
        assert!((mean_db - 20.0 * expected.log10()).abs() < 1e-6);
    }

    #[test]
    fn mask_sector_zeroes_iq_and_is_recorded_in_manifest() {
        let (nav, _) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let out_dir = std::env::temp_dir().join("gnss_synth_m15_mask");
        let _ = std::fs::remove_dir_all(&out_dir);
        let mut cfg = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_dir.clone());
        cfg.impairments.mask_sectors = vec![
            MaskSector::parse("330:30:90").unwrap(),
            MaskSector::parse("30:330:90").unwrap(),
        ];
        let summary = run(&cfg, |_, _| {}).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&summary.manifest_path).unwrap())
                .unwrap();
        let imp = &manifest["impairments"];
        assert_eq!(imp["mask_sectors"].as_array().unwrap().len(), 2);
        assert_eq!(imp["mask_sectors"][0]["wrap_around"], true);
        assert_eq!(imp["mask_sectors"][1]["wrap_around"], false);
        let svs = imp["satellites"].as_array().unwrap();
        assert_eq!(svs.len(), 1);
        assert_eq!(svs[0]["total_ms"], 10);
        assert_eq!(svs[0]["masked_ms"], 10);
        assert_eq!(svs[0]["visible_fraction"], 0.0);
        assert_eq!(svs[0]["mean_gain_db"], serde_json::Value::Null);

        // Signal components are fully masked; only thermal noise remains.
        let pairs = iq_pairs(&summary.iq_path);
        let rms =
            (pairs.iter().map(|(i, q)| i * i + q * q).sum::<f64>() / pairs.len() as f64).sqrt();
        assert!(rms < 6000.0, "masked IQ must be noise only, rms {rms}");
        let _ = std::fs::remove_dir_all(&out_dir);
    }

    #[test]
    fn two_ray_multipath_adds_a_delayed_correlation_peak() {
        let (nav, setup) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 2_046_000.0;
        let duration = 0.002;
        let channels = build_channels(
            vec![setup],
            &nav,
            start,
            &path,
            duration,
            fs,
            18,
            AtmoConfig::default(),
        )
        .unwrap();
        let spm = 2046usize;
        let total = (duration * fs).round() as u64;
        let file_base = std::env::temp_dir().join("gnss_synth_m15_mp_base.bin");
        let file_iso = std::env::temp_dir().join("gnss_synth_m15_mp_iso.bin");
        let file_short = std::env::temp_dir().join("gnss_synth_m15_mp_short.bin");
        let base_stats =
            crate::synth::generate_iq(&file_base, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
        let base = iq_pairs(&file_base);
        let st = &channels[0].steps[0];

        // A 1.5-chip echo is outside the C/A autocorrelation main lobe, so the
        // delayed replica can be correlated in isolation.
        let mp_iso = MultipathConfig::parse("1.5:0:0").unwrap();
        let iso_stats = crate::synth::generate_iq_with_impairments(
            &file_iso,
            &channels,
            total,
            fs,
            7,
            3000.0,
            &[],
            false,
            &Impairments {
                multipath: Some(mp_iso),
                ..Impairments::default()
            },
            |_| {},
        )
        .unwrap();
        let echoed = iq_pairs(&file_iso);
        let echo_hyp_base = correlate_shift(
            &base,
            &channels[0],
            st,
            1.5,
            std::f64::consts::FRAC_PI_2,
            spm,
        );
        let echo_hyp_mp = correlate_shift(
            &echoed,
            &channels[0],
            st,
            1.5,
            std::f64::consts::FRAC_PI_2,
            spm,
        );
        assert!(
            echo_hyp_mp > 4.0 * echo_hyp_base,
            "delayed replica missing: echo {echo_hyp_mp} vs baseline {echo_hyp_base}"
        );
        // The echo is a full-amplitude delayed copy (0 dB attenuation).
        let expected_echo = channels[0].amplitude * spm as f64 * iso_stats.scale;
        assert!(
            echo_hyp_mp > 0.4 * expected_echo,
            "echo peak {echo_hyp_mp} vs expected {expected_echo}"
        );
        assert_ne!(base, echoed);

        // A 0.5-chip echo overlaps the direct correlation triangle and
        // measurably distorts the direct peak.
        let mp_short = MultipathConfig::parse("0.5:0:0").unwrap();
        let short_stats = crate::synth::generate_iq_with_impairments(
            &file_short,
            &channels,
            total,
            fs,
            7,
            3000.0,
            &[],
            false,
            &Impairments {
                multipath: Some(mp_short),
                ..Impairments::default()
            },
            |_| {},
        )
        .unwrap();
        let short = iq_pairs(&file_short);
        let direct_base = correlate_shift(&base, &channels[0], st, 0.0, 0.0, spm);
        let direct_mp = correlate_shift(&short, &channels[0], st, 0.0, 0.0, spm);
        assert!(
            (direct_mp - direct_base).abs() > 0.03 * direct_base,
            "direct peak not distorted: {direct_mp} vs {direct_base}"
        );
        let echo_hyp_short = correlate_shift(
            &short,
            &channels[0],
            st,
            0.5,
            std::f64::consts::FRAC_PI_2,
            spm,
        );
        let echo_hyp_short_base = correlate_shift(
            &base,
            &channels[0],
            st,
            0.5,
            std::f64::consts::FRAC_PI_2,
            spm,
        );
        assert!(echo_hyp_short > 1.5 * echo_hyp_short_base);

        // Early/late discriminator: the baseline triangle is symmetric while
        // the in-phase echo pulls the late correlator up, i.e. a measurable
        // code-phase (pseudorange) bias.
        let corr = |samples: &[(f64, f64)], shift: f64| {
            correlate_shift(samples, &channels[0], st, shift, 0.0, spm)
        };
        let base_asym = ((corr(&base, -0.5) - corr(&base, 0.5)) / direct_base).abs();
        let mp_asym = ((corr(&short, -0.5) - corr(&short, 0.5)) / direct_mp).abs();
        assert!(
            mp_asym > 3.0 * base_asym + 0.05,
            "no DLL bias: baseline asymmetry {base_asym:.3}, multipath {mp_asym:.3}"
        );

        let _ = std::fs::remove_file(&file_base);
        let _ = std::fs::remove_file(&file_iso);
        let _ = std::fs::remove_file(&file_short);
        let _ = (base_stats, short_stats);
    }

    #[test]
    fn cw_jammer_peak_jsr_window_and_agc() {
        let (nav, setup) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 1_023_000.0;
        let duration = 0.004;
        let channels = build_channels(
            vec![setup],
            &nav,
            start,
            &path,
            duration,
            fs,
            18,
            AtmoConfig::default(),
        )
        .unwrap();
        let total = (duration * fs).round() as u64;
        let spm = 1023usize;
        let offset_hz = 100_000.0;
        let jsr_db = 10.0;
        let imp = Impairments {
            jammers: vec![
                JammerSpec::parse(&format!("cw:{offset_hz}:{jsr_db}:0.001:0.003")).unwrap(),
            ],
            ..Impairments::default()
        };
        let file = std::env::temp_dir().join("gnss_synth_m15_cw.bin");
        let stats = crate::synth::generate_iq_with_impairments(
            &file,
            &channels,
            total,
            fs,
            7,
            3000.0,
            &[],
            false,
            &imp,
            |_| {},
        )
        .unwrap();
        assert_eq!(stats.clipped_samples, 0, "jammer must not clip int16");
        let samples = iq_pairs(&file);

        let amp_ms = |ms: usize| tone_amplitude(&samples, offset_hz, ms * spm, spm, fs);
        let outside = amp_ms(0).max(amp_ms(3));
        let inside = amp_ms(1).min(amp_ms(2));
        assert!(
            inside > 4.0 * outside,
            "window scoping failed: inside {inside} outside {outside}"
        );

        // Measured J/S in the float domain: the composite signal power times
        // the AGC scale^2 is the signal power in LSB.
        let signal_power: f64 = channels.iter().map(|c| c.amplitude * c.amplitude).sum();
        let measured_jsr = inside * inside / (signal_power * stats.scale * stats.scale);
        assert!(
            (measured_jsr / 10f64.powf(jsr_db / 10.0) - 1.0).abs() < 0.15,
            "measured J/S {measured_jsr:.3} vs expected {}",
            10f64.powf(jsr_db / 10.0)
        );
        let _ = std::fs::remove_file(&file);

        // A strong CW jammer still fits the AGC budget.
        let strong = Impairments {
            jammers: vec![JammerSpec::parse("cw:-200000:20:0:0.004").unwrap()],
            ..Impairments::default()
        };
        let file_strong = std::env::temp_dir().join("gnss_synth_m15_cw_strong.bin");
        let strong_stats = crate::synth::generate_iq_with_impairments(
            &file_strong,
            &channels,
            total,
            fs,
            7,
            3000.0,
            &[],
            false,
            &strong,
            |_| {},
        )
        .unwrap();
        assert_eq!(strong_stats.clipped_samples, 0);
        let _ = std::fs::remove_file(&file_strong);
    }

    #[test]
    fn band_jammer_is_deterministic_and_windowed() {
        let (nav, setup) = sample_setup();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let fs = 1_023_000.0;
        let duration = 0.004;
        let channels = build_channels(
            vec![setup],
            &nav,
            start,
            &path,
            duration,
            fs,
            18,
            AtmoConfig::default(),
        )
        .unwrap();
        let total = (duration * fs).round() as u64;
        let imp = Impairments {
            jammers: vec![JammerSpec::parse("band:50000:30:0.001:0.003").unwrap()],
            ..Impairments::default()
        };
        let file_a = std::env::temp_dir().join("gnss_synth_m15_band_a.bin");
        let file_b = std::env::temp_dir().join("gnss_synth_m15_band_b.bin");
        crate::synth::generate_iq_with_impairments(
            &file_a,
            &channels,
            total,
            fs,
            7,
            3000.0,
            &[],
            false,
            &imp,
            |_| {},
        )
        .unwrap();
        crate::synth::generate_iq_with_impairments(
            &file_b,
            &channels,
            total,
            fs,
            7,
            3000.0,
            &[],
            false,
            &imp,
            |_| {},
        )
        .unwrap();
        assert_eq!(
            std::fs::read(&file_a).unwrap(),
            std::fs::read(&file_b).unwrap()
        );
        let samples = iq_pairs(&file_a);
        let spm = 1023usize;
        let power = |ms: usize| {
            samples[ms * spm..(ms + 1) * spm]
                .iter()
                .map(|(i, q)| i * i + q * q)
                .sum::<f64>()
                / spm as f64
        };
        let outside = power(0).max(power(3));
        let inside = power(1).min(power(2));
        assert!(
            inside > 10.0 * outside,
            "band jammer window not honoured: inside {inside} outside {outside}"
        );
        let _ = std::fs::remove_file(&file_a);
        let _ = std::fs::remove_file(&file_b);
    }
}
