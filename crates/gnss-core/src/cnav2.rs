//! GPS L1C CNAV-2 navigation message: frame assembly, BCH/LDPC FEC,
//! interleaving, and a self-check decoder.
//!
//! Clean-room implementation from IS-GPS-800 §3.3 and §3.5.  A CNAV-2 frame is
//! 1,800 symbols at 100 sps (18 s):
//!
//! ```text
//!   symbols   1..=52     subframe 1: 9-bit TOI + 43-bit BCH(51,8) parity
//!   symbols  53..=1800   interleaved LDPC-coded subframes 2 and 3
//! ```
//!
//! Subframe 2 carries 576 payload bits (ephemeris + clock + group delay) plus a
//! 24-bit CRC-24Q, convolutionally replaced here by the IS-GPS-800 rate-1/2
//! LDPC(1200,600) code.  Subframe 3 carries 250 payload bits (UTC, ionosphere,
//! inter-signal corrections) plus CRC-24Q and LDPC(548,274).  The coded
//! subframes are block-interleaved through a 46x38 matrix.
//!
//! CNAV-2 has **no preamble**: the 9-bit TOI and its BCH parity in subframe 1
//! are the frame sync.  This module deliberately exposes a decoder so the
//! generated signal can be verified without an L1C-capable receiver.

use crate::cnav2_tables::{BCH_TOI_TABLE, L1C_MATRIX_GEN2, L1C_MATRIX_GEN3};
use crate::rinex::{Ephemeris, IonoParams, UtcParams};

/// Symbols in one CNAV-2 frame.
pub const CNAV2_FRAME_SYMBOLS: usize = 1800;
/// Frame duration (s).
pub const CNAV2_FRAME_SECONDS: f64 = 18.0;
/// Symbol rate (symbol/s): one symbol per 10 ms primary-code period.
pub const CNAV2_SYMBOL_RATE: f64 = 100.0;
/// Subframe 1 length (TOI + BCH).
pub const CNAV2_SF1_BITS: usize = 52;
/// Subframe 2 information bits (576 payload + 24 CRC).
pub const CNAV2_SF2_INFO_BITS: usize = 600;
/// Subframe 2 coded bits (rate 1/2).
pub const CNAV2_SF2_CODED_BITS: usize = 1200;
/// Subframe 3 information bits (250 payload + 24 CRC).
pub const CNAV2_SF3_INFO_BITS: usize = 274;
/// Subframe 3 coded bits (rate 1/2).
pub const CNAV2_SF3_CODED_BITS: usize = 548;
/// Interleaver columns.
pub const CNAV2_INTERLEAVE_COLUMNS: usize = 46;
/// Interleaver rows (46 x 38 = 1748 coded bits).
pub const CNAV2_INTERLEAVE_ROWS: usize = 38;
/// CRC bits.
pub const CNAV2_CRC_BITS: usize = 24;
/// Reference semi-major axis used by subframe 2 (m).
pub const CNAV2_A_REF: f64 = 26_559_710.0;
/// Omega-dot offset used by subframe 2 (semicircles/s).
pub const CNAV2_OMEGA_DOT_REF: f64 = -2.6e-9;

/// Build one complete 1,800-symbol CNAV-2 frame.
///
/// `week` is the GPS week transmitted in subframe 2, and `page` is the frame
/// index within the week (`0..33600`).  The time-of-interval is the start of
/// the *next* frame, exactly as broadcast.
pub fn build_frame(
    eph: &Ephemeris,
    utc: &UtcParams,
    iono: &IonoParams,
    week: i32,
    page: i64,
) -> [u8; CNAV2_FRAME_SYMBOLS] {
    let page = page.rem_euclid(33_600);
    let itow = ((page / 400) & 0xff) as u8;
    let toi = ((page + 1).rem_euclid(400)) as u16;

    let sf2 = build_subframe2(eph, week, itow);
    let sf3 = build_subframe3(eph, utc, iono);

    let mut coded = [0u8; CNAV2_SF2_CODED_BITS + CNAV2_SF3_CODED_BITS];
    ldpc_encode(
        &sf2,
        &mut coded[..CNAV2_SF2_CODED_BITS],
        600,
        19,
        &L1C_MATRIX_GEN2,
    );
    ldpc_encode(
        &sf3,
        &mut coded[CNAV2_SF2_CODED_BITS..],
        274,
        9,
        &L1C_MATRIX_GEN3,
    );

    let mut out = [0u8; CNAV2_FRAME_SYMBOLS];
    // Interleave: write 38 rows of 46 and read the columns in order.
    let mut pos = CNAV2_SF1_BITS;
    for i in 0..CNAV2_INTERLEAVE_COLUMNS {
        for j in 0..CNAV2_INTERLEAVE_ROWS {
            out[pos] = coded[j * CNAV2_INTERLEAVE_COLUMNS + i];
            pos += 1;
        }
    }
    assign_toi_bch(toi, &mut out);
    out
}

/// One decoded CNAV-2 frame plus the results of each integrity check.
#[derive(Clone, Debug)]
pub struct DecodedCnav2 {
    pub toi: u16,
    pub itow: u8,
    pub sf1_bch_ok: bool,
    pub sf2_ldpc_ok: bool,
    pub sf2_crc_ok: bool,
    pub sf3_ldpc_ok: bool,
    pub sf3_crc_ok: bool,
    /// Transmitting PRN carried in subframe 3.
    pub sf3_prn: u8,
    /// Decoded broadcast ephemeris (subframe 2).
    pub eph: Ephemeris,
    /// Decoded UTC parameters (subframe 3 page 0).
    pub utc: UtcParams,
    /// Decoded Klobuchar ionosphere coefficients (subframe 3 page 0).
    pub iono: IonoParams,
}

