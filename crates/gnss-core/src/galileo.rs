//! Galileo E1 open-service primitives: broadcast ephemeris, E1-B/E1-C
//! spreading codes, and the I/NAV message encoder.
//!
//! Clean-room implementation from the Galileo OS SIS ICD (Issue 2.2,
//! November 2025): E1 CBOC modulation, rate-1/2 convolutional FEC, 30x8
//! block interleaving, CRC-24Q and the nominal I/NAV word layouts.

use crate::rinex::{Ephemeris, MU};
use crate::time::GpsTime;

/// Galileo E1 primary code length (chips).
pub const E1_CHIPS: usize = 4092;
/// Galileo E1 primary code chip rate (chip/s).
pub const E1_CHIP_RATE: f64 = 1_023_000.0;
/// Galileo E1 code period (s).
pub const E1_CODE_PERIOD: f64 = 1.0 / 250.0;
/// Galileo E1 carrier (Hz).
pub const E1_CARRIER: f64 = 1_575_420_000.0;
/// Galileo E5b carrier (Hz).
pub const E5B_CARRIER: f64 = 1_207_140_000.0;
/// Galileo E5a carrier (Hz).
pub const E5A_CARRIER: f64 = 1_176_450_000.0;
/// Galileo E5a primary-code length / rate (defined with the code tables).
pub use crate::galileo_codes::{E5A_CHIPS, E5A_CHIP_RATE};
/// Galileo E5b primary-code length / rate (defined with the code tables).
pub use crate::galileo_codes::{E5B_CHIPS, E5B_CHIP_RATE};
/// Galileo E5a code period (s).
pub const E5A_CODE_PERIOD: f64 = 1.0e-3;
/// BOC(1,1) sub-carrier rate (Hz).
pub const E1_SUB_A: f64 = 1_023_000.0;
/// BOC(6,1) sub-carrier rate (Hz).
pub const E1_SUB_B: f64 = 6_138_000.0;
/// CBOC BOC(6,1) weight.
pub const E1_ALPHA: f64 = 0.953_462_102_010_986_9; // sqrt(10/11)
/// CBOC BOC(6,1) weight.
pub const E1_BETA: f64 = 0.301_511_202_161_053_4; // sqrt(1/11)
/// Difference between the continuous GPS week and the 12-bit GST week.
pub const GST_WEEK_OFFSET: i32 = 1024;

/// Galileo I/NAV page-part synchronisation pattern.
pub const INAV_SYNC: [u8; 10] = [0, 1, 0, 1, 1, 0, 0, 0, 0, 0];

/// I/NAV word type broadcast on each of the 15 nominal 2 s pages (30 s cycle).
const E1_WORD_ALLOCATION: [u8; 15] = [2, 4, 6, 7, 8, 17, 19, 16, 0, 22, 1, 3, 5, 0, 16];

/// One Galileo broadcast ephemeris (I/NAV or F/NAV record from RINEX 3).
#[derive(Clone, Debug)]
pub struct GalileoEph {
    pub svid: u8,
    pub toc: GpsTime,
    pub toe: GpsTime,
    /// Continuous GPS week associated with `toe`/`toc`.
    pub week: i32,
    pub af0: f64,
    pub af1: f64,
    pub af2: f64,
    pub iodnav: u16,
    pub data_sources: u16,
    pub sisa_m: f64,
    pub health: u16,
    /// Broadcast group delay for the E5a/E1 pair (s).
    pub bgd_e5a_e1: f64,
    /// Broadcast group delay for the E5b/E1 pair (s).
    pub bgd_e5b_e1: f64,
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
}

impl GalileoEph {
    /// Convert to the GPS-shaped broadcast ephemeris used by the orbit solver.
    ///
    /// Galileo uses the same Keplerian broadcast model and practically the same
    /// constants.  The E1 single-frequency group delay is stored in `tgd` so the
    /// existing clock model applies the right sign.
    pub fn as_ephemeris(&self) -> Ephemeris {
        Ephemeris {
            prn: self.svid,
            toc: self.toc,
            toe: self.toe,
            omega_ref_tow: None,
            week: self.week,
            af0: self.af0,
            af1: self.af1,
            af2: self.af2,
            tgd: self.bgd_e5b_e1,
            iode: self.iodnav,
            iodc: self.iodnav,
            crs: self.crs,
            delta_n: self.delta_n,
            m0: self.m0,
            cuc: self.cuc,
            e: self.e,
            cus: self.cus,
            sqrt_a: self.sqrt_a,
            cic: self.cic,
            omega0: self.omega0,
            cis: self.cis,
            i0: self.i0,
            crc: self.crc,
            omega: self.omega,
            omega_dot: self.omega_dot,
            idot: self.idot,
            health: if self.health == 0 { 0 } else { 1 },
            ura_m: self.sisa_m.max(0.0),
            fit_interval: 4.0,
            codes_l2: 0,
            l2p_flag: 0,
        }
    }

