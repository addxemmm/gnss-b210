//! Signal planning: satellite selection and per-millisecond phase/code state.
//!
//! The carrier and code are advanced by two-point interpolation between
//! consecutive 1 ms epochs.  These epochs are derived from the light-time
//! solution, so code phase, Doppler and data bits are all consistent with the
//! broadcast ephemeris.

use anyhow::{bail, Result};
use gnss_core::atmo::{atmo_delays_s, AtmoConfig, IonoModel};
use gnss_core::b1c_codes::{b1c_code, b1c_pilot_secondary, B1C_CARRIER, B1C_CHIPS, B1C_CHIP_RATE};
use gnss_core::b2a_codes::{b2a_code, b2a_pilot_secondary, B2A_CARRIER, B2A_CHIPS, B2A_CHIP_RATE};
use gnss_core::b2b_codes::{b2b_code, is_b2b_prn, B2B_CARRIER, B2B_CHIPS, B2B_CHIP_RATE};
use gnss_core::bcnav1::Bcnav1Message;
use gnss_core::bcnav2::Bcnav2Message;
use gnss_core::bcnav3::{Bcnav3Message, BdtUtc};
use gnss_core::beidou::{
    is_geo_sv, BeidouEph, D1Almanac, D1Message, B1I_CARRIER, B1I_CHIPS, B1I_CHIP_RATE, B2I_CARRIER,
    B3I_CARRIER, BDT_SECOND_OFFSET,
};
use gnss_core::beidou_codes::{b1i_code, b3i_code, B3I_CHIPS, B3I_CHIP_RATE};
use gnss_core::ca::{ca_code, ca_code_qzss, CA_CHIPS, CA_CHIP_RATE};
use gnss_core::cnav::{CnavMessage, CNAV_L2C_TIMING};
use gnss_core::cnav2::Cnav2Message;
use gnss_core::fnav::FnavMessage;
use gnss_core::galileo::{
    GalileoAlmanac, GalileoEph, GalileoUtc, InavMessage, E1_CHIPS, E1_CHIP_RATE, E5A_CARRIER,
    E5A_CHIPS, E5A_CHIP_RATE, E5B_CARRIER, E5B_CHIPS, E5B_CHIP_RATE,
};
use gnss_core::galileo_codes::{
    e1_code, e1c_secondary, e5a_code, e5a_pilot_secondary, e5b_code, e5b_pilot_secondary,
};
use gnss_core::glonass::{
    glonass_carrier_hz, glonass_l2_carrier_hz, solve_glonass_geometry, GlonassEph,
    GLONASS_L1_FREQ_HZ, GLONASS_L2_FREQ_HZ,
};
use gnss_core::glonass_codes::{glonass_code, GLONASS_CHIPS, GLONASS_CHIP_RATE};
use gnss_core::gnav::GlonassNav;
use gnss_core::gps_l2c_codes::{
    l2c_composite_code, L2C_CARRIER, L2C_CHIP_RATE, L2C_CM_SLOT_PARITY, L2C_COMPOSITE_SLOTS,
};
use gnss_core::gps_l5_codes::{l5_code, L5Q_NH20, L5_CARRIER, L5_CHIPS, L5_CHIP_RATE};
use gnss_core::l1c_codes::{l1c_code, l1c_pilot_secondary, L1C_CARRIER, L1C_CHIPS, L1C_CHIP_RATE};
use gnss_core::lnav::{Almanac, NavMessage};
use gnss_core::orbit::{doppler_from_delay_rate_at, solve_geometry, Geometry};
use gnss_core::rinex::{Ephemeris, RinexNav, UtcParams};
use gnss_core::time::GpsTime;

use crate::trajectory::RxPath;

/// Satellite system that owns a channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GnssSystem {
    Gps,
    Qzss,
    Galileo,
    Beidou,
    Glonass,
}

impl GnssSystem {
    pub fn as_str(self) -> &'static str {
        match self {
            GnssSystem::Gps => "GPS",
            GnssSystem::Qzss => "QZSS",
            GnssSystem::Galileo => "Galileo",
            GnssSystem::Beidou => "BeiDou",
            GnssSystem::Glonass => "GLONASS",
        }
    }
}

/// Navigation-data source for a channel.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
pub enum NavSource {
    Gps(NavMessage),
    /// Galileo E1-B: one I/NAV symbol per 4 ms code period.
    GalileoData(InavMessage),
    /// Galileo E5a-I: one F/NAV symbol per 20 ms, multiplied by the 20-chip
    /// data secondary code.
    GalileoFnavData(FnavMessage),
    /// Pilot secondary code applied once per `chip_ms` milliseconds
    /// (Galileo E1-C/E5a-Q/E5b-Q, BeiDou B2a-P).
    GalileoPilotSecondary {
        code: Vec<i8>,
        chip_ms: f64,
    },
    /// GPS L5 I5 data: CNAV symbols at 100 sps with the I5 NH10 overlay.
    GpsL5Data(CnavMessage),
    /// GPS L2C CM data: CNAV symbols at 50 sps, applied to CM chip slots only.
    GpsL2cData(CnavMessage),
    /// GPS L1C data: CNAV-2 symbols at 100 sps (one per 10 ms code period).
    GpsL1cData(Cnav2Message),
    /// BeiDou B1C data: B-CNAV1 symbols at 100 sps (one per 10 ms code period).
    B1cData(Bcnav1Message),
    /// BeiDou B1I/B3I D1: navigation bits XORed with the 20-bit NH code.
    BeidouData(D1Message),
    /// BeiDou B2a data: B-CNAV2 symbols at 200 sps with the fixed 5-chip
    /// `00010` data secondary code.
    B2aData(Bcnav2Message),
    /// BeiDou B2b data: B-CNAV3 symbols at 1000 sps (one per 1 ms code period).
    B2bData(Bcnav3Message),
    /// GLONASS G1 C/A: 100 sym/s GNAV strings (meander + relative coding).
    GlonassData(GlonassNav),
}

/// CBOC sub-carrier selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subcarrier {
    /// Plain BPSK (GPS L1 C/A).
    None,
    /// Galileo E1 at narrow sample rates: BOC(1,1) only.
    Boc11,
    /// Galileo E1-B: alpha*sc(1.023 MHz) + beta*sc(6.138 MHz).
    CbocB,
    /// Galileo E1-C: alpha*sc(1.023 MHz) - beta*sc(6.138 MHz).
    CbocC,
    /// GPS L1C pilot: TMBOC(6,1,4/33).  BOC(6,1) is used on chips 0, 4, 6 and
    /// 29 of every 33-chip block; the remaining chips use BOC(1,1).
    Tmboc,
    /// BeiDou B1C pilot: QMBOC(6,1,4/33).  A complex, unit-power sub-carrier
    /// `sqrt(29/33)*sc(1.023 MHz) + j*sqrt(4/33)*sc(6.138 MHz)`; the BOC(6,1)
    /// part sits in phase quadrature with the BOC(1,1) part, as in the ICD.
    Qmboc,
}

/// One selected satellite before planning.
#[derive(Clone, Debug)]
pub struct ChannelSetup {
    pub prn: u8,
    pub eph: Ephemeris,
    pub az: f64,
    pub el: f64,
    pub range: f64,
    pub range_rate: f64,
    pub doppler: f64,
    pub cn0_dbhz: f64,
}

/// Per-millisecond signal state for one satellite component.
#[derive(Clone, Copy, Debug)]
pub struct MsStep {
    /// Code phase at the start of the millisecond (chips, modulo code length).
    pub code0: f64,
    /// Code phase advance over the millisecond (chips, ~code length).
    pub code_span: f64,
    /// Carrier phase at the start of the millisecond (rad, 0..2pi).
    pub phase0: f64,
    /// Carrier phase advance over the millisecond (rad; includes the integer
    /// part so the NCO keeps the true Doppler).
    pub dphase: f64,
    /// Data/secondary-code polarity: +1 for logical 0, -1 for logical 1.
    pub bit_sign: f64,
    /// Per-millisecond amplitude scale from the optional elevation/mask
    /// impairments.  Exactly `1.0` when no impairment is configured, so the
    /// baseline samples are unaffected.
    pub amp_scale: f32,
}

/// A fully planned satellite component.
#[derive(Clone, Debug)]
pub struct Channel {
    pub setup: ChannelSetup,
    pub system: GnssSystem,
    /// Human-readable component name ("L1 C/A", "E1-B", "E1-C").
    pub signal: &'static str,
    pub gal_eph: Option<GalileoEph>,
    pub nav: NavSource,
    pub code: Vec<i8>,
    pub code_len: usize,
    pub chip_rate: f64,
    /// RF carrier frequency of this component (Hz).
    pub carrier_hz: f64,
    /// Carrier phase offset for quadrature components (rad).
    pub carrier_phase_offset: f64,
    /// Optional ionospheric/tropospheric delay configuration.
    pub atmo: AtmoConfig,
    /// True for pilot components (excluded from truth rows).
    pub is_pilot: bool,
    /// Complex-baseband offset of this component relative to the nominal
    /// capture centre (Hz).  GLONASS FDMA uses this for the `k * 562.5 kHz`
    /// channel offset; all other signals leave it at zero.
    pub baseband_offset_hz: f64,
    /// GLONASS ephemeris when this channel is a G1 C/A component.
    pub glonass_eph: Option<GlonassEph>,
    /// When set, the navigation-data sign is applied only to code chips whose
    /// index has this parity.  L2C uses `Some(0)`: data rides on the even CM
    /// slots, the odd CL slots stay data-free.
    pub data_chip_parity: Option<u8>,
    pub subcarrier: Subcarrier,
    /// Relative amplitude (noise sigma is 1.0 in the float domain).
    pub amplitude: f64,
    pub steps: Vec<MsStep>,
}

/// Select visible, healthy GPS satellites at the scenario start.
pub fn select_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
) -> Result<Vec<ChannelSetup>> {
    if max_satellites == 0 || max_satellites > 32 {
        bail!("--max-sat must be in 1..=32");
    }
    let (lat, lon, alt) = path.lla_at(0.0);
    let rx = gnss_core::coords::lla_to_ecef(lat, lon, alt);
    let mut candidates = Vec::new();
    let mut best_el = f64::NEG_INFINITY;

    for prn in 1..=32u8 {
        let Some(eph) = nav.best_for_prn(prn, &start) else {
            continue;
        };
        let g = solve_geometry(eph, rx, start.absolute(), (lat, lon));
        best_el = best_el.max(g.el);
        if g.el < elevation_mask_deg {
            continue;
        }
        candidates.push(ChannelSetup {
            prn,
            eph: eph.clone(),
            az: g.az,
            el: g.el,
            range: g.range,
            range_rate: g.range_rate,
            doppler: doppler_from_delay_rate_at(gnss_core::rinex::F_L1, g.delay_rate),
            cn0_dbhz,
        });
    }

    if candidates.is_empty() {
        bail!(
            "no healthy GPS satellites above {:.1} deg elevation at the start time (max elevation {:.1} deg)",
            elevation_mask_deg,
            if best_el.is_finite() { best_el } else { 0.0 }
        );
    }
    candidates.sort_by(|a, b| b.el.partial_cmp(&a.el).unwrap_or(std::cmp::Ordering::Equal));
    candidates.truncate(max_satellites);
    Ok(candidates)
}

/// Select visible, healthy QZSS L1 C/A satellites at the scenario start.
///
/// QZSS PRN 193..202 reuse the GPS C/A codes 1..10.  The navigation message
/// keeps PRN 1..10 in its 6-bit field (as specified for QZSS); the reported
/// truth PRN uses the 193..202 range so it matches receiver output.
pub fn select_qzss(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    ignore_health: bool,
) -> Result<Vec<ChannelSetup>> {
    if max_satellites == 0 {
        bail!("--qzss-max-sat must be at least 1");
    }
    let max_satellites = max_satellites.min(10);
    let (lat, lon, alt) = path.lla_at(0.0);
    let rx = gnss_core::coords::lla_to_ecef(lat, lon, alt);
    let mut candidates = Vec::new();
    for code_prn in 1..=10u8 {
        let Some(eph) = nav.best_qzss(code_prn, &start, ignore_health) else {
            continue;
        };
        let mut eph = eph.clone();
        // L1 C/A is healthy (bit 0 clear); the LNAV health word is a single bit.
        eph.health = 0;
        // QZSS fixes the two IODC MSBs to 00 (IS-QZSS 4.1.2.7).
        eph.iodc &= 0xFF;
        let g = solve_geometry(&eph, rx, start.absolute(), (lat, lon));
        if g.el < elevation_mask_deg {
            continue;
        }
        candidates.push(ChannelSetup {
            prn: 192 + code_prn,
            eph,
            az: g.az,
            el: g.el,
            range: g.range,
            range_rate: g.range_rate,
            doppler: doppler_from_delay_rate_at(gnss_core::rinex::F_L1, g.delay_rate),
            cn0_dbhz,
        });
    }
    if candidates.is_empty() {
        bail!(
            "no healthy QZSS satellites above {:.1} deg elevation at the start time",
            elevation_mask_deg
        );
    }
    candidates.sort_by(|a, b| b.el.partial_cmp(&a.el).unwrap_or(std::cmp::Ordering::Equal));
    candidates.truncate(max_satellites);
    Ok(candidates)
}

