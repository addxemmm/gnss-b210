//! QZSS L1 C/A channel planning.

use anyhow::{bail, Result};
use gnss_core::atmo::{AtmoConfig, IonoModel};
use gnss_core::ca::{ca_code_qzss, CA_CHIPS, CA_CHIP_RATE};
use gnss_core::lnav::{Almanac, NavMessage};
use gnss_core::orbit::{doppler_from_delay_rate_at, solve_geometry};
use gnss_core::rinex::{RinexNav, UtcParams};
use gnss_core::time::GpsTime;

use super::common::{plan_channel, Channel, ChannelSetup, GnssSystem, NavSource, Subcarrier};
use crate::trajectory::RxPath;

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
