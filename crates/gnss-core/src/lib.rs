//! Core GNSS primitives: time, coordinates, orbits.
//!
//! This is the clean-room core. It intentionally does not depend on UHD;
//! the transmitter is a separate C++ process.

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// WGS84 semi-major axis (m).
pub const WGS84_A: f64 = 6_378_137.0;
/// WGS84 flattening.
pub const WGS84_F: f64 = 1.0 / 298.257_223_563;
/// Speed of light (m/s).
pub const C: f64 = 299_792_458.0;

/// Convert geodetic latitude/longitude/height to ECEF (meters).
pub fn lla_to_ecef(lat_deg: f64, lon_deg: f64, h: f64) -> [f64; 3] {
    let lat = lat_deg.to_radians();
    let lon = lon_deg.to_radians();
    let e2 = WGS84_F * (2.0 - WGS84_F);
    let n = WGS84_A / (1.0 - e2 * lat.sin().powi(2)).sqrt();
    let x = (n + h) * lat.cos() * lon.cos();
    let y = (n + h) * lat.cos() * lon.sin();
    let z = (n * (1.0 - e2) + h) * lat.sin();
    [x, y, z]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecef_origin_radius() {
        let p = lla_to_ecef(0.0, 0.0, 0.0);
        assert!((p[0] - WGS84_A).abs() < 1e-6);
        assert!(p[1].abs() < 1e-6);
        assert!(p[2].abs() < 1e-6);
    }

    #[test]
    fn ecef_pole() {
        let p = lla_to_ecef(90.0, 0.0, 0.0);
        assert!(p[0].abs() < 1e-6);
        assert!(p[1].abs() < 1e-6);
        assert!(p[2] > 6_356_000.0);
    }
}