/// Build QZSS L1 C/A channels (same code/LNAV as GPS, QZSS ephemeris).
#[allow(clippy::too_many_arguments)]
pub fn build_qzss_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    leap_seconds: i32,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    ignore_health: bool,
    atmo: AtmoConfig,
) -> Result<Vec<Channel>> {
    let setups = select_qzss(
        nav,
        start,
        path,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
        ignore_health,
    )?;
    // Bench fallback: the broadcast files frequently flag most QZSS L1 C/A records
    // unhealthy even though the signals are usable for simulation.  A one-satellite
    // plan can never produce a fix, so retry without the health filter and warn.
    // The broadcast health word is forced healthy below, so the receiver sees a
    // consistent constellation.
    let setups = if setups.len() < 4 && !ignore_health {
        match select_qzss(
            nav,
            start,
            path,
            elevation_mask_deg,
            max_satellites,
            cn0_dbhz,
            true,
        ) {
            Ok(all) if all.len() > setups.len() => {
                eprintln!(
                    "warning: only {} healthy QZSS L1 C/A record(s); using {} for bench simulation",
                    setups.len(),
                    all.len()
                );
                all
            }
            _ => setups,
        }
    } else {
        setups
    };
    let utc = UtcParams::from_header(
        nav.utc_a0,
        nav.utc_a1,
        nav.utc_tot,
        nav.utc_wn_t,
        leap_seconds,
    );
    let iono = if atmo.iono == IonoModel::Klobuchar {
        atmo.effective_iono_params()
    } else {
        nav.iono
    };
    let almanac = Almanac::default();
    let samples_per_ms = (sample_rate / 1000.0).round() as usize;
    let total_samples = (duration * sample_rate).round() as u64;
    let n_ms = total_samples.div_ceil(samples_per_ms as u64) as usize;

    let mut channels = Vec::with_capacity(setups.len());
    for setup in setups {
        let code = ca_code_qzss(setup.prn)
            .map_err(|e| anyhow::anyhow!("QZSS C/A code generation failed: {e}"))?;
        let cn0_linear = 10f64.powf(setup.cn0_dbhz / 10.0);
        let amplitude = (2.0 * cn0_linear / sample_rate).sqrt();
        let nav_msg = NavMessage::new_qzss(
            setup.eph.clone(),
            utc,
            iono,
            setup.eph.week,
            almanac.clone(),
        );
        let mut channel = Channel {
            setup,
            system: GnssSystem::Qzss,
            signal: "L1 C/A",
            gal_eph: None,
            nav: NavSource::Gps(nav_msg),
            code: code.to_vec(),
            code_len: CA_CHIPS,
            chip_rate: CA_CHIP_RATE,
            carrier_hz: gnss_core::rinex::F_L1,
            carrier_phase_offset: 0.0,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            is_pilot: false,
            data_chip_parity: None,
            subcarrier: Subcarrier::None,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        if let NavSource::Gps(nav) = &mut channel.nav {
            let _ = nav.bit_at(start.absolute() - 30.0);
        }
        plan_channel(&mut channel, start, path, n_ms);
        channels.push(channel);
    }
    Ok(channels)
}

/// Select visible, healthy Galileo satellites at the scenario start.
pub fn select_galileo(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
) -> Vec<(ChannelSetup, GalileoEph)> {
    let (lat, lon, alt) = path.lla_at(0.0);
    let rx = gnss_core::coords::lla_to_ecef(lat, lon, alt);
    let mut candidates = Vec::new();
    for svid in 1..=36u8 {
        let Some(g_eph) = nav.best_galileo(svid, &start) else {
            continue;
        };
        let eph = g_eph.as_ephemeris();
        let g = solve_geometry(&eph, rx, start.absolute(), (lat, lon));
        if g.el < elevation_mask_deg {
            continue;
        }
        candidates.push((
            ChannelSetup {
                prn: svid,
                eph,
                az: g.az,
                el: g.el,
                range: g.range,
                range_rate: g.range_rate,
                doppler: doppler_from_delay_rate_at(gnss_core::galileo::E1_CARRIER, g.delay_rate),
                cn0_dbhz,
            },
            g_eph.clone(),
        ));
    }
    candidates.sort_by(|a, b| {
        b.0.el
            .partial_cmp(&a.0.el)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    candidates.truncate(max_satellites);
    candidates
}

/// Select visible, healthy BeiDou MEO/IGSO satellites at the scenario start.
///
/// GEO satellites (SVID 1-5 and 59-63) broadcast the D2 message, which is not
/// implemented yet, so they are skipped.
pub fn select_beidou(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
) -> Vec<(ChannelSetup, BeidouEph)> {
    select_beidou_with_priority(
        nav,
        start,
        path,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
        B1I_CARRIER,
        false,
    )
}

/// Select visible, healthy BeiDou MEO/IGSO satellites for B2I, preferring BDS-2 SV 6..=18.
pub fn select_beidou_b2i(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
) -> Vec<(ChannelSetup, BeidouEph)> {
    select_beidou_with_priority(
        nav,
        start,
        path,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
        B2I_CARRIER,
        true,
    )
}

#[allow(clippy::too_many_arguments)]
fn select_beidou_with_priority(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    carrier_hz: f64,
    prefer_bds2: bool,
) -> Vec<(ChannelSetup, BeidouEph)> {
    let (lat, lon, alt) = path.lla_at(0.0);
    let rx = gnss_core::coords::lla_to_ecef(lat, lon, alt);
    let mut candidates = Vec::new();
    for svid in 1..=63u8 {
        if is_geo_sv(svid) {
            continue;
        }
        let Some(b_eph) = nav.best_beidou(svid, &start) else {
            continue;
        };
        let eph = b_eph.as_ephemeris();
        let g = solve_geometry(&eph, rx, start.absolute(), (lat, lon));
        if g.el < elevation_mask_deg {
            continue;
        }
        candidates.push((
            ChannelSetup {
                prn: svid,
                eph,
                az: g.az,
                el: g.el,
                range: g.range,
                range_rate: g.range_rate,
                doppler: doppler_from_delay_rate_at(carrier_hz, g.delay_rate),
                cn0_dbhz,
            },
            b_eph.clone(),
        ));
    }
    candidates.sort_by(|a, b| {
        if prefer_bds2 {
            let a_prio = u8::from(!(6..=18).contains(&a.0.prn));
            let b_prio = u8::from(!(6..=18).contains(&b.0.prn));
            if a_prio != b_prio {
                return a_prio.cmp(&b_prio);
            }
        }
        b.0.el
            .partial_cmp(&a.0.el)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    candidates.truncate(max_satellites);
    candidates
}

/// Select visible, healthy GLONASS satellites at the scenario start.
///
/// One channel per satellite; the FDMA channel number comes from the RINEX
/// `R` record and sets the carrier offset.
pub fn select_glonass(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
) -> Vec<(ChannelSetup, GlonassEph)> {
    let (lat, lon, alt) = path.lla_at(0.0);
    let rx = gnss_core::coords::lla_to_ecef(lat, lon, alt);
    let mut candidates = Vec::new();
    for slot in 1..=24u8 {
        let Some(geph) = nav.best_glonass(slot, &start) else {
            continue;
        };
        let g = solve_glonass_geometry(geph, rx, start.absolute(), (lat, lon));
        if g.el < elevation_mask_deg {
            continue;
        }
        let carrier = glonass_carrier_hz(geph.freq);
        candidates.push((
            ChannelSetup {
                prn: slot,
                eph: geph.as_ephemeris(),
                az: g.az,
                el: g.el,
                range: g.range,
                range_rate: g.range_rate,
                doppler: doppler_from_delay_rate_at(carrier, g.delay_rate),
                cn0_dbhz,
            },
            geph.clone(),
        ));
    }
    candidates.sort_by(|a, b| {
        b.0.el
            .partial_cmp(&a.0.el)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    candidates.truncate(max_satellites);
    candidates
}

/// Build the GPS LNAV encoder and C/A code for each selected satellite, and
/// pre-compute the per-millisecond phase plan.
#[allow(clippy::too_many_arguments)]
pub fn build_channels(
    setups: Vec<ChannelSetup>,
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    leap_seconds: i32,
    atmo: AtmoConfig,
) -> Result<Vec<Channel>> {
    let utc = UtcParams::from_header(
        nav.utc_a0,
        nav.utc_a1,
        nav.utc_tot,
        nav.utc_wn_t,
        leap_seconds,
    );
    let iono = if atmo.iono == IonoModel::Klobuchar {
        atmo.effective_iono_params()
    } else {
        nav.iono
    };
    let almanac = Almanac::from_sats(
        (1..=32u8)
            .map(|prn| nav.best_for_prn(prn, &start).cloned())
            .collect(),
    );
    let samples_per_ms = (sample_rate / 1000.0).round() as usize;
    let total_samples = (duration * sample_rate).round() as u64;
    let n_ms = total_samples.div_ceil(samples_per_ms as u64) as usize;

    let mut channels = Vec::with_capacity(setups.len() * 2);
    for setup in setups {
        let code =
            ca_code(setup.prn).map_err(|e| anyhow::anyhow!("C/A code generation failed: {e}"))?;
        // CN0 is referenced to the unit-variance noise used by the synthesizer:
        // sigma_iq = 1, so A^2 = 2 * CN0 / fs  (complex baseband).
        let cn0_linear = 10f64.powf(setup.cn0_dbhz / 10.0);
        let amplitude = (2.0 * cn0_linear / sample_rate).sqrt();
        let nav_msg = NavMessage::new_with_almanac(
            setup.eph.clone(),
            utc,
            iono,
            setup.eph.week,
            almanac.clone(),
        );
        let mut channel = Channel {
            setup,
            system: GnssSystem::Gps,
            signal: "L1 C/A",
            gal_eph: None,
            nav: NavSource::Gps(nav_msg),
            code: code.to_vec(),
            code_len: CA_CHIPS,
            chip_rate: CA_CHIP_RATE,
            carrier_hz: gnss_core::rinex::F_L1,
            carrier_phase_offset: 0.0,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            is_pilot: false,
            data_chip_parity: None,
            subcarrier: Subcarrier::None,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        // Warm up the LNAV parity chain with the previous frame so a chunk
        // boundary does not reset D29/D30 in the middle of the stream.
        if let NavSource::Gps(nav) = &mut channel.nav {
            let _ = nav.bit_at(start.absolute() - 30.0);
        }
        plan_channel(&mut channel, start, path, n_ms);
        channels.push(channel);
    }
    Ok(channels)
}

/// Build Galileo E1-B and E1-C channels.  Each satellite contributes two
/// orthogonal components, each carrying half of the satellite's power.
#[allow(clippy::too_many_arguments)]
pub fn build_galileo_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    leap_seconds: i32,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    simple_clock: bool,
    atmo: AtmoConfig,
) -> Vec<Channel> {
    let setups = select_galileo(
        nav,
        start,
        path,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
    );
    let samples_per_ms = (sample_rate / 1000.0).round() as usize;
    let total_samples = (duration * sample_rate).round() as u64;
    let n_ms = total_samples.div_ceil(samples_per_ms as u64) as usize;
    let mut channels = Vec::with_capacity(setups.len() * 2);
    let almanac = build_galileo_almanac(nav, start);
    for (setup, mut gal) in setups {
        if simple_clock {
            gal.af0 = 0.0;
            gal.af1 = 0.0;
            gal.af2 = 0.0;
            gal.bgd_e5a_e1 = 0.0;
            gal.bgd_e5b_e1 = 0.0;
        }
        let setup = ChannelSetup {
            eph: gal.as_ephemeris(),
            ..setup
        };
        let Some(b_code) = e1_code(gal.svid, false) else {
            continue;
        };
        let Some(c_code) = e1_code(gal.svid, true) else {
            continue;
        };
        let cn0_linear = 10f64.powf(setup.cn0_dbhz / 10.0);
        let amplitude = (cn0_linear / sample_rate).sqrt();
        let week = setup.eph.week;
        let utc = GalileoUtc {
            a0: 0.0,
            a1: 0.0,
            tot: 0,
            wn0t: ((week - 1024).rem_euclid(256)) as u8,
            wn_lsf: ((week - 1024).rem_euclid(256)) as u8,
            dn: 7,
            dt_ls: leap_seconds.clamp(0, 127) as i8,
            dt_lsf: leap_seconds.clamp(0, 127) as i8,
        };
        let inav = InavMessage::new(gal.clone(), utc, nav.gal_iono, week, almanac.clone());
        // The BOC(6,1) lobe extends to 6.138 MHz.  At narrow sample rates it
        // would alias into the band, so fall back to BOC(1,1) only.
        let (sub_b, sub_c) = if sample_rate >= 12_300_000.0 {
            (Subcarrier::CbocB, Subcarrier::CbocC)
        } else {
            (Subcarrier::Boc11, Subcarrier::Boc11)
        };

        let mut data = Channel {
            setup: setup.clone(),
            system: GnssSystem::Galileo,
            signal: "E1-B",
            gal_eph: Some(gal.clone()),
            nav: NavSource::GalileoData(inav),
            code: b_code.to_vec(),
            code_len: E1_CHIPS,
            chip_rate: E1_CHIP_RATE,
            carrier_hz: gnss_core::galileo::E1_CARRIER,
            carrier_phase_offset: 0.0,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            is_pilot: false,
            data_chip_parity: None,
            subcarrier: sub_b,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut data, start, path, n_ms);
        channels.push(data);

        let mut pilot = Channel {
            setup,
            system: GnssSystem::Galileo,
            signal: "E1-C",
            gal_eph: Some(gal),
            nav: NavSource::GalileoPilotSecondary {
                code: e1c_secondary().to_vec(),
                chip_ms: 4.0,
            },
            code: c_code.to_vec(),
            code_len: E1_CHIPS,
            chip_rate: E1_CHIP_RATE,
            carrier_hz: gnss_core::galileo::E1_CARRIER,
            carrier_phase_offset: 0.0,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            is_pilot: true,
            data_chip_parity: None,
            subcarrier: sub_c,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut pilot, start, path, n_ms);
        channels.push(pilot);
    }
    channels
}

/// Build Galileo E5b-I (data) and E5b-Q (pilot) channels.
///
/// E5b reuses the E1 I/NAV message verbatim; only the 10.23 Mcps BPSK(10)
/// codes, CS100 pilot secondary code and 1207.14 MHz carrier differ.
#[allow(clippy::too_many_arguments)]
pub fn build_galileo_e5b_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    leap_seconds: i32,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    simple_clock: bool,
    atmo: AtmoConfig,
) -> Vec<Channel> {
    let setups = select_galileo(
        nav,
        start,
        path,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
    );
    let samples_per_ms = (sample_rate / 1000.0).round() as usize;
    let total_samples = (duration * sample_rate).round() as u64;
    let n_ms = total_samples.div_ceil(samples_per_ms as u64) as usize;
    let almanac = build_galileo_almanac(nav, start);
    let mut channels = Vec::with_capacity(setups.len() * 2);
    for (setup, mut gal) in setups {
        if simple_clock {
            gal.af0 = 0.0;
            gal.af1 = 0.0;
            gal.af2 = 0.0;
            gal.bgd_e5a_e1 = 0.0;
            gal.bgd_e5b_e1 = 0.0;
        }
        let Some(i_code) = e5b_code(gal.svid, false) else {
            continue;
        };
        let Some(q_code) = e5b_code(gal.svid, true) else {
            continue;
        };
        let Some(secondary) = e5b_pilot_secondary(gal.svid) else {
            continue;
        };
        let mut setup = setup;
        setup.doppler = gnss_core::orbit::doppler_from_delay_rate_at(
            E5B_CARRIER,
            setup.range_rate / gnss_core::coords::C,
        );
        let setup = ChannelSetup {
            eph: gal.as_ephemeris(),
            ..setup
        };
        let cn0_linear = 10f64.powf(setup.cn0_dbhz / 10.0);
        let amplitude = (cn0_linear / sample_rate).sqrt();
        let week = setup.eph.week;
        let utc = GalileoUtc {
            a0: 0.0,
            a1: 0.0,
            tot: 0,
            wn0t: ((week - 1024).rem_euclid(256)) as u8,
            wn_lsf: ((week - 1024).rem_euclid(256)) as u8,
            dn: 7,
            dt_ls: leap_seconds.clamp(0, 127) as i8,
            dt_lsf: leap_seconds.clamp(0, 127) as i8,
        };
        let inav = InavMessage::new(gal.clone(), utc, nav.gal_iono, week, almanac.clone());

        let mut data = Channel {
            setup: setup.clone(),
            system: GnssSystem::Galileo,
            signal: "E5b-I",
            gal_eph: Some(gal.clone()),
            nav: NavSource::GalileoData(inav),
            code: i_code,
            code_len: E5B_CHIPS,
            chip_rate: E5B_CHIP_RATE,
            carrier_hz: E5B_CARRIER,
            carrier_phase_offset: 0.0,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            is_pilot: false,
            data_chip_parity: None,
            subcarrier: Subcarrier::None,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut data, start, path, n_ms);
        channels.push(data);

        let mut pilot = Channel {
            setup,
            system: GnssSystem::Galileo,
            signal: "E5b-Q",
            gal_eph: Some(gal),
            nav: NavSource::GalileoPilotSecondary {
                code: secondary.to_vec(),
                chip_ms: 1.0,
            },
            code: q_code,
            code_len: E5B_CHIPS,
            chip_rate: E5B_CHIP_RATE,
            carrier_hz: E5B_CARRIER,
            carrier_phase_offset: std::f64::consts::FRAC_PI_2,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            is_pilot: true,
            data_chip_parity: None,
            subcarrier: Subcarrier::None,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut pilot, start, path, n_ms);
        channels.push(pilot);
    }
    channels
}

/// Build Galileo E5a-I (data) and E5a-Q (pilot) channels.
///
/// E5a and E5b share the same 10230-chip Gold-code family and CS100 pilot
/// secondary code; only the carrier (1176.45 MHz) and the navigation message
/// (F/NAV) differ.  The E5a-I data channel additionally carries the 20-chip
/// data secondary code.
#[allow(clippy::too_many_arguments)]
pub fn build_galileo_e5a_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    leap_seconds: i32,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    simple_clock: bool,
    atmo: AtmoConfig,
) -> Vec<Channel> {
    let setups = select_galileo(
        nav,
        start,
        path,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
    );
    let samples_per_ms = (sample_rate / 1000.0).round() as usize;
    let total_samples = (duration * sample_rate).round() as u64;
    let n_ms = total_samples.div_ceil(samples_per_ms as u64) as usize;
    let almanac = build_galileo_almanac(nav, start);
    let mut channels = Vec::with_capacity(setups.len() * 2);
    for (setup, mut gal) in setups {
        if simple_clock {
            gal.af0 = 0.0;
            gal.af1 = 0.0;
            gal.af2 = 0.0;
            gal.bgd_e5a_e1 = 0.0;
            gal.bgd_e5b_e1 = 0.0;
        }
        let Some(i_code) = e5a_code(gal.svid, false) else {
            continue;
        };
        let Some(q_code) = e5a_code(gal.svid, true) else {
            continue;
        };
        let Some(secondary) = e5a_pilot_secondary(gal.svid) else {
            continue;
        };
        let mut setup = setup;
        setup.doppler = gnss_core::orbit::doppler_from_delay_rate_at(
            E5A_CARRIER,
            setup.range_rate / gnss_core::coords::C,
        );
        let setup = ChannelSetup {
            eph: {
                let mut eph = gal.as_ephemeris();
                // E5a uses the E5a/E1 group delay, matching F/NAV page 1.
                eph.tgd = gal.bgd_e5a_e1;
                eph
            },
            ..setup
        };
        let cn0_linear = 10f64.powf(setup.cn0_dbhz / 10.0);
        let amplitude = (cn0_linear / sample_rate).sqrt();
        let week = setup.eph.week;
        let utc = GalileoUtc {
            a0: 0.0,
            a1: 0.0,
            tot: 0,
            wn0t: ((week - 1024).rem_euclid(256)) as u8,
            wn_lsf: ((week - 1024).rem_euclid(256)) as u8,
            dn: 7,
            dt_ls: leap_seconds.clamp(0, 127) as i8,
            dt_lsf: leap_seconds.clamp(0, 127) as i8,
        };
        let fnav = FnavMessage::new(gal.clone(), utc, nav.gal_iono, week, almanac.clone());

        let mut data = Channel {
            setup: setup.clone(),
            system: GnssSystem::Galileo,
            signal: "E5a-I",
            gal_eph: Some(gal.clone()),
            nav: NavSource::GalileoFnavData(fnav),
            code: i_code,
            code_len: E5A_CHIPS,
            chip_rate: E5A_CHIP_RATE,
            carrier_hz: E5A_CARRIER,
            carrier_phase_offset: 0.0,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            is_pilot: false,
            data_chip_parity: None,
            subcarrier: Subcarrier::None,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut data, start, path, n_ms);
        channels.push(data);

        let mut pilot = Channel {
            setup,
            system: GnssSystem::Galileo,
            signal: "E5a-Q",
            gal_eph: Some(gal),
            nav: NavSource::GalileoPilotSecondary {
                code: secondary.to_vec(),
                chip_ms: 1.0,
            },
            code: q_code,
            code_len: E5A_CHIPS,
            chip_rate: E5A_CHIP_RATE,
            carrier_hz: E5A_CARRIER,
            carrier_phase_offset: std::f64::consts::FRAC_PI_2,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            is_pilot: true,
            data_chip_parity: None,
            subcarrier: Subcarrier::None,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut pilot, start, path, n_ms);
        channels.push(pilot);
    }
    channels
}

/// Build GPS L5 I5 (data) and Q5 (pilot) channels.
///
/// Each satellite contributes two orthogonal BPSK(10) components at
/// 1176.45 MHz.  The I5 channel carries CNAV at 100 sps with the NH10 overlay;
/// the Q5 pilot carries the 20 ms NH20 sequence and no data.  Both components
/// use 10230-chip codes at 10.23 Mchip/s (1 ms period).
#[allow(clippy::too_many_arguments)]
pub fn build_gps_l5_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    leap_seconds: i32,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    atmo: AtmoConfig,
) -> Result<Vec<Channel>> {
    let setups = select_channels(
        nav,
        start,
        path,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
    )?;
    let utc = UtcParams::from_header(
        nav.utc_a0,
        nav.utc_a1,
        nav.utc_tot,
        nav.utc_wn_t,
        leap_seconds,
    );
    let iono = nav.iono;
    let samples_per_ms = (sample_rate / 1000.0).round() as usize;
    let total_samples = (duration * sample_rate).round() as u64;
    let n_ms = total_samples.div_ceil(samples_per_ms as u64) as usize;
    let mut channels = Vec::with_capacity(setups.len() * 2);

    for mut setup in setups {
        let Some(i_code) = l5_code(setup.prn, false) else {
            continue;
        };
        let Some(q_code) = l5_code(setup.prn, true) else {
            continue;
        };

        // CNAV toe/toc have a 300 s LSB.  Retime the signal ephemeris to the
        // same 300 s grid so the generated orbit and the broadcast parameters
        // stay exactly consistent (important for arbitrary --retime starts).
        let mut toe_tow = (setup.eph.toe.tow / 300.0).round() * 300.0;
        let mut toe_week = setup.eph.week;
        if toe_tow >= 604_800.0 {
            toe_tow -= 604_800.0;
            toe_week += 1;
        }
        if (toe_tow - setup.eph.toe.tow.rem_euclid(604_800.0)).abs() > 1e-6
            || toe_week != setup.eph.week
        {
            setup.eph = setup.eph.retimed_to(GpsTime {
                week: toe_week,
                tow: toe_tow,
            });
        }

        setup.doppler = gnss_core::orbit::doppler_from_delay_rate_at(
            L5_CARRIER,
            setup.range_rate / gnss_core::coords::C,
        );
        let cn0_linear = 10f64.powf(setup.cn0_dbhz / 10.0);
        // I5 and Q5 share the satellite power equally in quadrature.
        let amplitude = (cn0_linear / sample_rate).sqrt();

        let cnav = CnavMessage::new(setup.eph.clone(), utc, iono);
        let mut data = Channel {
            setup: setup.clone(),
            system: GnssSystem::Gps,
            signal: "L5I",
            gal_eph: None,
            nav: NavSource::GpsL5Data(cnav),
            code: i_code,
            code_len: L5_CHIPS,
            chip_rate: L5_CHIP_RATE,
            carrier_hz: L5_CARRIER,
            carrier_phase_offset: 0.0,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            is_pilot: false,
            data_chip_parity: None,
            subcarrier: Subcarrier::None,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut data, start, path, n_ms);
        channels.push(data);

        let mut pilot = Channel {
            setup,
            system: GnssSystem::Gps,
            signal: "L5Q",
            gal_eph: None,
            nav: NavSource::GalileoPilotSecondary {
                code: L5Q_NH20.to_vec(),
                chip_ms: 1.0,
            },
            code: q_code,
            code_len: L5_CHIPS,
            chip_rate: L5_CHIP_RATE,
            carrier_hz: L5_CARRIER,
            carrier_phase_offset: std::f64::consts::FRAC_PI_2,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            is_pilot: true,
            data_chip_parity: None,
            subcarrier: Subcarrier::None,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut pilot, start, path, n_ms);
        channels.push(pilot);
    }
    Ok(channels)
}

/// Build GPS L2C channels (CM data + CL pilot multiplexed chip by chip).
///
/// Each satellite contributes one BPSK(1) component at 1227.60 MHz.  The
/// spreading sequence is the 1,534,500-slot composite of the 10230-chip CM
/// code (even slots, 20 ms) and the 767250-chip CL code (odd slots, 1.5 s),
/// clocked at 1.023 Mchip/s.  CNAV is emitted at 50 sps (12 s messages) and
/// gated onto the CM slots only.
#[allow(clippy::too_many_arguments)]
pub fn build_gps_l2c_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    leap_seconds: i32,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    atmo: AtmoConfig,
) -> Result<Vec<Channel>> {
    let setups = select_channels(
        nav,
        start,
        path,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
    )?;
    let utc = UtcParams::from_header(
        nav.utc_a0,
        nav.utc_a1,
        nav.utc_tot,
        nav.utc_wn_t,
        leap_seconds,
    );
    let iono = nav.iono;
    let samples_per_ms = (sample_rate / 1000.0).round() as usize;
    let total_samples = (duration * sample_rate).round() as u64;
    let n_ms = total_samples.div_ceil(samples_per_ms as u64) as usize;
    let mut channels = Vec::with_capacity(setups.len());

    for mut setup in setups {
        let Some(code) = l2c_composite_code(setup.prn) else {
            continue;
        };

        // CNAV toe/toc use a 300 s LSB, exactly as on L5.  Round the signal
        // ephemeris to that grid so the generated orbit and the broadcast
        // parameters stay consistent for arbitrary --retime starts.
        let mut toe_tow = (setup.eph.toe.tow / 300.0).round() * 300.0;
        let mut toe_week = setup.eph.week;
        if toe_tow >= 604_800.0 {
            toe_tow -= 604_800.0;
            toe_week += 1;
        }
        if (toe_tow - setup.eph.toe.tow.rem_euclid(604_800.0)).abs() > 1e-6
            || toe_week != setup.eph.week
        {
            setup.eph = setup.eph.retimed_to(GpsTime {
                week: toe_week,
                tow: toe_tow,
            });
        }

        setup.doppler = gnss_core::orbit::doppler_from_delay_rate_at(
            L2C_CARRIER,
            setup.range_rate / gnss_core::coords::C,
        );
        let cn0_linear = 10f64.powf(setup.cn0_dbhz / 10.0);
        // One BPSK component carries the whole satellite power.
        let amplitude = (2.0 * cn0_linear / sample_rate).sqrt();

        let cnav = CnavMessage::with_timing(setup.eph.clone(), utc, iono, CNAV_L2C_TIMING);
        let mut channel = Channel {
            setup,
            system: GnssSystem::Gps,
            signal: "L2C",
            gal_eph: None,
            nav: NavSource::GpsL2cData(cnav),
            code,
            code_len: L2C_COMPOSITE_SLOTS,
            chip_rate: L2C_CHIP_RATE,
            carrier_hz: L2C_CARRIER,
            carrier_phase_offset: 0.0,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            is_pilot: false,
            data_chip_parity: Some(L2C_CM_SLOT_PARITY),
            subcarrier: Subcarrier::None,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut channel, start, path, n_ms);
        channels.push(channel);
    }
    Ok(channels)
}

/// Build GPS L1C channels: L1C-D (data) and L1C-P (pilot), in quadrature.
///
/// Both components use 10,230-chip Weil codes at 1.023 Mchip/s (10 ms period)
/// on 1575.42 MHz.  L1C-D carries the CNAV-2 message at 100 sps and is
/// BOC(1,1); L1C-P carries the 1,800-chip secondary code (100 sps) and uses
/// TMBOC(6,1,4/33) when the sample rate can represent the BOC(6,1) lobe,
/// otherwise it falls back to BOC(1,1) just like Galileo E1 does.  The 1:3
/// data:pilot power split follows IS-GPS-800.
#[allow(clippy::too_many_arguments)]
pub fn build_gps_l1c_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    leap_seconds: i32,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    atmo: AtmoConfig,
) -> Result<Vec<Channel>> {
    let setups = select_channels(
        nav,
        start,
        path,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
    )?;
    let utc = UtcParams::from_header(
        nav.utc_a0,
        nav.utc_a1,
        nav.utc_tot,
        nav.utc_wn_t,
        leap_seconds,
    );
    let iono = nav.iono;
    let samples_per_ms = (sample_rate / 1000.0).round() as usize;
    let total_samples = (duration * sample_rate).round() as u64;
    let n_ms = total_samples.div_ceil(samples_per_ms as u64) as usize;
    let mut channels = Vec::with_capacity(setups.len() * 2);

    for mut setup in setups {
        let Some(data_code) = l1c_code(setup.prn, false) else {
            continue;
        };
        let Some(pilot_code) = l1c_code(setup.prn, true) else {
            continue;
        };
        let Some(secondary) = l1c_pilot_secondary(setup.prn) else {
            continue;
        };

        // CNAV-2 top/toe use a 300 s LSB; keep the generated orbit and the
        // broadcast parameters on the same grid for arbitrary --retime starts.
        let mut toe_tow = (setup.eph.toe.tow / 300.0).round() * 300.0;
        let mut toe_week = setup.eph.week;
        if toe_tow >= 604_800.0 {
            toe_tow -= 604_800.0;
            toe_week += 1;
        }
        if (toe_tow - setup.eph.toe.tow.rem_euclid(604_800.0)).abs() > 1e-6
            || toe_week != setup.eph.week
        {
            setup.eph = setup.eph.retimed_to(GpsTime {
                week: toe_week,
                tow: toe_tow,
            });
        }
        setup.doppler = gnss_core::orbit::doppler_from_delay_rate_at(
            L1C_CARRIER,
            setup.range_rate / gnss_core::coords::C,
        );

        let cn0_linear = 10f64.powf(setup.cn0_dbhz / 10.0);
        // Data:pilot power is 1:3.  The synthesizer's convention is
        // A^2 = 2 * fraction * CN0 / fs per quadrature component.
        let data_amplitude = (0.5 * cn0_linear / sample_rate).sqrt();
        let pilot_amplitude = (1.5 * cn0_linear / sample_rate).sqrt();
        let (data_sub, pilot_sub) = if sample_rate >= 12_300_000.0 {
            (Subcarrier::Boc11, Subcarrier::Tmboc)
        } else {
            (Subcarrier::Boc11, Subcarrier::Boc11)
        };

        let cnav2 = Cnav2Message::new(setup.eph.clone(), utc, iono);
        let mut data = Channel {
            setup: setup.clone(),
            system: GnssSystem::Gps,
            signal: "L1C-D",
            gal_eph: None,
            nav: NavSource::GpsL1cData(cnav2),
            code: data_code,
            code_len: L1C_CHIPS,
            chip_rate: L1C_CHIP_RATE,
            carrier_hz: L1C_CARRIER,
            carrier_phase_offset: 0.0,
            is_pilot: false,
            data_chip_parity: None,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            subcarrier: data_sub,
            amplitude: data_amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut data, start, path, n_ms);
        channels.push(data);

        let mut pilot = Channel {
            setup,
            system: GnssSystem::Gps,
            signal: "L1C-P",
            gal_eph: None,
            nav: NavSource::GalileoPilotSecondary {
                code: secondary.to_vec(),
                chip_ms: 10.0,
            },
            code: pilot_code,
            code_len: L1C_CHIPS,
            chip_rate: L1C_CHIP_RATE,
            carrier_hz: L1C_CARRIER,
            carrier_phase_offset: std::f64::consts::FRAC_PI_2,
            is_pilot: true,
            data_chip_parity: None,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            subcarrier: pilot_sub,
            amplitude: pilot_amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut pilot, start, path, n_ms);
        channels.push(pilot);
    }
    Ok(channels)
}

/// Build BeiDou B1I or B3I channels (D1 navigation message, one component per SV).
#[allow(clippy::too_many_arguments)]
pub fn build_beidou_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    b3i: bool,
    atmo: AtmoConfig,
) -> Vec<Channel> {
    let setups = select_beidou(
        nav,
        start,
        path,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
    );
    let (carrier, signal) = if b3i {
        (B3I_CARRIER, "B3I")
    } else {
        (B1I_CARRIER, "B1I")
    };
    build_beidou_d1_channels(
        setups,
        nav,
        start,
        path,
        duration,
        sample_rate,
        carrier,
        signal,
        b3i,
        atmo,
    )
}

/// Build BeiDou B2I channels (1207.14 MHz, reusing the B1I 2046-chip code and
/// D1/NH20 navigation message, preferring BDS-2 SV 6..=18).
#[allow(clippy::too_many_arguments)]
pub fn build_beidou_b2i_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    atmo: AtmoConfig,
) -> Vec<Channel> {
    let setups = select_beidou_b2i(
        nav,
        start,
        path,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
    );
    build_beidou_d1_channels(
        setups,
        nav,
        start,
        path,
        duration,
        sample_rate,
        B2I_CARRIER,
        "B2I",
        false,
        atmo,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_beidou_d1_channels(
    setups: Vec<(ChannelSetup, BeidouEph)>,
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    carrier: f64,
    signal: &'static str,
    b3i: bool,
    atmo: AtmoConfig,
) -> Vec<Channel> {
    // Almanac pages for all SV IDs, not only the selected transmitters: a
    // cold receiver uses them to decide which B1I/B2I PRNs to search.  The D1
    // 72-page cycle carries SV 1..24 in subframe 4 and SV 25..63 through the
    // subframe-5 pages, so one entry per SV ID up to 63 is needed.
    let almanac: Vec<D1Almanac> = (1..=63u8)
        .filter_map(|svid| nav.best_beidou(svid, &start).map(D1Almanac::from_eph))
        .collect();
    let almanac_week = setups
        .first()
        .map(|(_, eph)| eph.bdt_week() as u8)
        .unwrap_or(0);
    let samples_per_ms = (sample_rate / 1000.0).round() as usize;
    let total_samples = (duration * sample_rate).round() as u64;
    let n_ms = total_samples.div_ceil(samples_per_ms as u64) as usize;
    let mut channels = Vec::with_capacity(setups.len());
    for (setup, eph) in setups {
        let d1 = D1Message::new(&eph).with_almanac(almanac.clone(), almanac_week);
        let (code, code_len, chip_rate, nav) = if b3i {
            let Some(code) = b3i_code(eph.svid) else {
                continue;
            };
            (code, B3I_CHIPS, B3I_CHIP_RATE, NavSource::BeidouData(d1))
        } else {
            let Some(code) = b1i_code(eph.svid) else {
                continue;
            };
            (code, B1I_CHIPS, B1I_CHIP_RATE, NavSource::BeidouData(d1))
        };
        let cn0_linear = 10f64.powf(setup.cn0_dbhz / 10.0);
        let amplitude = (2.0 * cn0_linear / sample_rate).sqrt();
        let setup = ChannelSetup {
            eph: eph.as_ephemeris(),
            ..setup
        };
        let mut channel = Channel {
            setup,
            system: GnssSystem::Beidou,
            signal,
            gal_eph: None,
            nav,
            code,
            code_len,
            chip_rate,
            carrier_hz: carrier,
            carrier_phase_offset: 0.0,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            is_pilot: false,
            data_chip_parity: None,
            subcarrier: Subcarrier::None,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut channel, start, path, n_ms);
        channels.push(channel);
    }
    channels
}

/// Build GLONASS G1 C/A channels: one FDMA carrier per satellite.
#[allow(clippy::too_many_arguments)]
pub fn build_glonass_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    leap_seconds: i32,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    atmo: AtmoConfig,
) -> Vec<Channel> {
    build_glonass_band_channels(
        nav,
        start,
        path,
        duration,
        sample_rate,
        leap_seconds,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
        false,
        atmo,
    )
}

/// Build GLONASS G2 C/A channels (1246 MHz centre, df = 0.4375 MHz, reusing
/// the G1 511-chip code and GNAV).
#[allow(clippy::too_many_arguments)]
pub fn build_glonass_g2_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    leap_seconds: i32,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    atmo: AtmoConfig,
) -> Vec<Channel> {
    build_glonass_band_channels(
        nav,
        start,
        path,
        duration,
        sample_rate,
        leap_seconds,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
        true,
        atmo,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_glonass_band_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    leap_seconds: i32,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    g2: bool,
    atmo: AtmoConfig,
) -> Vec<Channel> {
    let setups = select_glonass(
        nav,
        start,
        path,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
    );
    let samples_per_ms = (sample_rate / 1000.0).round() as usize;
    let total_samples = (duration * sample_rate).round() as u64;
    let n_ms = total_samples.div_ceil(samples_per_ms as u64) as usize;
    let code = glonass_code();
    let (centre_hz, signal) = if g2 {
        (GLONASS_L2_FREQ_HZ, "G2 C/A")
    } else {
        (GLONASS_L1_FREQ_HZ, "G1 C/A")
    };
    let mut channels = Vec::with_capacity(setups.len());
    for (mut setup, geph) in setups {
        let carrier = if g2 {
            glonass_l2_carrier_hz(geph.freq)
        } else {
            glonass_carrier_hz(geph.freq)
        };
        let cn0_linear = 10f64.powf(setup.cn0_dbhz / 10.0);
        // One BPSK component carries the whole satellite power.
        let amplitude = (2.0 * cn0_linear / sample_rate).sqrt();
        setup.doppler =
            doppler_from_delay_rate_at(carrier, setup.range_rate / gnss_core::coords::C);
        setup.eph = geph.as_ephemeris();
        let nav_source = GlonassNav::new(geph.clone(), leap_seconds);
        let mut channel = Channel {
            setup,
            system: GnssSystem::Glonass,
            signal,
            gal_eph: None,
            nav: NavSource::GlonassData(nav_source),
            code: code.to_vec(),
            code_len: GLONASS_CHIPS,
            chip_rate: GLONASS_CHIP_RATE,
            carrier_hz: carrier,
            carrier_phase_offset: 0.0,
            baseband_offset_hz: carrier - centre_hz,
            glonass_eph: Some(geph),
            is_pilot: false,
            data_chip_parity: None,
            subcarrier: Subcarrier::None,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut channel, start, path, n_ms);
        channels.push(channel);
    }
    channels
}

/// Build BeiDou B2a data (B2a-D) and pilot (B2a-P) channels.
///
/// Each satellite contributes two orthogonal components at 1176.45 MHz: the
/// data component carries B-CNAV2 at 200 sps with the fixed 5-chip `00010`
/// secondary code, the pilot component carries the 100-chip per-SV secondary
/// code.  Power is split equally between the components.
#[allow(clippy::too_many_arguments)]
pub fn build_beidou_b2a_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    atmo: AtmoConfig,
) -> Vec<Channel> {
    let setups = select_beidou(
        nav,
        start,
        path,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
    );
    let samples_per_ms = (sample_rate / 1000.0).round() as usize;
    let total_samples = (duration * sample_rate).round() as u64;
    let n_ms = total_samples.div_ceil(samples_per_ms as u64) as usize;
    let mut channels = Vec::with_capacity(setups.len() * 2);
    for (setup, eph) in setups {
        // B-CNAV2 quantises toe/toc to 300 s.  Align the orbit model to the
        // same grid so the broadcast reference time matches the generated
        // geometry (otherwise the receiver evaluates a stale ephemeris).
        let eph = align_b2a_time(&eph);
        let Some(data_code) = b2a_code(eph.svid, false) else {
            continue;
        };
        let Some(pilot_code) = b2a_code(eph.svid, true) else {
            continue;
        };
        let Some(secondary) = b2a_pilot_secondary(eph.svid) else {
            continue;
        };
        let mut setup = setup;
        // Recompute the look angles from the aligned ephemeris; retiming can
        // move toe by up to 150 s.
        let aligned_eph = eph.as_ephemeris();
        let (lat, lon, alt) = path.lla_at(0.0);
        let rx = gnss_core::coords::lla_to_ecef(lat, lon, alt);
        let g = solve_geometry(&aligned_eph, rx, start.absolute(), (lat, lon));
        setup.az = g.az;
        setup.el = g.el;
        setup.range = g.range;
        setup.range_rate = g.range_rate;
        setup.doppler = gnss_core::orbit::doppler_from_delay_rate_at(B2A_CARRIER, g.delay_rate);
        let setup = ChannelSetup {
            eph: aligned_eph,
            ..setup
        };
        let cn0_linear = 10f64.powf(setup.cn0_dbhz / 10.0);
        let amplitude = (cn0_linear / sample_rate).sqrt();
        let message = Bcnav2Message::new(eph.clone());

        let mut data = Channel {
            setup: setup.clone(),
            system: GnssSystem::Beidou,
            signal: "B2a-D",
            gal_eph: None,
            nav: NavSource::B2aData(message),
            code: data_code,
            code_len: B2A_CHIPS,
            chip_rate: B2A_CHIP_RATE,
            carrier_hz: B2A_CARRIER,
            carrier_phase_offset: 0.0,
            is_pilot: false,
            data_chip_parity: None,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            subcarrier: Subcarrier::None,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut data, start, path, n_ms);
        channels.push(data);

        let mut pilot = Channel {
            setup,
            system: GnssSystem::Beidou,
            signal: "B2a-P",
            gal_eph: None,
            nav: NavSource::GalileoPilotSecondary {
                code: secondary.to_vec(),
                chip_ms: 1.0,
            },
            code: pilot_code,
            code_len: B2A_CHIPS,
            chip_rate: B2A_CHIP_RATE,
            carrier_hz: B2A_CARRIER,
            carrier_phase_offset: std::f64::consts::FRAC_PI_2,
            is_pilot: true,
            data_chip_parity: None,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            subcarrier: Subcarrier::None,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut pilot, start, path, n_ms);
        channels.push(pilot);
    }
    channels
}

