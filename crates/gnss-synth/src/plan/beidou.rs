//! BeiDou B1I, B3I, B2I, B2a, B1C and B2b channel planning.

use gnss_core::atmo::AtmoConfig;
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
use gnss_core::orbit::{doppler_from_delay_rate_at, solve_geometry};
use gnss_core::rinex::{RinexNav, UtcParams};
use gnss_core::time::GpsTime;

use super::common::{plan_channel, Channel, ChannelSetup, GnssSystem, NavSource, Subcarrier};
use crate::trajectory::RxPath;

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
pub(super) fn align_b2a_time(eph: &BeidouEph) -> BeidouEph {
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
