//! BeiDou B1I primitives: broadcast ephemeris and the D1 navigation message.
//!
//! Clean-room implementation from the BDS-SIS-ICD-B1I (version 3.0).  B1I uses
//! a 2046-chip BPSK(2) code at 2.046 Mchip/s with a 1 ms period; the MEO/IGSO
//! satellites broadcast the D1 message at 50 bit/s (20 ms per bit, 300-bit
//! subframes, five subframes per 30 s frame) and XOR every navigation bit with
//! the 20-bit Neumann-Hoffman code `0x72B20`, one chip per millisecond.
//!
//! The GEO satellites use the separate D2 message (500 bit/s); this module
//! implements D1 only, so GEO SVs are filtered out during selection.

use std::f64::consts::PI;

use crate::rinex::{Ephemeris, MU};
use crate::time::GpsTime;

/// B1I carrier frequency (Hz).
pub const B1I_CARRIER: f64 = 1_561_098_000.0;
/// BeiDou B3I carrier (Hz).
pub const B3I_CARRIER: f64 = 1_268_520_000.0;
/// B1I primary-code chip rate (chip/s).
pub const B1I_CHIP_RATE: f64 = 2_046_000.0;
/// B1I primary-code length (chips).
pub const B1I_CHIPS: usize = 2046;
/// B1I primary-code period (s).
pub const B1I_CODE_PERIOD: f64 = 1.0e-3;

/// Difference between the continuous GPS week and the 13-bit BDT week.
pub const BDT_WEEK_OFFSET: i32 = 1356;
/// BDT runs 14 s behind GPS time.
pub const BDT_SECOND_OFFSET: f64 = 14.0;

/// Bits in one D1 navigation frame (30 s at 50 bit/s).
pub const D1_FRAME_BITS: usize = 1500;
/// Bits in one D1 subframe (6 s at 50 bit/s).
pub const D1_SUBFRAME_BITS: usize = 300;
/// Subframes in one D1 frame.
pub const D1_SUBFRAMES: usize = 5;
/// Duration of one D1 navigation bit (s).
pub const D1_BIT_SECONDS: f64 = 0.02;
/// Duration of one D1 subframe (s).
pub const D1_SUBFRAME_SECONDS: f64 = 6.0;
/// D1 preamble (11 bits).
pub const D1_PREAMBLE: u32 = 0x712;
/// D1 Neumann-Hoffman secondary code.
pub const D1_NH_CODE: u32 = 0x72B20;
/// Length of the D1 Neumann-Hoffman code (chips).
pub const D1_NH_LEN: u32 = 20;

/// Whether `svid` is a BeiDou geostationary satellite (uses D2, not D1).
pub fn is_geo_sv(svid: u8) -> bool {
    matches!(svid, 1..=5 | 59..=63)
}

/// One BeiDou broadcast ephemeris (RINEX 3 `C` record).
///
/// `toc`, `toe` and `week` are stored in the continuous GPS time scale so the
/// shared orbit solver and truth output work unchanged; the D1 encoder converts
/// back to BDT when it builds the navigation message.
#[derive(Clone, Debug)]
pub struct BeidouEph {
    /// BeiDou satellite number (1..=63).
    pub svid: u8,
    pub toc: GpsTime,
    pub toe: GpsTime,
    /// Continuous GPS week associated with `toc`/`toe`.
    pub week: i32,
    pub af0: f64,
    pub af1: f64,
    pub af2: f64,
    /// Age of data, ephemeris (AODE).
    pub aode: u16,
    /// Age of data, clock (AODC).
    pub aodc: u16,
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
    /// Satellite health (0 = healthy).
    pub health: u8,
    /// Broadcast accuracy in metres.
    pub accuracy_m: f64,
    /// B1I group delay (s).
    pub tgd1: f64,
    /// B2I group delay (s).
    pub tgd2: f64,
}

impl BeidouEph {
    /// Convert to the GPS-shaped broadcast ephemeris used by the orbit solver.
    ///
    /// The B1I group delay is deliberately not folded into `tgd`: the reference
    /// B1I implementations broadcast it but compute the satellite clock without
    /// it, and the shared clock model subtracts `tgd`.
    pub fn as_ephemeris(&self) -> Ephemeris {
        Ephemeris {
            prn: self.svid,
            toc: self.toc,
            toe: self.toe,
            omega_ref_tow: Some(Self::bdt_sow(self.toe)),
            week: self.week,
            af0: self.af0,
            af1: self.af1,
            af2: self.af2,
            tgd: 0.0,
            iode: self.aode,
            iodc: self.aodc,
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
            ura_m: self.accuracy_m.max(0.0),
            fit_interval: 1.0,
            codes_l2: 0,
            l2p_flag: 0,
        }
    }

