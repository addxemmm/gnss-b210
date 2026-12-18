//! Scenario configuration, summary types and wideband constants.

use std::path::PathBuf;

use gnss_core::atmo::{IonoModel, TropoModel};
use gnss_core::rinex::RinexNav;
use gnss_core::time::GpsTime;

use crate::impairments::Impairments;
use crate::synth::OutageWindow;
use crate::trajectory::{RxPath, SpoofRamp};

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
    /// Optional C² ENU spoofing/pull-in ramp (off by default).
    pub spoof_ramp: Option<SpoofRamp>,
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
