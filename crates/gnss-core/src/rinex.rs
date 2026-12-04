//! RINEX 2 GPS broadcast navigation parser.
//!
//! The parser reads the fixed-column RINEX 2 navigation format (version 2.xx,
//! GPS records).  Field meanings and scaling are defined by the GPS interface
//! specification, IS-GPS-200 §20.3.3.3 (subframe 1) and §20.3.3.4 (subframes
//! 2 and 3); RINEX itself only changes the on-disk representation.

use std::fs;
use std::path::Path;

use crate::beidou::{BeidouEph, BDT_SECOND_OFFSET, BDT_WEEK_OFFSET};
use crate::coords::C;
use crate::galileo::{GalileoEph, GalileoIono};
use crate::glonass::GlonassEph;
use crate::time::{from_gps_civil, GpsTime};

/// Broadcast ephemeris for one GPS satellite.
#[derive(Clone, Debug)]
pub struct Ephemeris {
    pub prn: u8,
    /// Clock reference epoch (GPS time).
    pub toc: GpsTime,
    /// Ephemeris reference epoch (GPS time).
    pub toe: GpsTime,
    /// Time-of-week used in the Ω node reference term.  BeiDou defines the
    /// node at its BDT toe, which is 14 s behind GPS time; GPS/Galileo use
    /// their own toe.
    pub omega_ref_tow: Option<f64>,
    /// GPS week associated with `toe` / `toc` as transmitted.
    pub week: i32,

    // Clock correction polynomial (IS-GPS-200 §20.3.3.3.3.1).
    pub af0: f64,
    pub af1: f64,
    pub af2: f64,
    /// L1 - L2 group delay differential (IS-GPS-200 §20.3.3.3.3.2).
    pub tgd: f64,

    // Keplerian elements (IS-GPS-200 §20.3.3.4).
    pub iode: u16,
    pub iodc: u16,
    pub crs: f64,
    pub delta_n: f64,
    pub m0: f64,
    pub cuc: f64,
    pub e: f64,
    pub cus: f64,
    pub sqrt_a: f64,
    pub cic: f64,
    pub omega0: f64,
    pub cis: f64,
    pub i0: f64,
    pub crc: f64,
    pub omega: f64,
    pub omega_dot: f64,
    pub idot: f64,

    /// SV health word (0 = healthy).
    pub health: u8,
    /// User range accuracy as stored by RINEX (metres).
    pub ura_m: f64,
    /// Fit interval in hours (RINEX fit interval field).
    pub fit_interval: f64,
    /// Code(s) on L2 as transmitted (0..=3).
    pub codes_l2: u8,
    /// L2 P data flag.
    pub l2p_flag: u8,
}

impl Ephemeris {
    /// Absolute GPS seconds of the ephemeris reference epoch.
    pub fn toe_abs(&self) -> f64 {
        self.toe.absolute()
    }

    /// Absolute GPS seconds of the clock reference epoch.
    pub fn toc_abs(&self) -> f64 {
        self.toc.absolute()
    }

    /// Semi-major axis (m).
    pub fn semi_major_axis(&self) -> f64 {
        self.sqrt_a * self.sqrt_a
    }

    /// Return a copy whose reference epochs are moved to `target`.
    ///
    /// Only the broadcast mean anomaly and node are advanced; this is intended
    /// for synthetic scenarios outside the uploaded navigation file, not for
    /// precise orbit determination.  The generated signal and its navigation
    /// message use the same shifted elements, so a receiver stays self-
    /// consistent even when the target date is outside the RINEX span.
    pub fn retimed_to(&self, target: GpsTime) -> Self {
        let dt = wrap_half_week(target.absolute() - self.toe_abs());
        let a = self.semi_major_axis();
        let n = (MU / (a * a * a)).sqrt() + self.delta_n;
        let mut eph = self.clone();
        eph.toe = target;
        eph.toc = target;
        eph.week = target.week;
        eph.m0 = wrap_pi(self.m0 + n * dt);
        eph.omega0 = wrap_pi(self.omega0 + self.omega_dot * dt);
        eph.i0 = self.i0 + self.idot * dt;
        eph.af0 = self.af0 + self.af1 * dt + self.af2 * dt * dt;
        if self.omega_ref_tow.is_some() {
            eph.omega_ref_tow = Some((target.tow - 14.0).rem_euclid(604_800.0));
        }
        eph
    }

    /// Broadcast L1 clock bias, including relativistic correction and TGD.
    ///
    /// IS-GPS-200 §20.3.3.3.3.1 eq. (1)-(2) and §20.3.3.3.3.2:
    /// `t = t_sv - dt_sv`, `dt_sv = af0 + af1*dt + af2*dt^2 + dt_rel - TGD`
    /// for an L1 single-frequency user.
    pub fn clock_bias(&self, t_abs: f64) -> f64 {
        let (ecc_anomaly, _) = self.kepler(t_abs);
        let dt = wrap_half_week(t_abs - self.toc_abs());
        let rel = relativistic_correction(self.e, self.sqrt_a, ecc_anomaly);
        self.af0 + self.af1 * dt + self.af2 * dt * dt + rel - self.tgd
    }

    /// Clock drift (s/s), used for range-rate bookkeeping.
    pub fn clock_drift(&self, t_abs: f64) -> f64 {
        let (ecc_anomaly, edot) = self.kepler(t_abs);
        let dt = wrap_half_week(t_abs - self.toc_abs());
        let drel = relativistic_rate(self.e, self.sqrt_a, ecc_anomaly, edot);
        self.af1 + 2.0 * self.af2 * dt + drel
    }

    /// Solve Kepler's equation and return `(E, dE/dt)`.
    pub fn kepler(&self, t_abs: f64) -> (f64, f64) {
        let a = self.semi_major_axis();
        let n0 = (MU / (a * a * a)).sqrt();
        let n = n0 + self.delta_n;
        let mut tk = t_abs - self.toe_abs();
        if tk > 302_400.0 {
            tk -= 604_800.0;
        } else if tk < -302_400.0 {
            tk += 604_800.0;
        }
        let m = self.m0 + n * tk;
        let mut e = m;
        for _ in 0..12 {
            let f = e - self.e * e.sin() - m;
            let fp = 1.0 - self.e * e.cos();
            let step = f / fp;
            e -= step;
            if step.abs() < 1e-14 {
                break;
            }
        }
        let edot = n / (1.0 - self.e * e.cos());
        (e, edot)
    }
}

/// Earth's universal gravitational parameter (m^3/s^2).
pub const MU: f64 = 3.986_005e14;
/// WGS84 Earth rotation rate (rad/s), IS-GPS-200 Table 20-IV.
pub const OMEGA_E: f64 = 7.292_115_146_7e-5;
/// Relativistic correction constant F (s / sqrt(m)), IS-GPS-200 §20.3.3.3.3.1.
pub const F_REL: f64 = -4.442_807_633e-10;
/// Nominal L1 carrier frequency (Hz).
pub const F_L1: f64 = 1_575_420_000.0;
/// Nominal L1 wavelength (m).
pub const LAMBDA_L1: f64 = C / F_L1;