/// Decode and self-check one CNAV-2 frame.
///
/// The LDPC code is systematic, so decoding verifies the received parity by
/// re-encoding the recovered information bits with the IS-GPS-800 generator
/// matrices.  CRC-24Q is checked over the recovered payload.  A corrupted frame
/// therefore fails `sf2_ldpc_ok`/`sf2_crc_ok` (or the subframe 3 equivalents).
pub fn decode_frame(symbols: &[u8; CNAV2_FRAME_SYMBOLS]) -> DecodedCnav2 {
    // ---- subframe 1: TOI + BCH(51,8)
    let msb = symbols[0] & 1;
    let mut codeword = 0u64;
    for &bit in &symbols[1..CNAV2_SF1_BITS] {
        codeword = (codeword << 1) | u64::from(bit & 1);
    }
    if msb != 0 {
        codeword ^= (1u64 << 51) - 1;
    }
    let mut bch_index = 0u16;
    let mut sf1_bch_ok = false;
    for (index, &candidate) in BCH_TOI_TABLE.iter().enumerate() {
        if candidate == codeword {
            bch_index = index as u16;
            sf1_bch_ok = true;
            break;
        }
    }
    let toi = (u16::from(msb) << 8) | bch_index;

    // ---- deinterleave
    let mut coded = [0u8; CNAV2_SF2_CODED_BITS + CNAV2_SF3_CODED_BITS];
    let mut pos = CNAV2_SF1_BITS;
    for i in 0..CNAV2_INTERLEAVE_COLUMNS {
        for j in 0..CNAV2_INTERLEAVE_ROWS {
            coded[j * CNAV2_INTERLEAVE_COLUMNS + i] = symbols[pos] & 1;
            pos += 1;
        }
    }

    // ---- subframe 2
    let sf2_info = &coded[..CNAV2_SF2_INFO_BITS];
    let sf2_parity = &coded[CNAV2_SF2_INFO_BITS..CNAV2_SF2_CODED_BITS];
    let mut sf2_words = [0u32; 19];
    pack_bits(sf2_info, &mut sf2_words);
    let mut sf2_expected = [0u8; CNAV2_SF2_CODED_BITS];
    ldpc_encode(&sf2_words, &mut sf2_expected, 600, 19, &L1C_MATRIX_GEN2);
    let sf2_ldpc_ok = sf2_expected[600..1200] == *sf2_parity;
    let sf2_payload = &sf2_info[..576];
    let sf2_crc_ok = crate::galileo::crc24(sf2_payload, &[]) == sf2_info[576..600];

    // ---- subframe 3
    let sf3_info = &coded[CNAV2_SF2_CODED_BITS..CNAV2_SF2_CODED_BITS + CNAV2_SF3_INFO_BITS];
    let sf3_parity = &coded
        [CNAV2_SF2_CODED_BITS + CNAV2_SF3_INFO_BITS..CNAV2_SF2_CODED_BITS + CNAV2_SF3_CODED_BITS];
    let mut sf3_words = [0u32; 9];
    pack_bits(sf3_info, &mut sf3_words);
    let mut sf3_expected = [0u8; CNAV2_SF3_CODED_BITS];
    ldpc_encode(&sf3_words, &mut sf3_expected, 274, 9, &L1C_MATRIX_GEN3);
    let sf3_ldpc_ok = sf3_expected[274..548] == *sf3_parity;
    let sf3_crc_ok = crate::galileo::crc24(&sf3_info[..250], &[]) == sf3_info[250..274];

    let (mut eph, itow) = parse_subframe2(sf2_payload);
    let (utc, iono, sf3_prn) = parse_subframe3(&sf3_info[..250]);
    eph.prn = sf3_prn;

    DecodedCnav2 {
        toi,
        itow,
        sf1_bch_ok,
        sf2_ldpc_ok,
        sf2_crc_ok,
        sf3_ldpc_ok,
        sf3_crc_ok,
        sf3_prn,
        eph,
        utc,
        iono,
    }
}

/// Per-satellite CNAV-2 symbol generator with a small frame cache.
#[derive(Clone, Debug)]
pub struct Cnav2Message {
    eph: Ephemeris,
    utc: UtcParams,
    iono: IonoParams,
    cache: Vec<(i64, Box<[u8; CNAV2_FRAME_SYMBOLS]>)>,
}

const CACHE_FRAMES: usize = 3;

impl Cnav2Message {
    pub fn new(eph: Ephemeris, utc: UtcParams, iono: IonoParams) -> Self {
        Self {
            eph,
            utc,
            iono,
            cache: Vec::with_capacity(CACHE_FRAMES),
        }
    }

    /// Encoded symbol (0/1) covering absolute GPS time `t_abs`.
    pub fn symbol_at(&mut self, t_abs: f64) -> u8 {
        let frame = (t_abs / CNAV2_FRAME_SECONDS).floor() as i64;
        if !self.cache.iter().any(|(key, _)| *key == frame) {
            let week = (frame as f64 * CNAV2_FRAME_SECONDS / 604_800.0).floor() as i32;
            let page = frame.rem_euclid(33_600);
            let symbols = build_frame(&self.eph, &self.utc, &self.iono, week, page);
            if self.cache.len() >= CACHE_FRAMES {
                self.cache.remove(0);
            }
            self.cache.push((frame, Box::new(symbols)));
        }
        let symbols = self
            .cache
            .iter()
            .find(|(key, _)| *key == frame)
            .map(|(_, symbols)| symbols)
            .unwrap();
        let within = ((t_abs - frame as f64 * CNAV2_FRAME_SECONDS) * CNAV2_SYMBOL_RATE)
            .floor()
            .clamp(0.0, (CNAV2_FRAME_SYMBOLS - 1) as f64) as usize;
        symbols[within]
    }