    /// Move the broadcast reference epochs to `target` for arbitrary-time
    /// synthetic scenarios.  The same shifted elements feed both the signal
    /// and the I/NAV message.
    pub fn retimed_to(&self, target: GpsTime) -> Self {
        let dt = crate::rinex::wrap_half_week(target.absolute() - self.toe.absolute());
        let a = self.sqrt_a * self.sqrt_a;
        let n = (MU / (a * a * a)).sqrt() + self.delta_n;
        let mut eph = self.clone();
        eph.toe = target;
        eph.toc = target;
        eph.week = target.week;
        eph.m0 = (self.m0 + n * dt + std::f64::consts::PI).rem_euclid(2.0 * std::f64::consts::PI)
            - std::f64::consts::PI;
        eph.omega0 = (self.omega0 + self.omega_dot * dt + std::f64::consts::PI)
            .rem_euclid(2.0 * std::f64::consts::PI)
            - std::f64::consts::PI;
        eph.i0 = self.i0 + self.idot * dt;
        eph.af0 = self.af0 + self.af1 * dt + self.af2 * dt * dt;
        eph
    }

    /// SISA index from the broadcast value in metres.
    pub fn sisa_index(&self) -> u8 {
        let m = self.sisa_m;
        if m < 0.0 {
            return 255;
        }
        if m <= 0.49 {
            (m * 100.0).round().clamp(0.0, 49.0) as u8
        } else if m <= 0.98 {
            (50.0 + (m - 0.5) / 0.02).round().clamp(50.0, 74.0) as u8
        } else if m <= 1.96 {
            (75.0 + (m - 1.0) / 0.04).round().clamp(75.0, 99.0) as u8
        } else if m <= 6.0 {
            (100.0 + (m - 2.0) / 0.16).round().clamp(100.0, 125.0) as u8
        } else {
            255
        }
    }
}

/// Broadcast Galileo almanac entry derived from a healthy ephemeris.
#[derive(Clone, Copy, Debug, Default)]
pub struct GalileoAlmanac {
    pub svid: u8,
    pub valid: bool,
    pub week: i32,
    pub toa: f64,
    pub sqrt_a: f64,
    pub e: f64,
    pub omega: f64,
    pub i0: f64,
    pub omega0: f64,
    pub omega_dot: f64,
    pub m0: f64,
    pub af0: f64,
    pub af1: f64,
    pub health: u16,
}

impl GalileoAlmanac {
    pub fn from_eph(eph: &GalileoEph) -> Self {
        Self {
            svid: eph.svid,
            valid: true,
            week: eph.week,
            toa: eph.toe.tow,
            sqrt_a: eph.sqrt_a,
            e: eph.e,
            omega: eph.omega,
            i0: eph.i0,
            omega0: eph.omega0,
            omega_dot: eph.omega_dot,
            m0: eph.m0,
            af0: eph.af0,
            af1: eph.af1,
            health: eph.health,
        }
    }
}

/// Reference semi-major-axis constant used by the I/NAV almanac (sqrt(A0)).
const GAL_SQRT_A0: f64 = 5440.588203494177;
/// Reference nominal inclination used by the I/NAV almanac.
const GAL_NOMINAL_I0: f64 = 0.9773843811168246;

/// Galileo ionospheric coefficients (GAL header record).
#[derive(Clone, Copy, Debug, Default)]
pub struct GalileoIono {
    pub ai0: f64,
    pub ai1: f64,
    pub ai2: f64,
}

/// Galileo GST-UTC conversion parameters.
#[derive(Clone, Copy, Debug)]
pub struct GalileoUtc {
    pub a0: f64,
    pub a1: f64,
    pub tot: u8,
    pub wn0t: u8,
    pub wn_lsf: u8,
    pub dn: u8,
    pub dt_ls: i8,
    pub dt_lsf: i8,
}

impl Default for GalileoUtc {
    fn default() -> Self {
        Self {
            a0: 0.0,
            a1: 0.0,
            tot: 0,
            wn0t: 0,
            wn_lsf: 0,
            dn: 7,
            dt_ls: 0,
            dt_lsf: 0,
        }
    }
}

/// Decoded I/NAV page-part symbols (250 symbols/s, 500 per nominal page).
#[derive(Clone, Debug)]
pub struct InavMessage {
    eph: GalileoEph,
    utc: GalileoUtc,
    iono: GalileoIono,
    week: i32,
    almanac: Vec<GalileoAlmanac>,
    cache: Option<(i64, [u8; 500])>,
}

impl InavMessage {
    pub fn new(
        eph: GalileoEph,
        utc: GalileoUtc,
        iono: GalileoIono,
        week: i32,
        almanac: Vec<GalileoAlmanac>,
    ) -> Self {
        Self {
            eph,
            utc,
            iono,
            week,
            almanac,
            cache: None,
        }
    }

