//! Receiver motion: a static point or a 10 Hz lat/lon/alt CSV trajectory.
//!
//! The CSV format is `t,lat,lon,alt` with `t` in seconds relative to the
//! scenario start.  Positions are interpolated linearly in geodetic space,
//! which is well below the millimetre level for 10 Hz data over short
//! baselines.

use std::fs;
use std::path::Path;

use anyhow::{bail, Context, Result};
use gnss_core::coords::{ecef_to_enu, ecef_to_lla, lla_to_ecef};

#[derive(Clone, Copy, Debug)]
pub struct LlaPoint {
    pub t: f64,
    pub lat: f64,
    pub lon: f64,
    pub alt: f64,
}

/// Smooth C² position pull-in / spoofing ramp.
///
/// For `t <= hold_s` the local ENU displacement is zero; for
/// `hold_s < t < hold_s + ramp_s` it follows the quintic
/// `s(u) = 6u^5 - 15u^4 + 10u^3` (`u = (t - hold_s) / ramp_s`), which has
/// zero first and second derivatives at both endpoints; afterwards it stays at
/// `(de_m, dn_m, du_m)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpoofRamp {
    pub hold_s: f64,
    pub ramp_s: f64,
    pub de_m: f64,
    pub dn_m: f64,
    pub du_m: f64,
}

impl SpoofRamp {
    /// Parse `HOLD_S:RAMP_S:DE_M:DN_M:DU_M`.
    pub fn parse(spec: &str) -> Result<Self> {
        let parts: Vec<&str> = spec.split(':').collect();
        if parts.len() != 5 {
            bail!("invalid --spoof-ramp '{spec}'; expected HOLD_S:RAMP_S:DE_M:DN_M:DU_M");
        }
        let hold_s = parse_ramp_f64(parts[0], "hold_s", spec)?;
        let ramp_s = parse_ramp_f64(parts[1], "ramp_s", spec)?;
        let de_m = parse_ramp_f64(parts[2], "east displacement", spec)?;
        let dn_m = parse_ramp_f64(parts[3], "north displacement", spec)?;
        let du_m = parse_ramp_f64(parts[4], "up displacement", spec)?;
        let ramp = Self {
            hold_s,
            ramp_s,
            de_m,
            dn_m,
            du_m,
        };
        ramp.validate()?;
        Ok(ramp)
    }

    /// Reject configurations the synthesizer cannot honour.
    pub fn validate(&self) -> Result<()> {
        if !(self.hold_s.is_finite() && self.hold_s >= 0.0) {
            bail!("spoof-ramp hold_s must be finite and >= 0");
        }
        if !(self.ramp_s.is_finite() && self.ramp_s > 0.0) {
            bail!("spoof-ramp ramp_s must be finite and > 0");
        }
        if !(self.de_m.is_finite() && self.dn_m.is_finite() && self.du_m.is_finite()) {
            bail!("spoof-ramp de_m/dn_m/du_m must be finite");
        }
        Ok(())
    }

    /// Quintic blend factor `s(t)` in `[0, 1]`.
    pub fn progress(&self, t: f64) -> f64 {
        if t <= self.hold_s {
            0.0
        } else if t >= self.hold_s + self.ramp_s {
            1.0
        } else {
            let u = (t - self.hold_s) / self.ramp_s;
            u * u * u * (u * (u * 6.0 - 15.0) + 10.0)
        }
    }

    /// Local ENU displacement in metres at elapsed time `t`.
    pub fn offset_enu(&self, t: f64) -> [f64; 3] {
        let s = self.progress(t);
        [s * self.de_m, s * self.dn_m, s * self.du_m]
    }

    /// ECEF displacement in metres at elapsed time `t`, using the local ENU
    /// frame at geodetic `(lat_deg, lon_deg)`.
    pub fn offset_ecef(&self, t: f64, lat_deg: f64, lon_deg: f64) -> [f64; 3] {
        enu_to_ecef(self.offset_enu(t), lat_deg, lon_deg)
    }

    fn is_noop_at(&self, t: f64) -> bool {
        self.progress(t) == 0.0 || (self.de_m == 0.0 && self.dn_m == 0.0 && self.du_m == 0.0)
    }
}