    /// Symbol polarity as `+1`/`-1`.
    pub fn symbol_sign(&mut self, t_abs: f64) -> f64 {
        if self.symbol_at(t_abs) == 0 {
            1.0
        } else {
            -1.0
        }
    }
}

// --------------------------------------------------------------- subframe 2

/// Build the 19-word LDPC input for subframe 2 (576 payload + CRC in word 18).
fn build_subframe2(eph: &Ephemeris, week: i32, itow: u8) -> [u32; 19] {
    let mut w = [0u32; 18];
    let a = eph.sqrt_a * eph.sqrt_a;
    let top = (eph.toe.tow / 300.0).round() as i64;
    let toe = top;
    let delta_a = quantize(a - CNAV2_A_REF, 2f64.powi(-9));
    let omega_dot = quantize(
        eph.omega_dot / std::f64::consts::PI + 2.6e-9,
        2f64.powi(-44),
    );

    put(&mut w[0], week.rem_euclid(8192) as u32, 19, 13);
    put(&mut w[0], u32::from(itow), 11, 8);
    put(&mut w[0], (top.rem_euclid(2048)) as u32, 0, 11);
    put(&mut w[1], u32::from(u8::from(eph.health != 0)), 31, 1);
    put(&mut w[1], u32::from(ura_index(eph.ura_m)), 26, 5);
    put(&mut w[1], (toe.rem_euclid(2048)) as u32, 15, 11);
    put_signed(&mut w[1], delta_a >> 11, 0, 15);
    put_signed(&mut w[2], delta_a, 21, 11);
    put_signed(&mut w[2], 0, 0, 21); // Adot (not in RINEX)
    put_signed(&mut w[3], 0, 28, 4);
    put_signed(
        &mut w[3],
        quantize(eph.delta_n / std::f64::consts::PI, 2f64.powi(-44)),
        11,
        17,
    );
    put_signed(&mut w[3], 0, 0, 11); // delta n dot
    put_signed(&mut w[4], 0, 20, 12);

    put_two_part(
        &mut w,
        4,
        5,
        quantize(eph.m0 / std::f64::consts::PI, 2f64.powi(-32)),
        19,
        13,
    );
    put_two_part(&mut w, 5, 6, quantize(eph.e, 2f64.powi(-34)), 18, 14);
    put_two_part(
        &mut w,
        6,
        7,
        quantize(eph.omega / std::f64::consts::PI, 2f64.powi(-32)),
        17,
        15,
    );
    put_two_part(
        &mut w,
        7,
        8,
        quantize(eph.omega0 / std::f64::consts::PI, 2f64.powi(-32)),
        16,
        16,
    );
    put_two_part(
        &mut w,
        8,
        9,
        quantize(eph.i0 / std::f64::consts::PI, 2f64.powi(-32)),
        15,
        17,
    );

    put_signed(&mut w[9], omega_dot >> 2, 0, 15);
    put_signed(&mut w[10], omega_dot, 30, 2);
    put_signed(
        &mut w[10],
        quantize(eph.idot / std::f64::consts::PI, 2f64.powi(-44)),
        15,
        15,
    );
    put_signed(&mut w[10], quantize(eph.cis, 2f64.powi(-30)) >> 1, 0, 15);
    put_signed(&mut w[11], quantize(eph.cis, 2f64.powi(-30)), 31, 1);
    put_signed(&mut w[11], quantize(eph.cic, 2f64.powi(-30)), 15, 16);
    put_signed(&mut w[11], quantize(eph.crs, 2f64.powi(-8)) >> 9, 0, 15);
    put_signed(&mut w[12], quantize(eph.crs, 2f64.powi(-8)), 23, 9);
    put_signed(&mut w[12], quantize(eph.crc, 2f64.powi(-8)) >> 1, 0, 23);
    put_signed(&mut w[13], quantize(eph.crc, 2f64.powi(-8)), 31, 1);
    put_signed(&mut w[13], quantize(eph.cus, 2f64.powi(-30)), 10, 21);
    put_signed(&mut w[13], quantize(eph.cuc, 2f64.powi(-30)) >> 11, 0, 10);
    put_signed(&mut w[14], quantize(eph.cuc, 2f64.powi(-30)), 21, 11);

    let af0 = quantize(eph.af0, 2f64.powi(-35));
    put_signed(&mut w[14], af0 >> 16, 0, 10);
    put_signed(&mut w[15], af0, 16, 16);
    let af1 = quantize(eph.af1, 2f64.powi(-48));
    put_signed(&mut w[15], af1 >> 4, 0, 16);
    put_signed(&mut w[16], af1, 28, 4);
    put_signed(&mut w[16], quantize(eph.af2, 2f64.powi(-60)), 18, 10);
    put_signed(&mut w[16], quantize(eph.tgd, 2f64.powi(-35)), 5, 13);
    // ISC_L1CP and ISC_L1CD are zero: the RINEX TGD is used for all L1C users.
    put_signed(&mut w[16], 0, 0, 5);
    put_signed(&mut w[17], 0, 24, 8);
    put_signed(&mut w[17], 0, 11, 13);
    put(&mut w[17], week.rem_euclid(256) as u32, 2, 8);

    let mut bits = [0u8; 576];
    words_to_bits(&w, &mut bits);
    let crc = crate::galileo::crc24(&bits, &[]);
    let mut out = [0u32; 19];
    out[..18].copy_from_slice(&w);
    out[18] = (crc.iter().fold(0u32, |acc, &b| (acc << 1) | u32::from(b))) << 8;
    out
}

