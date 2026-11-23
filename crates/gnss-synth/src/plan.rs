//! Signal planning: satellite selection and per-millisecond phase/code state.
//!
//! The carrier and code are advanced by two-point interpolation between
//! consecutive 1 ms epochs.  These epochs are derived from the light-time
//! solution, so code phase, Doppler and data bits are all consistent with the
//! broadcast ephemeris.

use anyhow::{bail, Result};
use gnss_core::ca::{ca_code, CA_CHIPS, CA_CHIP_RATE};
use gnss_core::lnav::NavMessage;
use gnss_core::orbit::{doppler_from_delay_rate, solve_geometry, Geometry};
use gnss_core::rinex::{Ephemeris, RinexNav, UtcParams, F_L1};
use gnss_core::time::GpsTime;

use crate::trajectory::RxPath;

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

/// Per-millisecond signal state for one satellite.
#[derive(Clone, Copy, Debug)]
pub struct MsStep {
    /// Code phase at the start of the millisecond (chips, 0..1023).
    pub code0: f64,
    /// Code phase advance over the millisecond (chips, ~1023).
    pub code_span: f64,
    /// Carrier phase at the start of the millisecond (rad, 0..2pi).
    pub phase0: f64,
    /// Carrier phase advance over the millisecond (rad; includes the
    /// 1.57542e9-cycle integer part so the NCO keeps the true Doppler).
    pub dphase: f64,
    /// Data bit polarity: +1 for bit 0, -1 for bit 1.
    pub bit_sign: f64,
}

/// A fully planned satellite channel.
#[derive(Clone, Debug)]
pub struct Channel {
    pub setup: ChannelSetup,
    pub nav: NavMessage,
    pub code: [i8; CA_CHIPS],
    /// Relative amplitude (noise sigma is 1.0 in the float domain).
    pub amplitude: f64,
    pub steps: Vec<MsStep>,
}

/// Select visible, healthy satellites at the scenario start.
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
            doppler: doppler_from_delay_rate(g.delay_rate),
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

/// Build the LNAV encoder and C/A code for each selected satellite, and
/// pre-compute the per-millisecond phase plan.
pub fn build_channels(
    setups: Vec<ChannelSetup>,
    nav: &RinexNav,
    start: GpsTime,
    path: &RxPath,
    duration: f64,
    sample_rate: f64,
    leap_seconds: i32,
) -> Result<Vec<Channel>> {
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
    for setup in setups {
        let code =
            ca_code(setup.prn).map_err(|e| anyhow::anyhow!("C/A code generation failed: {e}"))?;
        // CN0 is referenced to the unit-variance noise used by the synthesizer:
        // sigma_iq = 1, so A^2 = 2 * CN0 / fs  (complex baseband).
        let cn0_linear = 10f64.powf(setup.cn0_dbhz / 10.0);
        let amplitude = (2.0 * cn0_linear / sample_rate).sqrt();
        let nav_msg = NavMessage::new(setup.eph.clone(), utc, iono, setup.eph.week);
        let mut channel = Channel {
            setup,
            nav: nav_msg,
            code,
            amplitude,
            steps: Vec::with_capacity(n_ms),
        };
        plan_channel(&mut channel, start, path, n_ms);
        channels.push(channel);
    }
    Ok(channels)
}

fn plan_channel(channel: &mut Channel, start: GpsTime, path: &RxPath, n_ms: usize) {
    let start_abs = start.absolute();
    let mut prev: Option<(f64, f64)> = None; // (pseudorange delay, tx time)
    for k in 0..=n_ms {
        let elapsed = k as f64 * 1e-3;
        let (lat, lon, alt) = path.lla_at(elapsed);
        let rx = gnss_core::coords::lla_to_ecef(lat, lon, alt);
        let t_rx = start_abs + elapsed;
        let g = solve_geometry(&channel.setup.eph, rx, t_rx, (lat, lon));
        if let Some((delay0, tx0)) = prev {
            // Received baseband carrier phase is -2*pi*f_c*tau, so only the
            // *change* in propagation delay produces the Doppler; the 1 ms of
            // receiver time is not added to the carrier phase.
            let delay_delta = g.delay - delay0;
            // Code phase is f_ca*(t - tau); over one millisecond the code
            // advances 1023 chips minus the delay-rate contribution.
            let d_delay = 1e-3 - delay_delta;
            let code0 = (-CA_CHIP_RATE * delay0).rem_euclid(CA_CHIPS as f64);
            let code_span = CA_CHIP_RATE * d_delay;
            let phase0 = (-std::f64::consts::TAU * F_L1 * delay0).rem_euclid(std::f64::consts::TAU);
            let dphase = -std::f64::consts::TAU * F_L1 * delay_delta;
            let bit = channel.nav.bit_at(tx0 + 1.0e-3);
            channel.steps.push(MsStep {
                code0,
                code_span,
                phase0,
                dphase,
                bit_sign: if bit == 0 { -1.0 } else { 1.0 },
            });
        }
        prev = Some((g.delay, g.t_tx));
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
            let g: Geometry = solve_geometry(&ch.setup.eph, ecef, t.absolute(), (lat, lon));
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
                prn: ch.setup.prn,
                az_deg: g.az,
                el_deg: g.el,
                range_m: g.range,
                range_rate_mps: g.range_rate,
                doppler_hz: doppler_from_delay_rate(g.delay_rate),
                cn0_dbhz: ch.setup.cn0_dbhz,
                // No ionospheric/tropospheric delay is modelled yet.
                iono_m: 0.0,
                tropo_m: 0.0,
            });
        }
    }
    rows
}
