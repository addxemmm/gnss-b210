//! GLONASS L1 C/A ephemeris, orbit propagation and time system.
//!
//! GLONASS broadcasts a PZ-90 ECEF state vector (position, velocity and
//! lunisolar acceleration) at the reference epoch `tb`, not Keplerian elements.
//! The satellite position is obtained by numerically integrating the GLONASS
//! equations of motion (ICD Edition 5.1, Appendix A.3.1; the same RK4 scheme
//! used by RTKLIB/GNSS-SDR, including the J2 term and the rotating-frame
//! Coriolis terms).
//!
//! GLONASS system time is UTC(SU) + 3 h.  This module converts the UTC epochs
//! found in RINEX `R` records into both the GLONASS time-of-day used by the
//! navigation message and an absolute GPS time used internally by the
//! synthesizer.
//!
//! The broadcast state is expressed in PZ-90.  GNSS-SDR/RTKLIB interpret those
//! coordinates directly as ECEF WGS84 (no Helmert transform); this module does
//! the same so the generated truth and the receiver's PVT use one frame.  The
//! PZ-90/WGS84 difference is a few metres and is visible in the ~10 m vertical
//! residual of the 2026-11-25 validation (together with the unmodelled
//! ionosphere/troposphere).

use crate::coords::{az_el, norm, rotate_z_neg, sub, C};
use crate::orbit::{Geometry, SatState};
use crate::rinex::{Ephemeris, OMEGA_E};
use crate::time::{
    civil_from_days, days_from_civil, gps_seconds_from_civil, GpsTime, GPS_EPOCH_DAYS,
};

/// Nominal GLONASS L1 FDMA centre frequency (Hz), corresponding to k = 0.
pub const GLONASS_L1_FREQ_HZ: f64 = 1_602_000_000.0;
/// GLONASS L1 FDMA channel spacing (Hz).
pub const GLONASS_L1_DFREQ_HZ: f64 = 562_500.0;
/// Nominal GLONASS G2 (L2) FDMA centre frequency (Hz), corresponding to k = 0.
pub const GLONASS_L2_FREQ_HZ: f64 = 1_246_000_000.0;
/// GLONASS G2 (L2) FDMA channel spacing (Hz).
pub const GLONASS_L2_DFREQ_HZ: f64 = 437_500.0;
/// GLONASS time is UTC + 3 h (seconds).
pub const GLONASS_UTC_OFFSET_S: f64 = 3.0 * 3600.0;

/// PZ-90 Earth gravitational constant (m^3/s^2), GLONASS ICD.
pub const PZ90_GM: f64 = 3.986_004_4e14;
/// PZ-90 semi-major axis (m).
pub const PZ90_AE: f64 = 6_378_136.0;
/// PZ-90 second zonal harmonic coefficient (J2).
pub const PZ90_J2: f64 = 1.082_625_7e-3;
/// PZ-90 Earth rotation rate used by the GLONASS equations of motion (rad/s).
const PZ90_OMEGA: f64 = 7.292_115e-5;

/// GLONASS L1 carrier frequency for a frequency-channel number `k` (-7..=6).
pub fn glonass_carrier_hz(freq: i8) -> f64 {
    GLONASS_L1_FREQ_HZ + GLONASS_L1_DFREQ_HZ * freq as f64
}

/// GLONASS G2 (L2) carrier frequency for a frequency-channel number `k` (-7..=6).
pub fn glonass_l2_carrier_hz(freq: i8) -> f64 {
    GLONASS_L2_FREQ_HZ + GLONASS_L2_DFREQ_HZ * freq as f64
}

/// Broadcast GLONASS ephemeris (RINEX `R` record).
#[derive(Clone, Debug)]
pub struct GlonassEph {
    /// Orbital slot / PRN (1..=24).
    pub slot: u8,
    /// Frequency-channel number `k` (-7..=6).
    pub freq: i8,
    /// Absolute GPS time of the reference epoch `tb`.
    pub tb_gps_abs: f64,
    /// GLONASS time-of-day of `tb` (0..86400 s).
    pub tb_glot: f64,
    /// 7-bit `tb` field (units of 900 s).
    pub tb_field: u8,
    /// Day number in the four-year interval (`N_T`, 1..=1461).
    pub n_t: u16,
    /// Four-year interval number since 1996 (`N_4`, 1 based).
    pub n_4: u8,
    /// Clock bias term `tau_n` (s); the broadcast clock bias is `-tau_n`.
    pub tau_n: f64,
    /// Relative frequency bias `gamma_n`.
    pub gamma: f64,
    /// L1-L2 delay `Delta tau_n` (s), normally 0.
    pub delta_tau_n: f64,
    /// PZ-90 ECEF position at `tb` (m).
    pub pos: [f64; 3],
    /// PZ-90 ECEF velocity at `tb` (m/s).
    pub vel: [f64; 3],
    /// PZ-90 ECEF acceleration at `tb` (m/s^2).
    pub acc: [f64; 3],
    /// Health flag (0 = healthy).
    pub health: u8,
    /// Age of the operational information (days).
    pub age_days: u8,
}