    /// BDT week number as transmitted (13 bits).
    pub fn bdt_week(&self) -> u16 {
        (self.week - BDT_WEEK_OFFSET).rem_euclid(1 << 13) as u16
    }

    /// Move the broadcast reference epochs to `target` for arbitrary-time
    /// synthetic scenarios.  Mean anomaly, node and inclination are advanced
    /// with the broadcast rates; the D1 message is rebuilt from the result.
    pub fn retimed_to(&self, target: GpsTime) -> Self {
        let dt = crate::rinex::wrap_half_week(target.absolute() - self.toe.absolute());
        let a = self.sqrt_a * self.sqrt_a;
        let n = (MU / (a * a * a)).sqrt() + self.delta_n;
        let mut eph = self.clone();
        eph.toe = target;
        eph.toc = target;
        eph.week = target.week;
        eph.m0 = (self.m0 + n * dt + PI).rem_euclid(2.0 * PI) - PI;
        eph.omega0 = (self.omega0 + self.omega_dot * dt + PI).rem_euclid(2.0 * PI) - PI;
        eph.i0 = self.i0 + self.idot * dt;
        eph.af0 = self.af0 + self.af1 * dt + self.af2 * dt * dt;
        eph
    }

    /// Seconds of the BDT week for a GPS-scale instant.
    fn bdt_sow(time: GpsTime) -> f64 {
        (time.absolute() - BDT_SECOND_OFFSET).rem_euclid(604_800.0)
    }

    /// D1 subframe-1 information words (22 bits each, SOW not yet inserted).
    fn subframe1_words(&self) -> [u32; 9] {
        let toc = (Self::bdt_sow(self.toc) / 8.0).round() as i64;
        let tgd1 = quantize(self.tgd1, 1.0e-10);
        let tgd2 = quantize(self.tgd2, 1.0e-10);
        let af0 = quantize(self.af0, 2f64.powi(-33));
        let af1 = quantize(self.af1, 2f64.powi(-50));
        let af2 = quantize(self.af2, 2f64.powi(-66));

        let mut w = [0u32; 9];
        // Satellite health, AODC, URAI.
        w[0] = place(w[0], i64::from(self.health != 0), 9, 1);
        w[0] = place(w[0], i64::from(self.aodc & 0x1f), 4, 5);
        // w[0] bits 3..0 stay zero (URA index 0).
        // BDT week and the high nine bits of toc/8.
        w[1] = place(w[1], i64::from(self.bdt_week()), 9, 13);
        w[1] = place(w[1], toc >> 8, 0, 9);
        // toc low eight bits, TGD1, high four bits of TGD2.
        w[2] = place(w[2], toc, 14, 8);
        w[2] = place(w[2], tgd1, 4, 10);
        w[2] = place(w[2], tgd2 >> 6, 0, 4);
        // TGD2 low six bits; ionospheric coefficients are broadcast as zero.
        w[3] = place(w[3], tgd2, 16, 6);
        // Ionospheric a0..b3 occupy w[3]..w[5] and stay zero.
        // AF2, high bits of AF0.
        w[6] = place(w[6], af2, 7, 11);
        w[6] = place(w[6], af0 >> 17, 0, 7);
        // AF0 low 17 bits, high five bits of AF1.
        w[7] = place(w[7], af0, 5, 17);
        w[7] = place(w[7], af1 >> 17, 0, 5);
        // AF1 low 17 bits, AODE.
        w[8] = place(w[8], af1, 5, 17);
        w[8] = place(w[8], i64::from(self.aode & 0x1f), 0, 5);
        w
    }