/// Build BeiDou B1C data (B1C-D) and pilot (B1C-P) channels.
///
/// Each satellite contributes two quadrature components at 1575.42 MHz:
/// B1C-D carries B-CNAV1 at 100 sps (one symbol per 10 ms code period) with
/// BOC(1,1); B1C-P carries the 1,800-chip secondary code at 100 sps with
/// QMBOC(6,1,4/33).  The ICD power split is 1/4 data, 29/44 pilot BOC(1,1)
/// and 1/11 pilot BOC(6,1).  The pilot's complex sub-carrier is rendered by
/// the synthesizer, so two `Channel`s per SV represent all three components.
#[allow(clippy::too_many_arguments)]
pub fn build_beidou_b1c_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    leap_seconds: i32,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    atmo: AtmoConfig,
) -> Vec<Channel> {
    let setups = select_beidou(
        nav,
        start,
        path,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
    );
    let utc = UtcParams::from_header(
        nav.utc_a0,
        nav.utc_a1,
        nav.utc_tot,
        nav.utc_wn_t,
        leap_seconds,
    );
    let samples_per_ms = (sample_rate / 1000.0).round() as usize;
    let total_samples = (duration * sample_rate).round() as u64;
    let n_ms = total_samples.div_ceil(samples_per_ms as u64) as usize;
    let mut channels = Vec::with_capacity(setups.len() * 2);
    for (setup, eph) in setups {
        // B-CNAV1 quantises toe/toc to 300 s.  Align the orbit model to the
        // same BDT grid so the broadcast reference time matches the geometry.
        let eph = align_b2a_time(&eph);
        let Some(data_code) = b1c_code(eph.svid, false) else {
            continue;
        };
        let Some(pilot_code) = b1c_code(eph.svid, true) else {
            continue;
        };
        let Some(secondary) = b1c_pilot_secondary(eph.svid) else {
            continue;
        };
        let mut setup = setup;
        let aligned_eph = eph.as_ephemeris();
        let (lat, lon, alt) = path.lla_at(0.0);
        let rx = gnss_core::coords::lla_to_ecef(lat, lon, alt);
        let g = solve_geometry(&aligned_eph, rx, start.absolute(), (lat, lon));
        setup.az = g.az;
        setup.el = g.el;
        setup.range = g.range;
        setup.range_rate = g.range_rate;
        setup.doppler = gnss_core::orbit::doppler_from_delay_rate_at(B1C_CARRIER, g.delay_rate);
        let setup = ChannelSetup {
            eph: aligned_eph,
            ..setup
        };
        let cn0_linear = 10f64.powf(setup.cn0_dbhz / 10.0);
        // Data is 1/4 of the power, pilot 3/4.  The QMBOC complex sub-carrier
        // is normalised to unit mean power, so the AGC amplitude convention
        // (A^2 = 2 * power_fraction * CN0 / fs) applies unchanged.
        let data_amplitude = (0.5 * cn0_linear / sample_rate).sqrt();
        let pilot_amplitude = (1.5 * cn0_linear / sample_rate).sqrt();
        let pilot_sub = if sample_rate >= 12_300_000.0 {
            Subcarrier::Qmboc
        } else {
            Subcarrier::Boc11
        };
        let message = Bcnav1Message::new(eph.clone(), utc);

        let mut data = Channel {
            setup: setup.clone(),
            system: GnssSystem::Beidou,
            signal: "B1C-D",
            gal_eph: None,
            nav: NavSource::B1cData(message),
            code: data_code,
            code_len: B1C_CHIPS,
            chip_rate: B1C_CHIP_RATE,
            carrier_hz: B1C_CARRIER,
            carrier_phase_offset: 0.0,
            is_pilot: false,
            data_chip_parity: None,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            subcarrier: Subcarrier::Boc11,
            amplitude: data_amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut data, start, path, n_ms);
        channels.push(data);

        let mut pilot = Channel {
            setup,
            system: GnssSystem::Beidou,
            signal: "B1C-P",
            gal_eph: None,
            nav: NavSource::GalileoPilotSecondary {
                code: secondary.to_vec(),
                chip_ms: 10.0,
            },
            code: pilot_code,
            code_len: B1C_CHIPS,
            chip_rate: B1C_CHIP_RATE,
            carrier_hz: B1C_CARRIER,
            carrier_phase_offset: std::f64::consts::FRAC_PI_2,
            is_pilot: true,
            data_chip_parity: None,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            subcarrier: pilot_sub,
            amplitude: pilot_amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut pilot, start, path, n_ms);
        channels.push(pilot);
    }
    channels
}

