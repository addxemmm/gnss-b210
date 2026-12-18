//! Galileo E1, E5b and E5a channel planning.

use gnss_core::atmo::AtmoConfig;
use gnss_core::fnav::FnavMessage;
use gnss_core::galileo::{
    GalileoAlmanac, GalileoEph, GalileoUtc, InavMessage, E1_CHIPS, E1_CHIP_RATE, E5A_CARRIER,
    E5A_CHIPS, E5A_CHIP_RATE, E5B_CARRIER, E5B_CHIPS, E5B_CHIP_RATE,
};
use gnss_core::galileo_codes::{
    e1_code, e1c_secondary, e5a_code, e5a_pilot_secondary, e5b_code, e5b_pilot_secondary,
};
use gnss_core::orbit::{doppler_from_delay_rate_at, solve_geometry};
use gnss_core::rinex::RinexNav;
use gnss_core::time::GpsTime;

use super::common::{plan_channel, Channel, ChannelSetup, GnssSystem, NavSource, Subcarrier};
use crate::trajectory::RxPath;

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
