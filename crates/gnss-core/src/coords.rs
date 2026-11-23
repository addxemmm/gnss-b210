//! WGS84 coordinates and local geometry.
//!
//! References: WGS84 ellipsoid parameters; IS-GPS-200 §20.3.3.4.3.3 (ECEF
//! coordinate system) for the frame convention.

/// WGS84 semi-major axis (m).
pub const WGS84_A: f64 = 6_378_137.0;
/// WGS84 flattening.
pub const WGS84_F: f64 = 1.0 / 298.257_223_563;
/// Speed of light in vacuum (m/s), IS-GPS-200 §20.3.4.3.
pub const C: f64 = 299_792_458.0;
/// WGS84 first eccentricity squared.
pub const WGS84_E2: f64 = WGS84_F * (2.0 - WGS84_F);

/// Convert geodetic latitude/longitude/height to ECEF (meters).
pub fn lla_to_ecef(lat_deg: f64, lon_deg: f64, h: f64) -> [f64; 3] {
    let lat = lat_deg.to_radians();
    let lon = lon_deg.to_radians();
    let n = WGS84_A / (1.0 - WGS84_E2 * lat.sin().powi(2)).sqrt();
    let x = (n + h) * lat.cos() * lon.cos();
    let y = (n + h) * lat.cos() * lon.sin();
    let z = (n * (1.0 - WGS84_E2) + h) * lat.sin();
    [x, y, z]
}

/// Convert ECEF (meters) to geodetic latitude/longitude/height.
///
/// Uses Bowring's closed-form estimate refined by two Newton steps; accuracy
/// is far below a millimetre for terrestrial positions.
pub fn ecef_to_lla(p: [f64; 3]) -> (f64, f64, f64) {
    let x = p[0];
    let y = p[1];
    let z = p[2];
    let lon = y.atan2(x);
    let r = (x * x + y * y).sqrt();
    if r < 1e-9 {
        let lat = if z >= 0.0 { 90.0 } else { -90.0 };
        return (lat, lon.to_degrees(), z.abs() - WGS84_A * (1.0 - WGS84_F));
    }
    let mut lat = z.atan2(r * (1.0 - WGS84_E2));
    let mut h = 0.0;
    for _ in 0..6 {
        let sin_lat = lat.sin();
        let cos_lat = lat.cos();
        let n = WGS84_A / (1.0 - WGS84_E2 * sin_lat * sin_lat).sqrt();
        h = r / cos_lat - n;
        lat = z.atan2(r * (1.0 - WGS84_E2 * n / (n + h)));
    }
    (lat.to_degrees(), lon.to_degrees(), h)
}

/// Rotate a vector about the Z axis by `angle` radians (right-handed).
pub fn rotate_z(v: [f64; 3], angle: f64) -> [f64; 3] {
    let (s, c) = angle.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
}

/// Rotate a vector about the Z axis by `-angle` radians.
pub fn rotate_z_neg(v: [f64; 3], angle: f64) -> [f64; 3] {
    rotate_z(v, -angle)
}

pub fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn norm(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

/// Convert an ECEF vector to local east/north/up components at a geodetic site.
pub fn ecef_to_enu(d: [f64; 3], lat_deg: f64, lon_deg: f64) -> [f64; 3] {
    let lat = lat_deg.to_radians();
    let lon = lon_deg.to_radians();
    let (sl, cl) = lat.sin_cos();
    let (so, co) = lon.sin_cos();
    let east = -so * d[0] + co * d[1];
    let north = -sl * co * d[0] - sl * so * d[1] + cl * d[2];
    let up = cl * co * d[0] + cl * so * d[1] + sl * d[2];
    [east, north, up]
}

/// Azimuth/elevation (degrees) of an ECEF vector seen from a geodetic site.
///
/// Azimuth is clockwise from true north in `[0, 360)`.
pub fn az_el(d: [f64; 3], lat_deg: f64, lon_deg: f64) -> (f64, f64) {
    let enu = ecef_to_enu(d, lat_deg, lon_deg);
    let range = norm(enu);
    if range < 1e-9 {
        return (0.0, 90.0);
    }
    let el = (enu[2] / range).clamp(-1.0, 1.0).asin().to_degrees();
    let mut az = enu[0].atan2(enu[1]).to_degrees();
    if az < 0.0 {
        az += 360.0;
    }
    (az, el)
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

    #[test]
    fn lla_roundtrip() {
        for &(lat, lon, h) in &[
            (31.2304, 121.4737, 10.0),
            (-33.8688, 151.2093, 58.0),
            (0.0, 0.0, 0.0),
            (64.0, -147.0, 300.0),
            (-89.9, 10.0, 1000.0),
        ] {
            let p = lla_to_ecef(lat, lon, h);
            let (la, lo, hh) = ecef_to_lla(p);
            assert!((la - lat).abs() < 1e-9, "lat {la} vs {lat}");
            assert!((lo - lon).abs() < 1e-8, "lon {lo} vs {lon}");
            assert!((hh - h).abs() < 1e-4, "h {hh} vs {h}");
        }
    }

    #[test]
    fn azimuth_conventions() {
        // At the equator/prime meridian: +y is east, +z is north, +x is up.
        let (az, el) = az_el([0.0, 1.0, 0.0], 0.0, 0.0);
        assert!((az - 90.0).abs() < 1e-9);
        assert!(el.abs() < 1e-9);
        let (_, el) = az_el([1.0, 0.0, 0.0], 0.0, 0.0);
        assert!((el - 90.0).abs() < 1e-9);
        let (az, el) = az_el([0.0, 0.0, 1.0], 0.0, 0.0);
        assert!(az.abs() < 1e-9, "az {az}");
        assert!(el.abs() < 1e-9);
    }

    #[test]
    fn rotate_z_direction() {
        let r = rotate_z([1.0, 0.0, 0.0], std::f64::consts::FRAC_PI_2);
        assert!(r[0].abs() < 1e-12);
        assert!((r[1] - 1.0).abs() < 1e-12);
        let back = rotate_z_neg(r, std::f64::consts::FRAC_PI_2);
        assert!((back[0] - 1.0).abs() < 1e-12);
    }
}