/// Build BeiDou B2b (B2b_I data) channels: one BPSK(10) component per SV.
///
/// BDS-SIS-ICD-B2b-1.0 defines only the I (data) component; there is no pilot
/// and no secondary code.  Each satellite therefore contributes a single
/// 10230-chip channel at 1207.14 MHz, with B-CNAV3 at 1000 sps.
#[allow(clippy::too_many_arguments)]
pub fn build_beidou_b2b_channels(
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    leap_seconds: i32,
    elevation_mask_deg: f64,
    max_satellites: usize,
    cn0_dbhz: f64,
    atmo: AtmoConfig,
) -> Vec<Channel> {
    let setups = select_beidou(
        nav,
        start,
        path,
        elevation_mask_deg,
        max_satellites,
        cn0_dbhz,
    );
    let samples_per_ms = (sample_rate / 1000.0).round() as usize;
    let total_samples = (duration * sample_rate).round() as u64;
    let n_ms = total_samples.div_ceil(samples_per_ms as u64) as usize;
    let mut channels = Vec::with_capacity(setups.len());
    for (setup, eph) in setups {
        if !is_b2b_prn(eph.svid) {
            continue;
        }
        // B-CNAV3 quantises toe/toc to 300 s.  Align the orbit model to the
        // same grid so the broadcast reference time matches the generated
        // geometry (otherwise the receiver evaluates a stale ephemeris).
        let eph = align_b2a_time(&eph);
        let Some(code) = b2b_code(eph.svid) else {
            continue;
        };
        let mut setup = setup;
        let aligned_eph = eph.as_ephemeris();
        let (lat, lon, alt) = path.lla_at(0.0);
        let rx = gnss_core::coords::lla_to_ecef(lat, lon, alt);
        let g = solve_geometry(&aligned_eph, rx, start.absolute(), (lat, lon));
        setup.az = g.az;
        setup.el = g.el;
        setup.range = g.range;
        setup.range_rate = g.range_rate;
        setup.doppler = gnss_core::orbit::doppler_from_delay_rate_at(B2B_CARRIER, g.delay_rate);
        let setup = ChannelSetup {
            eph: aligned_eph,
            ..setup
        };
        let cn0_linear = 10f64.powf(setup.cn0_dbhz / 10.0);
        // A single BPSK component carries the whole satellite power.
        let amplitude = (2.0 * cn0_linear / sample_rate).sqrt();
        let utc =
            BdtUtc::from_leap_seconds(leap_seconds, eph.bdt_week(), BeidouEph::bdt_sow(eph.toe));
        let message = Bcnav3Message::new(eph.clone(), utc);

        let mut channel = Channel {
            setup,
            system: GnssSystem::Beidou,
            signal: "B2b-D",
            gal_eph: None,
            nav: NavSource::B2bData(message),
            code,
            code_len: B2B_CHIPS,
            chip_rate: B2B_CHIP_RATE,
            carrier_hz: B2B_CARRIER,
            carrier_phase_offset: 0.0,
            is_pilot: false,
            data_chip_parity: None,
            baseband_offset_hz: 0.0,
            glonass_eph: None,
            subcarrier: Subcarrier::None,
            amplitude,
            atmo,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut channel, start, path, n_ms);
        channels.push(channel);
    }
    channels
}

