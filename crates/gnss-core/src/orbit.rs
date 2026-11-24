//! Broadcast-ephemeris orbit propagation and receiver/satellite geometry.
//!
//! Equations follow IS-GPS-200 §20.3.3.4.3 (Table 20-IV): Kepler's equation,
//! second-harmonic perturbations, corrected argument of latitude / radius /
//! inclination, ECEF position and velocity.  Transit-time iteration, the
//! Sagnac (Earth-rotation) correction and the clock model are described in
//! §20.3.3.3.3 and §20.3.4.3.

use crate::coords::{az_el, norm, rotate_z_neg, sub, C};
use crate::rinex::{Ephemeris, F_L1, OMEGA_E};
use crate::time::SECONDS_PER_WEEK;

/// Satellite state in the ECEF frame at the requested GPS time.
#[derive(Clone, Copy, Debug)]
pub struct SatState {
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    /// L1 clock bias (s), including relativistic correction and TGD.
    pub clock_bias: f64,
    /// Clock drift (s/s).
    pub clock_drift: f64,
}

impl Ephemeris {
    /// Propagate the broadcast ephemeris to absolute GPS time `t_abs`.
    pub fn state(&self, t_abs: f64) -> SatState {
        let a = self.semi_major_axis();
        let mut tk = t_abs - self.toe_abs();
        if tk > 302_400.0 {
            tk -= SECONDS_PER_WEEK;
        } else if tk < -302_400.0 {
            tk += SECONDS_PER_WEEK;
        }
        let (ecc_anomaly, edot) = self.kepler(t_abs);
        let sin_e = ecc_anomaly.sin();
        let cos_e = ecc_anomaly.cos();
        let one_minus_e_cos = 1.0 - self.e * cos_e;

        let sqrt_one_minus_e2 = (1.0 - self.e * self.e).sqrt();
        let true_anomaly = (sqrt_one_minus_e2 * sin_e).atan2(cos_e - self.e);
        let vdot = sqrt_one_minus_e2 * edot / one_minus_e_cos;
        let phi = true_anomaly + self.omega;
        let (sin_2phi, cos_2phi) = (2.0 * phi).sin_cos();

        let du = self.cus * sin_2phi + self.cuc * cos_2phi;
        let dr = self.crs * sin_2phi + self.crc * cos_2phi;
        let di = self.cis * sin_2phi + self.cic * cos_2phi;

        let u = phi + du;
        let r = a * one_minus_e_cos + dr;
        let inc = self.i0 + self.idot * tk + di;
        let omega_ref = self.omega_ref_tow.unwrap_or(self.toe.tow);
        let omega_node = self.omega0 + (self.omega_dot - OMEGA_E) * tk - OMEGA_E * omega_ref;

        let du_dot = 2.0 * (self.cus * cos_2phi - self.cuc * sin_2phi) * vdot;
        let dr_dot = 2.0 * (self.crs * cos_2phi - self.crc * sin_2phi) * vdot;
        let di_dot = 2.0 * (self.cis * cos_2phi - self.cic * sin_2phi) * vdot;

        let u_dot = vdot + du_dot;
        let r_dot = a * self.e * sin_e * edot + dr_dot;
        let inc_dot = self.idot + di_dot;
        let node_dot = self.omega_dot - OMEGA_E;

        let (sin_u, cos_u) = u.sin_cos();
        let (sin_i, cos_i) = inc.sin_cos();
        let (sin_o, cos_o) = omega_node.sin_cos();

        let x_orb = r * cos_u;
        let y_orb = r * sin_u;
        let xdot_orb = r_dot * cos_u - r * u_dot * sin_u;
        let ydot_orb = r_dot * sin_u + r * u_dot * cos_u;

        let pos = [
            x_orb * cos_o - y_orb * cos_i * sin_o,
            x_orb * sin_o + y_orb * cos_i * cos_o,
            y_orb * sin_i,
        ];

        let common = ydot_orb * cos_i - y_orb * sin_i * inc_dot;
        let vel = [
            xdot_orb * cos_o
                - x_orb * sin_o * node_dot
                - common * sin_o
                - y_orb * cos_i * cos_o * node_dot,
            xdot_orb * sin_o + x_orb * cos_o * node_dot + common * cos_o
                - y_orb * cos_i * sin_o * node_dot,
            ydot_orb * sin_i + y_orb * cos_i * inc_dot,
        ];

        let clock_bias = self.clock_bias(t_abs);
        let clock_drift = self.clock_drift(t_abs);
        SatState {
            pos,
            vel,
            clock_bias,
            clock_drift,
        }
    }
}