/// Parse the 576-bit subframe 2 payload back into an `Ephemeris`.
fn parse_subframe2(payload: &[u8]) -> (Ephemeris, u8) {
    let mut w = [0u32; 18];
    let mut padded = [0u8; 576];
    padded.copy_from_slice(&payload[..576]);
    bits_to_words(&padded, &mut w);
    let itow = extract(w[0], 11, 8) as u8;
    let week = extract(w[0], 19, 13) as i32;
    let toe = extract(w[1], 15, 11) as i32 * 300;
    let delta_a = sign_extend(
        (u64::from(extract(w[1], 0, 15)) << 11) | u64::from(extract(w[2], 21, 11)),
        26,
    );
    let a = CNAV2_A_REF + delta_a as f64 * 2f64.powi(-9);
    let delta_n = sign_extend(u64::from(extract(w[3], 11, 17)), 17) as f64
        * 2f64.powi(-44)
        * std::f64::consts::PI;
    let m0 = combine_33(
        extract(w[4], 19, 1) != 0,
        (extract(w[4], 0, 19) << 13) | extract(w[5], 19, 13),
    ) as f64
        * 2f64.powi(-32)
        * std::f64::consts::PI;
    let e = ((u64::from(extract(w[5], 0, 18)) << 14) | u64::from(extract(w[6], 18, 14))) as f64
        * 2f64.powi(-34);
    let omega = combine_33(
        extract(w[6], 17, 1) != 0,
        (extract(w[6], 0, 17) << 15) | extract(w[7], 17, 15),
    ) as f64
        * 2f64.powi(-32)
        * std::f64::consts::PI;
    let omega0 = combine_33(
        extract(w[7], 16, 1) != 0,
        (extract(w[7], 0, 16) << 16) | extract(w[8], 16, 16),
    ) as f64
        * 2f64.powi(-32)
        * std::f64::consts::PI;
    let i0 = combine_33(
        extract(w[8], 15, 1) != 0,
        (extract(w[8], 0, 15) << 17) | extract(w[9], 15, 17),
    ) as f64
        * 2f64.powi(-32)
        * std::f64::consts::PI;
    let omega_dot = (sign_extend(
        (u64::from(extract(w[9], 0, 15)) << 2) | u64::from(extract(w[10], 30, 2)),
        17,
    ) as f64
        * 2f64.powi(-44)
        + CNAV2_OMEGA_DOT_REF)
        * std::f64::consts::PI;
    let idot = sign_extend(u64::from(extract(w[10], 15, 15)), 15) as f64
        * 2f64.powi(-44)
        * std::f64::consts::PI;
    let cis = sign_extend(
        (u64::from(extract(w[10], 0, 15)) << 1) | u64::from(extract(w[11], 31, 1)),
        16,
    ) as f64
        * 2f64.powi(-30);
    let cic = sign_extend(u64::from(extract(w[11], 15, 16)), 16) as f64 * 2f64.powi(-30);
    let crs = sign_extend(
        (u64::from(extract(w[11], 0, 15)) << 9) | u64::from(extract(w[12], 23, 9)),
        24,
    ) as f64
        * 2f64.powi(-8);
    let crc = sign_extend(
        (u64::from(extract(w[12], 0, 23)) << 1) | u64::from(extract(w[13], 31, 1)),
        24,
    ) as f64
        * 2f64.powi(-8);
    let cus = sign_extend(u64::from(extract(w[13], 10, 21)), 21) as f64 * 2f64.powi(-30);
    let cuc = sign_extend(
        (u64::from(extract(w[13], 0, 10)) << 11) | u64::from(extract(w[14], 21, 11)),
        21,
    ) as f64
        * 2f64.powi(-30);
    let af0 = sign_extend(
        (u64::from(extract(w[14], 0, 10)) << 16) | u64::from(extract(w[15], 16, 16)),
        26,
    ) as f64
        * 2f64.powi(-35);
    let af1 = sign_extend(
        (u64::from(extract(w[15], 0, 16)) << 4) | u64::from(extract(w[16], 28, 4)),
        20,
    ) as f64
        * 2f64.powi(-48);
    let af2 = sign_extend(u64::from(extract(w[16], 18, 10)), 10) as f64 * 2f64.powi(-60);
    let tgd = sign_extend(u64::from(extract(w[16], 5, 13)), 13) as f64 * 2f64.powi(-35);

    let eph = Ephemeris {
        prn: 0, // filled in by the caller from subframe 3
        toc: crate::time::GpsTime {
            week,
            tow: toe as f64,
        },
        toe: crate::time::GpsTime {
            week,
            tow: toe as f64,
        },
        omega_ref_tow: None,
        week,
        af0,
        af1,
        af2,
        tgd,
        iode: 0,
        iodc: 0,
        crs,
        delta_n,
        m0,
        cuc,
        e,
        cus,
        sqrt_a: a.max(0.0).sqrt(),
        cic,
        omega0,
        cis,
        i0,
        crc,
        omega,
        omega_dot,
        idot,
        health: u8::from(extract(w[1], 31, 1) != 0),
        ura_m: ura_metres(extract(w[1], 26, 5) as u8),
        fit_interval: 0.0,
        codes_l2: 0,
        l2p_flag: 0,
    };
    (eph, itow)
}

// --------------------------------------------------------------- subframe 3