/// Move a BeiDou ephemeris onto the 300 s B-CNAV1/B-CNAV2/B-CNAV3 toe/toc grid.
fn align_b2a_time(eph: &BeidouEph) -> BeidouEph {
    let absolute = eph.toe.absolute();
    let bdt = absolute - BDT_SECOND_OFFSET;
    let rounded = (bdt / 300.0).round() * 300.0;
    let target_abs = rounded + BDT_SECOND_OFFSET;
    let week = (target_abs / 604_800.0).floor() as i32;
    let target = GpsTime {
        week,
        tow: target_abs - week as f64 * 604_800.0,
    };
    if (target.absolute() - absolute).abs() < 1e-9 {
        eph.clone()
    } else {
        eph.retimed_to(target)
    }
}

/// Build a 36-entry Galileo almanac vector from the ephemerides in the nav
/// file, one entry per SVID (default/invalid when missing).
fn build_galileo_almanac(nav: &RinexNav, start: GpsTime) -> Vec<GalileoAlmanac> {
    (1..=36u8)
        .map(|svid| {
            nav.best_galileo(svid, &start)
                .map(GalileoAlmanac::from_eph)
                .unwrap_or_default()
        })
        .collect()
}

/// Re-run the per-millisecond planner after changing the complex-baseband
/// offset.  `build_*_channels` always plans with a zero offset, so wideband
/// mode must rebuild `MsStep.phase0/dphase` once the capture centre is known.
pub(crate) fn replan_with_baseband_offset(
    channel: &mut Channel,
    baseband_offset_hz: f64,
    start: GpsTime,
    path: &RxPath,
    n_ms: usize,
) {
    channel.baseband_offset_hz = baseband_offset_hz;
    channel.steps.clear();
    plan_channel(channel, start, path, n_ms);
}

/// Upper bound on threads used for the per-millisecond geometry grid.  A live
/// chunk can be planned while the previous chunk is transmitting, so leave
/// headroom for UHD.
const MAX_PLAN_THREADS: usize = 8;
/// Keep very short chunks on the calling thread.
const MIN_STEPS_PER_PLAN_THREAD: usize = 1024;

fn plan_channel(channel: &mut Channel, start: GpsTime, path: &RxPath, n_ms: usize) {
    let start_abs = start.absolute();
    // Geometry is the expensive part (three light-time solves per millisecond)
    // and each millisecond is independent, so evaluate the grid on several
    // cores.  The step builder below stays serial: it carries the previous
    // delay and the navigation-message state.
    let geoms = plan_geometry(channel, start_abs, path, n_ms);
    // (code delay, carrier delay, transmit time)
    let mut prev: Option<(f64, f64, f64)> = None;
    for (k, &(code_delay, carrier_delay, t_tx)) in geoms.iter().enumerate() {
        if let Some((code_delay0, carrier_delay0, tx0)) = prev {
            // Received baseband carrier phase is -2*pi*f_c*tau, so only the
            // *change* in propagation delay produces the Doppler; the 1 ms of
            // receiver time is not added to the carrier phase.
            let delay_delta = code_delay - code_delay0;
            let carrier_delta = carrier_delay - carrier_delay0;
            // Code phase is f_ca*(t - tau); over one millisecond the code
            // advances one code length minus the delay-rate contribution.
            let d_delay = 1e-3 - delay_delta;
            // Code phase at the start of this 1 ms step.  GPS/BDS codes repeat
            // every millisecond, so the elapsed-time term is a whole number of
            // code periods and can be omitted.  Galileo E1 has a 4 ms code
            // period, so dropping it would jump the code phase by a quarter
            // period every millisecond and destroy correlation.
            let code_period_s = channel.code_len as f64 / channel.chip_rate;
            let epoch_chips = if (code_period_s - 1.0e-3).abs() < 1.0e-9 {
                0.0
            } else {
                (k as f64 - 1.0) * 1.0e-3 * channel.chip_rate
            };
            let code0 =
                (epoch_chips - channel.chip_rate * code_delay0).rem_euclid(channel.code_len as f64);
            let code_span = channel.chip_rate * d_delay;
            // The nominal capture centre is 1602 MHz for GLONASS FDMA; each
            // satellite has its own carrier, so the complex baseband also
            // carries the `k * 562.5 kHz` channel offset.  For all other
            // signals `baseband_offset_hz` is zero.
            let offset_phase =
                std::f64::consts::TAU * channel.baseband_offset_hz * (k as f64 - 1.0) * 1.0e-3;
            let phase0 = (-std::f64::consts::TAU * channel.carrier_hz * carrier_delay0
                + offset_phase
                + channel.carrier_phase_offset)
                .rem_euclid(std::f64::consts::TAU);
            let dphase = -std::f64::consts::TAU * channel.carrier_hz * carrier_delta
                + std::f64::consts::TAU * channel.baseband_offset_hz * 1.0e-3;
            let bit_sign = match &mut channel.nav {
                NavSource::Gps(nav) => {
                    let bit = nav.bit_at(tx0 + 1.0e-3);
                    if bit == 0 {
                        -1.0
                    } else {
                        1.0
                    }
                }
                NavSource::GalileoData(nav) => {
                    // Sample the middle of the millisecond, not the next
                    // millisecond: E1-B symbols are 4 ms long.
                    let bit = nav.symbol_at(tx0 + 0.5e-3);
                    if bit == 0 {
                        -1.0
                    } else {
                        1.0
                    }
                }
                NavSource::GalileoFnavData(nav) => {
                    // F/NAV symbols are 20 ms long and carry the 20-chip
                    // E5a-I data secondary code.
                    nav.data_sign(tx0 + 0.5e-3)
                }
                NavSource::GalileoPilotSecondary { code, chip_ms } => {
                    let idx = ((tx0 + 0.5e-3) / (*chip_ms * 1.0e-3)).floor() as i64;
                    let v = code[idx.rem_euclid(code.len() as i64) as usize];
                    v as f64
                }
                NavSource::GpsL5Data(nav) => {
                    // 100 sps CNAV symbol with the 1 kchip/s I5 NH10 overlay.
                    nav.data_sign(tx0 + 0.5e-3)
                }
                NavSource::GpsL2cData(nav) => {
                    // 50 sps CNAV symbol (20 ms); the sign is gated onto the
                    // even CM chip slots by `data_chip_parity`.
                    nav.symbol_sign(tx0 + 0.5e-3)
                }
                NavSource::GpsL1cData(nav) => {
                    // 100 sps CNAV-2 symbol (10 ms, one per code period).
                    nav.symbol_sign(tx0 + 0.5e-3)
                }
                NavSource::B1cData(nav) => {
                    // 100 sps B-CNAV1 symbol (10 ms, one per code period).
                    nav.symbol_sign(tx0 + 0.5e-3)
                }
                NavSource::BeidouData(nav) => {
                    // Sample the middle of the millisecond so the nav bit and
                    // the NH chip are unambiguously in the same 20 ms symbol.
                    nav.symbol_sign(tx0 + 0.5e-3)
                }
                NavSource::B2aData(nav) => {
                    // 200 sps B-CNAV2 symbol with the 1 kchip/s secondary code.
                    nav.data_sign(tx0 + 0.5e-3)
                }
                NavSource::B2bData(nav) => {
                    // 1000 sps B-CNAV3 symbol: exactly one symbol per 1 ms
                    // code period, no secondary code.
                    nav.symbol_sign(tx0 + 0.5e-3)
                }
                NavSource::GlonassData(nav) => {
                    // 100 sym/s GNAV; each symbol occupies 10 ms.
                    nav.sign_at(tx0 + 0.5e-3)
                }
            };
            channel.steps.push(MsStep {
                code0,
                code_span,
                phase0,
                dphase,
                bit_sign,
                amp_scale: 1.0,
            });
        }
        prev = Some((code_delay, carrier_delay, t_tx));
    }
}

/// Satellite azimuth/elevation of `channel` at `elapsed_s`, using the same
/// light-time solution as the per-millisecond planner.
pub fn satellite_az_el(
    channel: &Channel,
    start_abs: f64,
    path: &RxPath,
    elapsed_s: f64,
) -> (f64, f64) {
    let (lat, lon, alt) = path.lla_at(elapsed_s);
    let rx = gnss_core::coords::lla_to_ecef(lat, lon, alt);
    let t_rx = start_abs + elapsed_s;
    let g = if let Some(geph) = &channel.glonass_eph {
        solve_glonass_geometry(geph, rx, t_rx, (lat, lon))
    } else {
        solve_geometry(&channel.setup.eph, rx, t_rx, (lat, lon))
    };
    (g.az, g.el)
}