impl GlonassEph {
    /// Build an ephemeris from the raw RINEX 3 `R` record fields.
    ///
    /// `pos_km`, `vel_km_s` and `acc_km_s2` are the RINEX values; the epoch is
    /// the UTC(SU) civil time found in the record.  Returns `None` when the
    /// record is clearly invalid.
    #[allow(clippy::too_many_arguments)]
    pub fn from_rinex(
        slot: u8,
        freq: i8,
        year: i64,
        month: u32,
        day: u32,
        hour: u32,
        minute: u32,
        second: f64,
        af0: f64,
        gamma: f64,
        pos_km: [f64; 3],
        vel_km_s: [f64; 3],
        acc_km_s2: [f64; 3],
        health: u8,
        age_days: u8,
        leap_seconds: i32,
    ) -> Option<Self> {
        if !(1..=24).contains(&slot) || !(-7..=6).contains(&freq) {
            return None;
        }
        let pos = [pos_km[0] * 1e3, pos_km[1] * 1e3, pos_km[2] * 1e3];
        let vel = [vel_km_s[0] * 1e3, vel_km_s[1] * 1e3, vel_km_s[2] * 1e3];
        let acc = [acc_km_s2[0] * 1e3, acc_km_s2[1] * 1e3, acc_km_s2[2] * 1e3];
        let radius = norm(pos);
        let speed = norm(vel);
        if !(2.0e7..3.2e7).contains(&radius) || !(500.0..6.0e3).contains(&speed) {
            return None;
        }
        let utc_abs = gps_seconds_from_civil(year, month, day, hour, minute, second);
        let gps_abs = utc_abs + leap_seconds as f64;
        let glot_abs = utc_abs + GLONASS_UTC_OFFSET_S;
        let glot_day = (glot_abs / 86_400.0).floor();
        let glot_sod = glot_abs - glot_day * 86_400.0;

        let mut tb_field = (glot_sod / 900.0).round() as i32;
        let mut tb_glot = tb_field as f64 * 900.0;
        if tb_glot >= 86_400.0 {
            tb_field -= 96;
            tb_glot -= 86_400.0;
        }
        let tb_field = tb_field.clamp(0, 95) as u8;
        let tb_gps_abs = gps_abs + (tb_glot - glot_sod);

        // Keep the broadcast state consistent with the (900 s quantised) tb.
        let mut state = [pos[0], pos[1], pos[2], vel[0], vel[1], vel[2]];
        integrate_state(&mut state, tb_glot - glot_sod, &acc);
        let (n_t, n_4) = glonass_day_numbers(tb_gps_abs, leap_seconds);
        Some(Self {
            slot,
            freq,
            tb_gps_abs,
            tb_glot,
            tb_field,
            n_t,
            n_4,
            tau_n: -af0,
            gamma,
            delta_tau_n: 0.0,
            pos: [state[0], state[1], state[2]],
            vel: [state[3], state[4], state[5]],
            acc,
            health,
            age_days,
        })
    }

    /// Propagate the broadcast state to absolute GPS time `t_abs`.
    pub fn state(&self, t_abs: f64) -> SatState {
        let dt = t_abs - self.tb_gps_abs;
        let mut state = [
            self.pos[0],
            self.pos[1],
            self.pos[2],
            self.vel[0],
            self.vel[1],
            self.vel[2],
        ];
        integrate_state(&mut state, dt, &self.acc);
        SatState {
            pos: [state[0], state[1], state[2]],
            vel: [state[3], state[4], state[5]],
            clock_bias: self.clock_bias(dt),
            clock_drift: self.gamma,
        }
    }

    /// Broadcast satellite clock bias (s) at `dt` seconds from `tb`.
    ///
    /// RTKLIB/GNSS-SDR use `dts = -tau_n + gamma_n * (t - tb)` for GLONASS.
    pub fn clock_bias(&self, dt: f64) -> f64 {
        -self.tau_n + self.gamma * dt
    }