    /// D1 subframe-2 information words.
    fn subframe2_words(&self) -> [u32; 9] {
        let delta_n = quantize(self.delta_n / PI, 2f64.powi(-43));
        let cuc = quantize(self.cuc, 2f64.powi(-31));
        let m0 = quantize(self.m0 / PI, 2f64.powi(-31));
        let ecc = quantize_unsigned(self.e, 2f64.powi(-33)) as i64;
        let cus = quantize(self.cus, 2f64.powi(-31));
        let crc = quantize(self.crc, 2f64.powi(-6));
        let crs = quantize(self.crs, 2f64.powi(-6));
        let sqrt_a = quantize_unsigned(self.sqrt_a, 2f64.powi(-19)) as i64;
        let toe = (Self::bdt_sow(self.toe) / 8.0).round() as i64;

        let mut w = [0u32; 9];
        w[0] = place(w[0], delta_n >> 6, 0, 10);
        w[1] = place(w[1], delta_n, 16, 6);
        w[1] = place(w[1], cuc >> 2, 0, 16);
        w[2] = place(w[2], cuc, 20, 2);
        w[2] = place(w[2], m0 >> 12, 0, 20);
        w[3] = place(w[3], m0, 10, 12);
        w[3] = place(w[3], ecc >> 22, 0, 10);
        w[4] = place(w[4], ecc, 0, 22);
        w[5] = place(w[5], cus, 4, 18);
        w[5] = place(w[5], crc >> 14, 0, 4);
        w[6] = place(w[6], crc, 8, 14);
        w[6] = place(w[6], crs >> 10, 0, 8);
        w[7] = place(w[7], crs, 12, 10);
        w[7] = place(w[7], sqrt_a >> 20, 0, 12);
        w[8] = place(w[8], sqrt_a, 2, 20);
        // toe is a 17-bit field with an 8 s LSB: high two bits here, low
        // fifteen bits in subframe 3.
        w[8] = place(w[8], toe >> 15, 0, 2);
        w
    }

    /// D1 subframe-3 information words.
    fn subframe3_words(&self) -> [u32; 9] {
        let toe = (Self::bdt_sow(self.toe) / 8.0).round() as i64;
        let i0 = quantize(self.i0 / PI, 2f64.powi(-31));
        let cic = quantize(self.cic, 2f64.powi(-31));
        let omega_dot = quantize(self.omega_dot / PI, 2f64.powi(-43));
        let cis = quantize(self.cis, 2f64.powi(-31));
        let idot = quantize(self.idot / PI, 2f64.powi(-43));
        let omega0 = quantize(self.omega0 / PI, 2f64.powi(-31));
        let omega = quantize(self.omega / PI, 2f64.powi(-31));

        let mut w = [0u32; 9];
        // toe low 15 bits: ten bits here, five bits at the top of w[1].
        w[0] = place(w[0], toe >> 5, 0, 10);
        w[1] = place(w[1], toe, 17, 5);
        w[1] = place(w[1], i0 >> 15, 0, 17);
        w[2] = place(w[2], i0, 7, 15);
        w[2] = place(w[2], cic >> 11, 0, 7);
        w[3] = place(w[3], cic, 11, 11);
        w[3] = place(w[3], omega_dot >> 13, 0, 11);
        w[4] = place(w[4], omega_dot, 9, 13);
        w[4] = place(w[4], cis >> 9, 0, 9);
        w[5] = place(w[5], cis, 13, 9);
        w[5] = place(w[5], idot >> 1, 0, 13);
        w[6] = place(w[6], idot, 21, 1);
        w[6] = place(w[6], omega0 >> 11, 0, 21);
        w[7] = place(w[7], omega0, 11, 11);
        w[7] = place(w[7], omega >> 21, 0, 11);
        w[8] = place(w[8], omega, 1, 21);
        w
    }
}

/// One D1 almanac page entry (broadcast for one SV ID).
#[derive(Clone, Debug)]
pub struct D1Almanac {
    pub svid: u8,
    pub sqrt_a: f64,
    pub e: f64,
    pub omega: f64,
    pub m0: f64,
    pub omega0: f64,
    pub omega_dot: f64,
    pub delta_i: f64,
    pub toa: f64,
    pub a0: f64,
    pub a1: f64,
}