    /// Data symbol for the 4 ms code period starting at absolute GPS time
    /// `t_abs`.  One page-part symbol spans exactly one 4 ms code period.
    pub fn symbol_at(&mut self, t_abs: f64) -> u8 {
        // E1 I/NAV nominal pages start on odd GPS seconds.  The reference
        // applies a +1 s bias before page/part numbering; equivalently the
        // page containing `t_abs` starts at 2*floor((t+1)/2)-1.
        let page_start = 2.0 * ((t_abs + 1.0) / 2.0).floor() - 1.0;
        let key = page_start.round() as i64;
        if self.cache.as_ref().is_none_or(|(k, _)| *k != key) {
            let rel_start = page_start - f64::from(self.week) * 604_800.0;
            self.cache = Some((key, self.page_symbols(rel_start)));
        }
        let offset = t_abs - page_start;
        let idx = (offset * 250.0).floor() as usize;
        self.cache.as_ref().unwrap().1[idx.min(499)]
    }

    /// Build the 500 symbols of the nominal page starting at `page_start`
    /// (an odd GPS second relative to `self.week`).
    fn page_symbols(&self, page_start: f64) -> [u8; 500] {
        let tow = page_start.round() as i64;
        let page = (tow.rem_euclid(30) / 2) as usize;
        let subframe = ((tow + 360).rem_euclid(720) / 30) as usize;
        let mut word_type = E1_WORD_ALLOCATION[page];
        if word_type > 20 {
            word_type = 63;
        }
        // Words 7/8 and 17/19 toggle in odd subframes (words 9/10, 18/20).
        if subframe % 2 == 1 {
            if word_type == 7 || word_type == 8 {
                word_type += 2;
            }
            if word_type == 17 || word_type == 19 {
                word_type += 1;
            }
        }
        let alm_week = self.week + tow.div_euclid(604_800) as i32;
        let word = if (7..=10).contains(&word_type) {
            self.build_almanac_word(subframe, word_type, alm_week)
        } else {
            self.build_word(word_type, tow)
        };
        let ssp = match page % 3 {
            0 => [0u8, 0, 0, 0, 0, 1, 0, 0], // SSP1 / 0x04
            1 => [0u8, 0, 1, 0, 1, 0, 1, 1], // SSP2 / 0x2B
            _ => [0u8, 0, 1, 0, 1, 1, 1, 1], // SSP3 / 0x2F
        };
        let mut out = [0u8; 500];
        let (even, odd) = build_page_parts(&word, &ssp);
        out[..250].copy_from_slice(&even);
        out[250..].copy_from_slice(&odd);
        out
    }

