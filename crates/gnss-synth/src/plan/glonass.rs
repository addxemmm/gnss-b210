//! GLONASS G1 and G2 FDMA channel planning.

use gnss_core::atmo::AtmoConfig;
use gnss_core::glonass::{
    glonass_carrier_hz, glonass_l2_carrier_hz, solve_glonass_geometry, GlonassEph,
    GLONASS_L1_FREQ_HZ, GLONASS_L2_FREQ_HZ,
};
use gnss_core::glonass_codes::{glonass_code, GLONASS_CHIPS, GLONASS_CHIP_RATE};
use gnss_core::gnav::GlonassNav;
use gnss_core::orbit::doppler_from_delay_rate_at;
use gnss_core::rinex::RinexNav;
use gnss_core::time::GpsTime;

use super::common::{plan_channel, Channel, ChannelSetup, GnssSystem, NavSource, Subcarrier};
use crate::trajectory::RxPath;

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