impl D1Almanac {
    /// Derive an almanac page from a broadcast ephemeris.
    ///
    /// `toa` is rounded to the 4096 s almanac LSB, as transmitted.  MEO/IGSO
    /// almanacs store the inclination offset from the 0.30 semi-circle
    /// nominal value; GEO uses a zero inclination.
    pub fn from_eph(eph: &BeidouEph) -> Self {
        let toa = ((Self::bdt_sow(eph.toe) / 4096.0).round() * 4096.0).rem_euclid(604_800.0);
        let delta_i = if is_geo_sv(eph.svid) {
            eph.i0
        } else {
            eph.i0 - 0.30 * PI
        };
        Self {
            svid: eph.svid,
            sqrt_a: eph.sqrt_a,
            e: eph.e,
            omega: eph.omega,
            m0: eph.m0,
            omega0: eph.omega0,
            omega_dot: eph.omega_dot,
            delta_i,
            toa,
            a0: eph.af0,
            a1: eph.af1,
        }
    }

    fn bdt_sow(time: GpsTime) -> f64 {
        BeidouEph::bdt_sow(time)
    }
}

/// D1 navigation-message generator for one satellite.
#[derive(Clone, Debug)]
pub struct D1Message {
    words: [[u32; 9]; 3],
    cache: Option<(i64, [u8; D1_SUBFRAME_BITS])>,
    almanac: Vec<D1Almanac>,
    almanac_week: u8,
}

impl D1Message {
    pub fn new(eph: &BeidouEph) -> Self {
        Self {
            words: [
                eph.subframe1_words(),
                eph.subframe2_words(),
                eph.subframe3_words(),
            ],
            cache: None,
            almanac: Vec::new(),
            almanac_week: eph.bdt_week() as u8,
        }
    }

    /// Attach almanac pages (subframes 4/5) for all known SV IDs.
    pub fn with_almanac(mut self, almanac: Vec<D1Almanac>, week: u8) -> Self {
        self.almanac = almanac;
        self.almanac_week = week;
        self.cache = None;
        self
    }

    /// Navigation bit (0/1) at absolute GPS transmission time `t_abs`.
    pub fn bit_at(&mut self, t_abs: f64) -> u8 {
        let (subframe, bit, sow) = Self::locate(t_abs);
        self.subframe(subframe, bit, sow)
    }

    /// Combined navigation-bit × NH-chip polarity at `t_abs`: `+1` or `-1`.
    ///
    /// The receiver strips the NH code, so the synthesizer applies it here.
    pub fn symbol_sign(&mut self, t_abs: f64) -> f64 {
        let (subframe, bit, sow) = Self::locate(t_abs);
        let nav = self.subframe(subframe, bit, sow);
        let bdt_ms = ((t_abs - BDT_SECOND_OFFSET) * 1000.0).floor() as i64;
        let nh_pos = bdt_ms.rem_euclid(i64::from(D1_NH_LEN)) as u32;
        let nh = ((D1_NH_CODE >> nh_pos) & 1) as u8;
        if nav ^ nh == 1 {
            -1.0
        } else {
            1.0
        }
    }

    /// Map absolute GPS time to `(subframe, bit within subframe, subframe SOW)`.
    fn locate(t_abs: f64) -> (usize, usize, i64) {
        let bdt_sow = (t_abs - BDT_SECOND_OFFSET).rem_euclid(604_800.0);
        let bit_total = (bdt_sow / D1_BIT_SECONDS).floor() as i64;
        let frame_bit = bit_total.rem_euclid(D1_FRAME_BITS as i64) as usize;
        let subframe = frame_bit / D1_SUBFRAME_BITS;
        let bit = frame_bit % D1_SUBFRAME_BITS;
        let sow = (bit_total / D1_SUBFRAME_BITS as i64) * 6;
        (subframe, bit, sow)
    }

    /// Bit `bit` of the requested subframe, building/caching it on demand.
    fn subframe(&mut self, subframe: usize, bit: usize, sow: i64) -> u8 {
        let key = sow * 8 + subframe as i64;
        if self.cache.as_ref().is_none_or(|(k, _)| *k != key) {
            self.cache = Some((key, self.build_subframe(subframe, sow)));
        }
        self.cache.as_ref().unwrap().1[bit]
    }

