//! Receiver motion: a static point or a 10 Hz lat/lon/alt CSV trajectory.
//!
//! The CSV format is `t,lat,lon,alt` with `t` in seconds relative to the
//! scenario start.  Positions are interpolated linearly in geodetic space,
//! which is well below the millimetre level for 10 Hz data over short
//! baselines.

use std::fs;
use std::path::Path;

use anyhow::{bail, Context, Result};
use gnss_core::coords::{ecef_to_enu, lla_to_ecef};

#[derive(Clone, Copy, Debug)]
pub struct LlaPoint {
    pub t: f64,
    pub lat: f64,
    pub lon: f64,
    pub alt: f64,
}

#[derive(Clone, Debug)]
pub enum RxPath {
    Static(LlaPoint),
    Csv(Vec<LlaPoint>),
}

impl RxPath {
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
        let (lat, lon, alt) = self.lla_at(t);
        lla_to_ecef(lat, lon, alt)
    }

    /// ECEF velocity by finite difference: central inside the trajectory,
    /// one-sided at the ends so the first/last samples are not halved.
    pub fn velocity_ecef(&self, t: f64) -> [f64; 3] {
        let h = 0.005;
        let (p1, p0, dt) = match self {
            Self::Static(_) => return [0.0, 0.0, 0.0],
            Self::Csv(rows) => {
                let first = rows[0].t;
                let last = rows[rows.len() - 1].t;
                if t - h < first {
                    (self.ecef_at(t + h), self.ecef_at(t), h)
                } else if t + h > last {
                    (self.ecef_at(t), self.ecef_at(t - h), h)
                } else {
                    (self.ecef_at(t + h), self.ecef_at(t - h), 2.0 * h)
                }
            }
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
        }
    }

    pub fn start_lla(&self) -> (f64, f64, f64) {
        self.lla_at(0.0)
    }

    pub fn last_time(&self) -> f64 {
        match self {
            Self::Static(_) => 0.0,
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
    fn bad_csv_errors() {
        let path = std::env::temp_dir().join("gnss_synth_bad_traj.csv");
        std::fs::write(&path, "t,lat,lon,alt\n0,1,2\n").unwrap();
        assert!(RxPath::from_csv(&path).is_err());
        std::fs::remove_file(&path).ok();
    }
}