/// Pseudorange delay and transmit time for every millisecond boundary.
fn plan_geometry(
    channel: &Channel,
    start_abs: f64,
    path: &RxPath,
    n_ms: usize,
) -> Vec<(f64, f64, f64)> {
    let count = n_ms + 1;
    let mut geoms = vec![(0.0, 0.0, 0.0); count];
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(MAX_PLAN_THREADS)
        .min(count.div_ceil(MIN_STEPS_PER_PLAN_THREAD));
    if threads <= 1 {
        fill_geometry(&mut geoms, 0, channel, start_abs, path);
        return geoms;
    }
    let chunk = count.div_ceil(threads);
    std::thread::scope(|scope| {
        for (index, part) in geoms.chunks_mut(chunk).enumerate() {
            let base = index * chunk;
            scope.spawn(move || fill_geometry(part, base, channel, start_abs, path));
        }
    });
    geoms
}

fn fill_geometry(
    out: &mut [(f64, f64, f64)],
    base: usize,
    channel: &Channel,
    start_abs: f64,
    path: &RxPath,
) {
    for (offset, slot) in out.iter_mut().enumerate() {
        let elapsed = (base + offset) as f64 * 1e-3;
        let (lat, lon, alt) = path.lla_at(elapsed);
        let rx = gnss_core::coords::lla_to_ecef(lat, lon, alt);
        let t_rx = start_abs + elapsed;
        let g = if let Some(geph) = &channel.glonass_eph {
            solve_glonass_geometry(geph, rx, t_rx, (lat, lon))
        } else {
            solve_geometry(&channel.setup.eph, rx, t_rx, (lat, lon))
        };
        if channel.atmo.is_off() {
            // Keep the baseline arithmetic untouched so IEEE-754 bits match.
            *slot = (g.delay, g.delay, g.t_tx);
        } else {
            let (iono, tropo) = atmo_delays_s(
                &channel.atmo,
                lat,
                lon,
                alt,
                g.az,
                g.el,
                t_rx.rem_euclid(604_800.0),
                channel.carrier_hz,
            );
            // The ionosphere delays the code (group velocity) and advances
            // the carrier; the troposphere delays both equally.
            *slot = (g.delay + tropo + iono, g.delay + tropo - iono, g.t_tx);
        }
    }
}

/// Receiver and satellite geometry sampled on the truth grid.
#[derive(Clone, Debug)]
pub struct TruthRow {
    pub elapsed_s: f64,
    pub utc: String,
    pub week: i32,
    pub tow: f64,
    pub lat: f64,
    pub lon: f64,
    pub alt: f64,
    pub ecef: [f64; 3],
    pub vel_enu: [f64; 3],
    pub system: &'static str,
    pub signal: &'static str,
    pub prn: u8,
    pub az_deg: f64,
    pub el_deg: f64,
    pub range_m: f64,
    pub range_rate_mps: f64,
    pub doppler_hz: f64,
    pub cn0_dbhz: f64,
    pub iono_m: f64,
    pub tropo_m: f64,
}