/// Relativistic clock correction `F * e * sqrt(A) * sin(E)`.
pub fn relativistic_correction(e: f64, sqrt_a: f64, ecc_anomaly: f64) -> f64 {
    F_REL * e * sqrt_a * ecc_anomaly.sin()
}

/// Time derivative of the relativistic clock correction.
pub fn relativistic_rate(e: f64, sqrt_a: f64, ecc_anomaly: f64, edot: f64) -> f64 {
    F_REL * e * sqrt_a * ecc_anomaly.cos() * edot
}

/// Wrap a time difference into `[-302400, 302400]` seconds (half a week).
pub fn wrap_half_week(dt: f64) -> f64 {
    let mut d = dt;
    if d > 302_400.0 {
        d -= 604_800.0;
    } else if d < -302_400.0 {
        d += 604_800.0;
    }
    d
}

fn wrap_pi(angle: f64) -> f64 {
    let two_pi = 2.0 * std::f64::consts::PI;
    (angle + std::f64::consts::PI).rem_euclid(two_pi) - std::f64::consts::PI
}

/// Ionospheric coefficients (IS-GPS-200 §20.3.3.5.2.5, subframe 4 page 18).
#[derive(Clone, Copy, Debug, Default)]
pub struct IonoParams {
    pub alpha: [f64; 4],
    pub beta: [f64; 4],
}

/// UTC parameters (IS-GPS-200 Table 20-IX, subframe 4 page 18).
#[derive(Clone, Copy, Debug)]
pub struct UtcParams {
    pub a0: f64,
    pub a1: f64,
    /// Reference time of UTC parameters (seconds of week).
    pub tot: u32,
    /// UTC reference week number.
    pub wn_t: u16,
    /// Delta time due to leap seconds (`dt_LS`).
    pub dt_ls: i8,
    /// Week number of the leap-second event.
    pub wn_lsf: u16,
    /// Day number of the leap-second event.
    pub dn: i8,
    /// Delta time due to future leap seconds.
    pub dt_lsf: i8,
}

impl UtcParams {
    /// Build plausible UTC data from a RINEX header and the scenario week.
    pub fn from_header(
        a0: Option<f64>,
        a1: Option<f64>,
        tot: Option<u32>,
        wn: Option<u16>,
        leap_seconds: i32,
    ) -> Self {
        Self {
            a0: a0.unwrap_or(0.0),
            a1: a1.unwrap_or(0.0),
            tot: tot.unwrap_or(0),
            wn_t: wn.unwrap_or(0),
            dt_ls: leap_seconds.clamp(0, 127) as i8,
            wn_lsf: wn.unwrap_or(0),
            dn: 7,
            dt_lsf: leap_seconds.clamp(0, 127) as i8,
        }
    }
}

/// Parsed RINEX navigation file.
#[derive(Clone, Debug)]
pub struct RinexNav {
    pub ephemerides: Vec<Ephemeris>,
    pub galileo: Vec<GalileoEph>,
    pub beidou: Vec<BeidouEph>,
    pub glonass: Vec<GlonassEph>,
    /// QZSS L1 C/A broadcast ephemerides (RINEX `J` records, PRN 1-10).
    pub qzss: Vec<Ephemeris>,
    pub gal_iono: GalileoIono,
    pub iono: IonoParams,
    pub utc_a0: Option<f64>,
    pub utc_a1: Option<f64>,
    pub utc_tot: Option<u32>,
    pub utc_wn_t: Option<u16>,
    pub leap_seconds: Option<i32>,
    pub warnings: Vec<String>,
}

/// Align an anchor to a broadcast ephemeris grid.
///
/// `bdt_offset_s` is added before rounding and removed afterwards so BeiDou
/// D1 (`(toe - 14) % 8 == 0`) aligns in BDT while GPS/Galileo/GLONASS use 0.
pub fn align_time_to_grid(anchor: GpsTime, lsb_s: f64, bdt_offset_s: f64) -> GpsTime {
    let absolute = anchor.absolute();
    let rounded = ((absolute + bdt_offset_s) / lsb_s).round() * lsb_s - bdt_offset_s;
    let week = (rounded / 604_800.0).floor() as i32;
    GpsTime {
        week,
        tow: rounded - week as f64 * 604_800.0,
    }
}

/// Per-constellation retime targets (same absolute instant, different grids).
#[derive(Clone, Copy, Debug)]
pub struct RetimeGrids {
    pub gps: GpsTime,
    pub qzss: GpsTime,
    pub galileo: GpsTime,
    pub beidou: GpsTime,
    pub glonass: GpsTime,
}

impl RetimeGrids {
    pub fn uniform(target: GpsTime) -> Self {
        Self {
            gps: target,
            qzss: target,
            galileo: target,
            beidou: target,
            glonass: target,
        }
    }
}

impl RinexNav {
    /// Return a navigation set whose records are shifted to `target`.
    ///
    /// Useful when the operator asks for an arbitrary simulation instant
    /// outside the uploaded daily file.  This is a synthetic propagation, not
    /// an IGS precise product.
    pub fn retimed_to(&self, target: GpsTime) -> Self {
        self.retimed_with_grids(&RetimeGrids::uniform(target))
    }

    /// Retime each constellation onto its own broadcast toe/toc grid.
    ///
    /// `gps_lsb_s` is 16 s for LNAV or 300 s for CNAV/CNAV-2; BeiDou uses 8 s
    /// for D1 or 300 s for B-CNAV1/2/3; Galileo is 60 s and GLONASS 900 s.
    pub fn retimed_per_system(&self, anchor: GpsTime, gps_lsb_s: f64, bds_lsb_s: f64) -> Self {
        self.retimed_with_grids(&RetimeGrids {
            gps: align_time_to_grid(anchor, gps_lsb_s, 0.0),
            qzss: align_time_to_grid(anchor, gps_lsb_s, 0.0),
            galileo: align_time_to_grid(anchor, 60.0, 0.0),
            beidou: align_time_to_grid(anchor, bds_lsb_s, -14.0),
            glonass: align_time_to_grid(anchor, 900.0, 0.0),
        })
    }