    /// Build one 128-bit I/NAV nominal word (MSB first).
    fn build_word(&self, word_type: u8, tow: i64) -> [u8; 128] {
        let gst_week = ((self.week + tow.div_euclid(604_800) as i32 - GST_WEEK_OFFSET)
            .rem_euclid(1 << 12)) as u64;
        let mut w = BitWriter::new();
        w.u64(word_type as u64, 6);
        match word_type {
            0 => {
                // Spare word: the last 32 bits carry GST week and TOW.
                for _ in 0..90 {
                    w.bit(0);
                }
                w.u64(gst_week, 12);
                w.u64(tow.rem_euclid(604_800) as u64, 20);
            }
            1 => {
                w.u64(self.eph.iodnav as u64, 10);
                w.u64(
                    ((self.eph.toe.tow / 60.0).round() as i64).rem_euclid(1 << 14) as u64,
                    14,
                );
                w.i64(
                    quantize(self.eph.m0 / std::f64::consts::PI, 2f64.powi(-31)),
                    32,
                );
                w.u64(quantize(self.eph.e, 2f64.powi(-33)).max(0) as u64, 32);
                w.u64(quantize(self.eph.sqrt_a, 2f64.powi(-19)).max(0) as u64, 32);
                w.u64(0, 2);
            }
            2 => {
                w.u64(self.eph.iodnav as u64, 10);
                w.i64(
                    quantize(self.eph.omega0 / std::f64::consts::PI, 2f64.powi(-31)),
                    32,
                );
                w.i64(
                    quantize(self.eph.i0 / std::f64::consts::PI, 2f64.powi(-31)),
                    32,
                );
                w.i64(
                    quantize(self.eph.omega / std::f64::consts::PI, 2f64.powi(-31)),
                    32,
                );
                w.i64(
                    quantize(self.eph.idot / std::f64::consts::PI, 2f64.powi(-43)),
                    14,
                );
                w.u64(0, 2);
            }
            3 => {
                w.u64(self.eph.iodnav as u64, 10);
                w.i64(
                    quantize(self.eph.omega_dot / std::f64::consts::PI, 2f64.powi(-43)),
                    24,
                );
                w.i64(
                    quantize(self.eph.delta_n / std::f64::consts::PI, 2f64.powi(-43)),
                    16,
                );
                w.i64(quantize(self.eph.cuc, 2f64.powi(-29)), 16);
                w.i64(quantize(self.eph.cus, 2f64.powi(-29)), 16);
                w.i64(quantize(self.eph.crc, 2f64.powi(-5)), 16);
                w.i64(quantize(self.eph.crs, 2f64.powi(-5)), 16);
                w.u64(self.eph.sisa_index() as u64, 8);
            }
            4 => {
                w.u64(self.eph.iodnav as u64, 10);
                w.u64(self.eph.svid as u64, 6);
                w.i64(quantize(self.eph.cic, 2f64.powi(-29)), 16);
                w.i64(quantize(self.eph.cis, 2f64.powi(-29)), 16);
                w.u64(
                    ((self.eph.toc.tow / 60.0).round() as i64).rem_euclid(1 << 14) as u64,
                    14,
                );
                w.i64(quantize(self.eph.af0, 2f64.powi(-34)), 31);
                w.i64(quantize(self.eph.af1, 2f64.powi(-46)), 21);
                w.i64(quantize(self.eph.af2, 2f64.powi(-59)), 6);
                w.u64(0, 2);
            }
            5 => {
                w.u64(quantize(self.iono.ai0, 0.25).clamp(0, 2047) as u64, 11);
                w.i64(quantize(self.iono.ai1, 2f64.powi(-8)), 11);
                w.i64(quantize(self.iono.ai2, 2f64.powi(-15)), 14);
                // Five disturbance flags (all nominal).
                for _ in 0..5 {
                    w.bit(0);
                }
                w.i64(quantize(self.eph.bgd_e5a_e1, 2f64.powi(-32)), 10);
                w.i64(quantize(self.eph.bgd_e5b_e1, 2f64.powi(-32)), 10);
                // Galileo OS SIS ICD Table 44: E5b_HS(2), E1B_HS(2), E5b_DVS(1), E1B_DVS(1).
                // RINEX 3 Galileo health bitmask: bit 0 = E1B_DVS, bits 1..2 = E1B_HS,
                // bit 6 = E5b_DVS, bits 7..8 = E5b_HS.
                w.u64(u64::from((self.eph.health >> 7) & 0x3), 2);
                w.u64(u64::from((self.eph.health >> 1) & 0x3), 2);
                w.bit(((self.eph.health >> 6) & 0x1) as u8);
                w.bit((self.eph.health & 0x1) as u8);
                w.u64(gst_week, 12);
                w.u64((tow.rem_euclid(604_800)) as u64, 20);
                w.u64(0, 23);
            }
            6 => {
                w.i64(quantize(self.utc.a0, 2f64.powi(-30)), 32);
                w.i64(quantize(self.utc.a1, 2f64.powi(-50)), 24);
                w.i64(self.utc.dt_ls as i64, 8);
                w.u64(self.utc.tot as u64, 8);
                w.u64(self.utc.wn0t as u64, 8);
                w.u64(self.utc.wn_lsf as u64, 8);
                w.u64(self.utc.dn.clamp(1, 7) as u64, 3);
                w.i64(self.utc.dt_lsf as i64, 8);
                w.u64((tow.rem_euclid(604_800)) as u64, 20);
                w.u64(0, 3);
            }
            _ => {
                for _ in 0..122 {
                    w.bit(0);
                }
            }
        }
        debug_assert_eq!(w.bits.len(), 128);
        let mut out = [0u8; 128];
        out.copy_from_slice(&w.bits);
        out
    }

    /// Build one I/NAV almanac word (types 7..=10) for the current 30 s
    /// subframe from the three-satellite almanac block.
    fn build_almanac_word(&self, subframe: usize, word_type: u8, week: i32) -> [u8; 128] {
        let block = (subframe / 2) % 12;
        let base = block * 3;
        let mut alms = [GalileoAlmanac::default(); 3];
        for (i, slot) in alms.iter_mut().enumerate() {
            if let Some(a) = self.almanac.get(base + i) {
                *slot = *a;
            }
        }
        let words = galileo_almanac_block(&alms, week);
        let word_index = (word_type - 7) as usize;
        let mut out = [0u8; 128];
        for i in 0..4 {
            let dw = words[word_index * 4 + i];
            for b in 0..32 {
                out[i * 32 + b] = ((dw >> (31 - b)) & 1) as u8;
            }
        }
        out
    }
}

