//! Optional ionospheric and tropospheric propagation delays.
//!
//! Two models are provided, both disabled by default so a baseline scenario
//! stays bit-for-bit identical:
//!
//! * `IonoModel::Klobuchar` — IS-GPS-200 §20.3.3.5.2.5 (Fig. 20-4) L1 delay
//!   scaled to the carrier frequency by `(F_L1 / f)^2`.
//! * `TropoModel::Saastamoinen` — Saastamoinen zenith delay from a standard
//!   atmosphere, mapped with `1 / sin(el)`.
//!
//! The ionospheric delay is added to the code (group) delay and subtracted
//! from the carrier delay; the troposphere is non-dispersive, so it is added
//! to both.

use std::f64::consts::{PI, TAU};

use crate::coords::C;
use crate::rinex::{IonoParams, F_L1};

/// Ionospheric delay model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IonoModel {
    /// No ionospheric delay (baseline).
    #[default]
    Off,
    /// GPS Klobuchar broadcast model (IS-GPS-200).
    Klobuchar,
}

impl IonoModel {
    pub fn as_str(self) -> &'static str {
        match self {
            IonoModel::Off => "off",
            IonoModel::Klobuchar => "klobuchar",
        }
    }
}

/// Tropospheric delay model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TropoModel {
    /// No tropospheric delay (baseline).
    #[default]
    Off,
    /// Saastamoinen zenith delay from a standard atmosphere.
    Saastamoinen,
}

impl TropoModel {
    pub fn as_str(self) -> &'static str {
        match self {
            TropoModel::Off => "off",
            TropoModel::Saastamoinen => "saastamoinen",
        }
    }
}

/// Propagation-model selection plus the broadcast ionospheric coefficients.
#[derive(Clone, Copy, Debug, Default)]
pub struct AtmoConfig {
    pub iono: IonoModel,
    pub tropo: TropoModel,
    pub iono_params: IonoParams,
}

impl IonoParams {
    /// True when every `alpha` and `beta` coefficient is exactly zero.
    pub fn is_zero(&self) -> bool {
        self.alpha.iter().chain(self.beta.iter()).all(|v| *v == 0.0)
    }

    /// Standard mid-latitude daytime coefficients used when a RINEX header
    /// carries no ionospheric corrections but Klobuchar is enabled.
    pub fn default_daytime() -> Self {
        Self {
            alpha: [0.1118e-7, -0.7451e-8, -0.5961e-7, 0.1192e-6],
            beta: [0.1167e6, -0.2294e6, -0.1311e6, 0.1049e7],
        }
    }
}

impl AtmoConfig {
    /// True when both models are disabled.
    pub fn is_off(&self) -> bool {
        self.iono == IonoModel::Off && self.tropo == TropoModel::Off
    }

    /// Broadcast coefficients for the active ionospheric model: RINEX `alpha`
    /// / `beta` when present, otherwise the standard daytime fallback.
    pub fn effective_iono_params(&self) -> IonoParams {
        if self.iono == IonoModel::Klobuchar && self.iono_params.is_zero() {
            IonoParams::default_daytime()
        } else {
            self.iono_params
        }
    }
}

/// Klobuchar L1 ionospheric delay scaled to `carrier_hz`.
///
/// `lat_deg`, `lon_deg`, `az_deg` and `el_deg` describe the receiver-satellite
/// geometry at `gps_tow_s` (seconds of week).  Returns seconds; zero when the
/// carrier frequency is not usable.
pub fn klobuchar_delay_s(
    lat_deg: f64,
    lon_deg: f64,
    az_deg: f64,
    el_deg: f64,
    gps_tow_s: f64,
    params: &IonoParams,
    carrier_hz: f64,
) -> f64 {
    if !(carrier_hz.is_finite() && carrier_hz > 0.0) {
        return 0.0;
    }
    // IS-GPS-200 Fig. 20-4 works in semicircles.
    let phi_u = lat_deg / 180.0;
    let lambda_u = lon_deg / 180.0;
    let e = el_deg.max(0.0) / 180.0;
    let az = az_deg.to_radians();

    let psi = 0.0137 / (e + 0.11) - 0.022;
    let phi_i = (phi_u + psi * az.cos()).clamp(-0.416, 0.416);
    let lambda_i = lambda_u + psi * az.sin() / (phi_i * PI).cos();
    let phi_m = phi_i + 0.064 * ((lambda_i - 1.617) * PI).cos();
    let t = (43_200.0 * lambda_i + gps_tow_s).rem_euclid(86_400.0);
    let f = 1.0 + 16.0 * (0.53 - e).powi(3);

    let mut amp = 0.0;
    let mut per = 0.0;
    for (n, (a, b)) in params.alpha.iter().zip(params.beta.iter()).enumerate() {
        let p = phi_m.powi(n as i32);
        amp += a * p;
        per += b * p;
    }
    let amp = amp.max(0.0);
    let per = per.max(72_000.0);
    let x = TAU * (t - 50_400.0) / per;
    let l1_delay = if x.abs() < 1.57 {
        f * (5.0e-9 + amp * (1.0 - x * x / 2.0 + x.powi(4) / 24.0))
    } else {
        f * 5.0e-9
    };
    l1_delay * (F_L1 / carrier_hz).powi(2)
}