/// Rotate a local east/north/up vector into ECEF at `(lat_deg, lon_deg)`.
pub fn enu_to_ecef(enu: [f64; 3], lat_deg: f64, lon_deg: f64) -> [f64; 3] {
    let lat = lat_deg.to_radians();
    let lon = lon_deg.to_radians();
    let (sl, cl) = lat.sin_cos();
    let (so, co) = lon.sin_cos();
    let [e, n, u] = enu;
    [
        -so * e - sl * co * n + cl * co * u,
        co * e - sl * so * n + cl * so * u,
        cl * n + sl * u,
    ]
}

fn parse_ramp_f64(value: &str, what: &str, spec: &str) -> Result<f64> {
    let parsed: f64 = value
        .trim()
        .parse()
        .map_err(|_| anyhow::anyhow!("invalid {what} in '{spec}'"))?;
    if !parsed.is_finite() {
        bail!("invalid {what} in '{spec}': must be finite");
    }
    Ok(parsed)
}

#[derive(Clone, Debug)]
pub enum RxPath {
    Static(LlaPoint),
    Csv(Vec<LlaPoint>),
    /// Base trajectory plus an optional smooth ENU spoofing ramp.  At times
    /// before the ramp the base position is returned bit-for-bit.
    Perturbed(Box<RxPath>, SpoofRamp),
}

impl RxPath {
    /// Wrap this trajectory with a smooth ENU spoofing ramp (`None` leaves the
    /// path untouched so the baseline arithmetic is bit-identical).
    pub fn with_spoof_ramp(&self, ramp: Option<SpoofRamp>) -> Self {
        match ramp {
            None => self.clone(),
            Some(ramp) => match self {
                Self::Perturbed(base, _) => Self::Perturbed(base.clone(), ramp),
                other => Self::Perturbed(Box::new(other.clone()), ramp),
            },
        }
    }

    pub fn static_lla(lat: f64, lon: f64, alt: f64) -> Self {
        Self::Static(LlaPoint {
            t: 0.0,
            lat,
            lon,
            alt,
        })
    }

