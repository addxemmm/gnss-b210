//! `gnss-sim` — clean-room GPS L1 C/A IQ16 generator.
//!
//! Produces `rf.iq` (interleaved little-endian int16 I/Q), `truth.csv`,
//! `rf.sigmf-meta` and `manifest.json` for replay through the B210.

use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use clap::{Parser, ValueEnum};
use gnss_core::atmo::{IonoModel, TropoModel};
use gnss_core::rinex::RinexNav;
use gnss_core::time::{format_utc, utc_str_to_gps};
use gnss_synth::trajectory::RxPath;
use gnss_synth::{
    ElevCn0Model, HorizonProfile, Impairments, JammerSpec, MaskSector, MultipathConfig,
    MultipathSelector, SimConfig, SpoofRamp,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
enum IonoChoice {
    #[default]
    Off,
    Klobuchar,
}

impl From<IonoChoice> for IonoModel {
    fn from(value: IonoChoice) -> Self {
        match value {
            IonoChoice::Off => IonoModel::Off,
            IonoChoice::Klobuchar => IonoModel::Klobuchar,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
enum TropoChoice {
    #[default]
    Off,
    Saastamoinen,
}

impl From<TropoChoice> for TropoModel {
    fn from(value: TropoChoice) -> Self {
        match value {
            TropoChoice::Off => TropoModel::Off,
            TropoChoice::Saastamoinen => TropoModel::Saastamoinen,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
enum ElevCn0Choice {
    #[default]
    Off,
    Hemisphere,
}

impl From<ElevCn0Choice> for ElevCn0Model {
    fn from(value: ElevCn0Choice) -> Self {
        match value {
            ElevCn0Choice::Off => ElevCn0Model::Off,
            ElevCn0Choice::Hemisphere => ElevCn0Model::Hemisphere,
        }
    }
}

#[derive(Parser, Debug)]
#[command(
    name = "gnss-sim",
    version,
    about = "GPS L1 C/A IQ16 + truth + SigMF generator (clean-room)",
    long_about = None
)]
struct Args {
    /// RINEX 2 GPS broadcast navigation file (brdc*.n)
    #[arg(long, value_name = "FILE")]
    rinex: PathBuf,

    /// Scenario start in UTC, e.g. 2022-01-01T00:00:00Z
    #[arg(long, value_name = "ISO8601")]
    start: String,

    /// Duration in seconds
    #[arg(long, default_value_t = 30.0)]
    duration: f64,

    /// Sample rate in Hz (must be a multiple of 1000)
    #[arg(long, default_value_t = 5_000_000.0)]
    fs: f64,

    /// RF centre frequency in Hz (defaults to the primary system's carrier:
    /// L1 = 1575.42 MHz, B1I = 1561.098 MHz)
    #[arg(long, value_name = "HZ")]
    freq: Option<f64>,

    /// Output directory
    #[arg(long, default_value = "out", value_name = "DIR")]
    out: PathBuf,

    /// Overwrite an existing <out>/rf.iq in place instead of truncating it
    #[arg(long)]
    reuse_out: bool,

    /// Static receiver latitude (deg, WGS84)
    #[arg(long, default_value_t = 31.2304, allow_hyphen_values = true)]
    lat: f64,

    /// Static receiver longitude (deg, WGS84)
    #[arg(long, default_value_t = 121.4737, allow_hyphen_values = true)]
    lon: f64,

    /// Static receiver altitude (m, WGS84 ellipsoid)
    #[arg(long, default_value_t = 10.0, allow_hyphen_values = true)]
    alt: f64,

    /// Optional trajectory CSV with columns t,lat,lon,alt at 10 Hz
    #[arg(long, value_name = "CSV")]
    trajectory: Option<PathBuf>,

    /// C/N0 for every simulated satellite (dB-Hz)
    #[arg(long, default_value_t = 45.0)]
    cn0: f64,

    /// Elevation mask (deg)
    #[arg(long, default_value_t = 5.0)]
    elev_mask: f64,

    /// Maximum number of satellites
    #[arg(long, default_value_t = 12)]
    max_sat: usize,

    /// Also transmit Galileo E1-B/E1-C
    #[arg(long)]
    galileo: bool,

    /// Also transmit Galileo E5b (I/NAV, 1207.14 MHz, 20.46 Msps)
    #[arg(long)]
    galileo_e5b: bool,

    /// Transmit Galileo E5a (F/NAV, E5a-I/E5a-Q, 1176.45 MHz, 20.46 Msps)
    #[arg(long)]
    galileo_e5a: bool,

    /// Transmit GPS L5 (I5 data + Q5 pilot, CNAV, 1176.45 MHz, 20.46 Msps)
    /// instead of L1 C/A
    #[arg(long)]
    gps_l5: bool,

    /// Transmit GPS L2C (CM data + CL pilot, CNAV, 1227.60 MHz, 2.046 Msps)
    /// instead of L1 C/A
    #[arg(long)]
    gps_l2c: bool,

    /// Transmit GPS L1C (L1C-D data + L1C-P pilot, CNAV-2, 1575.42 MHz)
    /// instead of L1 C/A
    #[arg(long)]
    gps_l1c: bool,

    /// Transmit GLONASS G1 C/A (FDMA, 1602 MHz centre, 10 Msps)
    #[arg(long)]
    glonass: bool,

    /// Transmit GLONASS G2 C/A (FDMA, 1246 MHz centre, 10 Msps)
    #[arg(long)]
    glonass_g2: bool,

    /// Transmit QZSS L1 C/A (GPS-compatible C/A code, QZSS ephemeris)
    #[arg(long)]
    qzss: bool,

    /// Include QZSS satellites whose RINEX L1 C/A health bit is set (bench diagnostics)
    #[arg(long)]
    qzss_ignore_health: bool,

    /// Diagnostic same-frequency option: combine GPS L1 C/A with --qzss on 1575.42 MHz
    #[arg(long)]
    with_gps: bool,

    /// Suppress GPS L1 C/A (Galileo-only or BeiDou-only scenario)
    #[arg(long)]
    no_gps: bool,

    /// Zero Galileo clock/BGD for diagnosis (broadcast and generated signal)
    #[arg(long)]
    gal_simple_clock: bool,

    /// Maximum number of Galileo satellites when --galileo is set
    #[arg(long, default_value_t = 8)]
    gal_max_sat: usize,

    /// Also transmit BeiDou B1I (D1, MEO/IGSO only)
    #[arg(long)]
    beidou: bool,

    /// Single-IQ wideband composite: B1I (-7.161 MHz) + GPS/GAL (+7.161 MHz)
    #[arg(long)]
    wideband_b1i_l1: bool,

    /// Use BeiDou B3I (1268.52 MHz) instead of B1I; requires --beidou
    #[arg(long)]
    beidou_b3i: bool,

    /// Transmit BeiDou B2I (D1/NH20, 1207.14 MHz, 4.092 Msps)
    #[arg(long)]
    beidou_b2i: bool,

    /// Transmit BeiDou B2a (B-CNAV2, 1176.45 MHz, 20.46 Msps)
    #[arg(long)]
    beidou_b2a: bool,

    /// Transmit BeiDou B1C (B-CNAV1, 1575.42 MHz, BOC(1,1)/QMBOC(6,1,4/33))
    #[arg(long)]
    beidou_b1c: bool,

    /// Transmit BeiDou B2b (B-CNAV3, 1207.14 MHz, 20.46 Msps)
    #[arg(long)]
    beidou_b2b: bool,

    /// Maximum number of BeiDou satellites when --beidou is set
    #[arg(long, default_value_t = 12)]
    bds_max_sat: usize,

    /// Shift the broadcast ephemerides to --start when the file does not cover it
    #[arg(long)]
    retime: bool,

    /// Optional UTC anchor timestamp for --retime (keeps retimed toe/toc fixed across chunks)
    #[arg(long, value_name = "ISO8601")]
    retime_to: Option<String>,

    /// Deterministic noise seed
    #[arg(long, default_value_t = 42)]
    seed: u64,

    /// AGC target RMS in int16 LSB (per I/Q component)
    #[arg(long, default_value_t = 3000.0)]
    agc_rms: f64,

    /// Digital back-off in dB before quantization (0..90); lowers the RF level
    /// for close-range receivers without external attenuators
    #[arg(long, default_value_t = 0.0)]
    tx_backoff_db: f64,

    /// Suppress progress and warnings
    #[arg(long)]
    quiet: bool,

    /// Ionospheric delay model (default off keeps the baseline signal)
    #[arg(long, value_enum, default_value = "off")]
    iono: IonoChoice,

    /// Tropospheric delay model (default off keeps the baseline signal)
    #[arg(long, value_enum, default_value = "off")]
    tropo: TropoChoice,

    /// Repeatable closed-open RF outage window `START_S:END_S` (noise continues)
    #[arg(long = "outage", value_name = "START_S:END_S")]
    outage: Vec<String>,

    /// Elevation-dependent C/N0 model (default off keeps the baseline signal)
    #[arg(long = "elev-cn0-model", value_enum, default_value = "off")]
    elev_cn0_model: ElevCn0Choice,

    /// Repeatable azimuth sector mask `AZ1:AZ2:MIN_ELEV_DEG` (supports wrap)
    #[arg(long = "mask-sector", value_name = "AZ1:AZ2:MIN_ELEV_DEG")]
    mask_sector: Vec<String>,

    /// Two-ray specular multipath `DELAY_CHIPS:ATTEN_DB:DOPP_HZ`
    #[arg(long, value_name = "DELAY_CHIPS:ATTEN_DB:DOPP_HZ")]
    multipath: Option<String>,

    /// Restrict two-ray multipath to selected SVs (`G02,G07,C12,E05`) or
    /// elevation (`elev<35`); requires --multipath
    #[arg(long = "multipath-sv", value_name = "SPEC")]
    multipath_sv: Option<String>,

    /// 360-degree piecewise-linear horizon skyline `AZ:EL,AZ:EL,...` or
    /// `@FILE` with one `az,el` / `az:el` pair per line
    #[arg(long = "horizon-profile", value_name = "SPEC")]
    horizon_profile: Option<String>,

    /// Smooth C² ENU position pull-in / spoofing ramp
    /// `HOLD_S:RAMP_S:DE_M:DN_M:DU_M`
    #[arg(
        long = "spoof-ramp",
        value_name = "HOLD_S:RAMP_S:DE_M:DN_M:DU_M",
        allow_hyphen_values = true
    )]
    spoof_ramp: Option<String>,

    /// Repeatable jammer `cw|band:OFFSET_HZ:JSR_DB:START_S:END_S`
    #[arg(long = "jammer", value_name = "cw|band:OFFSET_HZ:JSR_DB:START_S:END_S")]
    jammer: Vec<String>,
}

fn parse_outage_window(spec: &str) -> Result<gnss_synth::OutageWindow> {
    let Some((start_str, end_str)) = spec.split_once(':') else {
        bail!("invalid --outage '{spec}'; expected START_S:END_S");
    };
    let start_s: f64 = start_str
        .trim()
        .parse()
        .with_context(|| format!("invalid outage start in '{spec}'"))?;
    let end_s: f64 = end_str
        .trim()
        .parse()
        .with_context(|| format!("invalid outage end in '{spec}'"))?;
    if !(start_s.is_finite() && end_s.is_finite()) || start_s < 0.0 || end_s <= start_s {
        bail!("invalid --outage '{spec}': require 0 <= start < end");
    }
    Ok(gnss_synth::OutageWindow { start_s, end_s })
}

/// Parse every impairment option into the synthesizer configuration.
fn parse_impairments(args: &Args) -> Result<Impairments> {
    let mask_sectors = args
        .mask_sector
        .iter()
        .map(|spec| MaskSector::parse(spec))
        .collect::<Result<Vec<_>>>()?;
    let mut multipath = args
        .multipath
        .as_deref()
        .map(MultipathConfig::parse)
        .transpose()?;
    if let Some(spec) = args.multipath_sv.as_deref() {
        let Some(mp) = multipath.take() else {
            bail!("--multipath-sv '{spec}' requires --multipath");
        };
        let selector = MultipathSelector::parse(spec)?;
        multipath = Some(mp.with_selector(selector));
    }
    let horizon_profile = args
        .horizon_profile
        .as_deref()
        .map(HorizonProfile::parse)
        .transpose()?;
    let jammers = args
        .jammer
        .iter()
        .map(|spec| JammerSpec::parse(spec))
        .collect::<Result<Vec<_>>>()?;
    Ok(Impairments {
        elev_cn0_model: args.elev_cn0_model.into(),
        mask_sectors,
        horizon_profile,
        multipath,
        jammers,
    })
}

/// Reject unsupported multi-system combinations before any generation starts.
fn validate_selection(args: &Args) -> Result<()> {
    if args.beidou_b3i && !args.beidou {
        bail!("--beidou-b3i requires --beidou");
    }
    let active_signals: Vec<&str> = [
        (args.galileo, "--galileo"),
        (args.galileo_e5a, "--galileo-e5a"),
        (args.galileo_e5b, "--galileo-e5b"),
        (args.gps_l5, "--gps-l5"),
        (args.gps_l2c, "--gps-l2c"),
        (args.gps_l1c, "--gps-l1c"),
        (args.glonass, "--glonass"),
        (args.glonass_g2, "--glonass-g2"),
        (args.qzss, "--qzss"),
        (args.beidou, "--beidou"),
        (args.beidou_b2i, "--beidou-b2i"),
        (args.beidou_b2a, "--beidou-b2a"),
        (args.beidou_b1c, "--beidou-b1c"),
        (args.beidou_b2b, "--beidou-b2b"),
    ]
    .into_iter()
    .filter_map(|(enabled, name)| enabled.then_some(name))
    .collect();
    let only_l1_combo = active_signals.len() == 2 && args.galileo && args.qzss;
    let wideband_combo = args.wideband_b1i_l1 && args.beidou && args.galileo && args.with_gps;
    if args.wideband_b1i_l1 && !wideband_combo {
        bail!("--wideband-b1i-l1 requires --beidou --galileo --with-gps");
    }
    if active_signals.len() > 1 && !only_l1_combo && !wideband_combo {
        bail!(
            "{} cannot be combined with {}; simulate one signal at a time (or GPS L1 + Galileo E1 + QZSS L1 on 1575.42 MHz, or --wideband-b1i-l1)",
            active_signals[0],
            active_signals[1]
        );
    }
    if args.retime_to.is_some() && !args.retime {
        bail!("--retime-to requires --retime");
    }
    if args.with_gps && (!(args.qzss || args.galileo) || args.no_gps) {
        bail!("--with-gps requires --galileo or --qzss without --no-gps");
    }
    for spec in &args.outage {
        parse_outage_window(spec)?;
    }
    if let Some(spec) = args.spoof_ramp.as_deref() {
        SpoofRamp::parse(spec)?;
    }
    let impairments = parse_impairments(args)?;
    impairments.validate(args.fs)?;
    Ok(())
}

/// Carrier of the selected single-system signal.
fn primary_frequency(args: &Args) -> f64 {
    if args.glonass_g2 {
        gnss_core::glonass::GLONASS_L2_FREQ_HZ
    } else if args.glonass {
        gnss_core::glonass::GLONASS_L1_FREQ_HZ
    } else if args.gps_l5 {
        gnss_core::gps_l5_codes::L5_CARRIER
    } else if args.gps_l2c {
        gnss_core::gps_l2c_codes::L2C_CARRIER
    } else if args.gps_l1c {
        gnss_core::l1c_codes::L1C_CARRIER
    } else if args.qzss {
        gnss_core::rinex::F_L1
    } else if args.galileo_e5a {
        gnss_core::galileo::E5A_CARRIER
    } else if args.galileo_e5b {
        gnss_core::galileo::E5B_CARRIER
    } else if args.beidou_b2i {
        gnss_core::beidou::B2I_CARRIER
    } else if args.beidou_b2a {
        gnss_core::b2a_codes::B2A_CARRIER
    } else if args.beidou_b1c {
        gnss_core::b1c_codes::B1C_CARRIER
    } else if args.beidou_b2b {
        gnss_core::b2b_codes::B2B_CARRIER
    } else if args.beidou_b3i {
        gnss_core::beidou::B3I_CARRIER
    } else if args.beidou {
        gnss_core::beidou::B1I_CARRIER
    } else if args.galileo {
        gnss_core::galileo::E1_CARRIER
    } else {
        gnss_core::rinex::F_L1
    }
}

fn main() -> Result<()> {
    let args = Args::parse();

    if !args.rinex.is_file() {
        bail!(
            "RINEX navigation file not found: {} - pass --rinex <brdc*.n>",
            args.rinex.display()
        );
    }
    if !(0.0..=90.0).contains(&args.elev_mask) {
        bail!("--elev-mask must be in 0..=90 degrees");
    }
    if !(0.0..=100.0).contains(&args.cn0) {
        bail!("--cn0 must be in 0..=100 dB-Hz");
    }
    // One constellation at a time: the transmitter is tuned to a single carrier
    // and the receivers under test are configured per system.
    validate_selection(&args)?;
    let wideband = args.wideband_b1i_l1;
    let primary_freq = if wideband {
        gnss_synth::WIDEBAND_CENTRE_HZ
    } else {
        primary_frequency(&args)
    };
    let rf_freq = args.freq.unwrap_or(primary_freq);
    if wideband {
        if (rf_freq - gnss_synth::WIDEBAND_CENTRE_HZ).abs() > 1.0 {
            bail!(
                "--wideband-b1i-l1 requires --freq {:.0} Hz (got {rf_freq})",
                gnss_synth::WIDEBAND_CENTRE_HZ
            );
        }
        if args.fs < gnss_synth::WIDEBAND_MIN_FS {
            bail!(
                "--wideband-b1i-l1 requires --fs >= {:.0} Hz (got {})",
                gnss_synth::WIDEBAND_MIN_FS,
                args.fs
            );
        }
    } else {
        if args.beidou && (rf_freq - primary_freq).abs() > 1.0 {
            let label = if args.beidou_b3i { "B3I" } else { "B1I" };
            bail!(
                "--freq {rf_freq} Hz does not match the BeiDou {label} carrier {primary_freq} Hz"
            );
        }
        if args.beidou_b2i && (rf_freq - primary_freq).abs() > 1.0 {
            bail!("--freq {rf_freq} Hz does not match the BeiDou B2I carrier {primary_freq} Hz");
        }
        if args.beidou_b2a && (rf_freq - primary_freq).abs() > 1.0 {
            bail!("--freq {rf_freq} Hz does not match the BeiDou B2a carrier {primary_freq} Hz");
        }
        if args.beidou_b1c && (rf_freq - primary_freq).abs() > 1.0 {
            bail!("--freq {rf_freq} Hz does not match the BeiDou B1C carrier {primary_freq} Hz");
        }
        if args.beidou_b2b && (rf_freq - primary_freq).abs() > 1.0 {
            bail!("--freq {rf_freq} Hz does not match the BeiDou B2b carrier {primary_freq} Hz");
        }
        if args.galileo_e5b && (rf_freq - primary_freq).abs() > 1.0 {
            bail!("--freq {rf_freq} Hz does not match the Galileo E5b carrier {primary_freq} Hz");
        }
        if args.galileo_e5a && (rf_freq - primary_freq).abs() > 1.0 {
            bail!("--freq {rf_freq} Hz does not match the Galileo E5a carrier {primary_freq} Hz");
        }
        if args.gps_l5 && (rf_freq - primary_freq).abs() > 1.0 {
            bail!("--freq {rf_freq} Hz does not match the GPS L5 carrier {primary_freq} Hz");
        }
        if args.gps_l2c && (rf_freq - primary_freq).abs() > 1.0 {
            bail!("--freq {rf_freq} Hz does not match the GPS L2C carrier {primary_freq} Hz");
        }
        if args.gps_l1c && (rf_freq - primary_freq).abs() > 1.0 {
            bail!("--freq {rf_freq} Hz does not match the GPS L1C carrier {primary_freq} Hz");
        }
        if args.qzss && (rf_freq - primary_freq).abs() > 1.0 {
            bail!("--freq {rf_freq} Hz does not match the QZSS L1 carrier {primary_freq} Hz");
        }
        if args.glonass && (rf_freq - primary_freq).abs() > 1.0 {
            bail!(
                "--freq {rf_freq} Hz does not match the GLONASS FDMA centre {primary_freq} Hz \
             (the 14 channels are +/-0.5625 MHz apart; the IQ must be centred on 1602 MHz \
             so GNSS-SDR can apply its k*0.5625 MHz offsets)"
            );
        }
        if args.glonass_g2 && (rf_freq - primary_freq).abs() > 1.0 {
            bail!(
                "--freq {rf_freq} Hz does not match the GLONASS G2 FDMA centre {primary_freq} Hz \
             (the 14 channels are +/-0.4375 MHz apart; the IQ must be centred on 1246 MHz)"
            );
        }
    }

    let nav = RinexNav::parse_file(&args.rinex)
        .map_err(|e| anyhow::anyhow!(e))
        .with_context(|| format!("parsing {}", args.rinex.display()))?;
    if !args.quiet {
        for w in &nav.warnings {
            eprintln!("warning: {w}");
        }
    }
    let leap_seconds = nav.leap_seconds_or_default();
    let start = utc_str_to_gps(&args.start, leap_seconds)
        .map_err(|e| anyhow::anyhow!(e))
        .with_context(|| format!("invalid --start {}", args.start))?;
    let nav = if args.retime {
        // Each constellation must land on its own broadcast toe/toc grid.
        // A single shared target cannot satisfy GPS 16 s, Galileo 60 s and
        // BeiDou 8 s simultaneously (8k+14 is never a multiple of 16).
        let gps_lsb = if args.gps_l5 || args.gps_l2c || args.gps_l1c {
            300.0
        } else {
            16.0
        };
        let bds_lsb = if args.beidou_b2a || args.beidou_b1c || args.beidou_b2b {
            300.0
        } else {
            8.0
        };
        let retime_anchor = match &args.retime_to {
            Some(ts) => utc_str_to_gps(ts, leap_seconds)
                .map_err(|e| anyhow::anyhow!(e))
                .with_context(|| format!("invalid --retime-to {ts}"))?,
            None => start,
        };
        if !args.quiet {
            eprintln!(
                "note: retiming broadcast ephemerides per-system (GPS {gps_lsb:.0} s, GAL 60 s, BDS {bds_lsb:.0} s, GLO 900 s)"
            );
        }
        nav.retimed_per_system(retime_anchor, gps_lsb, bds_lsb)
    } else {
        nav
    };

    let this_year = {
        let (y, _, _, _, _, _) = gnss_core::time::utc_civil_from_gps(&start, leap_seconds);
        y
    };
    if !(1980..=2100).contains(&this_year) {
        bail!(
            "--start resolves outside the supported GPS date range: {}",
            args.start
        );
    }

    let rx = match &args.trajectory {
        Some(path) => {
            if !args.quiet {
                println!(
                    "note: using trajectory {} (static --lat/--lon/--alt are ignored)",
                    path.display()
                );
            }
            RxPath::from_csv(path)?
        }
        None => RxPath::static_lla(args.lat, args.lon, args.alt),
    };
    if rx.description() == "csv" && rx.last_time() + 1e-9 < args.duration {
        bail!(
            "trajectory ends at {:.3} s but --duration is {:.1} s",
            rx.last_time(),
            args.duration
        );
    }

    let outage_windows = args
        .outage
        .iter()
        .map(|s| parse_outage_window(s))
        .collect::<Result<Vec<_>>>()?;

    let cfg = SimConfig {
        nav,
        rinex_path: args.rinex.display().to_string(),
        start,
        start_utc: args.start.clone(),
        duration: args.duration,
        sample_rate: args.fs,
        rf_freq,
        out_dir: args.out.clone(),
        reuse_out: args.reuse_out,
        rx,
        cn0_dbhz: args.cn0,
        elevation_mask_deg: args.elev_mask,
        max_satellites: args.max_sat,
        galileo: args.galileo,
        galileo_e5a: args.galileo_e5a,
        galileo_e5b: args.galileo_e5b,
        gps_l5: args.gps_l5,
        gps_l2c: args.gps_l2c,
        gps_l1c: args.gps_l1c,
        glonass: args.glonass,
        glonass_g2: args.glonass_g2,
        qzss: args.qzss,
        qzss_ignore_health: args.qzss_ignore_health,
        with_gps: args.with_gps,
        no_gps: args.no_gps,
        gal_simple_clock: args.gal_simple_clock,
        galileo_max_satellites: args.gal_max_sat,
        beidou: args.beidou,
        wideband_b1i_l1: args.wideband_b1i_l1,
        beidou_b3i: args.beidou_b3i,
        beidou_b2i: args.beidou_b2i,
        beidou_b2a: args.beidou_b2a,
        beidou_b1c: args.beidou_b1c,
        beidou_b2b: args.beidou_b2b,
        beidou_max_satellites: args.bds_max_sat,
        seed: args.seed,
        agc_target_rms: args.agc_rms,
        digital_atten_db: args.tx_backoff_db,
        leap_seconds,
        iono_model: args.iono.into(),
        tropo_model: args.tropo.into(),
        outage_windows,
        impairments: parse_impairments(&args)?,
        spoof_ramp: args
            .spoof_ramp
            .as_deref()
            .map(SpoofRamp::parse)
            .transpose()?,
    };

    let mut last_bucket = -1i32;
    let summary = gnss_synth::run(&cfg, |stage, frac| {
        if args.quiet {
            return;
        }
        let pct = (frac * 100.0).clamp(0.0, 100.0);
        let bucket = (pct / 5.0) as i32;
        if bucket != last_bucket {
            last_bucket = bucket;
            eprintln!("[{:3.0}%] {}", pct, stage);
        }
    })?;

    let total_samples = (args.duration * args.fs).round() as u64;
    let primary = if args.beidou_b2b {
        "BeiDou B2b"
    } else if args.beidou_b2i {
        "BeiDou B2I"
    } else if args.beidou_b2a {
        "BeiDou B2a"
    } else if args.beidou_b1c {
        "BeiDou B1C"
    } else if args.beidou_b3i {
        "BeiDou B3I"
    } else if args.beidou {
        "BeiDou B1I"
    } else if args.glonass_g2 {
        "GLONASS G2 C/A"
    } else if args.glonass {
        "GLONASS L1 C/A"
    } else if args.gps_l5 {
        "GPS L5"
    } else if args.gps_l2c {
        "GPS L2C"
    } else if args.gps_l1c {
        "GPS L1C"
    } else if args.galileo && args.qzss && !args.no_gps {
        "GPS L1 + Galileo E1 + QZSS L1"
    } else if args.galileo && args.qzss {
        "Galileo E1 + QZSS L1"
    } else if args.galileo && (args.with_gps || !args.no_gps) {
        "GPS L1 + Galileo E1"
    } else if args.qzss && args.with_gps {
        "GPS+QZSS L1 C/A"
    } else if args.qzss {
        "QZSS L1 C/A"
    } else if args.galileo_e5a {
        "Galileo E5a"
    } else if args.galileo_e5b {
        "Galileo E5b"
    } else if args.galileo {
        "Galileo E1"
    } else {
        "GPS L1 C/A"
    };
    println!("gnss-sim {} - {}", env!("CARGO_PKG_VERSION"), primary);
    println!(
        "start   {}  (GPS week {}, TOW {:.3} s, leap {} s)",
        format_utc(&start, leap_seconds),
        start.week,
        start.tow,
        leap_seconds
    );
    println!(
        "signal  {:.3} Msps, {:.1} MHz, {} samples ({:.2} s)",
        args.fs / 1e6,
        rf_freq / 1e6,
        total_samples,
        args.duration
    );
    let (rx_lat, rx_lon, rx_alt) = cfg.rx.start_lla();
    let data_satellites: Vec<_> = summary.satellites.iter().filter(|s| !s.is_pilot).collect();
    println!(
        "rx      lat {rx_lat:.6} lon {rx_lon:.6} alt {rx_alt:.1} m, {} satellites",
        data_satellites.len()
    );
    println!();
    println!("PRN   az(deg)  el(deg)    range(m)  range-rate(m/s)  doppler(Hz)  C/N0   k");
    for s in data_satellites {
        let k = s
            .freq_channel
            .map_or_else(|| "-".to_string(), |k| k.to_string());
        println!(
            "{:>3}   {:7.2}  {:7.2}  {:10.1}  {:14.2}  {:11.1}  {:5.1}  {:>2}",
            s.prn, s.az, s.el, s.range, s.range_rate, s.doppler, s.cn0, k
        );
    }
    println!();
    println!(
        "outputs {} ({} bytes), {}, {}, {}",
        summary.iq_path.display(),
        summary.iq_bytes,
        summary.truth_path.display(),
        summary.sigmf_path.display(),
        summary.manifest_path.display()
    );
    println!(
        "truth   {} rows at 0.1 s, AGC scale {:.1}, max |sample| {}, clipped {}",
        summary.truth_rows, summary.scale, summary.max_abs, summary.clipped_samples
    );
    if summary.clipped_samples > 0 {
        let frac = summary.clipped_samples as f64 / summary.samples.max(1) as f64;
        if frac > 1e-4 {
            eprintln!(
                "warning: {:.3}% samples clipped; reduce --cn0 or --agc-rms",
                frac * 100.0
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gnss_synth::JammerKind;

    fn args(extra: &[&str]) -> Args {
        let mut argv = vec![
            "gnss-sim",
            "--rinex",
            "nav.rnx",
            "--start",
            "2026-11-25T20:05:00Z",
        ];
        argv.extend_from_slice(extra);
        Args::try_parse_from(argv).unwrap()
    }

    #[test]
    fn atmo_flags_default_to_off() {
        let a = args(&[]);
        assert_eq!(a.iono, IonoChoice::Off);
        assert_eq!(a.tropo, TropoChoice::Off);
        assert_eq!(IonoModel::from(a.iono), IonoModel::Off);
        assert_eq!(TropoModel::from(a.tropo), TropoModel::Off);
    }

    #[test]
    fn atmo_flags_accept_model_names() {
        let a = args(&["--iono", "klobuchar", "--tropo", "saastamoinen"]);
        assert_eq!(a.iono, IonoChoice::Klobuchar);
        assert_eq!(a.tropo, TropoChoice::Saastamoinen);
        assert_eq!(IonoModel::from(a.iono), IonoModel::Klobuchar);
        assert_eq!(TropoModel::from(a.tropo), TropoModel::Saastamoinen);
        assert!(Args::try_parse_from([
            "gnss-sim",
            "--rinex",
            "nav.rnx",
            "--start",
            "2026-11-25T20:05:00Z",
            "--iono",
            "bogus"
        ])
        .is_err());
    }

    #[test]
    fn gps_l5_option_selects_the_l5_carrier() {
        let a = args(&["--gps-l5"]);
        assert!(a.gps_l5);
        assert!((primary_frequency(&a) - gnss_core::gps_l5_codes::L5_CARRIER).abs() < 1e-6);
    }

    #[test]
    fn galileo_e5a_option_selects_the_e5a_carrier() {
        let a = args(&["--galileo-e5a"]);
        assert!(a.galileo_e5a);
        assert!((primary_frequency(&a) - gnss_core::galileo::E5A_CARRIER).abs() < 1e-6);
        assert!((primary_frequency(&a) - 1_176_450_000.0).abs() < 1e-6);
    }

    #[test]
    fn galileo_e5a_is_mutually_exclusive_with_other_systems() {
        for other in [
            ["--galileo"].as_slice(),
            ["--galileo-e5b"].as_slice(),
            ["--beidou"].as_slice(),
            ["--gps-l5"].as_slice(),
        ] {
            let mut argv = vec!["--galileo-e5a"];
            argv.extend_from_slice(other);
            let a = args(&argv);
            assert!(
                validate_selection(&a).is_err(),
                "{argv:?} should be rejected"
            );
        }
    }

    #[test]
    fn gps_l5_is_mutually_exclusive_with_other_systems() {
        for other in [
            ["--galileo"].as_slice(),
            ["--galileo-e5a"].as_slice(),
            ["--galileo-e5b"].as_slice(),
            ["--beidou"].as_slice(),
        ] {
            let mut argv = vec!["--gps-l5"];
            argv.extend_from_slice(other);
            let a = args(&argv);
            assert!(
                validate_selection(&a).is_err(),
                "{argv:?} should be rejected"
            );
        }
    }

    #[test]
    fn gps_l2c_option_selects_the_l2c_carrier() {
        let a = args(&["--gps-l2c"]);
        assert!(a.gps_l2c);
        assert!((primary_frequency(&a) - gnss_core::gps_l2c_codes::L2C_CARRIER).abs() < 1e-6);
        assert!((primary_frequency(&a) - 1_227_600_000.0).abs() < 1e-6);
    }

    #[test]
    fn gps_l2c_is_mutually_exclusive_with_other_systems() {
        for other in [
            ["--gps-l5"].as_slice(),
            ["--galileo"].as_slice(),
            ["--galileo-e5a"].as_slice(),
            ["--galileo-e5b"].as_slice(),
            ["--beidou"].as_slice(),
        ] {
            let mut argv = vec!["--gps-l2c"];
            argv.extend_from_slice(other);
            let a = args(&argv);
            assert!(
                validate_selection(&a).is_err(),
                "{argv:?} should be rejected"
            );
        }
    }

    #[test]
    fn gps_l1c_option_selects_the_l1c_carrier() {
        let a = args(&["--gps-l1c"]);
        assert!(a.gps_l1c);
        assert!((primary_frequency(&a) - gnss_core::l1c_codes::L1C_CARRIER).abs() < 1e-6);
        assert!((primary_frequency(&a) - 1_575_420_000.0).abs() < 1e-6);
    }

    #[test]
    fn gps_l1c_is_mutually_exclusive_with_other_systems() {
        for other in [
            ["--gps-l5"].as_slice(),
            ["--gps-l2c"].as_slice(),
            ["--galileo"].as_slice(),
            ["--galileo-e5a"].as_slice(),
            ["--galileo-e5b"].as_slice(),
            ["--beidou"].as_slice(),
        ] {
            let mut argv = vec!["--gps-l1c"];
            argv.extend_from_slice(other);
            let a = args(&argv);
            assert!(
                validate_selection(&a).is_err(),
                "{argv:?} should be rejected"
            );
        }
    }

    #[test]
    fn beidou_b3i_still_requires_beidou() {
        let a = args(&["--beidou-b3i"]);
        assert!(validate_selection(&a).is_err());
    }

    #[test]
    fn beidou_b2a_option_selects_the_b2a_carrier() {
        let a = args(&["--beidou-b2a"]);
        assert!(a.beidou_b2a);
        assert!((primary_frequency(&a) - 1_176_450_000.0).abs() < 1e-6);
    }

    #[test]
    fn beidou_b2a_is_mutually_exclusive_with_other_systems() {
        for other in [
            ["--beidou"].as_slice(),
            ["--beidou-b3i"].as_slice(),
            ["--galileo"].as_slice(),
            ["--galileo-e5a"].as_slice(),
            ["--galileo-e5b"].as_slice(),
            ["--gps-l5"].as_slice(),
            ["--gps-l2c"].as_slice(),
        ] {
            let mut argv = vec!["--beidou-b2a"];
            argv.extend_from_slice(other);
            let a = args(&argv);
            assert!(
                validate_selection(&a).is_err(),
                "{argv:?} should be rejected"
            );
        }
    }

    #[test]
    fn beidou_b1c_option_selects_the_b1c_carrier() {
        let a = args(&["--beidou-b1c"]);
        assert!(a.beidou_b1c);
        assert!((primary_frequency(&a) - 1_575_420_000.0).abs() < 1e-6);
        assert!((primary_frequency(&a) - gnss_core::b1c_codes::B1C_CARRIER).abs() < 1e-6);
    }

    #[test]
    fn beidou_b1c_is_mutually_exclusive_with_other_systems() {
        for other in [
            ["--beidou"].as_slice(),
            ["--beidou-b3i"].as_slice(),
            ["--beidou-b2a"].as_slice(),
            ["--beidou-b2b"].as_slice(),
            ["--galileo"].as_slice(),
            ["--galileo-e5a"].as_slice(),
            ["--galileo-e5b"].as_slice(),
            ["--gps-l5"].as_slice(),
            ["--gps-l2c"].as_slice(),
            ["--gps-l1c"].as_slice(),
            ["--glonass"].as_slice(),
        ] {
            let mut argv = vec!["--beidou-b1c"];
            argv.extend_from_slice(other);
            let a = args(&argv);
            assert!(
                validate_selection(&a).is_err(),
                "{argv:?} should be rejected"
            );
        }
    }

    #[test]
    fn beidou_b2b_option_selects_the_b2b_carrier() {
        let a = args(&["--beidou-b2b"]);
        assert!(a.beidou_b2b);
        assert!((primary_frequency(&a) - 1_207_140_000.0).abs() < 1e-6);
        assert!((primary_frequency(&a) - gnss_core::b2b_codes::B2B_CARRIER).abs() < 1e-6);
    }

    #[test]
    fn beidou_b2b_is_mutually_exclusive_with_other_systems() {
        for other in [
            ["--beidou"].as_slice(),
            ["--beidou-b2a"].as_slice(),
            ["--beidou-b1c"].as_slice(),
            ["--beidou-b3i"].as_slice(),
            ["--galileo"].as_slice(),
            ["--galileo-e5a"].as_slice(),
            ["--galileo-e5b"].as_slice(),
            ["--gps-l5"].as_slice(),
            ["--gps-l2c"].as_slice(),
            ["--gps-l1c"].as_slice(),
            ["--glonass"].as_slice(),
        ] {
            let mut argv = vec!["--beidou-b2b"];
            argv.extend_from_slice(other);
            let a = args(&argv);
            assert!(
                validate_selection(&a).is_err(),
                "{argv:?} should be rejected"
            );
        }
    }

    #[test]
    fn glonass_option_selects_the_fdma_centre() {
        let a = args(&["--glonass"]);
        assert!(a.glonass);
        assert!((primary_frequency(&a) - 1_602_000_000.0).abs() < 1e-6);
        assert!((primary_frequency(&a) - gnss_core::glonass::GLONASS_L1_FREQ_HZ).abs() < 1e-6);
    }

    #[test]
    fn glonass_is_mutually_exclusive_with_other_systems() {
        for other in [
            ["--galileo"].as_slice(),
            ["--galileo-e5a"].as_slice(),
            ["--galileo-e5b"].as_slice(),
            ["--gps-l5"].as_slice(),
            ["--gps-l2c"].as_slice(),
            ["--beidou"].as_slice(),
        ] {
            let mut argv = vec!["--glonass"];
            argv.extend_from_slice(other);
            let a = args(&argv);
            assert!(
                validate_selection(&a).is_err(),
                "{argv:?} should be rejected"
            );
        }
    }

    #[test]
    fn qzss_with_gps_is_accepted_on_l1() {
        let a = args(&["--qzss", "--with-gps"]);
        assert!(validate_selection(&a).is_ok());
        assert!((primary_frequency(&a) - gnss_core::rinex::F_L1).abs() < 1e-6);
    }

    #[test]
    fn with_gps_and_retime_to_guards_work() {
        assert!(validate_selection(&args(&["--with-gps"])).is_err());
        assert!(validate_selection(&args(&["--qzss", "--with-gps", "--no-gps"])).is_err());
        assert!(validate_selection(&args(&["--gps-l5", "--with-gps"])).is_err());
        assert!(validate_selection(&args(&["--retime-to", "2026-11-25T20:00:00Z"])).is_err());
        assert!(
            validate_selection(&args(&["--retime", "--retime-to", "2026-11-25T20:00:00Z"])).is_ok()
        );
    }

    #[test]
    fn glonass_g2_option_selects_the_g2_fdma_centre() {
        let a = args(&["--glonass-g2"]);
        assert!(a.glonass_g2);
        assert!((primary_frequency(&a) - 1_246_000_000.0).abs() < 1e-6);
        assert!((primary_frequency(&a) - gnss_core::glonass::GLONASS_L2_FREQ_HZ).abs() < 1e-6);
        assert!(validate_selection(&a).is_ok());
    }

    #[test]
    fn glonass_g2_is_mutually_exclusive_with_other_systems() {
        for other in [
            ["--glonass"].as_slice(),
            ["--galileo"].as_slice(),
            ["--galileo-e5a"].as_slice(),
            ["--galileo-e5b"].as_slice(),
            ["--gps-l5"].as_slice(),
            ["--gps-l2c"].as_slice(),
            ["--gps-l1c"].as_slice(),
            ["--beidou"].as_slice(),
            ["--beidou-b2i"].as_slice(),
            ["--beidou-b2a"].as_slice(),
            ["--beidou-b1c"].as_slice(),
            ["--beidou-b2b"].as_slice(),
            ["--qzss"].as_slice(),
        ] {
            let mut argv = vec!["--glonass-g2"];
            argv.extend_from_slice(other);
            let a = args(&argv);
            assert!(
                validate_selection(&a).is_err(),
                "{argv:?} should be rejected"
            );
        }
    }

    #[test]
    fn beidou_b2i_option_selects_the_b2i_carrier() {
        let a = args(&["--beidou-b2i"]);
        assert!(a.beidou_b2i);
        assert!((primary_frequency(&a) - 1_207_140_000.0).abs() < 1e-6);
        assert!((primary_frequency(&a) - gnss_core::beidou::B2I_CARRIER).abs() < 1e-6);
        assert!(validate_selection(&a).is_ok());
    }

    #[test]
    fn beidou_b2i_is_mutually_exclusive_with_other_systems() {
        for other in [
            ["--beidou"].as_slice(),
            ["--beidou-b2a"].as_slice(),
            ["--beidou-b1c"].as_slice(),
            ["--beidou-b2b"].as_slice(),
            ["--galileo"].as_slice(),
            ["--galileo-e5a"].as_slice(),
            ["--galileo-e5b"].as_slice(),
            ["--gps-l5"].as_slice(),
            ["--gps-l2c"].as_slice(),
            ["--gps-l1c"].as_slice(),
            ["--glonass"].as_slice(),
            ["--glonass-g2"].as_slice(),
            ["--qzss"].as_slice(),
        ] {
            let mut argv = vec!["--beidou-b2i"];
            argv.extend_from_slice(other);
            let a = args(&argv);
            assert!(
                validate_selection(&a).is_err(),
                "{argv:?} should be rejected"
            );
        }
    }

    #[test]
    fn multi_l1_composite_and_outage_options_validate() {
        let dual = args(&["--galileo", "--with-gps"]);
        assert!(validate_selection(&dual).is_ok());
        assert!((primary_frequency(&dual) - gnss_core::rinex::F_L1).abs() < 1e-6);

        let tri = args(&["--galileo", "--qzss", "--with-gps"]);
        assert!(validate_selection(&tri).is_ok());
        assert!((primary_frequency(&tri) - gnss_core::rinex::F_L1).abs() < 1e-6);

        assert!(validate_selection(&args(&["--outage", "90:105"])).is_ok());
        assert!(validate_selection(&args(&["--outage", "90:90"])).is_err());
        assert!(parse_outage_window("-1:5").is_err());
        assert!(validate_selection(&args(&["--outage", "bad"])).is_err());
    }

    #[test]
    fn impairment_options_parse_and_validate() {
        // Defaults keep the baseline path.
        let default_imp = parse_impairments(&args(&[])).unwrap();
        assert!(default_imp.is_off());
        assert_eq!(default_imp.elev_cn0_model, ElevCn0Model::Off);

        let a = args(&["--elev-cn0-model", "hemisphere"]);
        assert_eq!(a.elev_cn0_model, ElevCn0Choice::Hemisphere);
        assert!(validate_selection(&a).is_ok());
        assert_eq!(
            parse_impairments(&a).unwrap().elev_cn0_model,
            ElevCn0Model::Hemisphere
        );

        let a = args(&["--mask-sector", "330:30:40", "--mask-sector", "0:90:10"]);
        assert!(validate_selection(&a).is_ok());
        let imp = parse_impairments(&a).unwrap();
        assert_eq!(imp.mask_sectors.len(), 2);
        assert!(imp.mask_sectors[0].contains_az(350.0));
        assert!(imp.mask_sectors[0].contains_az(10.0));

        let a = args(&["--multipath", "1.5:6:0.5"]);
        assert!(validate_selection(&a).is_ok());
        let mp = parse_impairments(&a).unwrap().multipath.unwrap();
        assert_eq!(mp.delay_chips, 1.5);
        assert_eq!(mp.atten_db, 6.0);
        assert_eq!(mp.dopp_hz, 0.5);

        let a = args(&[
            "--jammer",
            "cw:100000:20:2:6",
            "--jammer",
            "band:-50000:10:0:1",
        ]);
        assert!(validate_selection(&a).is_ok());
        let imp = parse_impairments(&a).unwrap();
        assert_eq!(imp.jammers.len(), 2);
        assert_eq!(imp.jammers[0].kind, JammerKind::Cw);
        assert_eq!(imp.jammers[1].kind, JammerKind::Band);
        assert!(imp.jammers[0].active_at(3.0));
        assert!(!imp.jammers[0].active_at(6.0));

        // Invalid values are rejected before generation starts.
        assert!(validate_selection(&args(&["--mask-sector", "0:10"])).is_err());
        assert!(validate_selection(&args(&["--mask-sector", "0:361:5"])).is_err());
        assert!(validate_selection(&args(&["--mask-sector", "0:10:91"])).is_err());
        assert!(validate_selection(&args(&["--multipath", "0:6:0"])).is_err());
        assert!(validate_selection(&args(&["--multipath", "1:-6:0"])).is_err());
        assert!(validate_selection(&args(&["--jammer", "cw:0:10:5:5"])).is_err());
        assert!(validate_selection(&args(&["--jammer", "bogus:0:10:0:5"])).is_err());
        // 3 MHz is outside the default 5 Msps Nyquist band.
        assert!(validate_selection(&args(&["--jammer", "cw:3000000:10:0:5"])).is_err());
        assert!(Args::try_parse_from([
            "gnss-sim",
            "--rinex",
            "nav.rnx",
            "--start",
            "2026-11-25T20:05:00Z",
            "--elev-cn0-model",
            "bogus"
        ])
        .is_err());
    }

    #[test]
    fn advanced_impairment_options_parse_and_validate() {
        // --multipath-sv extends --multipath and requires it.
        assert!(validate_selection(&args(&["--multipath-sv", "G02"])).is_err());
        let a = args(&[
            "--multipath",
            "1.5:6:0.5",
            "--multipath-sv",
            "G02,G07,C12,E05",
            "--horizon-profile",
            "300:30,60:10,180:20",
            "--spoof-ramp",
            "30:30:100:0:0",
        ]);
        assert!(validate_selection(&a).is_ok());
        let imp = parse_impairments(&a).unwrap();
        let mp = imp.multipath.as_ref().unwrap();
        assert_eq!(mp.selector.kind(), "sv_list");
        assert_eq!(mp.selector.spec_string(), "G02,G07,C12,E05");
        let hp = imp.horizon_profile.as_ref().unwrap();
        assert!((hp.elevation_at(0.0) - 20.0).abs() < 1e-12);
        assert!(imp.needs_epoch_gains());
        let ramp = SpoofRamp::parse(a.spoof_ramp.as_deref().unwrap()).unwrap();
        assert_eq!(ramp.hold_s, 30.0);
        assert_eq!(ramp.ramp_s, 30.0);
        assert_eq!(ramp.de_m, 100.0);

        let elev = args(&["--multipath", "1.5:6:0.5", "--multipath-sv", "elev<35"]);
        assert!(validate_selection(&elev).is_ok());
        assert_eq!(
            parse_impairments(&elev)
                .unwrap()
                .multipath
                .unwrap()
                .selector,
            MultipathSelector::ElevBelow(35.0)
        );

        // Defaults remain off.
        let default_a = args(&[]);
        assert!(default_a.multipath_sv.is_none());
        assert!(default_a.horizon_profile.is_none());
        assert!(default_a.spoof_ramp.is_none());
        assert!(parse_impairments(&default_a).unwrap().is_off());

        for bad in [
            vec!["--multipath", "1.5:6:0.5", "--multipath-sv", "X02"],
            vec!["--multipath", "1.5:6:0.5", "--multipath-sv", "elev<91"],
            vec!["--horizon-profile", "0:10,361:20"],
            vec!["--horizon-profile", "0:91"],
            vec!["--horizon-profile", "360:10,0:20"],
            vec!["--spoof-ramp", "0:0:100:0:0"],
            vec!["--spoof-ramp", "-1:10:100:0:0"],
            vec!["--spoof-ramp", "0:10:NaN:0:0"],
            vec!["--spoof-ramp", "0:10:100:0"],
        ] {
            let a = args(&bad);
            assert!(
                validate_selection(&a).is_err(),
                "{bad:?} should be rejected"
            );
        }
    }
}