/// Build truth rows at the requested interval (seconds).
pub fn truth_rows(
    channels: &[Channel],
    start: GpsTime,
    duration: f64,
    path: &RxPath,
    interval: f64,
    leap_seconds: i32,
) -> Vec<TruthRow> {
    let steps = ((duration / interval) + 1e-9).floor() as usize;
    let mut rows = Vec::with_capacity((steps + 1) * channels.len());
    for j in 0..=steps {
        let elapsed = j as f64 * interval;
        if elapsed > duration + 1e-9 {
            break;
        }
        let (lat, lon, alt) = path.lla_at(elapsed);
        let ecef = gnss_core::coords::lla_to_ecef(lat, lon, alt);
        let vel = path.velocity_enu(elapsed);
        let t = start.add_seconds(elapsed);
        let utc = gnss_core::time::format_utc(&t, leap_seconds);
        for ch in channels {
            // The pilot component duplicates the data component's geometry.
            if ch.is_pilot {
                continue;
            }
            let g: Geometry = if let Some(geph) = &ch.glonass_eph {
                solve_glonass_geometry(geph, ecef, t.absolute(), (lat, lon))
            } else {
                solve_geometry(&ch.setup.eph, ecef, t.absolute(), (lat, lon))
            };
            let (iono_s, tropo_s) =
                atmo_delays_s(&ch.atmo, lat, lon, alt, g.az, g.el, t.tow, ch.carrier_hz);
            rows.push(TruthRow {
                elapsed_s: elapsed,
                utc: utc.clone(),
                week: t.week,
                tow: t.tow,
                lat,
                lon,
                alt,
                ecef,
                vel_enu: vel,
                system: ch.system.as_str(),
                signal: ch.signal,
                prn: ch.setup.prn,
                az_deg: g.az,
                el_deg: g.el,
                range_m: g.range,
                range_rate_mps: g.range_rate,
                doppler_hz: doppler_from_delay_rate_at(ch.carrier_hz, g.delay_rate),
                cn0_dbhz: ch.setup.cn0_dbhz,
                iono_m: iono_s * gnss_core::coords::C,
                tropo_m: tropo_s * gnss_core::coords::C,
            });
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trajectory::RxPath;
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

    fn l5_channels() -> Vec<Channel> {
        let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        build_gps_l5_channels(
            &nav,
            start,
            &path,
            0.005,
            20_460_000.0,
            18,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        )
        .unwrap()
    }

    #[test]
    fn parallel_geometry_matches_serial() {
        // >1024 ms exercises the chunked geometry grid.
        let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let eph = nav.best_for_prn(1, &start).unwrap().clone();
        let rx = gnss_core::coords::lla_to_ecef(31.2304, 121.4737, 10.0);
        let g = solve_geometry(&eph, rx, start.absolute(), (31.2304, 121.4737));
        let setup = ChannelSetup {
            prn: 1,
            eph,
            az: g.az,
            el: g.el,
            range: g.range,
            range_rate: g.range_rate,
            doppler: doppler_from_delay_rate_at(gnss_core::rinex::F_L1, g.delay_rate),
            cn0_dbhz: 45.0,
        };
        let channels = build_channels(
            vec![setup],
            &nav,
            start,
            &path,
            2.0,
            1_023_000.0,
            18,
            AtmoConfig::default(),
        )
        .unwrap();
        let channel = &channels[0];
        let n_ms = 2_000;
        let start_abs = start.absolute();
        let parallel = plan_geometry(channel, start_abs, &path, n_ms);
        let mut serial = vec![(0.0, 0.0, 0.0); n_ms + 1];
        fill_geometry(&mut serial, 0, channel, start_abs, &path);
        assert_eq!(parallel, serial);
    }

    #[test]
    fn gps_l5_builds_two_components_per_satellite() {
        let channels = l5_channels();
        assert_eq!(channels.len(), 2);
        let data = &channels[0];
        let pilot = &channels[1];
        assert_eq!(data.system, GnssSystem::Gps);
        assert_eq!(data.signal, "L5I");
        assert_eq!(pilot.signal, "L5Q");
        assert!(!data.is_pilot);
        assert!(pilot.is_pilot);
        assert_eq!(data.carrier_hz, L5_CARRIER);
        assert_eq!(pilot.carrier_hz, L5_CARRIER);
        assert_eq!(data.code_len, L5_CHIPS);
        assert_eq!(pilot.code_len, L5_CHIPS);
        assert_eq!(data.chip_rate, L5_CHIP_RATE);
        assert_eq!(pilot.chip_rate, L5_CHIP_RATE);
        assert_ne!(data.code, pilot.code);
        assert_eq!(data.carrier_phase_offset, 0.0);
        assert!((pilot.carrier_phase_offset - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!((data.steps[0].code_span - L5_CHIPS as f64).abs() < 1.0);
    }

    #[test]
    fn gps_l5_truth_rows_contain_only_the_data_component() {
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let channels = l5_channels();
        let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
        assert_eq!(rows.len(), 3);
        for row in &rows {
            assert_eq!(row.system, "GPS");
            assert_eq!(row.signal, "L5I");
            assert!(row.doppler_hz.abs() < 20_000.0);
        }
    }

    #[test]
    fn gps_l5_retime_uses_the_300_second_cnav_grid() {
        let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
        let target = gnss_core::time::GpsTime {
            week: 2190,
            tow: 100_000.0,
        };
        let retimed = nav.retimed_to(target);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let channels = build_gps_l5_channels(
            &retimed,
            target,
            &path,
            0.005,
            20_460_000.0,
            18,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        )
        .unwrap();
        let toe = channels[0].setup.eph.toe.tow;
        assert!(
            (toe - 99900.0).abs() < 1e-6,
            "toe {toe} should be on the 300 s CNAV grid"
        );
    }

    #[test]
    fn gps_l5_rejects_bad_prn_ranges() {
        assert!(gnss_core::gps_l5_codes::l5_code(33, false).is_none());
    }

    /// Minimal RINEX 3 Galileo file with one healthy record (SVID 2).
    fn galileo_sample_rinex() -> String {
        let values = [
            0.469126738608e-3,   // af0
            -0.100044417195e-10, // af1
            0.0,                 // af2
            16.0,                // IODnav
            39.0,                // Crs
            0.398838041777e-8,   // delta_n
            -0.624294238235,     // M0
            -0.736303627491e-5,  // Cuc
            0.112181392033e-1,   // e
            0.469572842121e-5,   // Cus
            0.515367499542e4,    // sqrt(A)
            0.518400000000e6,    // toe (2022-01-01 00:00 GPST)
            -0.316649675369e-7,  // Cic
            -0.103661124009e1,   // Omega0
            0.195577740669e-6,   // Cis
            0.986418769490,      // i0
            0.299750000000e3,    // Crc
            0.884087601569,      // omega
            -0.813355308085e-8,  // Omega_dot
            -0.377872882780e-9,  // i_dot
            1.0,                 // data sources
            2190.0,              // GST week
            0.0,                 // spare
            0.2,                 // SISA
            0.0,                 // health
            0.512227416039e-8,   // BGD E5a/E1
            0.0,                 // BGD E5b/E1
            0.0,
            0.0,
            0.0,
            0.0,
        ];
        let mut s = String::from(
            "     3.03           N: GNSS NAV DATA    G: GALILEO         RINEX VERSION / TYPE\n\
             \x20                                                            END OF HEADER\n",
        );
        s.push_str("E02 2022 01 01 00 00 00");
        for v in &values[..3] {
            s.push_str(&format!("{v:19.12E}"));
        }
        s.push('\n');
        for line in 0..7 {
            s.push_str("    ");
            for v in &values[3 + line * 4..3 + line * 4 + 4] {
                s.push_str(&format!("{v:19.12E}"));
            }
            s.push('\n');
        }
        s
    }

    fn e5a_channels() -> Vec<Channel> {
        let nav = RinexNav::parse_str(&galileo_sample_rinex()).unwrap();
        assert_eq!(nav.galileo.len(), 1);
        let start = from_gps_civil(2022, 1, 1, 0, 0, 0.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        build_galileo_e5a_channels(
            &nav,
            start,
            &path,
            0.005,
            20_460_000.0,
            18,
            -90.0,
            1,
            45.0,
            false,
            AtmoConfig::default(),
        )
    }

    #[test]
    fn galileo_e5a_builds_two_components_per_satellite() {
        let channels = e5a_channels();
        assert_eq!(channels.len(), 2);
        let data = &channels[0];
        let pilot = &channels[1];
        assert_eq!(data.system, GnssSystem::Galileo);
        assert_eq!(data.signal, "E5a-I");
        assert_eq!(pilot.signal, "E5a-Q");
        assert!(!data.is_pilot);
        assert!(pilot.is_pilot);
        assert_eq!(data.carrier_hz, E5A_CARRIER);
        assert_eq!(pilot.carrier_hz, E5A_CARRIER);
        assert_eq!(data.code_len, E5A_CHIPS);
        assert_eq!(pilot.code_len, E5A_CHIPS);
        assert_eq!(data.chip_rate, E5A_CHIP_RATE);
        assert_eq!(pilot.chip_rate, E5A_CHIP_RATE);
        assert_ne!(data.code, pilot.code);
        assert_eq!(data.carrier_phase_offset, 0.0);
        assert!((pilot.carrier_phase_offset - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!((data.steps[0].code_span - E5A_CHIPS as f64).abs() < 1.0);
        assert_eq!(data.steps.len(), 5);
        // The E5a-I data channel carries the 20-chip secondary code, so its
        // sign changes within a 20 ms F/NAV symbol; the pilot's CS100 code is
        // one chip per ms as well.
        assert!(matches!(data.nav, NavSource::GalileoFnavData(_)));
        assert!(matches!(
            pilot.nav,
            NavSource::GalileoPilotSecondary { chip_ms: 1.0, .. }
        ));
    }

    #[test]
    fn galileo_e5a_truth_rows_contain_only_the_data_component() {
        let start = from_gps_civil(2022, 1, 1, 0, 0, 0.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let channels = e5a_channels();
        let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
        assert_eq!(rows.len(), 3);
        for row in &rows {
            assert_eq!(row.system, "Galileo");
            assert_eq!(row.signal, "E5a-I");
            assert_eq!(row.prn, 2);
            assert!(row.doppler_hz.abs() < 20_000.0);
        }
    }

    #[test]
    fn galileo_e5a_iq_has_a_correlation_peak() {
        let channels = e5a_channels();
        let fs = 20_460_000.0;
        let total = 2 * 20_460u64;
        let file = std::env::temp_dir().join("gnss_synth_e5a_iq_test.bin");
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
        let mut acc = (0.0f64, 0.0f64);
        for s in 0..spm {
            let frac = s as f64 / spm as f64;
            let idx = ((st.code0 + st.code_span * frac).floor() as i64)
                .rem_euclid(ch.code_len as i64) as usize;
            let ph = st.phase0 + s as f64 * (st.dphase / spm as f64);
            let (sp, cp) = ph.sin_cos();
            let (i, q) = sample(s);
            let re = i * cp + q * sp;
            let im = -i * sp + q * cp;
            let replica = ch.code[idx] as f64 * st.bit_sign;
            acc.0 += re * replica;
            acc.1 += im * replica;
        }
        let peak = (acc.0 * acc.0 + acc.1 * acc.1).sqrt();
        let expected = ch.amplitude * spm as f64 * stats.scale;
        assert!(peak > 0.4 * expected, "peak {peak} expected {expected}");
        std::fs::remove_file(&file).ok();
    }

    fn l2c_channels() -> Vec<Channel> {
        let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        build_gps_l2c_channels(
            &nav,
            start,
            &path,
            0.005,
            2_046_000.0,
            18,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        )
        .unwrap()
    }

    fn l1c_channels(sample_rate: f64) -> Vec<Channel> {
        let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        build_gps_l1c_channels(
            &nav,
            start,
            &path,
            0.02,
            sample_rate,
            18,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        )
        .unwrap()
    }

    #[test]
    fn gps_l1c_builds_two_components_per_satellite() {
        let channels = l1c_channels(20_460_000.0);
        assert_eq!(channels.len(), 2);
        let data = &channels[0];
        let pilot = &channels[1];
        assert_eq!(data.system, GnssSystem::Gps);
        assert_eq!(data.signal, "L1C-D");
        assert_eq!(pilot.signal, "L1C-P");
        assert!(!data.is_pilot);
        assert!(pilot.is_pilot);
        assert_eq!(data.carrier_hz, L1C_CARRIER);
        assert_eq!(pilot.carrier_hz, L1C_CARRIER);
        assert_eq!(data.code_len, L1C_CHIPS);
        assert_eq!(pilot.code_len, L1C_CHIPS);
        assert_eq!(data.chip_rate, L1C_CHIP_RATE);
        assert_eq!(pilot.chip_rate, L1C_CHIP_RATE);
        assert_ne!(data.code, pilot.code);
        assert_eq!(data.carrier_phase_offset, 0.0);
        assert!((pilot.carrier_phase_offset - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert_eq!(data.subcarrier, Subcarrier::Boc11);
        assert_eq!(pilot.subcarrier, Subcarrier::Tmboc);
        // The 1:3 power split gives the pilot sqrt(3) times the data amplitude.
        assert!((pilot.amplitude / data.amplitude - 3f64.sqrt()).abs() < 1e-12);
        // One millisecond advances a little over 1023 chips, and the 10 ms code
        // period wraps.
        assert!((data.steps[0].code_span - 1023.0).abs() < 2.0);
        let advance = (data.steps[1].code0 - data.steps[0].code0).rem_euclid(L1C_CHIPS as f64);
        assert!(
            (advance - 1023.0).abs() < 2.0,
            "code phase did not advance by one ms: {advance}"
        );
        let wrap = (data.steps[10].code0 - data.steps[0].code0).rem_euclid(L1C_CHIPS as f64);
        assert!(
            wrap < 2.0 || wrap > L1C_CHIPS as f64 - 2.0,
            "code period did not wrap after 10 ms: {wrap}"
        );
        assert_eq!(data.steps.len(), 20);
    }

    #[test]
    fn gps_l1c_uses_boc11_at_low_sample_rates() {
        let channels = l1c_channels(5_000_000.0);
        assert_eq!(channels[0].subcarrier, Subcarrier::Boc11);
        assert_eq!(channels[1].subcarrier, Subcarrier::Boc11);
    }

    #[test]
    fn gps_l1c_truth_rows_contain_only_the_data_component() {
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let channels = l1c_channels(5_000_000.0);
        let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
        assert_eq!(rows.len(), 3);
        for row in &rows {
            assert_eq!(row.system, "GPS");
            assert_eq!(row.signal, "L1C-D");
            assert!(row.doppler_hz.abs() < 10_000.0);
        }
    }

    #[test]
    fn gps_l1c_pilot_secondary_code_changes_every_ten_ms() {
        let channels = l1c_channels(5_000_000.0);
        let pilot = &channels[1];
        match &pilot.nav {
            NavSource::GalileoPilotSecondary { code, chip_ms } => {
                assert_eq!(code.len(), 1800);
                assert_eq!(*chip_ms, 10.0);
            }
            other => panic!("expected pilot secondary source, got {other:?}"),
        }
        // The secondary code is held for ten 1 ms steps.  Over 20 ms there are
        // at most three chip transitions, and they are exactly 10 ms apart
        // (the absolute phase is shifted by the propagation delay).
        let changes: Vec<usize> = pilot
            .steps
            .windows(2)
            .enumerate()
            .filter(|(_, pair)| pair[0].bit_sign != pair[1].bit_sign)
            .map(|(i, _)| i)
            .collect();
        assert!(changes.len() <= 3, "changes at {changes:?}");
        for pair in changes.windows(2) {
            assert_eq!(pair[1] - pair[0], 10, "changes at {changes:?}");
        }
    }

    #[test]
    fn gps_l1c_data_uses_cnav2() {
        let channels = l1c_channels(5_000_000.0);
        assert!(matches!(channels[0].nav, NavSource::GpsL1cData(_)));
    }

    #[test]
    fn gps_l2c_builds_one_component_per_satellite() {
        let channels = l2c_channels();
        assert_eq!(channels.len(), 1);
        let ch = &channels[0];
        assert_eq!(ch.system, GnssSystem::Gps);
        assert_eq!(ch.signal, "L2C");
        assert!(!ch.is_pilot);
        assert_eq!(ch.carrier_hz, L2C_CARRIER);
        assert_eq!(ch.code_len, L2C_COMPOSITE_SLOTS);
        assert_eq!(ch.chip_rate, L2C_CHIP_RATE);
        assert_eq!(ch.data_chip_parity, Some(L2C_CM_SLOT_PARITY));
        assert!(matches!(ch.nav, NavSource::GpsL2cData(_)));
        // Composite code: even slots CM, odd slots CL.
        let cm = gnss_core::gps_l2c_codes::l2c_cm_code(ch.setup.prn).unwrap();
        let cl = gnss_core::gps_l2c_codes::l2c_cl_code(ch.setup.prn).unwrap();
        assert_eq!(ch.code[0], cm[0]);
        assert_eq!(ch.code[1], cl[0]);
        assert_eq!(ch.code[2 * 10_230], cm[0]);
        assert_ne!(ch.code[1 + 2 * 10_230], cl[0]);
        // One millisecond advances ~1023 chip slots.
        assert!((ch.steps[0].code_span - L2C_CHIP_RATE * 1e-3).abs() < 1.0);
        assert_eq!(ch.steps.len(), 5);
    }

    #[test]
    fn gps_l2c_truth_rows_use_the_l2c_signal_name() {
        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let channels = l2c_channels();
        let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
        assert_eq!(rows.len(), 3);
        for row in &rows {
            assert_eq!(row.system, "GPS");
            assert_eq!(row.signal, "L2C");
            assert!(row.doppler_hz.abs() < 10_000.0);
        }
    }

    #[test]
    fn gps_l2c_uses_the_twelve_second_cnav_framing() {
        let channels = l2c_channels();
        match &channels[0].nav {
            NavSource::GpsL2cData(nav) => {
                assert_eq!(nav.timing(), gnss_core::cnav::CNAV_L2C_TIMING);
                assert_eq!(nav.timing().message_seconds, 12.0);
                assert_eq!(nav.timing().symbol_rate, 50.0);
            }
            other => panic!("expected L2C CNAV source, got {other:?}"),
        }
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

    fn b2a_channels() -> Vec<Channel> {
        let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
        let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        build_beidou_b2a_channels(
            &nav,
            start,
            &path,
            0.010,
            20_460_000.0,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        )
    }

    #[test]
    fn b2a_builds_data_and_pilot_components() {
        let channels = b2a_channels();
        assert_eq!(channels.len(), 2);
        let data = &channels[0];
        let pilot = &channels[1];
        assert_eq!(data.system, GnssSystem::Beidou);
        assert_eq!(data.signal, "B2a-D");
        assert_eq!(pilot.signal, "B2a-P");
        assert!(!data.is_pilot);
        assert!(pilot.is_pilot);
        assert_eq!(data.carrier_hz, B2A_CARRIER);
        assert_eq!(pilot.carrier_hz, B2A_CARRIER);
        assert_eq!(data.code_len, B2A_CHIPS);
        assert_eq!(data.chip_rate, B2A_CHIP_RATE);
        assert_eq!(data.carrier_phase_offset, 0.0);
        assert!((pilot.carrier_phase_offset - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!(matches!(data.nav, NavSource::B2aData(_)));
        assert!(matches!(pilot.nav, NavSource::GalileoPilotSecondary { .. }));
        // Equal power split between the two components.
        assert!((data.amplitude - pilot.amplitude).abs() < 1e-12);
        let expected = (10f64.powf(45.0 / 10.0) / 20_460_000.0).sqrt();
        assert!((data.amplitude - expected).abs() < 1e-12);
        // 10230 chips per millisecond, minus the delay-rate contribution.
        assert!((data.steps[0].code_span - B2A_CHIP_RATE * 1e-3).abs() < 1.0);
        assert_eq!(data.steps.len(), 10);
        // B-CNAV2 toe/toc must sit on the 300 s broadcast grid.
        let bdt_toe = BeidouEph::bdt_sow(data.setup.eph.toe);
        assert!((bdt_toe / 300.0 - (bdt_toe / 300.0).round()).abs() < 1e-9);
    }

    #[test]
    fn b2a_aligns_the_ephemeris_to_the_300_second_grid() {
        let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
        let mut eph = nav.beidou[0].clone();
        // Move toe 100 s off the B-CNAV2 grid.
        eph.toe = gnss_core::time::GpsTime {
            week: eph.toe.week,
            tow: eph.toe.tow + 100.0,
        };
        let aligned = align_b2a_time(&eph);
        let sow = BeidouEph::bdt_sow(aligned.toe);
        assert!((sow - (sow / 300.0).round() * 300.0).abs() < 1e-6);
        // The broadcast toe field now matches the orbit-model reference time.
        assert_eq!(
            (sow / 300.0).round() as i64,
            (BeidouEph::bdt_sow(eph.toe) / 300.0).round() as i64
        );
    }

    fn b2b_channels() -> Vec<Channel> {
        let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
        let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        build_beidou_b2b_channels(
            &nav,
            start,
            &path,
            0.010,
            20_460_000.0,
            18,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        )
    }

    #[test]
    fn b2b_builds_one_data_component_per_satellite() {
        let channels = b2b_channels();
        assert_eq!(channels.len(), 1, "B2b has no pilot component");
        let ch = &channels[0];
        assert_eq!(ch.system, GnssSystem::Beidou);
        assert_eq!(ch.signal, "B2b-D");
        assert!(!ch.is_pilot);
        assert_eq!(ch.carrier_hz, B2B_CARRIER);
        assert_eq!(ch.code_len, B2B_CHIPS);
        assert_eq!(ch.chip_rate, B2B_CHIP_RATE);
        assert_eq!(ch.carrier_phase_offset, 0.0);
        assert!(matches!(ch.nav, NavSource::B2bData(_)));
        // One BPSK component carries the whole satellite power.
        let expected = (2.0 * 10f64.powf(45.0 / 10.0) / 20_460_000.0).sqrt();
        assert!((ch.amplitude - expected).abs() < 1e-12);
        // 10230 chips per millisecond, minus the delay-rate contribution.
        assert!((ch.steps[0].code_span - B2B_CHIP_RATE * 1e-3).abs() < 1.0);
        assert_eq!(ch.steps.len(), 10);
        // B-CNAV3 toe/toc must sit on the 300 s broadcast grid.
        let bdt_toe = BeidouEph::bdt_sow(ch.setup.eph.toe);
        assert!((bdt_toe / 300.0 - (bdt_toe / 300.0).round()).abs() < 1e-9);
    }

    #[test]
    fn b2b_truth_rows_only_include_the_data_component() {
        let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let channels = b2b_channels();
        let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
        assert_eq!(rows.len(), 3);
        for row in &rows {
            assert_eq!(row.system, "BeiDou");
            assert_eq!(row.signal, "B2b-D");
            assert!(row.doppler_hz.abs() < 10_000.0);
            // Doppler is computed at the B2b carrier, not the B1I carrier.
            let expected = -B2B_CARRIER * row.range_rate_mps / gnss_core::coords::C;
            assert!((row.doppler_hz - expected).abs() < 40.0);
        }
    }

    #[test]
    fn b2b_uses_the_one_second_bcnav3_symbol_rate() {
        let channels = b2b_channels();
        match &channels[0].nav {
            NavSource::B2bData(nav) => {
                // The generator exposes the symbol rate through its constant;
                // 1000 sps means exactly one symbol per 1 ms code period.
                assert_eq!(gnss_core::bcnav3::B2B_SYMBOL_RATE, 1000.0);
                assert_eq!(gnss_core::bcnav3::B2B_FRAME_SECONDS, 1.0);
                let _ = nav;
            }
            other => panic!("expected B2b data source, got {other:?}"),
        }
    }

    #[test]
    fn b2a_truth_rows_only_include_the_data_component() {
        let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let channels = b2a_channels();
        let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
        assert_eq!(rows.len(), 3);
        for row in &rows {
            assert_eq!(row.system, "BeiDou");
            assert_eq!(row.signal, "B2a-D");
            assert!(row.doppler_hz.abs() < 10_000.0);
            // Doppler is computed at the B2a carrier, not the B1I carrier.
            let expected = -B2A_CARRIER * row.range_rate_mps / gnss_core::coords::C;
            assert!((row.doppler_hz - expected).abs() < 40.0);
        }
    }

    fn b1c_channels(sample_rate: f64) -> Vec<Channel> {
        let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
        let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        build_beidou_b1c_channels(
            &nav,
            start,
            &path,
            0.010,
            sample_rate,
            18,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        )
    }

    #[test]
    fn b1c_builds_data_and_pilot_components() {
        let channels = b1c_channels(20_460_000.0);
        assert_eq!(channels.len(), 2);
        let data = &channels[0];
        let pilot = &channels[1];
        assert_eq!(data.system, GnssSystem::Beidou);
        assert_eq!(data.signal, "B1C-D");
        assert_eq!(pilot.signal, "B1C-P");
        assert!(!data.is_pilot);
        assert!(pilot.is_pilot);
        assert_eq!(data.carrier_hz, B1C_CARRIER);
        assert_eq!(pilot.carrier_hz, B1C_CARRIER);
        assert_eq!(data.code_len, B1C_CHIPS);
        assert_eq!(pilot.code_len, B1C_CHIPS);
        assert_eq!(data.chip_rate, B1C_CHIP_RATE);
        assert_eq!(data.carrier_phase_offset, 0.0);
        assert!((pilot.carrier_phase_offset - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert_eq!(data.subcarrier, Subcarrier::Boc11);
        assert_eq!(pilot.subcarrier, Subcarrier::Qmboc);
        assert!(matches!(data.nav, NavSource::B1cData(_)));
        assert!(matches!(pilot.nav, NavSource::GalileoPilotSecondary { .. }));
        // ICD power split 1/4 data : 3/4 pilot; the QMBOC sub-carrier has unit
        // mean power, so A^2 is proportional to the component power.
        let cn0 = 10f64.powf(45.0 / 10.0);
        assert!((data.amplitude - (0.5 * cn0 / 20_460_000.0).sqrt()).abs() < 1e-12);
        assert!((pilot.amplitude - (1.5 * cn0 / 20_460_000.0).sqrt()).abs() < 1e-12);
        assert!(
            (pilot.amplitude * pilot.amplitude / (data.amplitude * data.amplitude) - 3.0).abs()
                < 1e-12
        );
        // 10230 chips per 10 ms code period, minus the delay-rate term.
        assert!((data.steps[0].code_span - B1C_CHIP_RATE * 1e-3).abs() < 1.0);
        assert_eq!(data.steps.len(), 10);
        // B-CNAV1 toe/toc sit on the 300 s BDT grid.
        let bdt_toe = BeidouEph::bdt_sow(data.setup.eph.toe);
        assert!((bdt_toe / 300.0 - (bdt_toe / 300.0).round()).abs() < 1e-9);
    }

    #[test]
    fn b1c_uses_boc11_at_low_sample_rates() {
        let channels = b1c_channels(5_000_000.0);
        assert_eq!(channels[0].subcarrier, Subcarrier::Boc11);
        assert_eq!(channels[1].subcarrier, Subcarrier::Boc11);
    }

    #[test]
    fn b1c_truth_rows_only_include_the_data_component() {
        let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let channels = b1c_channels(5_000_000.0);
        let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
        assert_eq!(rows.len(), 3);
        for row in &rows {
            assert_eq!(row.system, "BeiDou");
            assert_eq!(row.signal, "B1C-D");
            assert!(row.doppler_hz.abs() < 10_000.0);
            let expected = -B1C_CARRIER * row.range_rate_mps / gnss_core::coords::C;
            assert!((row.doppler_hz - expected).abs() < 40.0);
        }
    }

    #[test]
    fn b1c_pilot_uses_ten_ms_secondary_chips() {
        let channels = b1c_channels(5_000_000.0);
        let pilot = &channels[1];
        match &pilot.nav {
            NavSource::GalileoPilotSecondary { code, chip_ms } => {
                assert_eq!(code.len(), 1800);
                assert_eq!(*chip_ms, 10.0);
            }
            other => panic!("expected pilot secondary code, got {other:?}"),
        }
        // A secondary chip spans ten 1 ms steps, so at most one transition
        // can fall inside any ten-step window.
        let changes = (1..10)
            .filter(|&k| pilot.steps[k].bit_sign != pilot.steps[k - 1].bit_sign)
            .count();
        assert!(
            changes <= 1,
            "secondary chip changed {changes} times in 10 ms"
        );
    }

    #[test]
    fn b1c_data_symbols_are_ten_ms_long() {
        let channels = b1c_channels(5_000_000.0);
        let data = &channels[0];
        let changes = (1..10)
            .filter(|&k| data.steps[k].bit_sign != data.steps[k - 1].bit_sign)
            .count();
        assert!(
            changes <= 1,
            "B-CNAV1 symbol changed {changes} times in 10 ms"
        );
    }

    const SAMPLE_RINEX_GLO: &str = "\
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

    fn glonass_channels() -> Vec<Channel> {
        let nav = RinexNav::parse_str(SAMPLE_RINEX_GLO).unwrap();
        let start = gnss_core::time::utc_str_to_gps("2024-01-10T23:45:00Z", 18).unwrap();
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        build_glonass_channels(
            &nav,
            start,
            &path,
            0.01,
            10_000_000.0,
            18,
            -90.0,
            4,
            45.0,
            AtmoConfig::default(),
        )
    }

    #[test]
    fn glonass_builds_one_fdma_channel_per_satellite() {
        let channels = glonass_channels();
        assert_eq!(channels.len(), 1);
        let ch = &channels[0];
        assert_eq!(ch.system, GnssSystem::Glonass);
        assert_eq!(ch.signal, "G1 C/A");
        assert_eq!(ch.code_len, GLONASS_CHIPS);
        assert_eq!(ch.chip_rate, GLONASS_CHIP_RATE);
        assert_eq!(ch.code.len(), GLONASS_CHIPS);
        assert!(ch.glonass_eph.is_some());
        assert!(matches!(ch.nav, NavSource::GlonassData(_)));
        // Slot 1 uses frequency channel +1 in the RINEX record.
        assert!((ch.carrier_hz - 1_602_562_500.0).abs() < 1e-6);
        assert!((ch.baseband_offset_hz - 562_500.0).abs() < 1e-6);
        // 511 chips per millisecond at 10 Msps: the code span is ~511 chips.
        assert!((ch.steps[0].code_span - 511.0).abs() < 1.0);
        // The per-ms phase advance carries the FDMA offset plus the Doppler.
        let implied = ch.steps[0].dphase / (std::f64::consts::TAU * 1e-3);
        assert!((implied - ch.baseband_offset_hz).abs() < 10_000.0);
    }

    #[test]
    fn glonass_truth_rows_use_the_glonass_solver() {
        let channels = glonass_channels();
        let start = gnss_core::time::utc_str_to_gps("2024-01-10T23:45:00Z", 18).unwrap();
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
        assert_eq!(rows.len(), 3);
        for row in &rows {
            assert_eq!(row.system, "GLONASS");
            assert_eq!(row.signal, "G1 C/A");
            assert_eq!(row.prn, 1);
            assert!(row.doppler_hz.abs() < 10_000.0);
            assert!((17.0e6..33.0e6).contains(&row.range_m));
        }
    }

    #[test]
    fn glonass_g2_builds_l2_fdma_channels() {
        let nav = RinexNav::parse_str(SAMPLE_RINEX_GLO).unwrap();
        let start = gnss_core::time::utc_str_to_gps("2024-01-10T23:45:00Z", 18).unwrap();
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let channels = build_glonass_g2_channels(
            &nav,
            start,
            &path,
            0.01,
            10_000_000.0,
            18,
            -90.0,
            4,
            45.0,
            AtmoConfig::default(),
        );
        assert_eq!(channels.len(), 1);
        let ch = &channels[0];
        assert_eq!(ch.system, GnssSystem::Glonass);
        assert_eq!(ch.signal, "G2 C/A");
        assert_eq!(ch.code_len, GLONASS_CHIPS);
        assert_eq!(ch.chip_rate, GLONASS_CHIP_RATE);
        assert!(matches!(ch.nav, NavSource::GlonassData(_)));
        // Slot 1 uses frequency channel k = +1 -> 1246 MHz + 0.4375 MHz.
        assert!((ch.carrier_hz - 1_246_437_500.0).abs() < 1e-6);
        assert!((ch.baseband_offset_hz - 437_500.0).abs() < 1e-6);
        let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].system, "GLONASS");
        assert_eq!(rows[0].signal, "G2 C/A");
    }

    #[test]
    fn b2i_prefers_bds2_sv_6_to_18_and_reuses_b1i_d1() {
        let mut nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
        // Add a BDS-2 SV (C08) with identical orbit so both are visible, and
        // verify SV 6..=18 is preferred over BDS-3 C19 when max_satellites = 1.
        let mut bds2 = nav.beidou[0].clone();
        bds2.svid = 8;
        nav.beidou.push(bds2);
        let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let channels = build_beidou_b2i_channels(
            &nav,
            start,
            &path,
            0.010,
            4_092_000.0,
            -90.0,
            1,
            45.0,
            AtmoConfig::default(),
        );
        assert_eq!(channels.len(), 1);
        let ch = &channels[0];
        assert_eq!(ch.setup.prn, 8);
        assert_eq!(ch.system, GnssSystem::Beidou);
        assert_eq!(ch.signal, "B2I");
        assert_eq!(ch.carrier_hz, B2I_CARRIER);
        assert_eq!(ch.code_len, B1I_CHIPS);
        assert_eq!(ch.chip_rate, B1I_CHIP_RATE);
        assert!(matches!(ch.nav, NavSource::BeidouData(_)));
        let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].system, "BeiDou");
        assert_eq!(rows[0].signal, "B2I");
        let expected_dop = -B2I_CARRIER * rows[0].range_rate_mps / gnss_core::coords::C;
        assert!((rows[0].doppler_hz - expected_dop).abs() < 40.0);
    }

    fn gps_channel_at(atmo: AtmoConfig, start: GpsTime) -> (Channel, RxPath) {
        let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
        let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
        let eph = nav.best_for_prn(1, &start).unwrap().clone();
        let rx = gnss_core::coords::lla_to_ecef(31.2304, 121.4737, 10.0);
        let g = solve_geometry(&eph, rx, start.absolute(), (31.2304, 121.4737));
        let setup = ChannelSetup {
            prn: 1,
            eph,
            az: g.az,
            el: g.el,
            range: g.range,
            range_rate: g.range_rate,
            doppler: doppler_from_delay_rate_at(gnss_core::rinex::F_L1, g.delay_rate),
            cn0_dbhz: 45.0,
        };
        let channels =
            build_channels(vec![setup], &nav, start, &path, 0.02, 5_000_000.0, 18, atmo).unwrap();
        (channels.into_iter().next().unwrap(), path)
    }

    fn steps_equal(a: &[MsStep], b: &[MsStep]) -> bool {
        a.len() == b.len()
            && a.iter().zip(b).all(|(x, y)| {
                x.code0.to_bits() == y.code0.to_bits()
                    && x.code_span.to_bits() == y.code_span.to_bits()
                    && x.phase0.to_bits() == y.phase0.to_bits()
                    && x.dphase.to_bits() == y.dphase.to_bits()
                    && x.bit_sign.to_bits() == y.bit_sign.to_bits()
            })
    }

    #[test]
    fn disabled_atmosphere_is_bit_identical() {
        let start = from_gps_civil(2022, 1, 1, 4, 56, 0.0);
        let (default_off, _) = gps_channel_at(AtmoConfig::default(), start);
        let with_params = AtmoConfig {
            iono: IonoModel::Off,
            tropo: gnss_core::atmo::TropoModel::Off,
            iono_params: gnss_core::rinex::IonoParams::default_daytime(),
        };
        let (explicit_off, _) = gps_channel_at(with_params, start);
        assert!(steps_equal(&default_off.steps, &explicit_off.steps));
    }

    #[test]
    fn klobuchar_delays_code_and_advances_carrier() {
        let start = from_gps_civil(2022, 1, 1, 4, 56, 0.0);
        let (channel, path) = gps_channel_at(
            AtmoConfig {
                iono: IonoModel::Klobuchar,
                tropo: gnss_core::atmo::TropoModel::Off,
                iono_params: gnss_core::rinex::IonoParams::default(),
            },
            start,
        );
        let geoms = plan_geometry(&channel, start.absolute(), &path, 2);
        let (lat, lon, alt) = path.lla_at(0.0);
        let rx = gnss_core::coords::lla_to_ecef(lat, lon, alt);
        let g = solve_geometry(&channel.setup.eph, rx, start.absolute(), (lat, lon));
        let (iono, tropo) = atmo_delays_s(
            &channel.atmo,
            lat,
            lon,
            alt,
            g.az,
            g.el,
            start.absolute().rem_euclid(604_800.0),
            channel.carrier_hz,
        );
        assert!(iono > 0.0);
        assert_eq!(tropo, 0.0);
        assert_eq!(geoms[0].0, g.delay + tropo + iono);
        assert_eq!(geoms[0].1, g.delay + tropo - iono);
        assert!(geoms[0].0 > geoms[0].1);
    }

    #[test]
    fn saastamoinen_shifts_code_and_carrier_identically() {
        let start = from_gps_civil(2022, 1, 1, 4, 56, 0.0);
        let (channel, path) = gps_channel_at(
            AtmoConfig {
                iono: IonoModel::Off,
                tropo: gnss_core::atmo::TropoModel::Saastamoinen,
                iono_params: gnss_core::rinex::IonoParams::default(),
            },
            start,
        );
        let geoms = plan_geometry(&channel, start.absolute(), &path, 2);
        let (lat, lon, alt) = path.lla_at(0.0);
        let rx = gnss_core::coords::lla_to_ecef(lat, lon, alt);
        let g = solve_geometry(&channel.setup.eph, rx, start.absolute(), (lat, lon));
        let (iono, tropo) = atmo_delays_s(
            &channel.atmo,
            lat,
            lon,
            alt,
            g.az,
            g.el,
            start.absolute().rem_euclid(604_800.0),
            channel.carrier_hz,
        );
        assert_eq!(iono, 0.0);
        assert!(tropo > 0.0);
        assert_eq!(geoms[0].0, g.delay + tropo + iono);
        assert_eq!(geoms[0].1, g.delay + tropo - iono);
        assert_eq!(geoms[0].0, geoms[0].1);
        assert!(geoms[0].0 > g.delay);
    }

    #[test]
    fn atmosphere_is_reported_in_truth_rows() {
        let start = from_gps_civil(2022, 1, 1, 4, 56, 0.0);
        let (channel, path) = gps_channel_at(
            AtmoConfig {
                iono: IonoModel::Klobuchar,
                tropo: gnss_core::atmo::TropoModel::Saastamoinen,
                iono_params: gnss_core::rinex::IonoParams::default(),
            },
            start,
        );
        let rows = truth_rows(&[channel], start, 0.2, &path, 0.1, 18);
        assert_eq!(rows.len(), 3);
        for r in &rows {
            assert!(r.iono_m > 0.0 && r.iono_m < 100.0, "iono_m {}", r.iono_m);
            assert!(
                r.tropo_m > 1.0 && r.tropo_m < 500.0,
                "tropo_m {}",
                r.tropo_m
            );
        }
    }

    #[test]
    fn klobuchar_broadcasts_effective_params_in_sf4_page18() {
        use gnss_core::lnav::decode_subframe;

        let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        // GPS LNAV SF4 page 18 occurs when (frame_index + prn) % 25 == 17.
        let (mut channel, _) = gps_channel_at(
            AtmoConfig {
                iono: IonoModel::Klobuchar,
                tropo: gnss_core::atmo::TropoModel::Off,
                iono_params: gnss_core::rinex::IonoParams::default(),
            },
            start,
        );
        let NavSource::Gps(nav) = &mut channel.nav else {
            panic!("expected GPS LNAV");
        };
        let sf4_start = 2190.0 * 604_800.0 + 480.0 + 18.0;
        let mut bits = [0u8; gnss_core::lnav::BITS_PER_SUBFRAME];
        for (i, bit) in bits.iter_mut().enumerate() {
            *bit = nav.bit_at(sf4_start + i as f64 * 0.02);
        }
        let w = decode_subframe(&bits).unwrap();
        let alpha0 = (((w[2] >> 8) & 0xFF) as i32) as f64;
        let alpha0 = if (alpha0 as i32) & 0x80 != 0 {
            (alpha0 as i32 - 256) as f64
        } else {
            alpha0
        } * 2f64.powi(-30);
        let expected = gnss_core::rinex::IonoParams::default_daytime().alpha[0];
        assert!((alpha0 - expected).abs() < 2f64.powi(-30));
        assert_ne!(alpha0, 0.0);
    }
}
