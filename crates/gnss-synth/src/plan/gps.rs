//! GPS L1 C/A, L5, L2C and L1C channel planning.

use anyhow::{bail, Result};
use gnss_core::atmo::{AtmoConfig, IonoModel};
use gnss_core::ca::{ca_code, CA_CHIPS, CA_CHIP_RATE};
use gnss_core::cnav::{CnavMessage, CNAV_L2C_TIMING};
use gnss_core::cnav2::Cnav2Message;
use gnss_core::gps_l2c_codes::{
    l2c_composite_code, L2C_CARRIER, L2C_CHIP_RATE, L2C_CM_SLOT_PARITY, L2C_COMPOSITE_SLOTS,
};
use gnss_core::gps_l5_codes::{l5_code, L5Q_NH20, L5_CARRIER, L5_CHIPS, L5_CHIP_RATE};
use gnss_core::l1c_codes::{l1c_code, l1c_pilot_secondary, L1C_CARRIER, L1C_CHIPS, L1C_CHIP_RATE};
use gnss_core::lnav::{Almanac, NavMessage};
use gnss_core::orbit::{doppler_from_delay_rate_at, solve_geometry};
use gnss_core::rinex::{RinexNav, UtcParams};
use gnss_core::time::GpsTime;

use super::common::{plan_channel, Channel, ChannelSetup, GnssSystem, NavSource, Subcarrier};
use crate::trajectory::RxPath;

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