    fn retimed_with_grids(&self, grids: &RetimeGrids) -> Self {
        let mut nav = self.clone();
        let gps_abs = grids.gps.absolute();
        let qzss_abs = grids.qzss.absolute();
        let gal_abs = grids.galileo.absolute();
        let bds_abs = grids.beidou.absolute();
        let glo_abs = grids.glonass.absolute();
        let mut gps_prns: Vec<u8> = self.ephemerides.iter().map(|e| e.prn).collect();
        gps_prns.sort_unstable();
        gps_prns.dedup();
        nav.ephemerides = gps_prns
            .into_iter()
            .filter_map(|prn| {
                self.ephemerides
                    .iter()
                    .filter(|e| e.prn == prn)
                    .min_by(|a, b| {
                        (a.toe_abs() - gps_abs)
                            .abs()
                            .total_cmp(&(b.toe_abs() - gps_abs).abs())
                    })
                    .map(|e| e.retimed_to(grids.gps))
            })
            .collect();

        let mut qzss_prns: Vec<u8> = self.qzss.iter().map(|e| e.prn).collect();
        qzss_prns.sort_unstable();
        qzss_prns.dedup();
        nav.qzss = qzss_prns
            .into_iter()
            .filter_map(|prn| {
                self.qzss
                    .iter()
                    .filter(|e| e.prn == prn)
                    .min_by(|a, b| {
                        (a.toe_abs() - qzss_abs)
                            .abs()
                            .total_cmp(&(b.toe_abs() - qzss_abs).abs())
                    })
                    .map(|e| e.retimed_to(grids.qzss))
            })
            .collect();

        let mut gal_prns: Vec<u8> = self.galileo.iter().map(|e| e.svid).collect();
        gal_prns.sort_unstable();
        gal_prns.dedup();
        nav.galileo = gal_prns
            .into_iter()
            .filter_map(|svid| {
                self.galileo
                    .iter()
                    .filter(|e| e.svid == svid)
                    .min_by(|a, b| {
                        (a.toe.absolute() - gal_abs)
                            .abs()
                            .total_cmp(&(b.toe.absolute() - gal_abs).abs())
                    })
                    .map(|e| e.retimed_to(grids.galileo))
            })
            .collect();

        let mut bds_svids: Vec<u8> = self.beidou.iter().map(|e| e.svid).collect();
        bds_svids.sort_unstable();
        bds_svids.dedup();
        nav.beidou = bds_svids
            .into_iter()
            .filter_map(|svid| {
                self.beidou
                    .iter()
                    .filter(|e| e.svid == svid)
                    .min_by(|a, b| {
                        (a.toe.absolute() - bds_abs)
                            .abs()
                            .total_cmp(&(b.toe.absolute() - bds_abs).abs())
                    })
                    .map(|e| e.retimed_to(grids.beidou))
            })
            .collect();

        let leap_seconds = self.leap_seconds_or_default();
        let mut glo_slots: Vec<u8> = self.glonass.iter().map(|e| e.slot).collect();
        glo_slots.sort_unstable();
        glo_slots.dedup();
        nav.glonass = glo_slots
            .into_iter()
            .filter_map(|slot| {
                self.glonass
                    .iter()
                    .filter(|e| e.slot == slot)
                    .min_by(|a, b| {
                        (a.tb_gps_abs - glo_abs)
                            .abs()
                            .total_cmp(&(b.tb_gps_abs - glo_abs).abs())
                    })
                    .map(|e| e.retimed_to(grids.glonass, leap_seconds))
            })
            .collect();
        nav
    }