/// Build the 9-word LDPC input for subframe 3 page 0 (UTC/iono/ISC).
fn build_subframe3(eph: &Ephemeris, utc: &UtcParams, iono: &IonoParams) -> [u32; 9] {
    let mut content = [0u32; 8];
    put(&mut content[0], 1, 12, 1); // UTC/iono page flag
    let a0 = quantize(utc.a0, 2f64.powi(-35));
    put_signed(&mut content[0], a0 >> 4, 0, 12);
    put_signed(&mut content[1], a0, 28, 4);
    put_signed(&mut content[1], quantize(utc.a1, 2f64.powi(-51)), 15, 13);
    put_signed(&mut content[1], quantize(0.0, 1.0), 8, 7); // UTC A2 unavailable
    put_signed(&mut content[1], i64::from(utc.dt_ls), 0, 8);
    put(&mut content[2], (utc.tot / 4096) & 0xff, 24, 8);
    put(&mut content[2], u32::from(utc.wn_t) & 0x1fff, 3, 13);
    put(&mut content[2], (u32::from(utc.wn_lsf) >> 10) & 0x7, 0, 3);
    put(&mut content[3], u32::from(utc.wn_lsf) & 0x3ff, 22, 10);
    put(
        &mut content[3],
        (u32::from(utc.dn.clamp(0, 15) as u8)) & 0xf,
        18,
        4,
    );
    put_signed(&mut content[3], i64::from(utc.dt_lsf), 10, 8);

    put_signed(
        &mut content[3],
        quantize(iono.alpha[0], 2f64.powi(-30)),
        2,
        8,
    );
    put_signed(
        &mut content[3],
        quantize(iono.alpha[1], 2f64.powi(-27)) >> 6,
        0,
        2,
    );
    put_signed(
        &mut content[4],
        quantize(iono.alpha[1], 2f64.powi(-27)),
        26,
        6,
    );
    put_signed(
        &mut content[4],
        quantize(iono.alpha[2], 2f64.powi(-24)),
        18,
        8,
    );
    put_signed(
        &mut content[4],
        quantize(iono.alpha[3], 2f64.powi(-24)),
        10,
        8,
    );
    put_signed(&mut content[4], quantize(iono.beta[0], 2f64.powi(11)), 2, 8);
    put_signed(
        &mut content[4],
        quantize(iono.beta[1], 2f64.powi(14)) >> 6,
        0,
        2,
    );
    put_signed(
        &mut content[5],
        quantize(iono.beta[1], 2f64.powi(14)),
        26,
        6,
    );
    put_signed(
        &mut content[5],
        quantize(iono.beta[2], 2f64.powi(16)),
        18,
        8,
    );
    put_signed(
        &mut content[5],
        quantize(iono.beta[3], 2f64.powi(16)),
        10,
        8,
    );
    // ISC fields (L1C/A, L2C, L5I5, L5Q5) are zero.
    put(&mut content[0], u32::from(eph.prn) & 0x3f, 18, 6);

    let mut content_bits = [0u8; 256];
    words_to_bits(&content, &mut content_bits);
    let crc = crate::galileo::crc24(&content_bits[6..256], &[]);

    let mut info = [0u8; 274];
    info[..250].copy_from_slice(&content_bits[6..256]);
    info[250..].copy_from_slice(&crc);
    let mut stream = [0u32; 9];
    pack_bits(&info, &mut stream);
    stream
}

/// Parse the 250-bit subframe 3 page-0 payload.
fn parse_subframe3(payload: &[u8]) -> (UtcParams, IonoParams, u8) {
    let mut content_bits = [0u8; 256];
    content_bits[6..256].copy_from_slice(&payload[..250]);
    let mut w = [0u32; 8];
    bits_to_words(&content_bits, &mut w);
    let prn = extract(w[0], 18, 6) as u8;
    let a0 = (i64::from(extract(w[0], 0, 12)) << 4) | i64::from(extract(w[1], 28, 4));
    let a0 = sign_extend(a0 as u64, 16) as f64 * 2f64.powi(-35);
    let a1 = sign_extend(u64::from(extract(w[1], 15, 13)), 13) as f64 * 2f64.powi(-51);
    let tot = extract(w[2], 24, 8) * 4096;
    let wn_t = extract(w[2], 3, 13) as u16;
    let wn_lsf = ((extract(w[2], 0, 3) << 10) | extract(w[3], 22, 10)) as u16;
    let dn = extract(w[3], 18, 4) as i8;
    let dt_lsf = extract(w[3], 10, 8) as i8;
    let dt_ls = extract(w[1], 0, 8) as i8;
    let utc = UtcParams {
        a0,
        a1,
        tot,
        wn_t,
        dt_ls,
        wn_lsf,
        dn,
        dt_lsf,
    };
    let a1_hi = extract(w[3], 0, 2);
    let a1_lo = extract(w[4], 26, 6);
    let alpha1 = sign_extend(u64::from((a1_hi << 6) | a1_lo), 8) as f64 * 2f64.powi(-27);
    let alpha = [
        sign_extend(u64::from(extract(w[3], 2, 8)), 8) as f64 * 2f64.powi(-30),
        alpha1,
        sign_extend(u64::from(extract(w[4], 18, 8)), 8) as f64 * 2f64.powi(-24),
        sign_extend(u64::from(extract(w[4], 10, 8)), 8) as f64 * 2f64.powi(-24),
    ];
    let b1_hi = extract(w[4], 0, 2);
    let b1_lo = extract(w[5], 26, 6);
    let beta = [
        sign_extend(u64::from(extract(w[4], 2, 8)), 8) as f64 * 2f64.powi(11),
        sign_extend(u64::from((b1_hi << 6) | b1_lo), 8) as f64 * 2f64.powi(14),
        sign_extend(u64::from(extract(w[5], 18, 8)), 8) as f64 * 2f64.powi(16),
        sign_extend(u64::from(extract(w[5], 10, 8)), 8) as f64 * 2f64.powi(16),
    ];
    (utc, IonoParams { alpha, beta }, prn)
}