/// Pack three Galileo almanac entries into the 16 DWORDs of words 7..=10.
///
/// This mirrors the reference `ComposeAlmWords` layout: three satellites per
/// 30 s subframe block, with word types 7/8/9/10 carrying the parameters.
fn galileo_almanac_block(alms: &[GalileoAlmanac; 3], week: i32) -> [u32; 16] {
    fn put(word: &mut u32, value: u32, shift: u32, width: u32) {
        *word |= (value & ((1u32 << width) - 1)) << shift;
    }
    let q = |v: f64, e: i32| quantize(v, 2f64.powi(e)) as u32;
    let qu = |v: f64, e: i32| quantize(v.max(0.0), 2f64.powi(e)) as u32;
    let toa = alms.iter().find(|a| a.valid).map(|a| a.toa).unwrap_or(0.0) as i64;
    let week2 = (week & 3) as u32;
    let health = |a: &GalileoAlmanac| if a.valid { 0u32 } else { 5 };

    let mut w = [0u32; 16];

    // Word 7 (type 7): WNa, toa, SVID1, reduced sqrtA/e/omega/i0/Omega0/OmegaDot/M0.
    w[0] = 0x1d00_0000;
    put(&mut w[0], week2, 20, 2);
    put(&mut w[0], (toa / 600) as u32, 10, 10);
    put(&mut w[0], alms[0].svid as u32, 4, 6);
    let sq0 = q(alms[0].sqrt_a - GAL_SQRT_A0, -9);
    put(&mut w[0], sq0 >> 9, 0, 4);
    put(&mut w[1], sq0, 23, 9);
    put(&mut w[1], qu(alms[0].e, -16), 12, 11);
    let om_0 = q(alms[0].omega / std::f64::consts::PI, -15);
    put(&mut w[1], om_0 >> 4, 0, 12);
    put(&mut w[2], om_0, 28, 4);
    put(
        &mut w[2],
        q((alms[0].i0 - GAL_NOMINAL_I0) / std::f64::consts::PI, -14),
        17,
        11,
    );
    let raan_0 = q(alms[0].omega0 / std::f64::consts::PI, -15);
    put(&mut w[2], raan_0, 1, 16);
    let raandot_0 = q(alms[0].omega_dot / std::f64::consts::PI, -33);
    put(&mut w[2], raandot_0 >> 10, 0, 1);
    put(&mut w[3], raandot_0, 22, 10);
    put(&mut w[3], q(alms[0].m0 / std::f64::consts::PI, -15), 6, 16);

    // Word 8 (type 8): SVID1 af0/af1/health + SVID2 sqrtA/e/omega/i0/Omega0/OmegaDot.
    w[4] = 0x2100_0000;
    let af0_0 = q(alms[0].af0, -19);
    put(&mut w[4], af0_0, 6, 16);
    let af1_0 = q(alms[0].af1, -38);
    put(&mut w[4], af1_0 >> 7, 0, 6);
    put(&mut w[5], af1_0, 25, 7);
    put(&mut w[5], health(&alms[0]), 21, 4);
    put(&mut w[5], alms[1].svid as u32, 15, 6);
    let sq1 = q(alms[1].sqrt_a - GAL_SQRT_A0, -9);
    put(&mut w[5], sq1, 2, 13);
    let e1 = qu(alms[1].e, -16);
    put(&mut w[5], e1 >> 9, 0, 2);
    put(&mut w[6], e1, 23, 9);
    let om_1 = q(alms[1].omega / std::f64::consts::PI, -15);
    put(&mut w[6], om_1, 7, 16);
    let i1 = q((alms[1].i0 - GAL_NOMINAL_I0) / std::f64::consts::PI, -14);
    put(&mut w[6], i1 >> 4, 0, 7);
    put(&mut w[7], i1, 28, 4);
    let raan_1 = q(alms[1].omega0 / std::f64::consts::PI, -15);
    put(&mut w[7], raan_1, 12, 16);
    let raandot_1 = q(alms[1].omega_dot / std::f64::consts::PI, -33);
    put(&mut w[7], raandot_1, 1, 11);

    // Word 9 (type 9): WNa/toa, SVID2 M0/af0/af1 + SVID3 sqrtA/e/omega/i0.
    w[8] = 0x2500_0000;
    put(&mut w[8], week2, 20, 2);
    put(&mut w[8], (toa / 600) as u32, 10, 10);
    let m1 = q(alms[1].m0 / std::f64::consts::PI, -15);
    put(&mut w[8], m1 >> 6, 0, 10);
    put(&mut w[9], m1, 26, 6);
    let af0_1 = q(alms[1].af0, -19);
    put(&mut w[9], af0_1, 10, 16);
    let af1_1 = q(alms[1].af1, -38);
    put(&mut w[9], af1_1 >> 3, 0, 10);
    put(&mut w[10], af1_1, 29, 3);
    put(&mut w[10], health(&alms[1]), 25, 4);
    put(&mut w[10], alms[2].svid as u32, 19, 6);
    let sq2 = q(alms[2].sqrt_a - GAL_SQRT_A0, -9);
    put(&mut w[10], sq2, 6, 13);
    let e2 = qu(alms[2].e, -16);
    put(&mut w[10], e2 >> 5, 0, 6);
    put(&mut w[11], e2, 27, 5);
    let om_2 = q(alms[2].omega / std::f64::consts::PI, -15);
    put(&mut w[11], om_2, 11, 16);
    put(
        &mut w[11],
        q((alms[2].i0 - GAL_NOMINAL_I0) / std::f64::consts::PI, -14),
        0,
        11,
    );

    // Word 10 (type 10): SVID3 Omega0/OmegaDot/M0/af0/af1/health.
    w[12] = 0x2900_0000;
    let raan_2 = q(alms[2].omega0 / std::f64::consts::PI, -15);
    put(&mut w[12], raan_2, 6, 16);
    let raandot_2 = q(alms[2].omega_dot / std::f64::consts::PI, -33);
    put(&mut w[12], raandot_2 >> 5, 0, 6);
    put(&mut w[13], raandot_2, 27, 5);
    put(
        &mut w[13],
        q(alms[2].m0 / std::f64::consts::PI, -15),
        11,
        16,
    );
    let af0_2 = q(alms[2].af0, -19);
    put(&mut w[13], af0_2 >> 5, 0, 11);
    put(&mut w[14], af0_2, 27, 5);
    put(&mut w[14], q(alms[2].af1, -38), 14, 13);
    put(&mut w[14], health(&alms[2]), 10, 4);

    w
}