    /// Parse a RINEX 2 GPS navigation file.
    pub fn parse_file(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|e| format!("cannot read RINEX navigation file {}: {e}", path.display()))?;
        Self::parse_str(&text)
    }

    /// Parse RINEX 2 navigation text.
    pub fn parse_str(text: &str) -> Result<Self, String> {
        let lines: Vec<&str> = text.lines().collect();
        let header_end = lines
            .iter()
            .position(|l| l.contains("END OF HEADER"))
            .ok_or_else(|| "RINEX file has no 'END OF HEADER' line".to_string())?;

        let mut nav = RinexNav {
            ephemerides: Vec::new(),
            galileo: Vec::new(),
            beidou: Vec::new(),
            glonass: Vec::new(),
            qzss: Vec::new(),
            gal_iono: GalileoIono::default(),
            iono: IonoParams::default(),
            utc_a0: None,
            utc_a1: None,
            utc_tot: None,
            utc_wn_t: None,
            leap_seconds: None,
            warnings: Vec::new(),
        };
        nav.parse_header(&lines[..header_end]);

        let is_v3 = lines[..header_end]
            .iter()
            .find(|l| l.contains("RINEX VERSION / TYPE"))
            .map(|l| l.trim_start().starts_with('3') || l.trim_start().starts_with('4'))
            .unwrap_or(false);

        let mut i = header_end + 1;
        let mut bad_records = 0usize;
        let leap_seconds = nav.leap_seconds_or_default();
        while i < lines.len() {
            if lines[i].trim().is_empty() {
                i += 1;
                continue;
            }
            if is_v3 {
                let sys = lines[i].as_bytes().first().copied().unwrap_or(b' ');
                let record_lines = match sys {
                    b'R' | b'S' => 4,
                    b'G' | b'E' | b'C' | b'J' | b'I' => 8,
                    _ => {
                        i += 1;
                        continue;
                    }
                };
                if i + record_lines > lines.len() {
                    break;
                }
                if sys == b'G' {
                    match parse_record_v3(&lines[i..i + record_lines], 0.05) {
                        Ok(Some(eph)) => nav.ephemerides.push(eph),
                        Ok(None) => bad_records += 1,
                        Err(msg) => {
                            if bad_records < 3 {
                                nav.warnings
                                    .push(format!("record at line {}: {msg}", i + 1));
                            }
                            bad_records += 1;
                        }
                    }
                } else if sys == b'E' {
                    match parse_galileo_record_v3(&lines[i..i + record_lines]) {
                        Ok(Some(eph)) => nav.galileo.push(eph),
                        Ok(None) => bad_records += 1,
                        Err(msg) => {
                            if bad_records < 3 {
                                nav.warnings
                                    .push(format!("record at line {}: {msg}", i + 1));
                            }
                            bad_records += 1;
                        }
                    }
                } else if sys == b'C' {
                    match parse_beidou_record_v3(&lines[i..i + record_lines]) {
                        Ok(Some(eph)) => nav.beidou.push(eph),
                        Ok(None) => bad_records += 1,
                        Err(msg) => {
                            if bad_records < 3 {
                                nav.warnings
                                    .push(format!("record at line {}: {msg}", i + 1));
                            }
                            bad_records += 1;
                        }
                    }
                } else if sys == b'R' {
                    match parse_glonass_record_v3(&lines[i..i + record_lines], leap_seconds) {
                        Ok(Some(eph)) => nav.glonass.push(eph),
                        Ok(None) => bad_records += 1,
                        Err(msg) => {
                            if bad_records < 3 {
                                nav.warnings
                                    .push(format!("record at line {}: {msg}", i + 1));
                            }
                            bad_records += 1;
                        }
                    }
                } else if sys == b'J' {
                    match parse_record_v3(&lines[i..i + record_lines], 0.10) {
                        Ok(Some(eph)) => nav.qzss.push(eph),
                        Ok(None) => bad_records += 1,
                        Err(msg) => {
                            if bad_records < 3 {
                                nav.warnings
                                    .push(format!("record at line {}: {msg}", i + 1));
                            }
                            bad_records += 1;
                        }
                    }
                }
                i += record_lines;
                continue;
            }
            if i + 7 >= lines.len() {
                break;
            }
            match parse_record(&lines[i..i + 8]) {
                Ok(Some(eph)) => nav.ephemerides.push(eph),
                Ok(None) => bad_records += 1,
                Err(msg) => {
                    if bad_records < 3 {
                        nav.warnings
                            .push(format!("record at line {}: {msg}", i + 1));
                    }
                    bad_records += 1;
                }
            }
            i += 8;
        }

        if nav.ephemerides.is_empty()
            && nav.galileo.is_empty()
            && nav.beidou.is_empty()
            && nav.glonass.is_empty()
            && nav.qzss.is_empty()
        {
            return Err(
                "RINEX file contains no usable GPS, Galileo, BeiDou, GLONASS or QZSS ephemerides"
                    .to_string(),
            );
        }
        if bad_records > 0 {
            nav.warnings
                .push(format!("skipped {bad_records} malformed RINEX record(s)"));
        }
        Ok(nav)
    }

    fn parse_header(&mut self, header: &[&str]) {
        for line in header {
            let upper = line.to_uppercase();
            if upper.contains("ION ALPHA")
                || (upper.contains("IONOSPHERIC CORR") && line.starts_with("GPSA"))
            {
                if let Some(vals) = parse_float_fields(line, 4) {
                    self.iono.alpha = [vals[0], vals[1], vals[2], vals[3]];
                }
            } else if upper.contains("ION BETA")
                || (upper.contains("IONOSPHERIC CORR") && line.starts_with("GPSB"))
            {
                if let Some(vals) = parse_float_fields(line, 4) {
                    self.iono.beta = [vals[0], vals[1], vals[2], vals[3]];
                }
            } else if upper.contains("IONOSPHERIC CORR") && line.starts_with("GAL") {
                if let Some(vals) = parse_float_fields(line, 3) {
                    self.gal_iono = GalileoIono {
                        ai0: vals[0],
                        ai1: vals[1],
                        ai2: vals[2],
                    };
                }
            } else if upper.contains("DELTA-UTC")
                || (upper.contains("TIME SYSTEM CORR") && line.starts_with("GPUT"))
            {
                if let Some(vals) = parse_float_fields(line, 2) {
                    self.utc_a0 = Some(vals[0]);
                    self.utc_a1 = Some(vals[1]);
                }
                // Trailing integers: T (reference time), W (week).
                let tail: Vec<i64> = line
                    .split_whitespace()
                    .rev()
                    .filter_map(|t| t.parse::<i64>().ok())
                    .take(2)
                    .collect();
                if tail.len() == 2 {
                    self.utc_wn_t = Some((tail[0] as u16) & 0x3FF);
                    self.utc_tot = Some((tail[1] as u32).min(604_799));
                }
            } else if upper.contains("LEAP SECONDS") {
                if let Some(tok) = line.split_whitespace().next() {
                    if let Ok(v) = tok.parse::<i32>() {
                        self.leap_seconds = Some(v);
                    }
                }
            }
        }
    }

    /// Leap seconds from the header, or the modern default.
    pub fn leap_seconds_or_default(&self) -> i32 {
        self.leap_seconds
            .unwrap_or(crate::time::DEFAULT_LEAP_SECONDS)
    }

    /// Select the ephemeris for `prn` whose `toe` is closest to `t`, rejecting
    /// unhealthy satellites and datasets older than five hours.
    pub fn best_for_prn(&self, prn: u8, t: &GpsTime) -> Option<&Ephemeris> {
        let target = t.absolute();
        let mut best: Option<(&Ephemeris, f64)> = None;
        for eph in self.ephemerides.iter().filter(|e| e.prn == prn) {
            if eph.health != 0 {
                continue;
            }
            let dt = (eph.toe_abs() - target).abs();
            if dt > 5.0 * 3600.0 {
                continue;
            }
            if best.is_none_or(|(_, best_dt)| dt < best_dt) {
                best = Some((eph, dt));
            }
        }
        best.map(|(e, _)| e)
    }

    /// Select the QZSS ephemeris for `prn` (RINEX 1-10) closest to `t`.
    pub fn best_qzss(&self, prn: u8, t: &GpsTime, ignore_health: bool) -> Option<&Ephemeris> {
        let target = t.absolute();
        let mut best: Option<(&Ephemeris, f64)> = None;
        for eph in self.qzss.iter().filter(|e| e.prn == prn) {
            // QZSS RINEX health is a signal bitmask; bit 0 is L1 C/A.
            if !ignore_health && eph.health & 0x01 != 0 {
                continue;
            }
            let dt = (eph.toe_abs() - target).abs();
            if dt > 5.0 * 3600.0 {
                continue;
            }
            if best.is_none_or(|(_, best_dt)| dt < best_dt) {
                best = Some((eph, dt));
            }
        }
        best.map(|(e, _)| e)
    }

    /// Select the Galileo ephemeris for `svid` whose `toe` is closest to `t`.
    /// Records that include the I/NAV E1-B message are preferred, followed by
    /// records whose clock polynomial is referenced to E5a/E1.
    pub fn best_galileo(&self, svid: u8, t: &GpsTime) -> Option<&GalileoEph> {
        let target = t.absolute();
        let mut best: Option<(&GalileoEph, (u8, f64))> = None;
        for eph in self.galileo.iter().filter(|e| e.svid == svid) {
            // E1-B data valid (DVS) and healthy (HS) bits.
            if eph.health & 0b111 != 0 {
                continue;
            }
            let dt = (eph.toe.absolute() - target).abs();
            if dt > 5.0 * 3600.0 {
                continue;
            }
            let score = (if eph.data_sources & 0x1 != 0 { 0 } else { 1 }, dt);
            if best.is_none_or(|(_, best_score)| score < best_score) {
                best = Some((eph, score));
            }
        }
        best.map(|(e, _)| e)
    }

    /// Select the BeiDou ephemeris for `svid` whose `toe` is closest to `t`.
    pub fn best_beidou(&self, svid: u8, t: &GpsTime) -> Option<&BeidouEph> {
        let target = t.absolute();
        let mut best: Option<(&BeidouEph, f64)> = None;
        for eph in self.beidou.iter().filter(|e| e.svid == svid) {
            if eph.health != 0 {
                continue;
            }
            let dt = (eph.toe.absolute() - target).abs();
            if dt > 5.0 * 3600.0 {
                continue;
            }
            if best.is_none_or(|(_, best_dt)| dt < best_dt) {
                best = Some((eph, dt));
            }
        }
        best.map(|(e, _)| e)
    }

    /// Select the GLONASS ephemeris for orbital slot `slot` closest to `t`.
    pub fn best_glonass(&self, slot: u8, t: &GpsTime) -> Option<&GlonassEph> {
        let target = t.absolute();
        let mut best: Option<(&GlonassEph, f64)> = None;
        for eph in self.glonass.iter().filter(|e| e.slot == slot) {
            if eph.health != 0 {
                continue;
            }
            let dt = (eph.tb_gps_abs - target).abs();
            if dt > 5.0 * 3600.0 {
                continue;
            }
            if best.is_none_or(|(_, best_dt)| dt < best_dt) {
                best = Some((eph, dt));
            }
        }
        best.map(|(e, _)| e)
    }

    /// All healthy GLONASS orbital slots present in the file.
    pub fn healthy_glonass_slots(&self) -> Vec<u8> {
        let mut slots: Vec<u8> = self
            .glonass
            .iter()
            .filter(|e| e.health == 0)
            .map(|e| e.slot)
            .collect();
        slots.sort_unstable();
        slots.dedup();
        slots
    }

    /// All healthy BeiDou SVIDs present in the file.
    pub fn healthy_beidou_svids(&self) -> Vec<u8> {
        let mut svids: Vec<u8> = self
            .beidou
            .iter()
            .filter(|e| e.health == 0)
            .map(|e| e.svid)
            .collect();
        svids.sort_unstable();
        svids.dedup();
        svids
    }

    /// All Galileo SVIDs present in the file (healthy E1-B records only).
    pub fn healthy_galileo_svids(&self) -> Vec<u8> {
        let mut svids: Vec<u8> = self
            .galileo
            .iter()
            .filter(|e| e.health & 0b111 == 0)
            .map(|e| e.svid)
            .collect();
        svids.sort_unstable();
        svids.dedup();
        svids
    }
    pub fn healthy_prns(&self) -> Vec<u8> {
        let mut prns: Vec<u8> = self
            .ephemerides
            .iter()
            .filter(|e| e.health == 0)
            .map(|e| e.prn)
            .collect();
        prns.sort_unstable();
        prns.dedup();
        prns
    }
}