    fn build_subframe(&self, subframe: usize, sow: i64) -> [u8; D1_SUBFRAME_BITS] {
        let mut out = [0u8; D1_SUBFRAME_BITS];
        // Subframes 1-3 carry the broadcast satellite's own data; 4/5 are
        // subcommutated almanac pages (24 pages, one page per 30 s frame).
        if subframe >= 3 {
            let page = (((sow / 30).rem_euclid(24)) + 1) as u32;
            return self.build_page(subframe, sow, page);
        }
        let mut words = if subframe < self.words.len() {
            self.words[subframe]
        } else {
            [0u32; 9]
        };
        // The low 12 bits of SOW live in bits 21..10 of the first word.
        words[0] |= ((sow as u32) & 0x0fff) << 10;

        let sfid = (subframe + 1) as u32;
        let w0 = (D1_PREAMBLE << 19) | (sfid << 12) | ((((sow as u32) >> 12) & 0xff) << 4);
        pack_word(&mut out, 0, bch30(w0));
        for (i, word) in words.iter().enumerate() {
            let a = ((word >> 11) & 0x7ff) as u16;
            let b = (word & 0x7ff) as u16;
            let coded = interleave30(bch15(a), bch15(b));
            pack_word(&mut out, i + 1, coded);
        }
        out
    }

    /// Build one subframe-4/5 almanac page.
    fn build_page(&self, subframe: usize, sow: i64, page: u32) -> [u8; D1_SUBFRAME_BITS] {
        let mut out = [0u8; D1_SUBFRAME_BITS];
        let sfid = (subframe + 1) as u32;
        let w0 = (D1_PREAMBLE << 19) | (sfid << 12) | ((((sow as u32) >> 12) & 0xff) << 4);
        pack_word(&mut out, 0, bch30(w0));
        // Low 12 bits of SOW occupy bits 31..42.
        set_abs(&mut out, 31, 12, u64::from(sow as u32 & 0x0fff));
        set_abs(&mut out, 44, 7, u64::from(page));

        if subframe == 3 {
            if let Some(alm) = self
                .almanac
                .iter()
                .find(|a| usize::from(a.svid) == page as usize)
            {
                write_almanac(&mut out, alm);
            }
        } else {
            match page {
                1..=6 => {
                    let svid = 24 + page as u16;
                    if let Some(alm) = self.almanac.iter().find(|a| u16::from(a.svid) == svid) {
                        write_almanac(&mut out, alm);
                    }
                }
                8 => {
                    // Almanac week number and the page-8 copy of toa.
                    set_abs(&mut out, 190, 8, u64::from(self.almanac_week));
                    if let Some(alm) = self.almanac.first() {
                        let raw = ((alm.toa / 4096.0).round() as u64) & 0xff;
                        set_abs(&mut out, 198, 5, raw >> 3);
                        set_abs(&mut out, 211, 3, raw & 0x7);
                    }
                }
                _ => {}
            }
        }
        set_abs(&mut out, 291, 2, 0); // AmEpID: basic almanac only
        recompute_parity(&mut out);
        out
    }
}

/// Write `len` bits of a field into the 300-bit subframe at 1-based `first`.
fn set_abs(bits: &mut [u8; D1_SUBFRAME_BITS], first: usize, len: u32, value: u64) {
    let start = first - 1;
    for k in 0..len as usize {
        bits[start + k] = ((value >> (len as usize - 1 - k)) & 1) as u8;
    }
}

fn raw_unsigned(value: f64, lsb: f64, bits: u32) -> u64 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    let raw = (value / lsb).round() as u64;
    raw & ((1u64 << bits) - 1)
}

fn raw_signed(value: f64, lsb: f64, bits: u32) -> u64 {
    if !value.is_finite() {
        return 0;
    }
    let raw = (value / lsb).round() as i64;
    (raw as u64) & ((1u64 << bits) - 1)
}

/// Fill one almanac page in subframe 4/5 (pages 1..24).
fn write_almanac(bits: &mut [u8; D1_SUBFRAME_BITS], alm: &D1Almanac) {
    let sqrt_a = raw_unsigned(alm.sqrt_a, 2f64.powi(-11), 24);
    set_abs(bits, 51, 2, sqrt_a >> 22);
    set_abs(bits, 61, 22, sqrt_a & 0x3f_ffff);

    set_abs(bits, 91, 11, raw_signed(alm.a1, 2f64.powi(-38), 11));
    set_abs(bits, 102, 11, raw_signed(alm.a0, 2f64.powi(-20), 11));

    let omega0 = raw_signed(alm.omega0 / PI, 2f64.powi(-23), 24);
    set_abs(bits, 121, 22, omega0 >> 2);
    set_abs(bits, 151, 2, omega0 & 0x3);
    set_abs(bits, 153, 17, raw_unsigned(alm.e, 2f64.powi(-21), 17));

    let delta_i = raw_signed(alm.delta_i / PI, 2f64.powi(-19), 16);
    set_abs(bits, 170, 3, delta_i >> 13);
    set_abs(bits, 181, 13, delta_i & 0x1fff);
    set_abs(bits, 194, 8, raw_unsigned(alm.toa, 4096.0, 8));

    let omega_dot = raw_signed(alm.omega_dot / PI, 2f64.powi(-38), 17);
    set_abs(bits, 202, 1, omega_dot >> 16);
    set_abs(bits, 211, 16, omega_dot & 0xffff);

    let omega = raw_signed(alm.omega / PI, 2f64.powi(-23), 24);
    set_abs(bits, 227, 6, omega >> 18);
    set_abs(bits, 241, 18, omega & 0x3_ffff);

    let m0 = raw_signed(alm.m0 / PI, 2f64.powi(-23), 24);
    set_abs(bits, 259, 4, m0 >> 20);
    set_abs(bits, 271, 20, m0 & 0xf_ffff);
}