/// Geometry of one satellite as seen by a receiver at a given receive time.
#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    /// True GPS transmission time (s, absolute).
    pub t_tx: f64,
    /// Satellite position at transmission, rotated into the ECEF frame at
    /// reception (Sagnac correction applied).
    pub sat_pos: [f64; 3],
    /// Satellite velocity, rotated likewise.
    pub sat_vel: [f64; 3],
    /// Geometric range at the final iteration (m).
    pub range: f64,
    /// Geometric range rate (m/s), positive when receding.
    pub range_rate: f64,
    /// Pseudorange delay `range/c - clock_bias` (s).  The satellite clock
    /// bias is subtracted: a clock that is ahead transmits the code earlier.
    pub delay: f64,
    /// Time derivative of `delay` (dimensionless).
    pub delay_rate: f64,
    /// L1 satellite clock bias used in `delay` (s).
    pub clock_bias: f64,
    /// Azimuth from the receiver (deg, clockwise from north).
    pub az: f64,
    /// Elevation from the receiver (deg).
    pub el: f64,
}

struct RawDelay {
    tau: f64,
    range: f64,
    sat_pos: [f64; 3],
    sat_vel: [f64; 3],
    clock_bias: f64,
}

/// Iterate transmission time, applying the Sagnac rotation at each step.
fn solve_delay(eph: &Ephemeris, rx_pos: [f64; 3], t_rx: f64) -> RawDelay {
    let mut tau = 0.075;
    let mut range = 0.0;
    let mut sat_pos = [0.0; 3];
    let mut sat_vel = [0.0; 3];
    let mut clock_bias = 0.0;
    for _ in 0..6 {
        let t_tx = t_rx - tau;
        let st = eph.state(t_tx);
        // Signals propagate in an inertial frame; rotate the transmit-time
        // ECEF position forward by the Earth rotation during the transit.
        // IS-GPS-200 §20.3.3.4.3.3.2 / §20.3.4.3 (Sagnac).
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

/// Solve the full receive geometry for one satellite.
///
/// `rx_pos` is ECEF (m), `t_rx` absolute GPS seconds, and `rx_geo` is the
/// receiver geodetic latitude/longitude (degrees) used for az/el.
pub fn solve_geometry(
    eph: &Ephemeris,
    rx_pos: [f64; 3],
    t_rx: f64,
    rx_geo: (f64, f64),
) -> Geometry {
    let raw = solve_delay(eph, rx_pos, t_rx);
    // Range and delay rates by central difference; smooth over 1 ms.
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

/// Carrier Doppler (Hz) from the pseudorange delay rate at a given carrier.
///
/// The received phase is `-2*pi*f*tau`, so a receding satellite (positive
/// range rate) produces a negative Doppler shift.
pub fn doppler_from_delay_rate_at(carrier_hz: f64, delay_rate: f64) -> f64 {
    -carrier_hz * delay_rate
}

/// L1 carrier Doppler (Hz) from the pseudorange delay rate.
pub fn doppler_from_delay_rate(delay_rate: f64) -> f64 {
    doppler_from_delay_rate_at(F_L1, delay_rate)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coords::lla_to_ecef;
    use crate::rinex::RinexNav;

    fn sample_nav() -> RinexNav {
        RinexNav::parse_str(crate::rinex::SAMPLE_RINEX).unwrap()
    }

    fn sample_time() -> f64 {
        crate::time::from_gps_civil(2022, 1, 1, 0, 0, 18.0).absolute()
    }

    #[test]
    fn orbit_radius_and_speed_are_physical() {
        let nav = sample_nav();
        let eph = &nav.ephemerides[0];
        let st = eph.state(sample_time());
        let r = norm(st.pos);
        let v = norm(st.vel);
        assert!((26.0e6..27.2e6).contains(&r), "radius {r}");
        // ECEF velocity includes the Earth-rotation term, so its magnitude is
        // lower than the ~3.87 km/s inertial speed.
        assert!((1.5e3..5.5e3).contains(&v), "speed {v}");
        // Broadcast clock bias should be small (tens of microseconds at most).
        assert!(st.clock_bias.abs() < 2e-3, "clock {}", st.clock_bias);
    }

    #[test]
    fn velocity_matches_finite_difference() {
        let nav = sample_nav();
        let eph = &nav.ephemerides[0];
        let t = sample_time();
        let st = eph.state(t);
        let h = 0.1;
        let p1 = eph.state(t + h).pos;
        let p0 = eph.state(t - h).pos;
        for k in 0..3 {
            let fd = (p1[k] - p0[k]) / (2.0 * h);
            assert!(
                (fd - st.vel[k]).abs() < 0.02,
                "axis {k}: analytic {} finite-diff {}",
                st.vel[k],
                fd
            );
        }
    }

    #[test]
    fn retiming_preserves_state_at_target() {
        let nav = sample_nav();
        let eph = &nav.ephemerides[0];
        let target = crate::time::GpsTime {
            week: eph.week,
            tow: eph.toe.tow + 3600.0,
        };
        let shifted = eph.retimed_to(target);
        let a = eph.state(target.absolute());
        let b = shifted.state(target.absolute());
        for k in 0..3 {
            assert!(
                (a.pos[k] - b.pos[k]).abs() < 1.0,
                "axis {k}: {} vs {}",
                a.pos[k],
                b.pos[k]
            );
        }
    }

    #[test]
    fn geometry_has_expected_ranges() {
        let nav = sample_nav();
        let eph = &nav.ephemerides[0];
        let rx = lla_to_ecef(31.2304, 121.4737, 10.0);
        let t = sample_time();
        let g = solve_geometry(eph, rx, t, (31.2304, 121.4737));
        // GPS range is between ~20,000 km and ~32,000 km (a satellite may be
        // below the horizon for the chosen site).
        assert!((20.0e6..32.5e6).contains(&g.range), "range {}", g.range);
        assert!((-90.0..=90.0).contains(&g.el));
        assert!((0.0..360.0).contains(&g.az));
        assert!((g.range_rate.abs() < 1000.0), "range rate {}", g.range_rate);
        let dop = doppler_from_delay_rate(g.delay_rate);
        assert!(dop.abs() < 6000.0, "doppler {dop}");
        // Transit time must equal range/c plus the broadcast clock term.
        assert!(
            (t - g.t_tx - g.range / crate::coords::C + g.clock_bias).abs() < 1e-6,
            "delay identity"
        );
    }

    #[test]
    fn geometry_is_smooth_in_time() {
        let nav = sample_nav();
        let eph = &nav.ephemerides[0];
        let rx = lla_to_ecef(31.2304, 121.4737, 10.0);
        let t = sample_time();
        let g0 = solve_geometry(eph, rx, t, (31.2304, 121.4737));
        let g1 = solve_geometry(eph, rx, t + 1.0, (31.2304, 121.4737));
        assert!((g1.range - g0.range).abs() < 1000.0);
        assert!((g1.range_rate - g0.range_rate).abs() < 5.0);
    }
}