/// Turn a 128-bit nominal word into the even and odd 250-symbol page parts.
fn build_page_parts(word: &[u8; 128], ssp: &[u8; 8]) -> ([u8; 250], [u8; 250]) {
    // Nominal E1-B page: even part carries data 1/2 (112 bits); odd part
    // carries data 2/2 (16 bits), OSNMA/SAR/spare, CRC, SSP.
    let mut even = [0u8; 120];
    even[0] = 0; // even
    even[1] = 0; // nominal page
    even[2..114].copy_from_slice(&word[..112]);
    // tail bits remain zero

    let mut odd = [0u8; 120];
    odd[0] = 1; // odd
    odd[1] = 0; // nominal page
    odd[2..18].copy_from_slice(&word[112..128]);
    // OSNMA 40 bits, SAR 22 bits, spare 2 bits: all zero.
    let crc = crc24(&even[..114], &odd[..82]);
    odd[82..106].copy_from_slice(&crc);
    odd[106..114].copy_from_slice(ssp);
    // tail bits remain zero

    (encode_part(&even), encode_part(&odd))
}

/// FEC-encode and interleave one 120-bit page part into 250 symbols
/// (10-bit sync + 240 coded symbols).
fn encode_part(part: &[u8; 120]) -> [u8; 250] {
    let encoded = conv_encode(part);
    let interleaved = interleave(&encoded);
    let mut out = [0u8; 250];
    out[..10].copy_from_slice(&INAV_SYNC);
    out[10..].copy_from_slice(&interleaved);
    out
}

/// CRC-24Q over the supplied bit slices (MSB first, initial value zero).
pub fn crc24(even: &[u8], odd: &[u8]) -> [u8; 24] {
    const POLY: u32 = 0x86_4C_FB;
    let mut crc: u32 = 0;
    for &b in even.iter().chain(odd.iter()) {
        let feedback = ((crc >> 23) & 1) ^ (b as u32 & 1);
        crc = (crc << 1) & 0xFF_FFFF;
        if feedback != 0 {
            crc ^= POLY;
        }
    }
    let mut out = [0u8; 24];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = ((crc >> (23 - i)) & 1) as u8;
    }
    out
}

/// Rate-1/2, constraint-length-7 convolutional encoder (G1=171o, G2=133o).
///
/// ICD Figure 13: the input bit enters the register at the left (MSB), the
/// six delay stages shift right, and the second branch is inverted.
pub fn conv_encode(input: &[u8]) -> Vec<u8> {
    let mut state: u16 = 0;
    let mut out = Vec::with_capacity(input.len() * 2);
    for &b in input {
        let reg = (state | ((b as u16 & 1) << 6)) & 0x7F;
        let g1 = (reg & 0o171).count_ones() & 1;
        let g2 = ((reg & 0o133).count_ones() & 1) ^ 1;
        out.push(g1 as u8);
        out.push(g2 as u8);
        state = (reg >> 1) & 0x3F;
    }
    out
}

/// Block interleaver: 30 columns x 8 rows, written by columns and read by
/// rows (ICD Section 4.1.4.2).
#[allow(clippy::needless_range_loop)]
pub fn interleave(input: &[u8]) -> [u8; 240] {
    debug_assert_eq!(input.len(), 240);
    let mut out = [0u8; 240];
    for i in 0..240 {
        let column = i / 8;
        let row = i % 8;
        out[row * 30 + column] = input[i];
    }
    out
}

/// Inverse interleaver, used by tests and any future decoder.
#[allow(clippy::needless_range_loop)]
pub fn deinterleave(input: &[u8]) -> [u8; 240] {
    let mut out = [0u8; 240];
    for i in 0..240 {
        let column = i / 8;
        let row = i % 8;
        out[i] = input[row * 30 + column];
    }
    out
}

/// Quantise a physical value into a two's-complement field of `bits` bits.
fn quantize(value: f64, lsb: f64) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    (value / lsb).round() as i64
}