/// Parse one RINEX 2 navigation record (first line + seven data lines).
fn parse_record(lines: &[&str]) -> Result<Option<Ephemeris>, String> {
    if lines.len() < 8 {
        return Err("truncated record".to_string());
    }
    let first = lines[0];
    if first.trim().is_empty() {
        return Ok(None);
    }
    let prn: u8 = first
        .get(0..2)
        .map(str::trim)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "missing PRN".to_string())?;
    if !(1..=64).contains(&prn) {
        return Err(format!("PRN {prn} out of range"));
    }
    let year2: i64 = fixed_int(first, 3, 2).ok_or_else(|| "bad epoch year".to_string())?;
    let year = if year2 >= 80 {
        1900 + year2
    } else {
        2000 + year2
    };
    let month = fixed_int(first, 6, 2).unwrap_or(1).clamp(1, 12) as u32;
    let day = fixed_int(first, 9, 2).unwrap_or(1).clamp(1, 31) as u32;
    let hour = fixed_int(first, 12, 2).unwrap_or(0).clamp(0, 23) as u32;
    let minute = fixed_int(first, 15, 2).unwrap_or(0).clamp(0, 59) as u32;
    let second = fixed_float(first, 18, 4).unwrap_or(0.0).clamp(0.0, 60.0);
    let toc = from_gps_civil(year, month, day, hour, minute, second);

    let mut values = Vec::with_capacity(31);
    for k in 0..3 {
        values.push(field19(first, 22 + k * 19));
    }
    for line in &lines[1..8] {
        for k in 0..4 {
            values.push(field19(line, 3 + k * 19));
        }
    }

    let v = |i: usize| values.get(i).copied().unwrap_or(0.0);
    let iode = (v(3).round() as i64 & 0xFF) as u16;
    let sqrt_a = v(10);
    let e = v(8);
    if !(4000.0..7000.0).contains(&sqrt_a) || !(0.0..0.05).contains(&e) {
        return Ok(None);
    }

    let week_raw = v(21).round() as i32;
    let week = if (1000..=4000).contains(&week_raw) {
        week_raw
    } else {
        toc.week
    };
    let toe_sow = v(11).rem_euclid(604_800.0);
    let mut toe_abs = week as f64 * 604_800.0 + toe_sow;
    let toc_abs = toc.absolute();
    // Keep toe within half a week of toc.
    if toe_abs - toc_abs > 302_400.0 {
        toe_abs -= 604_800.0;
    } else if toe_abs - toc_abs < -302_400.0 {
        toe_abs += 604_800.0;
    }
    let toe = GpsTime::from_absolute(toe_abs);

    let health_raw = v(24).round() as i64;
    Ok(Some(Ephemeris {
        prn,
        toc,
        toe,
        week,
        omega_ref_tow: None,
        af0: v(0),
        af1: v(1),
        af2: v(2),
        tgd: v(25),
        iode,
        iodc: (v(26).round() as i64 & 0x3FF) as u16,
        crs: v(4),
        delta_n: v(5),
        m0: v(6),
        cuc: v(7),
        e,
        cus: v(9),
        sqrt_a,
        cic: v(12),
        omega0: v(13),
        cis: v(14),
        i0: v(15),
        crc: v(16),
        omega: v(17),
        omega_dot: v(18),
        idot: v(19),
        health: (health_raw & 0xFF) as u8,
        ura_m: v(23),
        fit_interval: v(28),
        codes_l2: (v(20).round() as i64 & 0x3) as u8,
        l2p_flag: (v(22).round() as i64 & 0x1) as u8,
    }))
}

fn parse_record_v3(lines: &[&str], max_eccentricity: f64) -> Result<Option<Ephemeris>, String> {
    if lines.len() < 8 {
        return Err("truncated record".to_string());
    }
    let first = lines[0];
    if first.trim().is_empty() {
        return Ok(None);
    }
    let prn: u8 = first
        .get(1..3)
        .map(str::trim)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "missing PRN".to_string())?;
    if !(1..=64).contains(&prn) {
        return Err(format!("PRN {prn} out of range"));
    }
    let year = fixed_int(first, 4, 4).ok_or_else(|| "bad epoch year".to_string())?;
    let month = fixed_int(first, 9, 2).unwrap_or(1).clamp(1, 12) as u32;
    let day = fixed_int(first, 12, 2).unwrap_or(1).clamp(1, 31) as u32;
    let hour = fixed_int(first, 15, 2).unwrap_or(0).clamp(0, 23) as u32;
    let minute = fixed_int(first, 18, 2).unwrap_or(0).clamp(0, 59) as u32;
    let second = fixed_float(first, 21, 2).unwrap_or(0.0).clamp(0.0, 60.0);
    let toc = from_gps_civil(year, month, day, hour, minute, second);

    let mut values = Vec::with_capacity(31);
    for k in 0..3 {
        values.push(field19(first, 23 + k * 19));
    }
    for line in &lines[1..8] {
        for k in 0..4 {
            values.push(field19(line, 4 + k * 19));
        }
    }

    let v = |i: usize| values.get(i).copied().unwrap_or(0.0);
    let iode = (v(3).round() as i64 & 0xFF) as u16;
    let sqrt_a = v(10);
    let e = v(8);
    if !(4000.0..7000.0).contains(&sqrt_a) || !(0.0..max_eccentricity).contains(&e) {
        return Ok(None);
    }

    let week_raw = v(21).round() as i32;
    let week = if (1000..=4000).contains(&week_raw) {
        week_raw
    } else {
        toc.week
    };
    let toe_sow = v(11).rem_euclid(604_800.0);
    let mut toe_abs = week as f64 * 604_800.0 + toe_sow;
    let toc_abs = toc.absolute();
    if toe_abs - toc_abs > 302_400.0 {
        toe_abs -= 604_800.0;
    } else if toe_abs - toc_abs < -302_400.0 {
        toe_abs += 604_800.0;
    }
    let toe = GpsTime::from_absolute(toe_abs);

    let health_raw = v(24).round() as i64;
    Ok(Some(Ephemeris {
        prn,
        toc,
        toe,
        week,
        omega_ref_tow: None,
        af0: v(0),
        af1: v(1),
        af2: v(2),
        tgd: v(25),
        iode,
        iodc: (v(26).round() as i64 & 0x3FF) as u16,
        crs: v(4),
        delta_n: v(5),
        m0: v(6),
        cuc: v(7),
        e,
        cus: v(9),
        sqrt_a,
        cic: v(12),
        omega0: v(13),
        cis: v(14),
        i0: v(15),
        crc: v(16),
        omega: v(17),
        omega_dot: v(18),
        idot: v(19),
        health: (health_raw & 0xFF) as u8,
        ura_m: v(23),
        fit_interval: v(28),
        codes_l2: (v(20).round() as i64 & 0x3) as u8,
        l2p_flag: (v(22).round() as i64 & 0x1) as u8,
    }))
}