    /// Parse a `t,lat,lon,alt` CSV file.
    pub fn from_csv(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("cannot read trajectory {}", path.display()))?;
        let mut rows = Vec::new();
        for (line_no, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let lower = line.to_ascii_lowercase();
            if lower.starts_with("t,") || lower.starts_with("time,") {
                continue; // header
            }
            let fields: Vec<&str> = line.split(',').map(str::trim).collect();
            if fields.len() < 4 {
                bail!(
                    "trajectory {} line {}: expected t,lat,lon,alt",
                    path.display(),
                    line_no + 1
                );
            }
            let parse = |idx: usize, name: &str| -> Result<f64> {
                fields[idx].parse::<f64>().with_context(|| {
                    format!(
                        "trajectory {} line {}: invalid {name} {:?}",
                        path.display(),
                        line_no + 1,
                        fields[idx]
                    )
                })
            };
            rows.push(LlaPoint {
                t: parse(0, "t")?,
                lat: parse(1, "lat")?,
                lon: parse(2, "lon")?,
                alt: parse(3, "alt")?,
            });
        }
        if rows.is_empty() {
            bail!("trajectory {} contains no samples", path.display());
        }
        rows.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
        for w in rows.windows(2) {
            if w[1].t <= w[0].t {
                bail!(
                    "trajectory {}: time stamps must be strictly increasing",
                    path.display()
                );
            }
        }
        for r in &rows {
            if !(-90.0..=90.0).contains(&r.lat) || !(-180.0..=180.0).contains(&r.lon) {
                bail!(
                    "trajectory {}: lat/lon out of range ({}, {})",
                    path.display(),
                    r.lat,
                    r.lon
                );
            }
        }
        if rows.len() == 1 {
            Ok(Self::Static(rows[0]))
        } else {
            Ok(Self::Csv(rows))
        }
    }

    /// Interpolated geodetic position at elapsed seconds `t`.
    pub fn lla_at(&self, t: f64) -> (f64, f64, f64) {
        match self {
            Self::Static(p) => (p.lat, p.lon, p.alt),
            Self::Perturbed(base, ramp) => {
                let (lat, lon, alt) = base.lla_at(t);
                if ramp.is_noop_at(t) {
                    return (lat, lon, alt);
                }
                let base_ecef = lla_to_ecef(lat, lon, alt);
                let d = ramp.offset_ecef(t, lat, lon);
                ecef_to_lla([
                    base_ecef[0] + d[0],
                    base_ecef[1] + d[1],
                    base_ecef[2] + d[2],
                ])
            }
            Self::Csv(rows) => {
                if t <= rows[0].t {
                    return (rows[0].lat, rows[0].lon, rows[0].alt);
                }
                if t >= rows[rows.len() - 1].t {
                    let p = rows[rows.len() - 1];
                    return (p.lat, p.lon, p.alt);
                }
                let mut lo = 0usize;
                let mut hi = rows.len() - 1;
                while hi - lo > 1 {
                    let mid = (lo + hi) / 2;
                    if rows[mid].t <= t {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let a = rows[lo];
                let b = rows[hi];
                let span = b.t - a.t;
                let f = if span > 0.0 { (t - a.t) / span } else { 0.0 };
                (
                    a.lat + (b.lat - a.lat) * f,
                    a.lon + (b.lon - a.lon) * f,
                    a.alt + (b.alt - a.alt) * f,
                )
            }
        }
    }

    pub fn ecef_at(&self, t: f64) -> [f64; 3] {
        match self {
            Self::Perturbed(base, ramp) => {
                if ramp.is_noop_at(t) {
                    return base.ecef_at(t);
                }
                let (lat, lon, alt) = base.lla_at(t);
                let base_ecef = lla_to_ecef(lat, lon, alt);
                let d = ramp.offset_ecef(t, lat, lon);
                [
                    base_ecef[0] + d[0],
                    base_ecef[1] + d[1],
                    base_ecef[2] + d[2],
                ]
            }
            _ => {
                let (lat, lon, alt) = self.lla_at(t);
                lla_to_ecef(lat, lon, alt)
            }
        }
    }

    /// Consistent ECEF position and geodetic position at `t`.
    ///
    /// For a perturbed path the ECEF position is shifted directly in the local
    /// ENU frame and converted once to geodetic, avoiding a lossy round trip
    /// between planning and truth output.
    pub fn ecef_lla_at(&self, t: f64) -> ([f64; 3], (f64, f64, f64)) {
        match self {
            Self::Perturbed(base, ramp) => {
                if ramp.is_noop_at(t) {
                    let (lat, lon, alt) = base.lla_at(t);
                    return (lla_to_ecef(lat, lon, alt), (lat, lon, alt));
                }
                let (lat, lon, alt) = base.lla_at(t);
                let base_ecef = lla_to_ecef(lat, lon, alt);
                let d = ramp.offset_ecef(t, lat, lon);
                let ecef = [
                    base_ecef[0] + d[0],
                    base_ecef[1] + d[1],
                    base_ecef[2] + d[2],
                ];
                (ecef, ecef_to_lla(ecef))
            }
            _ => {
                let (lat, lon, alt) = self.lla_at(t);
                (lla_to_ecef(lat, lon, alt), (lat, lon, alt))
            }
        }
    }

    fn static_bounds(&self) -> (bool, f64, f64) {
        match self {
            Self::Static(_) => (true, 0.0, 0.0),
            Self::Csv(rows) => (false, rows[0].t, rows[rows.len() - 1].t),
            Self::Perturbed(base, _) => base.static_bounds(),
        }
    }

    /// ECEF velocity by finite difference: central inside the trajectory,
    /// one-sided at the ends so the first/last samples are not halved.
    pub fn velocity_ecef(&self, t: f64) -> [f64; 3] {
        if matches!(self, Self::Static(_)) {
            return [0.0, 0.0, 0.0];
        }
        let h = 0.005;
        let (is_static, first, last) = self.static_bounds();
        let (p1, p0, dt) = if !is_static && t - h < first {
            (self.ecef_at(t + h), self.ecef_at(t), h)
        } else if !is_static && t + h > last {
            (self.ecef_at(t), self.ecef_at(t - h), h)
        } else {
            (self.ecef_at(t + h), self.ecef_at(t - h), 2.0 * h)
        };
        [
            (p1[0] - p0[0]) / dt,
            (p1[1] - p0[1]) / dt,
            (p1[2] - p0[2]) / dt,
        ]
    }

    /// East/north/up velocity.
    pub fn velocity_enu(&self, t: f64) -> [f64; 3] {
        let (lat, lon, _) = self.lla_at(t);
        ecef_to_enu(self.velocity_ecef(t), lat, lon)
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::Static(_) => "static",
            Self::Csv(_) => "csv",
            Self::Perturbed(base, _) => base.description(),
        }
    }

    pub fn start_lla(&self) -> (f64, f64, f64) {
        self.lla_at(0.0)
    }

    pub fn last_time(&self) -> f64 {
        match self {
            Self::Static(_) => 0.0,
            Self::Perturbed(base, _) => base.last_time(),
            Self::Csv(rows) => rows[rows.len() - 1].t,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn static_motion() {
        let p = RxPath::static_lla(31.2304, 121.4737, 10.0);
        assert_eq!(p.lla_at(123.0), (31.2304, 121.4737, 10.0));
        assert_eq!(p.velocity_enu(5.0), [0.0, 0.0, 0.0]);
        let e = p.ecef_at(0.0);
        assert!((e[0] + 2_850_078.0).abs() < 1.0);
        assert!((e[1] - 4_655_700.0).abs() < 1.0);
        assert!((e[2] - 3_287_768.0).abs() < 1.0);
    }

    #[test]
    fn csv_interpolation() {
        let path = std::env::temp_dir().join("gnss_synth_traj_test.csv");
        let mut f = std::fs::File::create(&path).unwrap();
        writeln!(f, "t,lat,lon,alt").unwrap();
        writeln!(f, "0,31.0,121.0,10").unwrap();
        writeln!(f, "1,31.001,121.001,12").unwrap();
        writeln!(f, "2,31.002,121.002,14").unwrap();
        drop(f);
        let p = RxPath::from_csv(&path).unwrap();
        assert_eq!(p.description(), "csv");
        let (lat, lon, alt) = p.lla_at(0.5);
        assert!((lat - 31.0005).abs() < 1e-12);
        assert!((lon - 121.0005).abs() < 1e-12);
        assert!((alt - 11.0).abs() < 1e-12);
        let v = p.velocity_enu(0.5);
        // Moving north-east at ~111 m/s and 2 m/s up.
        assert!((v[0] - 95.0).abs() < 8.0, "east {v:?}");
        assert!((v[1] - 111.0).abs() < 8.0, "north {v:?}");
        assert!((v[2] - 2.0).abs() < 0.2, "up {v:?}");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn spoof_ramp_is_c2_smooth() {
        let ramp = SpoofRamp::parse("10:20:100:20:-5").unwrap();
        assert_eq!(ramp.progress(0.0), 0.0);
        assert_eq!(ramp.progress(10.0), 0.0);
        assert_eq!(ramp.progress(30.0), 1.0);
        assert_eq!(ramp.progress(100.0), 1.0);
        assert!((ramp.progress(20.0) - 0.5).abs() < 1e-12);
        assert_eq!(ramp.offset_enu(5.0), [0.0, 0.0, 0.0]);
        assert_eq!(ramp.offset_enu(40.0), [100.0, 20.0, -5.0]);

        // C² endpoints: value and first/second derivatives vanish at both ends.
        let h = 1e-3;
        let s = |t: f64| ramp.progress(t);
        for &t in &[10.0, 30.0] {
            let v = (s(t + h) - s(t - h)) / (2.0 * h);
            let a = (s(t + h) - 2.0 * s(t) + s(t - h)) / (h * h);
            assert!(v.abs() < 1e-6, "velocity jump at {t}: {v}");
            assert!(a.abs() < 1e-3, "acceleration jump at {t}: {a}");
        }
        // Monotonic and symmetric blend.
        let mut prev = 0.0;
        for i in 0..=100 {
            let u = i as f64 / 100.0;
            let v = s(10.0 + 20.0 * u);
            assert!(v >= prev - 1e-15 && (0.0..=1.0).contains(&v));
            assert!((v + s(30.0 - 20.0 * u) - 1.0).abs() < 1e-12);
            prev = v;
        }

        assert!(SpoofRamp::parse("-1:10:100:0:0").is_err());
        assert!(SpoofRamp::parse("0:0:100:0:0").is_err());
        assert!(SpoofRamp::parse("0:-1:100:0:0").is_err());
        assert!(SpoofRamp::parse("0:10:NaN:0:0").is_err());
        assert!(SpoofRamp::parse("0:10:inf:0:0").is_err());
        assert!(SpoofRamp::parse("0:10:100:0").is_err());
    }

    #[test]
    fn perturbed_path_shifts_enu_and_preserves_hold() {
        let base_lla = (31.2304, 121.4737, 10.0);
        let base = RxPath::static_lla(base_lla.0, base_lla.1, base_lla.2);
        let ramp = SpoofRamp::parse("5:10:100:20:-5").unwrap();
        let path = base.with_spoof_ramp(Some(ramp));

        // Before/at hold the base position is returned exactly.
        assert_eq!(path.lla_at(0.0), base.lla_at(0.0));
        assert_eq!(path.lla_at(5.0), base.lla_at(5.0));
        assert_eq!(path.ecef_at(5.0), base.ecef_at(5.0));
        assert_eq!(path.ecef_lla_at(5.0).0, base.ecef_lla_at(5.0).0);

        // After the ramp the ECEF displacement is exactly the ENU vector.
        let start_ecef = base.ecef_at(0.0);
        let end_ecef = path.ecef_at(100.0);
        let d = [
            end_ecef[0] - start_ecef[0],
            end_ecef[1] - start_ecef[1],
            end_ecef[2] - start_ecef[2],
        ];
        let enu = ecef_to_enu(d, base_lla.0, base_lla.1);
        assert!((enu[0] - 100.0).abs() < 1e-6, "east {enu:?}");
        assert!((enu[1] - 20.0).abs() < 1e-6, "north {enu:?}");
        assert!((enu[2] + 5.0).abs() < 1e-6, "up {enu:?}");
        let (ecef, lla) = path.ecef_lla_at(100.0);
        assert_eq!(ecef, end_ecef);
        // 20 m north is ~1.8e-4 deg of latitude.
        assert!(
            lla.0 > base_lla.0 && (lla.0 - base_lla.0) < 1e-3,
            "lat {lla:?}"
        );
        assert!(lla.1 > base_lla.1, "east shift must increase longitude");

        // Velocity ramps smoothly and returns to zero after the ramp.  The
        // hold boundary uses a central finite difference, so the C² quintic
        // leaves only a tiny numerical residual there.
        let v_hold = path.velocity_enu(5.0);
        assert!(v_hold.iter().all(|v| v.abs() < 1e-3), "at hold {v_hold:?}");
        let v_mid = path.velocity_enu(10.0);
        // s'(0.5) = 1.875, so 1.875 * (100, 20, -5) / 10 s.
        assert!((v_mid[0] - 18.75).abs() < 0.05, "east velocity {v_mid:?}");
        assert!((v_mid[1] - 3.75).abs() < 0.05, "north velocity {v_mid:?}");
        assert!((v_mid[2] + 0.9375).abs() < 0.05, "up velocity {v_mid:?}");
        let v_after = path.velocity_enu(40.0);
        assert!(v_after.iter().all(|v| v.abs() < 1e-6), "after {v_after:?}");
    }

    #[test]
    fn bad_csv_errors() {
        let path = std::env::temp_dir().join("gnss_synth_bad_traj.csv");
        std::fs::write(&path, "t,lat,lon,alt\n0,1,2\n").unwrap();
        assert!(RxPath::from_csv(&path).is_err());
        std::fs::remove_file(&path).ok();
    }
}