    /// Return a copy propagated to the 900 s grid nearest `target`.
    ///
    /// Used by `--retime` for synthetic scenarios outside the uploaded file.
    pub fn retimed_to(&self, target: GpsTime, leap_seconds: i32) -> Self {
        let target_abs = target.absolute();
        let target_glot_abs = target_abs - leap_seconds as f64 + GLONASS_UTC_OFFSET_S;
        let target_glot_sod = target_glot_abs.rem_euclid(86_400.0);
        let mut tb_field = (target_glot_sod / 900.0).round() as i32;
        let mut tb_glot = tb_field as f64 * 900.0;
        if tb_glot >= 86_400.0 {
            tb_field -= 96;
            tb_glot -= 86_400.0;
        }
        let tb_field = tb_field.clamp(0, 95) as u8;
        let tb_gps_abs = target_abs + (tb_glot - target_glot_sod);
        let dt = tb_gps_abs - self.tb_gps_abs;

        let mut state = [
            self.pos[0],
            self.pos[1],
            self.pos[2],
            self.vel[0],
            self.vel[1],
            self.vel[2],
        ];
        integrate_state(&mut state, dt, &self.acc);
        let (n_t, n_4) = glonass_day_numbers(tb_gps_abs, leap_seconds);
        Self {
            slot: self.slot,
            freq: self.freq,
            tb_gps_abs,
            tb_glot,
            tb_field,
            n_t,
            n_4,
            // Keep the clock polynomial consistent: bias(tb') = bias(tb) + gamma*dt.
            tau_n: self.tau_n - self.gamma * dt,
            gamma: self.gamma,
            delta_tau_n: self.delta_tau_n,
            pos: [state[0], state[1], state[2]],
            vel: [state[3], state[4], state[5]],
            acc: self.acc,
            health: self.health,
            age_days: self.age_days,
        }
    }

    /// A placeholder Keplerian record for APIs that require `Ephemeris`.
    ///
    /// GLONASS channels always use [`solve_glonass_geometry`]; this record only
    /// carries the slot, reference epoch and health for summaries/manifests.
    pub fn as_ephemeris(&self) -> Ephemeris {
        let toe = GpsTime::from_absolute(self.tb_gps_abs);
        let sqrt_a = norm(self.pos).sqrt();
        Ephemeris {
            prn: self.slot,
            toc: toe,
            toe,
            omega_ref_tow: None,
            week: toe.week,
            af0: -self.tau_n,
            af1: self.gamma,
            af2: 0.0,
            tgd: 0.0,
            iode: 0,
            iodc: 0,
            crs: 0.0,
            delta_n: 0.0,
            m0: 0.0,
            cuc: 0.0,
            e: 0.0,
            cus: 0.0,
            sqrt_a,
            cic: 0.0,
            omega0: 0.0,
            cis: 0.0,
            i0: 0.0,
            crc: 0.0,
            omega: 0.0,
            omega_dot: 0.0,
            idot: 0.0,
            health: self.health,
            ura_m: 0.0,
            fit_interval: 0.25,
            codes_l2: 0,
            l2p_flag: 0,
        }
    }
}

/// GLONASS day number `N_T` (1..1461) and four-year interval `N_4`.
fn glonass_day_numbers(tb_gps_abs: f64, leap_seconds: i32) -> (u16, u8) {
    let glot_abs = tb_gps_abs - leap_seconds as f64 + GLONASS_UTC_OFFSET_S;
    let days = (glot_abs / 86_400.0).floor() as i64;
    let (year, month, day) = civil_from_days(days + GPS_EPOCH_DAYS);
    let since_1996 = days_from_civil(year, month, day) - days_from_civil(1996, 1, 1);
    let n_4 = (since_1996 / 1461 + 1) as u8;
    let n_t = (since_1996 % 1461 + 1) as u16;
    (n_t, n_4)
}

/// One RK4 step of the GLONASS equations of motion.
fn glorbit_step(h: f64, x: &mut [f64; 6], acc: &[f64; 3]) {
    let mut k1 = [0.0; 6];
    let mut k2 = [0.0; 6];
    let mut k3 = [0.0; 6];
    let mut k4 = [0.0; 6];
    let mut w = [0.0; 6];
    glonass_deq(x, acc, &mut k1);
    for i in 0..6 {
        w[i] = x[i] + k1[i] * h / 2.0;
    }
    glonass_deq(&w, acc, &mut k2);
    for i in 0..6 {
        w[i] = x[i] + k2[i] * h / 2.0;
    }
    glonass_deq(&w, acc, &mut k3);
    for i in 0..6 {
        w[i] = x[i] + k3[i] * h;
    }
    glonass_deq(&w, acc, &mut k4);
    for i in 0..6 {
        x[i] += (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]) * h / 6.0;
    }
}