/// Recompute the BCH parity of all ten words after setting data fields.
fn recompute_parity(bits: &mut [u8; D1_SUBFRAME_BITS]) {
    for w in 0..10usize {
        let mut word = 0u32;
        for k in 0..30 {
            word = (word << 1) | bits[w * 30 + k] as u32;
        }
        let coded = if w == 0 {
            bch30(word & !0x0f)
        } else {
            let mut a = 0u16;
            let mut b = 0u16;
            for m in 0..11u32 {
                a = (a << 1) | ((word >> (29 - 2 * m)) & 1) as u16;
                b = (b << 1) | ((word >> (28 - 2 * m)) & 1) as u16;
            }
            interleave30(bch15(a), bch15(b))
        };
        for k in 0..30 {
            bits[w * 30 + k] = ((coded >> (29 - k)) & 1) as u8;
        }
    }
}

/// Quantise a signed value into a two's-complement field.
fn quantize(value: f64, lsb: f64) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    (value / lsb).round() as i64
}

/// Quantise a non-negative value.
fn quantize_unsigned(value: f64, lsb: f64) -> u64 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    (value / lsb).round() as u64
}

/// Insert `len` low bits of `value` at bit position `pos`.
fn place(word: u32, value: i64, pos: u32, len: u32) -> u32 {
    debug_assert!(len < 32 && pos + len <= 32);
    let mask = ((1u64 << len) - 1) as u32;
    word | (((value as u32) & mask) << pos)
}

/// Systematic BCH(15,11) encoding with `g(x) = x^4 + x + 1`.
fn bch15(info: u16) -> u16 {
    let info = info & 0x7ff;
    let mut rem = (info as u32) << 4;
    for bit in (4..=14).rev() {
        if rem & (1 << bit) != 0 {
            rem ^= 0b1_0011 << (bit - 4);
        }
    }
    (info << 4) | (rem & 0x0f) as u16
}

/// BCH parity for the 26 information bits of the 30-bit word 0.
///
/// The ICD protects only the low 15 bits of the word (subframe id + SOW high
/// bits); the fixed preamble is excluded.
fn bch30(word: u32) -> u32 {
    let info = word & !0x0f;
    let parity = (bch15(((info >> 4) & 0x7ff) as u16) & 0x0f) as u32;
    info | parity
}

/// Interleave the two 15-bit codewords into one 30-bit word: a1 b1 a2 b2 ...
fn interleave30(a: u16, b: u16) -> u32 {
    let mut out = 0u32;
    for m in 0..15u32 {
        let ai = ((a >> (14 - m)) & 1) as u32;
        let bi = ((b >> (14 - m)) & 1) as u32;
        out |= ai << (29 - 2 * m);
        out |= bi << (28 - 2 * m);
    }
    out
}