/// Parse one RINEX 3 Galileo navigation record (first line + seven data lines).
fn parse_galileo_record_v3(lines: &[&str]) -> Result<Option<GalileoEph>, String> {
    if lines.len() < 8 {
        return Err("truncated record".to_string());
    }
    let first = lines[0];
    if first.trim().is_empty() {
        return Ok(None);
    }
    let svid: u8 = first
        .get(1..3)
        .map(str::trim)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "missing SVID".to_string())?;
    if !(1..=64).contains(&svid) {
        return Err(format!("SVID {svid} out of range"));
    }
    let year = fixed_int(first, 4, 4).ok_or_else(|| "bad epoch year".to_string())?;
    let month = fixed_int(first, 9, 2).unwrap_or(1).clamp(1, 12) as u32;
    let day = fixed_int(first, 12, 2).unwrap_or(1).clamp(1, 31) as u32;
    let hour = fixed_int(first, 15, 2).unwrap_or(0).clamp(0, 23) as u32;
    let minute = fixed_int(first, 18, 2).unwrap_or(0).clamp(0, 59) as u32;
    let second = fixed_float(first, 21, 2).unwrap_or(0.0).clamp(0.0, 60.0);
    let toc = from_gps_civil(year, month, day, hour, minute, second);

    let mut values = Vec::with_capacity(31);
    for k in 0..3 {
        values.push(field19(first, 23 + k * 19));
    }
    for line in &lines[1..8] {
        for k in 0..4 {
            values.push(field19(line, 4 + k * 19));
        }
    }

    let v = |i: usize| values.get(i).copied().unwrap_or(0.0);
    let sqrt_a = v(10);
    let e = v(8);
    if !(4000.0..7000.0).contains(&sqrt_a) || !(0.0..0.05).contains(&e) {
        return Ok(None);
    }

    let data_sources = v(20).round().clamp(0.0, 65535.0) as u16;
    let week_raw = v(21).round() as i32;
    let week = if (1000..=4000).contains(&week_raw) {
        week_raw
    } else {
        toc.week
    };
    let toe_sow = v(11).rem_euclid(604_800.0);
    let mut toe_abs = week as f64 * 604_800.0 + toe_sow;
    let toc_abs = toc.absolute();
    if toe_abs - toc_abs > 302_400.0 {
        toe_abs -= 604_800.0;
    } else if toe_abs - toc_abs < -302_400.0 {
        toe_abs += 604_800.0;
    }
    let toe = GpsTime::from_absolute(toe_abs);

    Ok(Some(GalileoEph {
        svid,
        toc,
        toe,
        week,
        af0: v(0),
        af1: v(1),
        af2: v(2),
        iodnav: (v(3).round() as i64 & 0x3FF) as u16,
        data_sources,
        sisa_m: v(23),
        health: (v(24).round() as i64 & 0x1FF) as u16,
        bgd_e5a_e1: v(25),
        bgd_e5b_e1: v(26),
        crs: v(4),
        delta_n: v(5),
        m0: v(6),
        cuc: v(7),
        e,
        cus: v(9),
        sqrt_a,
        cic: v(12),
        omega0: v(13),
        cis: v(14),
        i0: v(15),
        crc: v(16),
        omega: v(17),
        omega_dot: v(18),
        idot: v(19),
    }))
}

/// Parse one RINEX 3 BeiDou navigation record (first line + seven data lines).
fn parse_beidou_record_v3(lines: &[&str]) -> Result<Option<BeidouEph>, String> {
    if lines.len() < 8 {
        return Err("truncated record".to_string());
    }
    let first = lines[0];
    if first.trim().is_empty() {
        return Ok(None);
    }
    let svid: u8 = first
        .get(1..3)
        .map(str::trim)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "missing SVID".to_string())?;
    if !(1..=63).contains(&svid) {
        return Err(format!("BeiDou SVID {svid} out of range"));
    }
    let year = fixed_int(first, 4, 4).ok_or_else(|| "bad epoch year".to_string())?;
    let month = fixed_int(first, 9, 2).unwrap_or(1).clamp(1, 12) as u32;
    let day = fixed_int(first, 12, 2).unwrap_or(1).clamp(1, 31) as u32;
    let hour = fixed_int(first, 15, 2).unwrap_or(0).clamp(0, 23) as u32;
    let minute = fixed_int(first, 18, 2).unwrap_or(0).clamp(0, 59) as u32;
    let second = fixed_float(first, 21, 2).unwrap_or(0.0).clamp(0.0, 60.0);
    // RINEX BeiDou epochs are in BDT, which trails GPS time by 14 s.
    let toc = GpsTime::from_absolute(
        from_gps_civil(year, month, day, hour, minute, second).absolute() + BDT_SECOND_OFFSET,
    );

    let mut values = Vec::with_capacity(31);
    for k in 0..3 {
        values.push(field19(first, 23 + k * 19));
    }
    for line in &lines[1..8] {
        for k in 0..4 {
            values.push(field19(line, 4 + k * 19));
        }
    }

    let v = |i: usize| values.get(i).copied().unwrap_or(0.0);
    let sqrt_a = v(10);
    let e = v(8);
    if !(4000.0..7000.0).contains(&sqrt_a) || !(0.0..0.05).contains(&e) {
        return Ok(None);
    }

    let week_bdt = v(21).round() as i32;
    let week = if (0..8192).contains(&week_bdt) {
        week_bdt + BDT_WEEK_OFFSET
    } else {
        toc.week
    };
    let toe_sow = v(11).rem_euclid(604_800.0);
    let mut toe_abs = week as f64 * 604_800.0 + toe_sow + BDT_SECOND_OFFSET;
    let toc_abs = toc.absolute();
    if toe_abs - toc_abs > 302_400.0 {
        toe_abs -= 604_800.0;
    } else if toe_abs - toc_abs < -302_400.0 {
        toe_abs += 604_800.0;
    }
    let toe = GpsTime::from_absolute(toe_abs);

    Ok(Some(BeidouEph {
        svid,
        toc,
        toe,
        week,
        af0: v(0),
        af1: v(1),
        af2: v(2),
        aode: (v(3).round() as i64 & 0x1f) as u16,
        aodc: (v(28).round() as i64 & 0x1f) as u16,
        crs: v(4),
        delta_n: v(5),
        m0: v(6),
        cuc: v(7),
        e,
        cus: v(9),
        sqrt_a,
        cic: v(12),
        omega0: v(13),
        cis: v(14),
        i0: v(15),
        crc: v(16),
        omega: v(17),
        omega_dot: v(18),
        idot: v(19),
        health: (v(24).round() as i64 & 0xff) as u8,
        accuracy_m: v(23),
        tgd1: v(25),
        tgd2: v(26),
    }))
}