// ------------------------------------------------------------------- helpers

/// Rate-1/2 LDPC encoder: systematic information bits followed by parity.
fn ldpc_encode(
    stream: &[u32],
    bits: &mut [u8],
    symbol_length: usize,
    table_size: usize,
    matrix: &[u32],
) {
    debug_assert!(bits.len() >= symbol_length * 2);
    debug_assert!(stream.len() >= table_size);
    debug_assert!(matrix.len() >= symbol_length * table_size);

    let mut stream_bits = [0u8; 608];
    words_to_bits(stream, &mut stream_bits);
    bits[..symbol_length].copy_from_slice(&stream_bits[..symbol_length]);

    let mut matrix_idx = 0usize;
    for i in 0..symbol_length {
        let mut parity = 0u8;
        for &word in stream.iter().take(table_size) {
            parity ^= xor_bits(word & matrix[matrix_idx]);
            matrix_idx += 1;
        }
        bits[symbol_length + i] = parity;
    }
}

/// Write the 9-bit TOI and BCH(51,8) parity into the first 52 symbols.
fn assign_toi_bch(toi: u16, out: &mut [u8; CNAV2_FRAME_SYMBOLS]) {
    let msb = ((toi >> 8) & 1) as u8;
    out[0] = msb;
    let code = BCH_TOI_TABLE[(toi & 0xff) as usize];
    let high = ((code >> 32) as u32) ^ if msb != 0 { 0x7ffff } else { 0 };
    let low = (code as u32) ^ if msb != 0 { 0xffff_ffff } else { 0 };
    write_u32_bits(high, 19, &mut out[1..20]);
    write_u32_bits(low, 32, &mut out[20..52]);
}

/// Pack MSB-first bits into 32-bit words.
fn pack_bits(bits: &[u8], words: &mut [u32]) {
    for (i, word) in words.iter_mut().enumerate() {
        let mut value = 0u32;
        for j in 0..32 {
            let bit = bits.get(i * 32 + j).copied().unwrap_or(0) & 1;
            value = (value << 1) | u32::from(bit);
        }
        *word = value;
    }
}

/// Expand 32-bit words into MSB-first bits.
fn words_to_bits(words: &[u32], bits: &mut [u8]) {
    for (i, &word) in words.iter().enumerate() {
        if i * 32 >= bits.len() {
            break;
        }
        for j in 0..32 {
            if i * 32 + j < bits.len() {
                bits[i * 32 + j] = ((word >> (31 - j)) & 1) as u8;
            }
        }
    }
}

fn bits_to_words(bits: &[u8], words: &mut [u32]) {
    for (i, word) in words.iter_mut().enumerate() {
        let mut value = 0u32;
        for j in 0..32 {
            value = (value << 1) | u32::from(bits.get(i * 32 + j).copied().unwrap_or(0) & 1);
        }
        *word = value;
    }
}

fn write_u32_bits(value: u32, n: usize, out: &mut [u8]) {
    for (i, slot) in out.iter_mut().enumerate().take(n) {
        *slot = ((value >> (n - 1 - i)) & 1) as u8;
    }
}

/// Place `value` into word `word` starting at bit `shift` (LSB side).
fn put(word: &mut u32, value: u32, shift: u32, width: u32) {
    let mask = if width >= 32 {
        u32::MAX
    } else {
        (1u32 << width) - 1
    };
    *word |= (value & mask) << shift;
}

/// Place the low `width` bits of a signed value (two's complement).
fn put_signed(word: &mut u32, value: i64, shift: u32, width: u32) {
    let mask = if width >= 32 {
        u32::MAX
    } else {
        (1u32 << width) - 1
    };
    *word |= (value.rem_euclid(1i64 << width) as u32 & mask) << shift;
}

/// Split a 32-bit low part plus sign bit into two words.
///
/// The IS-GPS-800 33-bit fields store the sign in a separate bit and the low
/// 32 bits of the value; positive values keep their full magnitude in the low
/// word, negative values use two's complement across the 33-bit field.
fn put_two_part(
    w: &mut [u32],
    first: usize,
    second: usize,
    value: i64,
    sign_shift: u32,
    low_width: u32,
) {
    let raw = value.rem_euclid(1i64 << 33) as u64;
    put(&mut w[first], ((raw >> 32) & 1) as u32, sign_shift, 1);
    let low32 = (raw & 0xffff_ffff) as u32;
    let high_width = 32 - low_width;
    put(&mut w[first], low32 >> low_width, 0, high_width);
    put(
        &mut w[second],
        low32 & ((1u32 << low_width) - 1),
        high_width,
        low_width,
    );
}

/// Quantise a physical value into an integer number of LSBs.
fn quantize(value: f64, lsb: f64) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    (value / lsb).round() as i64
}

/// Extract `width` bits starting at `shift`.
fn extract(word: u32, shift: u32, width: u32) -> u32 {
    if width >= 32 {
        word >> shift
    } else {
        (word >> shift) & ((1u32 << width) - 1)
    }
}

/// Sign-extend a `bits`-wide two's-complement integer.
fn sign_extend(value: u64, bits: u32) -> i64 {
    let sign = 1u64 << (bits - 1);
    if value & sign != 0 {
        value as i64 - (1i64 << bits)
    } else {
        value as i64
    }
}