/// GLONASS equations of motion in the PZ-90 rotating frame.
fn glonass_deq(x: &[f64; 6], acc: &[f64; 3], xdot: &mut [f64; 6]) {
    let r2 = x[0] * x[0] + x[1] * x[1] + x[2] * x[2];
    let r3 = r2 * r2.sqrt();
    let omg2 = PZ90_OMEGA * PZ90_OMEGA;
    if r2 <= 0.0 {
        *xdot = [0.0; 6];
        return;
    }
    let a = 1.5 * PZ90_J2 * PZ90_GM * PZ90_AE * PZ90_AE / r2 / r3;
    let b = 5.0 * x[2] * x[2] / r2;
    let c = -PZ90_GM / r3 - a * (1.0 - b);
    xdot[0] = x[3];
    xdot[1] = x[4];
    xdot[2] = x[5];
    xdot[3] = (c + omg2) * x[0] + 2.0 * PZ90_OMEGA * x[4] + acc[0];
    xdot[4] = (c + omg2) * x[1] - 2.0 * PZ90_OMEGA * x[3] + acc[1];
    xdot[5] = (c - 2.0 * a) * x[2] + acc[2];
}

/// Integrate the state by `dt` seconds using RTKLIB's 60 s RK4 steps.
fn integrate_state(x: &mut [f64; 6], dt: f64, acc: &[f64; 3]) {
    let mut remaining = dt;
    let step = 60.0;
    while remaining.abs() > 1e-9 {
        let h = if remaining.abs() < step {
            remaining
        } else {
            step.copysign(remaining)
        };
        glorbit_step(h, x, acc);
        remaining -= h;
    }
}

struct RawDelay {
    tau: f64,
    range: f64,
    sat_pos: [f64; 3],
    sat_vel: [f64; 3],
    clock_bias: f64,
}

fn solve_delay(eph: &GlonassEph, rx_pos: [f64; 3], t_rx: f64) -> RawDelay {
    let mut tau = 0.075;
    let mut range = 0.0;
    let mut sat_pos = [0.0; 3];
    let mut sat_vel = [0.0; 3];
    let mut clock_bias = 0.0;
    for _ in 0..6 {
        let t_tx = t_rx - tau;
        let st = eph.state(t_tx);
        let theta = OMEGA_E * tau;
        sat_pos = rotate_z_neg(st.pos, theta);
        sat_vel = rotate_z_neg(st.vel, theta);
        range = norm(sub(sat_pos, rx_pos));
        clock_bias = st.clock_bias;
        tau = range / C - clock_bias;
    }
    RawDelay {
        tau,
        range,
        sat_pos,
        sat_vel,
        clock_bias,
    }
}