/// Write a 30-bit word MSB first into `bits[index*30..]`.
fn pack_word(bits: &mut [u8; D1_SUBFRAME_BITS], index: usize, word: u32) {
    for k in 0..30 {
        bits[index * 30 + k] = ((word >> (29 - k)) & 1) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_eph() -> BeidouEph {
        let week = 2446;
        BeidouEph {
            svid: 12,
            toc: GpsTime {
                week,
                tow: 100_000.0,
            },
            toe: GpsTime {
                week,
                tow: 100_000.0,
            },
            week,
            af0: 1.5e-4,
            af1: -2.0e-12,
            af2: 3.0e-19,
            aode: 17,
            aodc: 9,
            crs: 134.75,
            delta_n: 2.8e-9,
            m0: 1.8,
            cuc: 6.1e-6,
            e: 5.0e-4,
            cus: 1.5e-5,
            sqrt_a: 5282.0,
            cic: -2.6e-8,
            omega0: 2.73,
            cis: -3.5e-8,
            i0: 0.96,
            crc: 10.5,
            omega: 0.6,
            omega_dot: -5.2e-9,
            idot: -3.3e-10,
            health: 0,
            accuracy_m: 2.0,
            tgd1: -1.2e-9,
            tgd2: -1.4e-9,
        }
    }

    #[test]
    fn subframe_preamble_id_and_parity() {
        let eph = sample_eph();
        let msg = D1Message::new(&eph);
        let sow = 100_000;
        let bits = msg.build_subframe(0, sow);
        let preamble: u32 = (0..11).fold(0, |acc, i| (acc << 1) | bits[i] as u32);
        assert_eq!(preamble, D1_PREAMBLE);
        let sfid: u32 = (0..3).fold(0, |acc, i| (acc << 1) | bits[15 + i] as u32);
        assert_eq!(sfid, 1);

        // Every 30-bit word must carry a valid BCH parity field.
        for w in 0..10 {
            let word = word_at(&bits, w);
            if w == 0 {
                assert_eq!(bch30(word), word, "word 0 parity");
            } else {
                let (a, b) = deinterleave30(word);
                assert_eq!(bch15(a >> 4), a, "word {w} A parity");
                assert_eq!(bch15(b >> 4), b, "word {w} B parity");
            }
        }
    }

    #[test]
    fn all_subframes_carry_valid_framing() {
        let eph = sample_eph();
        let msg = D1Message::new(&eph);
        for sf in 0..5usize {
            let bits = msg.build_subframe(sf, 100_002);
            let preamble: u32 = (0..11).fold(0, |acc, i| (acc << 1) | bits[i] as u32);
            assert_eq!(preamble, D1_PREAMBLE, "subframe {sf} preamble");
            let word0 = word_at(&bits, 0);
            assert_eq!((word0 >> 12) & 0x7, (sf + 1) as u32, "subframe {sf} id");
            assert_eq!(bch30(word0), word0, "subframe {sf} word 0 parity");
            for w in 1..10 {
                let word = word_at(&bits, w);
                let (a, b) = deinterleave30(word);
                assert_eq!(bch15(a >> 4), a, "subframe {sf} word {w} A parity");
                assert_eq!(bch15(b >> 4), b, "subframe {sf} word {w} B parity");
            }
        }
    }

    #[test]
    fn sow_is_split_across_the_first_two_words() {
        let eph = sample_eph();
        let msg = D1Message::new(&eph);
        let sow = 345_678u32 & 0xfffff;
        let bits = msg.build_subframe(1, sow as i64);
        let word0 = word_at(&bits, 0);
        let word1 = word_at(&bits, 1);
        let (word1_a, word1_b) = deinterleave30(word1);
        let info1 = (((word1_a >> 4) as u32) << 11) | ((word1_b >> 4) as u32);
        let high = (word0 >> 4) & 0xff;
        let low = (info1 >> 10) & 0xfff;
        assert_eq!(((high << 12) | low) & 0xfffff, sow);
        let sfid = (word0 >> 12) & 0x7;
        assert_eq!(sfid, 2);
    }

    #[test]
    fn toe_is_split_across_subframes_2_and_3() {
        let eph = sample_eph();
        let msg = D1Message::new(&eph);
        let bits2 = msg.build_subframe(1, 100_002);
        let bits3 = msg.build_subframe(2, 100_008);

        let info = |bits: &[u8; D1_SUBFRAME_BITS], w: usize| -> u32 {
            let (a, b) = deinterleave30(word_at(bits, w));
            (((a >> 4) as u32) << 11) | ((b >> 4) as u32)
        };
        let high2 = info(&bits2, 9) & 0x3;
        let low10 = info(&bits3, 1) & 0x3ff;
        let low5 = (info(&bits3, 2) >> 17) & 0x1f;
        let decoded = (high2 << 15) | (low10 << 5) | low5;
        let expected = (BeidouEph::bdt_sow(eph.toe) / 8.0).round() as u32;
        assert_eq!(decoded, expected);
    }

    #[test]
    fn time_keeps_advancing_and_symbols_differ() {
        let eph = sample_eph();
        let mut msg = D1Message::new(&eph);
        let t0 = eph.toe.absolute();
        let mut signs = std::collections::HashSet::new();
        for k in 0..25 {
            signs.insert(msg.symbol_sign(t0 + 0.001 * k as f64).to_bits());
        }
        assert_eq!(signs.len(), 2, "NH code should flip polarity");
    }

    #[test]
    fn geo_satellites_are_flagged() {
        for sv in [1u8, 5, 59, 63] {
            assert!(is_geo_sv(sv), "{sv}");
        }
        for sv in [6u8, 30, 58] {
            assert!(!is_geo_sv(sv), "{sv}");
        }
    }

    #[test]
    fn week_and_time_conversion() {
        let eph = sample_eph();
        assert_eq!(eph.bdt_week(), (2446 - 1356) as u16);
        // 100000 GPS seconds -> 99986 BDT seconds; the field stores /8.
        let toc = BeidouEph::bdt_sow(eph.toc) / 8.0;
        assert!((toc - (100_000.0 - 14.0) / 8.0).abs() < 1e-9);
        // The orbit node uses the BDT toe, not the GPS-scale toe.
        let gps = eph.as_ephemeris();
        assert_eq!(gps.omega_ref_tow, Some(BeidouEph::bdt_sow(eph.toe)));
    }

    #[test]
    fn retiming_preserves_ephemeris_state() {
        let eph = sample_eph();
        let target = GpsTime {
            week: eph.week,
            tow: eph.toe.tow + 3600.0,
        };
        let a = eph.as_ephemeris().state(target.absolute());
        let b = eph
            .retimed_to(target)
            .as_ephemeris()
            .state(target.absolute());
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
    fn almanac_page_roundtrip() {
        let eph = sample_eph();
        let alm = D1Almanac {
            svid: 12,
            sqrt_a: 5282.0,
            e: 5.0e-4,
            omega: 0.6,
            m0: 1.8,
            omega0: 2.73,
            omega_dot: -5.2e-9,
            delta_i: 0.017,
            toa: 4096.0,
            a0: 1.5e-4,
            a1: -2.0e-12,
        };
        let msg = D1Message::new(&eph).with_almanac(vec![alm], 66);
        // Frame 11 -> page 12; subframe 4 carries SV 12.
        let sf4 = msg.build_subframe(3, 11 * 30 + 18);
        assert_eq!(read_abs(&sf4, 44, 7), 12);
        let sqrt_a = (read_abs(&sf4, 51, 2) << 22) | read_abs(&sf4, 61, 22);
        let expected = ((5282.0 / 2f64.powi(-11)).round() as u64) & 0x00ff_ffff;
        assert_eq!(sqrt_a, expected);
        for w in 1..10 {
            let word = word_at(&sf4, w);
            let (a, b) = deinterleave30(word);
            assert_eq!(bch15(a >> 4), a, "almanac word {w} A parity");
            assert_eq!(bch15(b >> 4), b, "almanac word {w} B parity");
        }

        // Frame 7 -> page 8 of subframe 5: WNa lives there.
        let sf5 = msg.build_subframe(4, 7 * 30 + 24);
        assert_eq!(read_abs(&sf5, 44, 7), 8);
        assert_eq!(read_abs(&sf5, 190, 8), 66);
    }

    fn read_abs(bits: &[u8; D1_SUBFRAME_BITS], first: usize, len: u32) -> u64 {
        let mut value = 0u64;
        for k in 0..len as usize {
            value = (value << 1) | u64::from(bits[first - 1 + k]);
        }
        value
    }

    fn word_at(bits: &[u8; D1_SUBFRAME_BITS], index: usize) -> u32 {
        let mut word = 0u32;
        for k in 0..30 {
            word = (word << 1) | bits[index * 30 + k] as u32;
        }
        word
    }

    fn deinterleave30(word: u32) -> (u16, u16) {
        let mut a = 0u16;
        let mut b = 0u16;
        for m in 0..15u32 {
            let ai = ((word >> (29 - 2 * m)) & 1) as u16;
            let bi = ((word >> (28 - 2 * m)) & 1) as u16;
            a |= ai << (14 - m);
            b |= bi << (14 - m);
        }
        (a, b)
    }
}