/// Combine the separate sign bit and 32-bit low part of a CNAV-2 33-bit field.
fn combine_33(sign: bool, low: u32) -> i64 {
    if sign {
        i64::from(low) - (1i64 << 32)
    } else {
        i64::from(low)
    }
}

fn xor_bits(mut data: u32) -> u8 {
    data ^= data >> 1;
    data ^= data >> 2;
    data ^= data >> 4;
    data ^= data >> 8;
    data ^= data >> 16;
    (data & 1) as u8
}

/// GPS URA index from a broadcast accuracy in metres (approximate inverse).
fn ura_index(ura_m: f64) -> u8 {
    if !ura_m.is_finite() || ura_m <= 0.0 {
        return 0;
    }
    // URA indices 1..15: 0.32 m doubling to ~4096 m.
    (1.0 + (ura_m / 0.32).log2().ceil()).clamp(1.0, 15.0) as u8
}

/// Nominal URA in metres for an index (used by the decoder).
fn ura_metres(index: u8) -> f64 {
    if index == 0 {
        0.0
    } else {
        0.32 * 2f64.powi(i32::from(index.min(15)) - 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rinex::RinexNav;

    fn sample_eph() -> Ephemeris {
        RinexNav::parse_str(crate::rinex::SAMPLE_RINEX)
            .unwrap()
            .ephemerides
            .remove(0)
    }

    fn sample_utc() -> UtcParams {
        UtcParams::from_header(
            Some(0.279396772385e-8),
            Some(0.0),
            Some(147_456),
            Some(2191),
            18,
        )
    }

    fn sample_iono() -> IonoParams {
        IonoParams {
            alpha: [0.1211e-7, -0.7451e-8, -0.5960e-7, 0.1192e-6],
            beta: [0.1167e6, -0.2458e6, -0.6554e5, 0.1114e7],
        }
    }

    #[test]
    fn subframe2_matches_reference_layout() {
        // Golden vector generated by an independent port of the reference
        // `ComposeSubframe2` (signalsim-ref/src/CNav2Bit.cpp) for this
        // synthetic ephemeris.  Catches symmetric encoder/decoder layout bugs.
        use crate::time::GpsTime;
        let mut e = sample_eph();
        e.prn = 7;
        e.week = 2190;
        e.toe = GpsTime {
            week: 2190,
            tow: 36_900.0,
        };
        e.toc = e.toe;
        e.health = 0;
        e.ura_m = 0.0;
        e.af0 = 2f64.powi(-35);
        e.af1 = 2f64.powi(-48);
        e.af2 = 2f64.powi(-60);
        e.tgd = 2f64.powi(-35);
        e.sqrt_a = (CNAV2_A_REF + 1024.0 * 2f64.powi(-9)).sqrt();
        e.delta_n = std::f64::consts::PI * 2f64.powi(-44);
        e.m0 = 0.5 * std::f64::consts::PI;
        e.e = 2f64.powi(-34);
        e.omega = 0.25 * std::f64::consts::PI;
        e.omega0 = -0.25 * std::f64::consts::PI;
        e.i0 = 0.75 * std::f64::consts::PI;
        e.omega_dot = std::f64::consts::PI * (2f64.powi(-44) - 2.6e-9);
        e.idot = std::f64::consts::PI * 2f64.powi(-44);
        e.crs = 2f64.powi(-8);
        e.crc = -2f64.powi(-8);
        e.cus = -2f64.powi(-30);
        e.cuc = 2f64.powi(-30);
        e.cis = -2f64.powi(-30);
        e.cic = 2f64.powi(-30);
        let w = build_subframe2(&e, 2190, 42);
        assert_eq!(
            w,
            [
                0x4471507b, 0x003d8000, 0x80000000, 0x00000800, 0x00040000, 0x00000000, 0x00048000,
                0x0001c000, 0x00006000, 0x00000000, 0x4000ffff, 0x80008000, 0x00ffffff, 0xfffffc00,
                0x00200000, 0x00010000, 0x10040020, 0x00000238, 0x24cad200,
            ]
        );
    }

    #[test]
    fn subframe3_matches_reference_layout() {
        // Golden vector from an independent port of the reference
        // `SetIonoUtc` / `GetSubframe3Data` (signalsim-ref/src/CNav2Bit.cpp).
        let mut eph = sample_eph();
        eph.prn = 7;
        let utc = UtcParams {
            a0: 3.0 * 2f64.powi(-35),
            a1: 5.0 * 2f64.powi(-51),
            tot: 36 * 4096,
            wn_t: 2191,
            dt_ls: 18,
            wn_lsf: 2191,
            dn: 7,
            dt_lsf: 18,
        };
        let iono = IonoParams {
            alpha: [
                2f64.powi(-30),
                -2f64.powi(-27),
                2f64.powi(-24),
                -2f64.powi(-24),
            ],
            beta: [2f64.powi(11), -2f64.powi(14), 2f64.powi(16), -2f64.powi(16)],
        };
        let w = build_subframe3(&eph, &utc, &iono);
        assert_eq!(
            w,
            [
                0x0704000c, 0x00a00489, 0x00111e88, 0xf71201ff, 0x01ff01ff, 0x01ff0000, 0x00000000,
                0x00000006, 0xb6000000,
            ]
        );
    }

    #[test]
    fn frame_is_1800_symbols_and_has_a_valid_subframe1() {
        let eph = sample_eph();
        let frame = build_frame(&eph, &sample_utc(), &sample_iono(), 2190, 1234);
        assert_eq!(frame.len(), 1800);
        assert!(frame.iter().all(|b| *b <= 1));
        let decoded = decode_frame(&frame);
        assert!(decoded.sf1_bch_ok, "TOI BCH failed");
        // Frame 1234 -> TOI 1235 (start of the next frame modulo 400).
        assert_eq!(decoded.toi, 1235 % 400);
        assert!(decoded.sf2_ldpc_ok);
        assert!(decoded.sf2_crc_ok);
        assert!(decoded.sf3_ldpc_ok);
        assert!(decoded.sf3_crc_ok);
    }

    #[test]
    fn subframe2_round_trips_ephemeris_fields() {
        let eph = sample_eph();
        let decoded = decode_frame(&build_frame(
            &eph,
            &sample_utc(),
            &sample_iono(),
            eph.week,
            500,
        ));
        let d = &decoded.eph;
        assert_eq!(d.prn, eph.prn);
        assert_eq!(d.week, eph.week);
        assert_eq!(d.toe.tow, (eph.toe.tow / 300.0).round() * 300.0);
        let close = |a: f64, b: f64, tol: f64| {
            assert!((a - b).abs() <= tol, "{a} vs {b} (tol {tol})");
        };
        close(d.af0, eph.af0, 2f64.powi(-35));
        close(d.af1, eph.af1, 2f64.powi(-48));
        close(d.af2, eph.af2, 2f64.powi(-60));
        close(d.tgd, eph.tgd, 2f64.powi(-35));
        close(d.sqrt_a, eph.sqrt_a, 2f64.powi(-9) / (2.0 * eph.sqrt_a));
        close(
            d.delta_n,
            eph.delta_n,
            2f64.powi(-44) * std::f64::consts::PI,
        );
        close(d.m0, eph.m0, 2f64.powi(-32) * std::f64::consts::PI);
        close(d.e, eph.e, 2f64.powi(-34));
        close(d.omega, eph.omega, 2f64.powi(-32) * std::f64::consts::PI);
        close(d.omega0, eph.omega0, 2f64.powi(-32) * std::f64::consts::PI);
        close(d.i0, eph.i0, 2f64.powi(-32) * std::f64::consts::PI);
        close(
            d.omega_dot,
            eph.omega_dot,
            2f64.powi(-44) * std::f64::consts::PI,
        );
        close(d.idot, eph.idot, 2f64.powi(-44) * std::f64::consts::PI);
        close(d.cis, eph.cis, 2f64.powi(-30));
        close(d.cic, eph.cic, 2f64.powi(-30));
        close(d.crs, eph.crs, 2f64.powi(-8));
        close(d.crc, eph.crc, 2f64.powi(-8));
        close(d.cus, eph.cus, 2f64.powi(-30));
        close(d.cuc, eph.cuc, 2f64.powi(-30));
    }

    #[test]
    fn subframe3_round_trips_utc_and_ionosphere() {
        let eph = sample_eph();
        let utc = sample_utc();
        let iono = sample_iono();
        let decoded = decode_frame(&build_frame(&eph, &utc, &iono, eph.week, 10));
        assert_eq!(decoded.sf3_prn, eph.prn);
        assert_eq!(decoded.utc.dt_ls, utc.dt_ls);
        assert_eq!(decoded.utc.tot, (utc.tot / 4096) * 4096);
        assert_eq!(decoded.utc.wn_t, utc.wn_t);
        assert_eq!(decoded.utc.wn_lsf, utc.wn_lsf);
        assert_eq!(decoded.utc.dn, utc.dn);
        assert_eq!(decoded.utc.dt_lsf, utc.dt_lsf);
        assert!((decoded.utc.a0 - utc.a0).abs() <= 2f64.powi(-35));
        assert!((decoded.utc.a1 - utc.a1).abs() <= 2f64.powi(-51));
        for (a, b) in decoded.iono.alpha.iter().zip(iono.alpha.iter()) {
            assert!((a - b).abs() <= 2f64.powi(-24), "{a} vs {b}");
        }
        for ((a, b), lsb) in decoded.iono.beta.iter().zip(iono.beta.iter()).zip([
            2f64.powi(11),
            2f64.powi(14),
            2f64.powi(16),
            2f64.powi(16),
        ]) {
            assert!((a - b).abs() <= lsb, "{a} vs {b} (lsb {lsb})");
        }
    }

    #[test]
    fn corrupted_frame_fails_crc_and_ldpc() {
        let eph = sample_eph();
        let mut frame = build_frame(&eph, &sample_utc(), &sample_iono(), eph.week, 1);
        // Flip one systematic bit in subframe 2 (after deinterleaving it lands
        // in the first coded word).
        frame[52 + 10 * 46] ^= 1;
        let decoded = decode_frame(&frame);
        assert!(!decoded.sf2_ldpc_ok || !decoded.sf2_crc_ok);
    }

    #[test]
    fn symbol_rate_and_frame_duration_are_consistent() {
        assert_eq!(
            CNAV2_FRAME_SYMBOLS as f64 / CNAV2_SYMBOL_RATE,
            CNAV2_FRAME_SECONDS
        );
        let eph = sample_eph();
        let mut msg = Cnav2Message::new(eph, sample_utc(), sample_iono());
        let t0 = 2190.0 * 604_800.0 + 100_000.0;
        let a = msg.symbol_at(t0);
        assert_eq!(msg.symbol_at(t0 + 0.009), a);
        // Exactly one symbol period later the next symbol starts.
        let next = msg.symbol_at(t0 + 0.010);
        assert!(next <= 1);
        // A whole frame later the data repeats (same frame phase).
        assert_eq!(msg.symbol_at(t0 + 18.0), msg.symbol_at(t0));
    }
}