/// Parse one RINEX 3 GLONASS `R` record (4 lines).
fn parse_glonass_record_v3(
    lines: &[&str],
    leap_seconds: i32,
) -> Result<Option<GlonassEph>, String> {
    if lines.len() < 4 {
        return Err("truncated GLONASS record".to_string());
    }
    let first = lines[0];
    if first.len() < 23 {
        return Err("truncated GLONASS epoch".to_string());
    }
    let id = first
        .get(0..3)
        .ok_or_else(|| "missing GLONASS slot".to_string())?;
    if !id.starts_with('R') {
        return Err(format!("not a GLONASS record: {id}"));
    }
    let slot: u8 = id[1..]
        .trim()
        .parse()
        .map_err(|_| format!("bad GLONASS slot {id}"))?;
    let year = fixed_int(first, 4, 4).ok_or_else(|| "bad epoch year".to_string())?;
    let month = fixed_int(first, 9, 2).unwrap_or(1).clamp(1, 12) as u32;
    let day = fixed_int(first, 12, 2).unwrap_or(1).clamp(1, 31) as u32;
    let hour = fixed_int(first, 15, 2).unwrap_or(0).clamp(0, 23) as u32;
    let minute = fixed_int(first, 18, 2).unwrap_or(0).clamp(0, 59) as u32;
    let second = fixed_float(first, 21, 2).unwrap_or(0.0).clamp(0.0, 60.0);
    // RINEX 3 GLONASS: three 19-character values after the epoch.
    let af0 = field19(first, 23);
    let gamma = field19(first, 42);
    let _message_time = field19(first, 61);

    // Lines 2-4: X dX d2X health / Y dY d2Y freq / Z dZ d2Z age, each 19
    // characters wide starting at column 4.  Fixed columns are required:
    // adjacent negative values are not whitespace separated.
    let mut values = Vec::with_capacity(12);
    for line in &lines[1..4] {
        for k in 0..4 {
            values.push(field19(line, 4 + k * 19));
        }
    }
    if values.len() < 12 {
        return Err("truncated GLONASS state vector".to_string());
    }
    let pos_km = [values[0], values[4], values[8]];
    let vel_km_s = [values[1], values[5], values[9]];
    let acc_km_s2 = [values[2], values[6], values[10]];
    let health = values[3].round() as i64;
    let freq = values[7].round() as i64;
    let age = values[11].round() as i64;
    if !(0..=1).contains(&health) || !(-7..=6).contains(&freq) {
        return Ok(None);
    }
    Ok(GlonassEph::from_rinex(
        slot,
        freq as i8,
        year,
        month,
        day,
        hour,
        minute,
        second,
        af0,
        gamma,
        pos_km,
        vel_km_s,
        acc_km_s2,
        health as u8,
        age.clamp(0, 31) as u8,
        leap_seconds,
    ))
}

fn field19(line: &str, start: usize) -> f64 {
    let bytes = line.as_bytes();
    if start >= bytes.len() {
        return 0.0;
    }
    let end = (start + 19).min(bytes.len());
    let slice = &line[start..end];
    parse_rinex_float(slice).unwrap_or(0.0)
}

fn parse_rinex_float(s: &str) -> Option<f64> {
    let cleaned: String = s
        .trim()
        .chars()
        .map(|c| match c {
            'D' | 'd' => 'E',
            c => c,
        })
        .collect();
    if cleaned.is_empty() || cleaned == "." {
        return None;
    }
    cleaned.parse::<f64>().ok()
}

fn fixed_int(line: &str, start: usize, len: usize) -> Option<i64> {
    line.get(start..start + len)?.trim().parse().ok()
}

fn fixed_float(line: &str, start: usize, len: usize) -> Option<f64> {
    let s = line.get(start..start + len)?;
    parse_rinex_float(s)
}

/// Find the first `n` D/E-notation floats in a free-form RINEX header line.
fn parse_float_fields(line: &str, n: usize) -> Option<Vec<f64>> {
    let mut out = Vec::new();
    for tok in line.split_whitespace() {
        let cleaned: String = tok
            .chars()
            .map(|c| match c {
                'D' | 'd' => 'E',
                c => c,
            })
            .collect();
        if let Ok(v) = cleaned.parse::<f64>() {
            out.push(v);
            if out.len() == n {
                return Some(out);
            }
        }
    }
    None
}

/// Format an SV accuracy value (metres) as a URA index (IS-GPS-200 §20.3.3.3.1.3).
pub fn ura_index_from_meters(ura_m: f64) -> u8 {
    let table = [
        2.4, 3.4, 4.85, 6.85, 9.65, 13.65, 24.0, 48.0, 96.0, 192.0, 384.0, 768.0, 1536.0, 3072.0,
        6144.0,
    ];
    for (i, limit) in table.iter().enumerate() {
        if ura_m < *limit {
            return i as u8;
        }
    }
    15
}

#[cfg(test)]
pub(crate) const SAMPLE_RINEX: &str = "\
     2              NAVIGATION DATA                         RINEX VERSION / TYPE
CCRINEXN V1.6.0 UX  CDDIS               02-JAN-22 18:31     PGM / RUN BY / DATE
IGS BROADCAST EPHEMERIS FILE                                COMMENT
    0.1211D-07 -0.7451D-08 -0.5960D-07  0.1192D-06          ION ALPHA
    0.1167D+06 -0.2458D+06 -0.6554D+05  0.1114D+07          ION BETA
    0.279396772385D-08 0.799360577730D-14   147456     2191 DELTA-UTC: A0,A1,T,W
    18                                                      LEAP SECONDS
                                                            END OF HEADER
 1 22  1  1  0  0  0.0 0.469126738608D-03-0.100044417195D-10 0.000000000000D+00
    0.390000000000D+02-0.141125000000D+03 0.398838041777D-08-0.624294238235D+00
   -0.736303627491D-05 0.112181392033D-01 0.469572842121D-05 0.515367499542D+04
    0.518400000000D+06-0.316649675369D-07-0.103661124009D+01 0.195577740669D-06
    0.986418769490D+00 0.299750000000D+03 0.884087601569D+00-0.813355308085D-08
   -0.377872882780D-09 0.100000000000D+01 0.219000000000D+04 0.000000000000D+00
    0.200000000000D+01 0.000000000000D+00 0.512227416039D-08 0.390000000000D+02
    0.511218000000D+06 0.400000000000D+01 0.000000000000D+00 0.000000000000D+00
";

#[cfg(test)]
const SAMPLE_RINEX_GLO: &str = "\
     3.05           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE
BNC 2.13.9          rtproc              20241124 065301 UTC PGM / RUN BY / DATE
                                                            COMMENT
    18                                                      LEAP SECONDS
                                                            END OF HEADER