/// Solve the receive geometry for a GLONASS satellite.
pub fn solve_glonass_geometry(
    eph: &GlonassEph,
    rx_pos: [f64; 3],
    t_rx: f64,
    rx_geo: (f64, f64),
) -> Geometry {
    let raw = solve_delay(eph, rx_pos, t_rx);
    let h = 1.0e-3;
    let a = solve_delay(eph, rx_pos, t_rx + h);
    let b = solve_delay(eph, rx_pos, t_rx - h);
    let range_rate = (a.range - b.range) / (2.0 * h);
    let delay_rate = (a.tau - b.tau) / (2.0 * h);
    let (az, el) = az_el(sub(raw.sat_pos, rx_pos), rx_geo.0, rx_geo.1);
    Geometry {
        t_tx: t_rx - raw.tau,
        sat_pos: raw.sat_pos,
        sat_vel: raw.sat_vel,
        range: raw.range,
        range_rate,
        delay: raw.tau,
        delay_rate,
        clock_bias: raw.clock_bias,
        az,
        el,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coords::lla_to_ecef;

    fn sample() -> GlonassEph {
        // R01 from a 2024-01-10 RINEX 3 file (UTC epoch 23:45).
        GlonassEph::from_rinex(
            1,
            1,
            2024,
            1,
            10,
            23,
            45,
            0.0,
            0.742636620998e-04,
            0.909494701773e-12,
            [23648.0644531, -5672.99414063, -7685.67578125],
            [1.03614330292, -0.241332054138, 3.36600685120],
            [2.79396772385e-08, 9.31322574615e-09, 3.72529029846e-08],
            0,
            0,
            18,
        )
        .unwrap()
    }

    #[test]
    fn carrier_spacing_is_562_5_khz() {
        assert!((glonass_carrier_hz(0) - 1_602_000_000.0).abs() < 1e-6);
        assert!((glonass_carrier_hz(1) - 1_602_562_500.0).abs() < 1e-6);
        assert!((glonass_carrier_hz(-7) - 1_598_062_500.0).abs() < 1e-6);
        assert!((glonass_carrier_hz(6) - 1_605_375_000.0).abs() < 1e-6);
    }

    #[test]
    fn l2_carrier_spacing_is_437_5_khz() {
        assert!((glonass_l2_carrier_hz(0) - 1_246_000_000.0).abs() < 1e-6);
        assert!((glonass_l2_carrier_hz(1) - 1_246_437_500.0).abs() < 1e-6);
        assert!((glonass_l2_carrier_hz(-7) - 1_242_937_500.0).abs() < 1e-6);
        assert!((glonass_l2_carrier_hz(6) - 1_248_625_000.0).abs() < 1e-6);
    }

    #[test]
    fn rinex_epoch_maps_to_glonass_time() {
        let eph = sample();
        // 23:45 UTC -> 02:45 GLONASS next day (9900 s of day).
        assert!((eph.tb_glot - 9900.0).abs() < 1e-6);
        assert_eq!(eph.tb_field, 11);
        // 2024-01-11 is day 11 of the 2024-2027 four-year interval (N_4 = 8).
        assert_eq!(eph.n_4, 8);
        assert_eq!(eph.n_t, 11);
        // GPS time of tb is UTC + 18 s.
        let utc = gps_seconds_from_civil(2024, 1, 10, 23, 45, 0.0);
        assert!((eph.tb_gps_abs - (utc + 18.0)).abs() < 1e-6);
    }

    #[test]
    fn orbit_radius_and_speed_are_physical() {
        let eph = sample();
        let st = eph.state(eph.tb_gps_abs);
        let r = norm(st.pos);
        let v = norm(st.vel);
        assert!((25.0e6..27.5e6).contains(&r), "radius {r}");
        assert!((2.0e3..5.0e3).contains(&v), "speed {v}");
    }

    #[test]
    fn velocity_matches_finite_difference() {
        let eph = sample();
        let t = eph.tb_gps_abs + 60.0;
        let st = eph.state(t);
        let h = 0.1;
        let p1 = eph.state(t + h).pos;
        let p0 = eph.state(t - h).pos;
        for k in 0..3 {
            let fd = (p1[k] - p0[k]) / (2.0 * h);
            assert!(
                (fd - st.vel[k]).abs() < 0.05,
                "axis {k}: analytic {} finite-diff {}",
                st.vel[k],
                fd
            );
        }
    }

    #[test]
    fn clock_is_small_and_linear() {
        let eph = sample();
        let st = eph.state(eph.tb_gps_abs);
        assert!(st.clock_bias.abs() < 2e-3, "clock {}", st.clock_bias);
        assert_eq!(st.clock_drift, eph.gamma);
    }

    #[test]
    fn geometry_has_expected_ranges() {
        let eph = sample();
        let (lat, lon) = (31.2304, 121.4737);
        let rx = lla_to_ecef(lat, lon, 10.0);
        let g = solve_glonass_geometry(&eph, rx, eph.tb_gps_abs, (lat, lon));
        assert!((17.0e6..33.0e6).contains(&g.range), "range {}", g.range);
        assert!((-90.0..=90.0).contains(&g.el));
        assert!((0.0..360.0).contains(&g.az));
        assert!(g.range_rate.abs() < 1500.0, "range rate {}", g.range_rate);
        assert!(
            (g.t_tx - (eph.tb_gps_abs - g.range / C + g.clock_bias)).abs() < 1e-6,
            "delay identity"
        );
    }

    #[test]
    fn retime_preserves_the_state_at_the_target() {
        let eph = sample();
        let target = GpsTime::from_absolute(eph.tb_gps_abs + 3600.0);
        let shifted = eph.retimed_to(target, 18);
        let a = eph.state(target.absolute());
        let b = shifted.state(target.absolute());
        for k in 0..3 {
            assert!(
                (a.pos[k] - b.pos[k]).abs() < 50.0,
                "axis {k}: {} vs {}",
                a.pos[k],
                b.pos[k]
            );
        }
        assert!((a.clock_bias - b.clock_bias).abs() < 1e-9);
    }
}