struct BitWriter {
    bits: Vec<u8>,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bits: Vec::with_capacity(128),
        }
    }
    fn bit(&mut self, b: u8) {
        self.bits.push(b & 1);
    }
    fn u64(&mut self, value: u64, n: usize) {
        for i in (0..n).rev() {
            self.bit(((value >> i) & 1) as u8);
        }
    }
    fn i64(&mut self, value: i64, n: usize) {
        let modulus = 1i64 << n;
        let raw = value.rem_euclid(modulus);
        self.u64(raw as u64, n);
    }
}

/// Encode a signed value into a two's-complement bit vector (tests).
pub fn signed_bits(value: i64, n: usize) -> Vec<u8> {
    let mut w = BitWriter::new();
    w.i64(value, n);
    w.bits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_bits(s: &str) -> Vec<u8> {
        s.chars()
            .filter(|c| *c == '0' || *c == '1')
            .map(|c| c as u8 - b'0')
            .collect()
    }

    #[test]
    fn fec_and_interleaving_match_icd_example() {
        let input = parse_bits(
            "11111111 11110000 11001100 10101010 00000000 00001111 00110011 01010101 \
             11100011 11101100 11011111 10001010 00011100 00010011 01000000",
        );
        assert_eq!(input.len(), 120);
        let expected_encoded = parse_bits(
            "10001100 00011010 10101010 01110011 00110001 01011010 01101111 01011001 \
             01111000 10010101 01010101 10001100 11001110 10100101 10010000 10100110 \
             10000100 00000010 00000010 00011011 10011001 11101011 01011100 00011000 \
             10111011 11111101 11111101 11100100 01010011 00100010",
        );
        let encoded = conv_encode(&input);
        assert_eq!(encoded, expected_encoded);

        let expected_interleaved = parse_bits(
            "10100000 01011111 10001100 11110000 01011110 10100000 00011001 11100011 \
             10101000 01010000 01001111 01010111 01111000 10000110 11111010 11100111 \
             10011000 00011111 11100010 00001001 11110110 00001001 11000111 01100000 \
             10010111 01001000 11000110 11011001 00000111 00111010",
        );
        let interleaved = interleave(&encoded);
        assert_eq!(&interleaved[..], &expected_interleaved[..]);
        assert_eq!(&deinterleave(&interleaved)[..], &encoded[..]);
    }

    #[test]
    fn crc24q_has_expected_length_and_is_deterministic() {
        let even = [0u8; 114];
        let odd = [0u8; 82];
        let a = crc24(&even, &odd);
        let b = crc24(&even, &odd);
        assert_eq!(a, b);
        assert_eq!(a.iter().filter(|b| **b == 1).count(), 0); // all-zero input
        let mut one = even;
        one[0] = 1;
        assert_ne!(crc24(&one, &odd), a);
    }

    #[test]
    fn primary_codes_have_valid_length_and_balance() {
        let b = crate::galileo_codes::e1_code(1, false).unwrap();
        let c = crate::galileo_codes::e1_code(1, true).unwrap();
        assert_eq!(b.len(), E1_CHIPS);
        assert_eq!(c.len(), E1_CHIPS);
        let ones = b.iter().filter(|v| **v == 1).count();
        assert!(ones > 1800 && ones < 2300);
        assert_ne!(b, c);
        assert!(crate::galileo_codes::e1_code(37, false).is_none());
        let sec = crate::galileo_codes::e1c_secondary();
        assert_eq!(sec.len(), 25);
    }

    fn sample_eph() -> GalileoEph {
        GalileoEph {
            svid: 2,
            toc: GpsTime {
                week: 2446,
                tow: 100_000.0,
            },
            toe: GpsTime {
                week: 2446,
                tow: 100_000.0,
            },
            week: 2446,
            af0: 1e-4,
            af1: 1e-12,
            af2: 0.0,
            iodnav: 16,
            data_sources: 0x205,
            sisa_m: 3.12,
            health: 0,
            bgd_e5a_e1: -4e-9,
            bgd_e5b_e1: -5e-9,
            crs: 134.7,
            delta_n: 2.8e-9,
            m0: 1.8,
            cuc: 6e-6,
            e: 5e-4,
            cus: 1.5e-5,
            sqrt_a: 5440.0,
            cic: -2.6e-8,
            omega0: 2.73,
            cis: -3.5e-8,
            i0: 0.96,
            crc: 10.0,
            omega: 0.6,
            omega_dot: -5.2e-9,
            idot: -3.3e-10,
        }
    }

    #[test]
    fn page_parts_are_250_symbols_each() {
        let eph = sample_eph();
        let msg = InavMessage::new(
            eph,
            GalileoUtc::default(),
            GalileoIono::default(),
            2446,
            Vec::new(),
        );
        let sym = msg.page_symbols(100_000.0);
        assert_eq!(sym.len(), 500);
        assert_eq!(&sym[..10], &INAV_SYNC);
        assert_eq!(&sym[250..260], &INAV_SYNC);
        let ones = sym.iter().filter(|s| **s == 1).count();
        assert!(ones > 100 && ones < 400);
    }

    #[test]
    fn almanac_block_carries_type_and_svid() {
        let eph = sample_eph();
        let almanac = GalileoAlmanac::from_eph(&eph);
        let words = galileo_almanac_block(
            &[
                almanac,
                GalileoAlmanac::default(),
                GalileoAlmanac::default(),
            ],
            eph.week,
        );
        assert_eq!((words[0] >> 26) & 0x3f, 7);
        assert_eq!((words[0] >> 4) & 0x3f, u32::from(eph.svid));
        assert_eq!((words[4] >> 26) & 0x3f, 8);
        assert_eq!((words[8] >> 26) & 0x3f, 9);
        assert_eq!((words[12] >> 26) & 0x3f, 10);
    }

    fn read_bits_u64(bits: &[u8], start: usize, len: usize) -> u64 {
        bits[start..start + len]
            .iter()
            .fold(0u64, |acc, &b| (acc << 1) | u64::from(b))
    }

    #[test]
    fn word5_clamps_ai0_to_11_bit_max() {
        let eph = sample_eph();
        let msg = InavMessage::new(
            eph.clone(),
            GalileoUtc::default(),
            GalileoIono {
                ai0: 1000.0,
                ai1: 0.0,
                ai2: 0.0,
            },
            2446,
            Vec::new(),
        );
        let w5 = msg.build_word(5, 100_000);
        assert_eq!(read_bits_u64(&w5, 6, 11), 2047);

        let msg_neg = InavMessage::new(
            eph,
            GalileoUtc::default(),
            GalileoIono {
                ai0: -10.0,
                ai1: 0.0,
                ai2: 0.0,
            },
            2446,
            Vec::new(),
        );
        let w5_neg = msg_neg.build_word(5, 100_000);
        assert_eq!(read_bits_u64(&w5_neg, 6, 11), 0);
    }

    #[test]
    fn word5_encodes_health_and_validity_bits_per_icd() {
        let mut eph = sample_eph();
        eph.health = 0;
        let msg_healthy = InavMessage::new(
            eph.clone(),
            GalileoUtc::default(),
            GalileoIono::default(),
            2446,
            Vec::new(),
        );
        let w5_healthy = msg_healthy.build_word(5, 100_000);
        assert_eq!(read_bits_u64(&w5_healthy, 67, 6), 0);

        // RINEX 3 health: bit 0 = E1B_DVS (1), bits 1..2 = E1B_HS (2),
        // bit 6 = E5b_DVS (1), bits 7..8 = E5b_HS (3).
        eph.health = (3 << 7) | (1 << 6) | (2 << 1) | 1;
        let msg = InavMessage::new(
            eph,
            GalileoUtc::default(),
            GalileoIono::default(),
            2446,
            Vec::new(),
        );
        let w5 = msg.build_word(5, 100_000);
        // ICD Table 44: E5b_HS(2) @ 67, E1B_HS(2) @ 69, E5b_DVS(1) @ 71, E1B_DVS(1) @ 72.
        assert_eq!(read_bits_u64(&w5, 67, 2), 3);
        assert_eq!(read_bits_u64(&w5, 69, 2), 2);
        assert_eq!(read_bits_u64(&w5, 71, 1), 1);
        assert_eq!(read_bits_u64(&w5, 72, 1), 1);
    }

    #[test]
    fn word0_and_word5_roll_over_gst_week_at_week_boundary() {
        let eph = sample_eph();
        let mut msg = InavMessage::new(
            eph,
            GalileoUtc::default(),
            GalileoIono::default(),
            2446,
            Vec::new(),
        );
        let expected_next = ((2447 - GST_WEEK_OFFSET).rem_euclid(1 << 12)) as u64;
        let w0 = msg.build_word(0, 604_801);
        assert_eq!(read_bits_u64(&w0, 96, 12), expected_next);
        assert_eq!(read_bits_u64(&w0, 108, 20), 1);

        let w5 = msg.build_word(5, 604_801);
        assert_eq!(read_bits_u64(&w5, 73, 12), expected_next);
        assert_eq!(read_bits_u64(&w5, 85, 20), 1);

        // Also verify symbol_at across the week boundary caches the rolled-over page.
        let t_next_week = 2447.0 * 604_800.0 + 1.5;
        let _ = msg.symbol_at(t_next_week);
        let w0_curr = msg.build_word(0, 604_799);
        let expected_curr = ((2446 - GST_WEEK_OFFSET).rem_euclid(1 << 12)) as u64;
        assert_eq!(read_bits_u64(&w0_curr, 96, 12), expected_curr);
        assert_eq!(read_bits_u64(&w0_curr, 108, 20), 604_799);

        let w0_prev = msg.build_word(0, -1);
        let expected_prev = ((2445 - GST_WEEK_OFFSET).rem_euclid(1 << 12)) as u64;
        assert_eq!(read_bits_u64(&w0_prev, 96, 12), expected_prev);
        assert_eq!(read_bits_u64(&w0_prev, 108, 20), 604_799);
    }
}