/// Saastamoinen zenith delay mapped to the given elevation.
///
/// Standard sea-level atmosphere (`P0 = 1013.25` hPa, `T0 = 288.15` K,
/// 70 % relative humidity) adjusted for `alt_m`; `el_deg` is clamped to
/// `[1, 90]` so the mapping stays finite.  Returns seconds.
pub fn saastamoinen_delay_s(_lat_deg: f64, alt_m: f64, el_deg: f64) -> f64 {
    const P0: f64 = 1013.25;
    const T0: f64 = 288.15;
    const RH: f64 = 0.70;

    let alt = alt_m.clamp(-100.0, 15_000.0);
    let p = P0 * (1.0 - 2.2557e-5 * alt).powf(5.2568);
    let t = T0 - 0.0065 * alt;
    let e = RH * 6.108 * ((17.15 * t - 4684.0) / (t - 38.45)).exp();
    let el = el_deg.clamp(1.0, 90.0).to_radians();
    let zenith_m = 0.002277 * (p + (1255.0 / t + 0.05) * e);
    let slant_m = (zenith_m / el.sin()).max(0.0);
    slant_m / C
}

/// `(ionospheric, tropospheric)` delays in seconds for one geometry sample.
///
/// Disabled models return exactly `0.0`.
#[allow(clippy::too_many_arguments)]
pub fn atmo_delays_s(
    cfg: &AtmoConfig,
    lat_deg: f64,
    lon_deg: f64,
    alt_m: f64,
    az_deg: f64,
    el_deg: f64,
    gps_tow_s: f64,
    carrier_hz: f64,
) -> (f64, f64) {
    let iono = match cfg.iono {
        IonoModel::Off => 0.0,
        IonoModel::Klobuchar => klobuchar_delay_s(
            lat_deg,
            lon_deg,
            az_deg,
            el_deg,
            gps_tow_s,
            &cfg.effective_iono_params(),
            carrier_hz,
        ),
    };
    let tropo = match cfg.tropo {
        TropoModel::Off => 0.0,
        TropoModel::Saastamoinen => saastamoinen_delay_s(lat_deg, alt_m, el_deg),
    };
    (iono, tropo)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAT: f64 = 31.2304;
    const LON: f64 = 121.4737;
    const AZ: f64 = 45.0;
    const TOW: f64 = 43_200.0;

    #[test]
    fn default_daytime_is_nonzero_and_is_zero_reports_false() {
        let p = IonoParams::default_daytime();
        assert!(!p.is_zero());
        assert!(IonoParams::default().is_zero());
        assert_eq!(p.alpha[0], 0.1118e-7);
        assert_eq!(p.beta[3], 0.1049e7);
    }

    #[test]
    fn zero_params_fall_back_only_when_klobuchar_is_enabled() {
        let off = AtmoConfig {
            iono: IonoModel::Off,
            tropo: TropoModel::Off,
            iono_params: IonoParams::default(),
        };
        assert!(off.effective_iono_params().is_zero());

        let on = AtmoConfig {
            iono: IonoModel::Klobuchar,
            ..off
        };
        assert_eq!(
            on.effective_iono_params().alpha,
            IonoParams::default_daytime().alpha
        );

        let rinnex = IonoParams {
            alpha: [0.1211e-7, 0.0, 0.0, 0.0],
            beta: [0.1167e6, 0.0, 0.0, 0.0],
        };
        let with_header = AtmoConfig {
            iono: IonoModel::Klobuchar,
            iono_params: rinnex,
            ..off
        };
        assert_eq!(with_header.effective_iono_params().alpha, rinnex.alpha);
    }

    #[test]
    fn klobuchar_daytime_delay_is_physical() {
        let p = IonoParams::default_daytime();
        let dt = klobuchar_delay_s(LAT, LON, AZ, 30.0, TOW, &p, F_L1);
        assert!(dt.is_finite() && dt > 0.0);
        assert!((5.0e-9..=20.0e-9).contains(&dt), "L1 delay {dt} s");
        // Elevation increases -> obliquity factor shrinks -> smaller delay.
        let low = klobuchar_delay_s(LAT, LON, AZ, 10.0, TOW, &p, F_L1);
        let high = klobuchar_delay_s(LAT, LON, AZ, 75.0, TOW, &p, F_L1);
        assert!(low > dt && dt > high);
    }

    #[test]
    fn klobuchar_scales_with_inverse_frequency_squared() {
        let p = IonoParams::default_daytime();
        let l1 = klobuchar_delay_s(LAT, LON, AZ, 25.0, TOW, &p, F_L1);
        let l5 = klobuchar_delay_s(LAT, LON, AZ, 25.0, TOW, &p, 1_176_450_000.0);
        let ratio = (F_L1 / 1_176_450_000.0).powi(2);
        assert!((l5 / l1 - ratio).abs() < 1e-12);
        assert!(l5 > l1);
        // B1I (1561.098 MHz) sits just below L1.
        let b1i = klobuchar_delay_s(LAT, LON, AZ, 25.0, TOW, &p, 1_561_098_000.0);
        assert!(b1i > l1 && b1i < l5);
    }

    #[test]
    fn klobuchar_guards_invalid_frequency_and_elevation() {
        let p = IonoParams::default_daytime();
        assert_eq!(klobuchar_delay_s(LAT, LON, AZ, 30.0, TOW, &p, 0.0), 0.0);
        assert_eq!(klobuchar_delay_s(LAT, LON, AZ, 30.0, TOW, &p, -1.0), 0.0);
        let horizon = klobuchar_delay_s(LAT, LON, AZ, -5.0, TOW, &p, F_L1);
        let zero_el = klobuchar_delay_s(LAT, LON, AZ, 0.0, TOW, &p, F_L1);
        assert_eq!(horizon, zero_el);
        assert!(horizon.is_finite() && horizon > 0.0);
    }

    #[test]
    fn saastamoinen_zenith_is_physical() {
        let zen = saastamoinen_delay_s(LAT, 0.0, 90.0);
        // Full dry+wet Saastamoinen at sea level is ~2.4 m.
        assert!((7.5e-9..=8.5e-9).contains(&zen), "zenith {zen} s");
        // Dry-only ~2.307 m == 7.7 ns, so the wet term is present.
        assert!(zen > 7.8e-9);
    }

    #[test]
    fn saastamoinen_is_monotonic_in_elevation_and_altitude() {
        let low = saastamoinen_delay_s(LAT, 0.0, 10.0);
        let mid = saastamoinen_delay_s(LAT, 0.0, 30.0);
        let zen = saastamoinen_delay_s(LAT, 0.0, 90.0);
        assert!(low > mid && mid > zen);
        assert!(saastamoinen_delay_s(LAT, 2_000.0, 90.0) < zen);
        assert!(saastamoinen_delay_s(LAT, -50.0, 90.0).is_finite());
        // Extreme elevations stay finite after clamping.
        assert!(saastamoinen_delay_s(LAT, 0.0, 0.0).is_finite());
        assert_eq!(
            saastamoinen_delay_s(LAT, 0.0, 0.0),
            saastamoinen_delay_s(LAT, 0.0, 1.0)
        );
    }

    #[test]
    fn disabled_models_produce_exact_zero() {
        let cfg = AtmoConfig::default();
        let (iono, tropo) = atmo_delays_s(&cfg, LAT, LON, 10.0, AZ, 30.0, TOW, F_L1);
        assert_eq!(iono, 0.0);
        assert_eq!(tropo, 0.0);
        assert!(cfg.is_off());
    }

    #[test]
    fn atmo_delays_combines_both_models() {
        let cfg = AtmoConfig {
            iono: IonoModel::Klobuchar,
            tropo: TropoModel::Saastamoinen,
            iono_params: IonoParams::default(),
        };
        let (iono, tropo) = atmo_delays_s(&cfg, LAT, LON, 10.0, AZ, 30.0, TOW, F_L1);
        assert!(iono > 0.0);
        assert!(tropo > 0.0);
        assert_eq!(
            iono,
            klobuchar_delay_s(
                LAT,
                LON,
                AZ,
                30.0,
                TOW,
                &IonoParams::default_daytime(),
                F_L1
            )
        );
        assert_eq!(tropo, saastamoinen_delay_s(LAT, 10.0, 30.0));
    }
}