R01 2024 01 10 23 45 00  .742636620998E-04  .909494701773E-12  .344160000000E+06
      .236480644531E+05  .103614330292E+01  .279396772385E-08  .000000000000E+00
     -.567299414063E+04 -.241332054138E+00  .931322574615E-09  .100000000000E+01
     -.768567578125E+04  .336600685120E+01  .372529029846E-08  .000000000000E+00
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_header_and_first_record() {
        let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
        assert_eq!(nav.ephemerides.len(), 1);
        assert_eq!(nav.leap_seconds, Some(18));
        assert!((nav.iono.alpha[0] - 0.1211e-7).abs() < 1e-18);
        let e = &nav.ephemerides[0];
        assert_eq!(e.prn, 1);
        assert!((e.af0 - 0.469126738608e-3).abs() < 1e-15);
        assert!((e.af1 - (-0.100044417195e-10)).abs() < 1e-20);
        assert_eq!(e.iode, 39);
        assert!((e.crs - (-141.125)).abs() < 1e-12);
        assert!((e.delta_n - 0.398838041777e-8).abs() < 1e-20);
        assert!((e.m0 - (-0.624294238235)).abs() < 1e-12);
        assert!((e.e - 0.0112181392033).abs() < 1e-15);
        assert!((e.sqrt_a - 5153.67499542).abs() < 1e-8);
        assert!((e.toe.tow - 518_400.0).abs() < 1e-9);
        assert_eq!(e.toe.week, 2190);
        assert!((e.omega0 - (-1.03661124009)).abs() < 1e-11);
        assert!((e.i0 - 0.98641876949).abs() < 1e-12);
        assert!((e.omega - 0.884087601569).abs() < 1e-12);
        assert!((e.omega_dot - (-0.813355308085e-8)).abs() < 1e-18);
        assert!((e.idot - (-0.37787288278e-9)).abs() < 1e-18);
        assert_eq!(e.health, 0);
        assert!((e.tgd - 0.512227416039e-8).abs() < 1e-18);
        assert_eq!(e.iodc, 39);
        assert!((e.fit_interval - 4.0).abs() < 1e-12);
    }

    #[test]
    fn selection_prefers_nearest_toe() {
        let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
        let t = crate::time::from_gps_civil(2022, 1, 1, 0, 0, 18.0);
        let e = nav.best_for_prn(1, &t).unwrap();
        assert_eq!(e.prn, 1);
        assert!((e.toe_abs() - t.absolute()).abs() < 60.0);
        assert_eq!(nav.healthy_prns(), vec![1]);
    }

    #[test]
    fn ura_table() {
        assert_eq!(ura_index_from_meters(0.0), 0);
        assert_eq!(ura_index_from_meters(2.0), 0);
        assert_eq!(ura_index_from_meters(4.0), 2);
        assert_eq!(ura_index_from_meters(10_000.0), 15);
    }

    #[test]
    fn parses_rinex3_gpsa_gpsb_ionospheric_corr() {
        let text = SAMPLE_RINEX_GLO.replace(
            "LEAP SECONDS\n",
            "LEAP SECONDS\n\
             GPSA   0.1211D-07 -0.7451D-08 -0.5960D-07  0.1192D-06          IONOSPHERIC CORR\n\
             GPSB   0.1167D+06 -0.2458D+06 -0.6554D+05  0.1114D+07          IONOSPHERIC CORR\n",
        );
        assert!(text.contains("GPSA"));
        let nav = RinexNav::parse_str(&text).unwrap();
        assert!((nav.iono.alpha[0] - 0.1211e-7).abs() < 1e-18);
        assert!((nav.iono.alpha[1] - (-0.7451e-8)).abs() < 1e-18);
        assert!((nav.iono.alpha[2] - (-0.5960e-7)).abs() < 1e-18);
        assert!((nav.iono.alpha[3] - 0.1192e-6).abs() < 1e-18);
        assert!((nav.iono.beta[0] - 0.1167e6).abs() < 1e-6);
        assert!((nav.iono.beta[1] - (-0.2458e6)).abs() < 1e-6);
        assert!((nav.iono.beta[2] - (-0.6554e5)).abs() < 1e-6);
        assert!((nav.iono.beta[3] - 0.1114e7).abs() < 1e-6);
    }

    #[test]
    fn parses_a_glonass_r_record() {
        let nav = RinexNav::parse_str(SAMPLE_RINEX_GLO).unwrap();
        assert_eq!(nav.glonass.len(), 1);
        let e = &nav.glonass[0];
        assert_eq!(e.slot, 1);
        assert_eq!(e.freq, 1);
        assert_eq!(e.health, 0);
        assert!((e.tb_glot - 9900.0).abs() < 1e-6);
        assert_eq!(e.tb_field, 11);
        assert!((e.pos[0] - 23_648_064.453_1).abs() < 1e-3);
        assert!((e.vel[0] - 1_036.14330292).abs() < 1e-6);
        assert!((e.tau_n - (-0.742636620998e-4)).abs() < 1e-18);
        assert!((e.gamma - 0.909494701773e-12).abs() < 1e-24);
        assert_eq!(nav.healthy_glonass_slots(), vec![1]);
        let t = GpsTime::from_absolute(e.tb_gps_abs);
        assert!(nav.best_glonass(1, &t).is_some());
        assert!(nav.best_glonass(2, &t).is_none());
    }

    #[test]
    fn retime_includes_glonass() {
        let nav = RinexNav::parse_str(SAMPLE_RINEX_GLO).unwrap();
        let target = GpsTime::from_absolute(nav.glonass[0].tb_gps_abs + 1800.0);
        let retimed = nav.retimed_to(target);
        assert_eq!(retimed.glonass.len(), 1);
        assert!((retimed.glonass[0].tb_gps_abs - target.absolute()).abs() < 450.0);
    }

    #[test]
    fn qzss_qzo_record_with_high_eccentricity_parses() {
        // Real J02 (QZO, e = 0.0755) record; the GPS 0.05 eccentricity guard
        // must not reject QZSS quasi-zenith orbits.
        let record = [
            "J02 2026 11 27 01 00 00-2.798624336720e-07-1.136868377216e-13 0.000000000000e+00",
            "     3.300000000000e+01-1.509062500000e+02 1.079330672741e-09 1.297635957666e+00",
            "    -3.814697265625e-06 7.552844565362e-02 1.862086355686e-05 6.492968572617e+03",
            "     4.356000000000e+05 2.063810825348e-06 3.138816024835e+00-1.007691025734e-06",
            "     6.845818807946e-01-3.901250000000e+02-1.582222176350e+00-9.443250492144e-10",
            "    -9.903983969257e-10 2.000000000000e+00 2.446000000000e+03 0.000000000000e+00",
            "     4.000000000000e+00 1.000000000000e+00 9.313225746155e-10 8.010000000000e+02",
            "     9.999000000000e+08                                                         ",
        ];
        let eph = parse_record_v3(&record, 0.10).unwrap().unwrap();
        assert_eq!(eph.prn, 2);
        assert!(eph.e > 0.07);
        assert!((eph.i0 - 0.6845818807946).abs() < 1e-12);
        assert!(parse_record_v3(&record, 0.05).unwrap().is_none());
    }
}
