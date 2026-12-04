//! GPS L1 LNAV (legacy navigation) message encoding.
//!
//! Clean-room implementation of IS-GPS-200 §20.3.3 (message content),
//! Table 20-III / 20-XIII (parameter scaling) and §20.3.5 / Table 20-XIV
//! (parity).  Subframes 1, 2 and 3 carry the full clock/ephemeris set;
//! subframes 4 and 5 carry legal empty pages (page 18 additionally carries
//! UTC and ionospheric parameters, page 25 is empty/zeroed).
//!
//! Data flow: 50 bit/s, 300-bit subframes (10 words), each word is 24 data
//! bits followed by 6 parity bits.  Source data bits are inverted by the last
//! parity bit of the previous word, and words 2 and 10 choose their two
//! non-information bits so that their own last two parity bits are zero.

use crate::rinex::{ura_index_from_meters, Ephemeris, IonoParams, UtcParams};

pub const BITS_PER_WORD: usize = 30;
pub const WORDS_PER_SUBFRAME: usize = 10;
pub const BITS_PER_SUBFRAME: usize = 300;
pub const NAV_BIT_RATE: f64 = 50.0;
pub const SECONDS_PER_SUBFRAME: f64 = 6.0;
pub const TLM_PREAMBLE: u32 = 0b1000_1011;
const PI: f64 = std::f64::consts::PI;

/// Coarse GPS almanac for all 32 PRNs, used to populate subframe 4/5 pages.
///
/// The phone needs these pages to know which simulated satellites are above
/// the horizon; without them it may only search its locally assisted set.
#[derive(Clone, Debug, Default)]
pub struct Almanac {
    sats: Vec<Option<Ephemeris>>,
}

impl Almanac {
    pub fn from_sats(sats: Vec<Option<Ephemeris>>) -> Self {
        Self { sats }
    }

    pub fn get(&self, prn: u8) -> Option<&Ephemeris> {
        if prn == 0 {
            return None;
        }
        self.sats.get((prn - 1) as usize).and_then(|e| e.as_ref())
    }
}

/// Build a 300-bit subframe for the given subframe/page number.
///
/// `subframe` is 1..=5, `page` is 1..=25 (only meaningful for 4/5), and
/// `sf_start_tow` is the seconds-of-week at which this subframe starts.
pub fn build_subframe(
    eph: &Ephemeris,
    utc: &UtcParams,
    iono: &IonoParams,
    week: i32,
    subframe: u8,
    page: u8,
    sf_start_tow: f64,
) -> [u8; BITS_PER_SUBFRAME] {
    build_subframe_prev_alm(
        eph,
        utc,
        iono,
        week,
        subframe,
        page,
        sf_start_tow,
        0,
        0,
        &Almanac::default(),
        None,
    )
    .0
}

/// Build one subframe while carrying the previous word's D29/D30 parity state.
/// The GPS parity chain continues across subframe boundaries.
#[allow(clippy::too_many_arguments)]
pub fn build_subframe_prev(
    eph: &Ephemeris,
    utc: &UtcParams,
    iono: &IonoParams,
    week: i32,
    subframe: u8,
    page: u8,
    sf_start_tow: f64,
    prev29_in: u8,
    prev30_in: u8,
) -> ([u8; BITS_PER_SUBFRAME], (u8, u8)) {
    build_subframe_prev_alm(
        eph,
        utc,
        iono,
        week,
        subframe,
        page,
        sf_start_tow,
        prev29_in,
        prev30_in,
        &Almanac::default(),
        None,
    )
}

/// Build one subframe, including almanac pages in subframes 4/5.
#[allow(clippy::too_many_arguments)]
pub fn build_subframe_prev_alm(
    eph: &Ephemeris,
    utc: &UtcParams,
    iono: &IonoParams,
    week: i32,
    subframe: u8,
    page: u8,
    sf_start_tow: f64,
    prev29_in: u8,
    prev30_in: u8,
    almanac: &Almanac,
    qzss_almanac: Option<&Ephemeris>,
) -> ([u8; BITS_PER_SUBFRAME], (u8, u8)) {
    let mut words = [0u32; WORDS_PER_SUBFRAME];
    let mut prev29 = prev29_in & 1;
    let mut prev30 = prev30_in & 1;

    // Word 1: TLM.  8-bit preamble + 14-bit message (zero) + 2 reserved bits.
    let tlm_data = TLM_PREAMBLE << 16;
    words[0] = encode_word(tlm_data, prev29, prev30).0;
    prev29 = ((words[0] >> 1) & 1) as u8;
    prev30 = (words[0] & 1) as u8;

    // Word 2: HOW.  17-bit truncated TOW of the next subframe, alert, A-S,
    // 3-bit subframe ID, then two non-information bits solved for zero parity.
    let next_tow = sf_start_tow + SECONDS_PER_SUBFRAME;
    let towc = ((next_tow / SECONDS_PER_SUBFRAME).round() as i64).rem_euclid(100_800) as u32;
    let how22 = (towc << 5) | ((subframe as u32) & 0x7);
    words[1] = encode_zero_parity(how22, prev29, prev30);
    prev29 = ((words[1] >> 1) & 1) as u8;
    prev30 = (words[1] & 1) as u8;

    // Words 3..10.
    let wk = week.rem_euclid(1024) as u32;
    let (w3, w4, w5, w6, w7, w8, w9, w10_info) = match subframe {
        1 => subframe1_data(eph, wk),
        2 => subframe2_data(eph),
        3 => subframe3_data(eph),
        4 => subframe4_data(iono, utc, page, sf_start_tow, almanac, qzss_almanac),
        5 => subframe5_data(week, page, sf_start_tow, almanac, qzss_almanac, iono, utc),
        _ => (0, 0, 0, 0, 0, 0, 0, 0),
    };

    for (idx, data24) in [w3, w4, w5, w6, w7, w8, w9].iter().enumerate() {
        let word = idx + 2;
        words[word] = encode_word(*data24, prev29, prev30).0;
        prev29 = ((words[word] >> 1) & 1) as u8;
        prev30 = (words[word] & 1) as u8;
    }
    // Word 10 has only 22 information bits; solve the other two.
    words[9] = encode_zero_parity(w10_info, prev29, prev30);
    // The parity chain continues from the *transmitted* last word, not word 9.
    prev29 = ((words[9] >> 1) & 1) as u8;
    prev30 = (words[9] & 1) as u8;

    let mut bits = [0u8; BITS_PER_SUBFRAME];
    for (i, word) in words.iter().enumerate() {
        for b in 0..BITS_PER_WORD {
            bits[i * BITS_PER_WORD + b] = ((word >> (BITS_PER_WORD - 1 - b)) & 1) as u8;
        }
    }
    (bits, (prev29, prev30))
}

/// Subframe 1 data words (words 3..10).  Returns the 24-bit data payloads and
/// the 22 information bits of word 10.
fn subframe1_data(eph: &Ephemeris, week: u32) -> (u32, u32, u32, u32, u32, u32, u32, u32) {
    let ura = ura_index_from_meters(eph.ura_m) as u32;
    let iodc = (eph.iodc & 0x3FF) as u32;
    let toc = ((eph.toc.tow / 16.0).round() as i64).rem_euclid(65_536) as u32;

    let w3 = (week & 0x3FF) << 14
        | ((eph.codes_l2 as u32) & 0x3) << 12
        | (ura & 0xF) << 8
        | ((eph.health as u32) & 0x3F) << 2
        | ((iodc >> 8) & 0x3);
    let w4 = ((eph.l2p_flag as u32) & 1) << 23;
    let w5 = 0;
    let w6 = 0;
    let w7 = signed(eph.tgd, 2f64.powi(-31), 8) << 16;
    let w8 = (iodc & 0xFF) << 16 | toc;
    let w9 = signed(eph.af2, 2f64.powi(-55), 8) << 16 | signed(eph.af1, 2f64.powi(-43), 16);
    let w10 = signed(eph.af0, 2f64.powi(-31), 22);
    (w3, w4, w5, w6, w7, w8, w9, w10)
}

fn subframe2_data(eph: &Ephemeris) -> (u32, u32, u32, u32, u32, u32, u32, u32) {
    // RINEX stores M0, Delta n and the harmonic angles in radians; the
    // navigation message uses semicircles for the large angles/rates.
    let m0 = signed(eph.m0 / PI, 2f64.powi(-31), 32);
    let e = signed(eph.e, 2f64.powi(-33), 32);
    let sqrt_a = signed(eph.sqrt_a, 2f64.powi(-19), 32);
    let toe = ((eph.toe.tow / 16.0).round() as i64).rem_euclid(65_536) as u32;
    let fit = if eph.fit_interval > 4.0 { 1u32 } else { 0u32 };
    // QZSS has no NMCT in LNAV; IS-QZSS-PNT fixes AODO to "11111" (unused),
    // the same code GPS uses when the NMCT is unavailable.
    let aodo = 31u32;

    let w3 = (eph.iode as u32 & 0xFF) << 16 | signed(eph.crs, 2f64.powi(-5), 16);
    let w4 = signed(eph.delta_n / PI, 2f64.powi(-43), 16) << 8 | ((m0 >> 24) & 0xFF);
    let w5 = m0 & 0xFF_FFFF;
    let w6 = signed(eph.cuc, 2f64.powi(-29), 16) << 8 | ((e >> 24) & 0xFF);
    let w7 = e & 0xFF_FFFF;
    let w8 = signed(eph.cus, 2f64.powi(-29), 16) << 8 | ((sqrt_a >> 24) & 0xFF);
    let w9 = sqrt_a & 0xFF_FFFF;
    let w10 = (toe & 0xFFFF) << 6 | (fit & 1) << 5 | (aodo & 0x1F);
    (w3, w4, w5, w6, w7, w8, w9, w10)
}

fn subframe3_data(eph: &Ephemeris) -> (u32, u32, u32, u32, u32, u32, u32, u32) {
    let omega0 = signed(eph.omega0 / PI, 2f64.powi(-31), 32);
    let i0 = signed(eph.i0 / PI, 2f64.powi(-31), 32);
    let omega = signed(eph.omega / PI, 2f64.powi(-31), 32);
    let idot = signed(eph.idot / PI, 2f64.powi(-43), 14);

    let w3 = signed(eph.cic, 2f64.powi(-29), 16) << 8 | ((omega0 >> 24) & 0xFF);
    let w4 = omega0 & 0xFF_FFFF;
    let w5 = signed(eph.cis, 2f64.powi(-29), 16) << 8 | ((i0 >> 24) & 0xFF);
    let w6 = i0 & 0xFF_FFFF;
    let w7 = signed(eph.crc, 2f64.powi(-5), 16) << 8 | ((omega >> 24) & 0xFF);
    let w8 = omega & 0xFF_FFFF;
    let w9 = signed(eph.omega_dot / PI, 2f64.powi(-43), 24);
    let w10 = (eph.iode as u32 & 0xFF) << 14 | (idot & 0x3FFF);
    (w3, w4, w5, w6, w7, w8, w9, w10)
}

fn subframe4_data(
    iono: &IonoParams,
    utc: &UtcParams,
    page: u8,
    sf_start_tow: f64,
    almanac: &Almanac,
    qzss_almanac: Option<&Ephemeris>,
) -> (u32, u32, u32, u32, u32, u32, u32, u32) {
    if let Some(eph) = qzss_almanac {
        if page == 8 {
            return qzss_almanac_words(eph, sf_start_tow);
        }
        if page == 56 || page == 61 {
            return iono_utc_words(iono, utc, 3, page as u32);
        }
        // QZSS uses Data ID 3 for subframes 4/5; keep the other pages empty.
        let header = (3u32 << 6) | (page as u32 & 0x3F);
        return (header << 16, 0, 0, 0, 0, 0, 0, 0);
    }
    if page == 18 {
        iono_utc_words(iono, utc, 1, 56)
    } else if (1..=24).contains(&page) {
        almanac_words(page, almanac.get(page), sf_start_tow)
    } else {
        let header = (1u32 << 6) | 63u32;
        (header << 16, 0, 0, 0, 0, 0, 0, 0)
    }
}

/// Pack the GPS/QZSS ionospheric + UTC page (GPS Data ID 1/SV 56, QZSS 3/56 or 3/61).
fn iono_utc_words(
    iono: &IonoParams,
    utc: &UtcParams,
    data_id: u32,
    sv_id: u32,
) -> (u32, u32, u32, u32, u32, u32, u32, u32) {
    let header = (data_id << 6) | (sv_id & 0x3F);
    let alpha0 = signed(iono.alpha[0], 2f64.powi(-30), 8);
    let alpha1 = signed(iono.alpha[1], 2f64.powi(-27), 8);
    let alpha2 = signed(iono.alpha[2], 2f64.powi(-24), 8);
    let alpha3 = signed(iono.alpha[3], 2f64.powi(-24), 8);
    let beta0 = signed(iono.beta[0], 2f64.powi(11), 8);
    let beta1 = signed(iono.beta[1], 2f64.powi(14), 8);
    let beta2 = signed(iono.beta[2], 2f64.powi(16), 8);
    let beta3 = signed(iono.beta[3], 2f64.powi(16), 8);

    let a0 = signed(utc.a0, 2f64.powi(-30), 32);
    let a1 = signed(utc.a1, 2f64.powi(-50), 24);
    let w3 = header << 16 | alpha0 << 8 | alpha1;
    let w4 = alpha2 << 16 | alpha3 << 8 | beta0;
    let w5 = beta1 << 16 | beta2 << 8 | beta3;
    let w6 = (a0 >> 8) & 0xFF_FFFF;
    let w7 = (a0 & 0xFF) << 16 | ((a1 >> 8) & 0xFFFF);
    let w8 = (a1 & 0xFF) << 16 | ((utc.tot / 4096) & 0xFF) << 8 | ((utc.wn_t as u32) & 0xFF);
    let w9 = ((utc.dt_ls as u8 as u32) & 0xFF) << 16
        | ((utc.dn as u8 as u32) & 0xFF) << 8
        | ((utc.dt_lsf as u8 as u32) & 0xFF);
    let w10 = ((utc.wn_lsf as u32) & 0xFF) << 14;
    (w3, w4, w5, w6, w7, w8, w9, w10)
}

fn subframe5_data(
    week: i32,
    page: u8,
    sf_start_tow: f64,
    almanac: &Almanac,
    qzss_almanac: Option<&Ephemeris>,
    iono: &IonoParams,
    utc: &UtcParams,
) -> (u32, u32, u32, u32, u32, u32, u32, u32) {
    if let Some(eph) = qzss_almanac {
        if page == 8 {
            return qzss_almanac_words(eph, sf_start_tow);
        }
        if page == 51 {
            return qzss_almanac_epoch_words(week, sf_start_tow);
        }
        if page == 56 || page == 61 {
            return iono_utc_words(iono, utc, 3, page as u32);
        }
        let header = (3u32 << 6) | (page as u32 & 0x3F);
        return (header << 16, 0, 0, 0, 0, 0, 0, 0);
    }
    if page == 25 {
        let header = (1u32 << 6) | 51u32;
        let wna = (week.rem_euclid(256)) as u32;
        let toa = ((sf_start_tow / 4096.0).round() as i64).rem_euclid(256) as u32;
        let w3 = header << 16 | (toa << 8) | wna;
        (w3, 0, 0, 0, 0, 0, 0, 0)
    } else if (1..=8).contains(&page) {
        let prn = 24 + page;
        almanac_words(prn, almanac.get(prn), sf_start_tow)
    } else {
        let header = (1u32 << 6) | (page as u32 & 0x3F);
        (header << 16, 0, 0, 0, 0, 0, 0, 0)
    }
}

/// Pack one 192-bit GPS almanac page (data ID = 1, SV ID = PRN).
fn almanac_words(
    prn: u8,
    eph: Option<&Ephemeris>,
    sf_start_tow: f64,
) -> (u32, u32, u32, u32, u32, u32, u32, u32) {
    let mut bits: Vec<u8> = Vec::with_capacity(192);
    let mut put = |value: u32, n: u32| {
        for i in (0..n).rev() {
            bits.push(((value >> i) & 1) as u8);
        }
    };
    put(1, 2); // data ID
    put(prn as u32, 6); // SV ID
    let toa = ((sf_start_tow / 4096.0).round() as i64).rem_euclid(256) as u32;
    if let Some(eph) = eph {
        put((eph.health as u32) & 0x3F, 6);
        put(((eph.e / 2f64.powi(-21)) as u32) & 0xFFFF, 16);
        put(toa, 8);
        // IS-GPS-200 Table 20-VIII: almanac stores delta-i = i0 - 0.30
        // semicircles, not the full inclination.  Packing i0 directly wraps
        // the signed 16-bit field and makes every almanac orbit unusable.
        put(signed(eph.i0 / PI - 0.30, 2f64.powi(-19), 16), 16);
        put(signed(eph.omega_dot / PI, 2f64.powi(-38), 16), 16);
        put(((eph.sqrt_a / 2f64.powi(-11)) as u32) & 0xFF_FFFF, 24);
        put(signed(eph.omega0 / PI, 2f64.powi(-23), 24), 24);
        put(signed(eph.omega / PI, 2f64.powi(-23), 24), 24);
        put(signed(eph.m0 / PI, 2f64.powi(-23), 24), 24);
        put(signed(eph.af0, 2f64.powi(-20), 11), 11);
        put(signed(eph.af1, 2f64.powi(-38), 11), 11);
    } else {
        put(0x3F, 6); // unhealthy / no data
        put(0, 16);
        put(toa, 8);
        put(0, 16);
        put(0, 16);
        put(0, 24);
        put(0, 24);
        put(0, 24);
        put(0, 24);
        put(0, 11);
        put(0, 11);
    }
    while bits.len() < 192 {
        bits.push(0);
    }
    let word = |i: usize| -> u32 {
        bits[i * 24..i * 24 + 24]
            .iter()
            .fold(0u32, |acc, &b| (acc << 1) | b as u32)
    };
    (
        word(0),
        word(1),
        word(2),
        word(3),
        word(4),
        word(5),
        word(6),
        word(7),
    )
}

/// Pack one 192-bit QZSS almanac page (data ID = 3, SV ID 1..10).
///
/// QZSS uses the GPS page layout but a separate Data ID.  QZO satellites
/// encode `e - 0.06` and `i0 - 0.25`; GEO satellites use zero references.
fn qzss_almanac_words(
    eph: &Ephemeris,
    sf_start_tow: f64,
) -> (u32, u32, u32, u32, u32, u32, u32, u32) {
    let mut bits: Vec<u8> = Vec::with_capacity(192);
    let mut put = |value: u32, n: u32| {
        for i in (0..n).rev() {
            bits.push(((value >> i) & 1) as u8);
        }
    };
    put(3, 2); // data ID = 3 (QZSS)
    put((eph.prn as u32) & 0x3F, 6); // SV ID 1..10
    let geo = (199..=201).contains(&eph.prn);
    let e_ref = if geo { 0.0 } else { 0.06 };
    let i_ref = if geo { 0.0 } else { 0.25 };
    let toa = ((sf_start_tow / 4096.0).round() as i64).rem_euclid(256) as u32;
    // QZSS almanac page order differs from GPS:
    // toa, e, di, OmegaDot, SV health (8 bits), A, Omega0, omega, M0, af0, af1.
    put(toa, 8);
    put(signed(eph.e - e_ref, 2f64.powi(-21), 16), 16);
    put(signed(eph.i0 / PI - i_ref, 2f64.powi(-19), 16), 16);
    put(signed(eph.omega_dot / PI, 2f64.powi(-38), 16), 16);
    put(0, 8); // SV health: L1 C/A healthy
    put(((eph.sqrt_a / 2f64.powi(-11)) as u32) & 0xFF_FFFF, 24);
    put(signed(eph.omega0 / PI, 2f64.powi(-23), 24), 24);
    put(signed(eph.omega / PI, 2f64.powi(-23), 24), 24);
    put(signed(eph.m0 / PI, 2f64.powi(-23), 24), 24);
    put(signed(eph.af0, 2f64.powi(-20), 11), 11);
    put(signed(eph.af1, 2f64.powi(-38), 11), 11);
    while bits.len() < 192 {
        bits.push(0);
    }
    let word = |i: usize| -> u32 {
        bits[i * 24..i * 24 + 24]
            .iter()
            .fold(0u32, |acc, &b| (acc << 1) | b as u32)
    };
    (
        word(0),
        word(1),
        word(2),
        word(3),
        word(4),
        word(5),
        word(6),
        word(7),
    )
}

/// Pack the QZSS almanac epoch/health page (Data ID 3, SV ID 51).
fn qzss_almanac_epoch_words(
    week: i32,
    sf_start_tow: f64,
) -> (u32, u32, u32, u32, u32, u32, u32, u32) {
    let mut bits: Vec<u8> = Vec::with_capacity(192);
    let mut put = |value: u32, n: u32| {
        for i in (0..n).rev() {
            bits.push(((value >> i) & 1) as u8);
        }
    };
    put(3, 2); // data ID
    put(51, 6); // SV ID = 51
    let toa = ((sf_start_tow / 4096.0).round() as i64).rem_euclid(256) as u32;
    put(toa, 8);
    put(week.rem_euclid(256) as u32, 8); // WNa
    for _ in 0..10 {
        put(0, 6); // PRN 193..202 health: healthy
    }
    while bits.len() < 192 {
        bits.push(0);
    }
    let word = |i: usize| -> u32 {
        bits[i * 24..i * 24 + 24]
            .iter()
            .fold(0u32, |acc, &b| (acc << 1) | b as u32)
    };
    (
        word(0),
        word(1),
        word(2),
        word(3),
        word(4),
        word(5),
        word(6),
        word(7),
    )
}

/// Two's-complement field packing with a power-of-two LSB.
fn signed(value: f64, lsb: f64, bits: u32) -> u32 {
    // Truncate toward zero like the reference C implementation (a C cast),
    // so the broadcast words match gps-sdr-sim bit-for-bit.
    let raw = (value / lsb) as i64;
    let mask = if bits >= 32 {
        u32::MAX
    } else {
        (1u32 << bits) - 1
    };
    (raw as i32 as u32) & mask
}

/// Encode a 24-bit data word with the GPS parity algorithm.
///
/// Returns `(30-bit word, D29, D30)`.  `prev29`/`prev30` are the last two bits
/// of the previous transmitted word (zero at the start of a subframe).
pub fn encode_word(data24: u32, prev29: u8, prev30: u8) -> (u32, u8, u8) {
    let data = data24 & 0xFF_FFFF;
    let d: [u8; 24] = std::array::from_fn(|i| ((data >> (23 - i)) & 1) as u8);
    let xor_set = |indices: &[usize]| indices.iter().fold(0u8, |acc, &i| acc ^ d[i - 1]);

    // The parity equations are evaluated on the un-inverted data bits; the
    // transmitted data is inverted afterwards when the previous D30 is set.
    // This matches the reference implementation used by gps-sdr-sim.
    let transmitted_data = if prev30 != 0 { data ^ 0xFF_FFFF } else { data };
    let p25 = prev29 ^ xor_set(&[1, 2, 3, 5, 6, 10, 11, 12, 13, 14, 17, 18, 20, 23]);
    let p26 = prev30 ^ xor_set(&[2, 3, 4, 6, 7, 11, 12, 13, 14, 15, 18, 19, 21, 24]);
    let p27 = prev29 ^ xor_set(&[1, 3, 4, 5, 7, 8, 12, 13, 14, 15, 16, 19, 20, 22]);
    let p28 = prev30 ^ xor_set(&[2, 4, 5, 6, 8, 9, 13, 14, 15, 16, 17, 20, 21, 23]);
    let p29 = prev30 ^ xor_set(&[1, 3, 5, 6, 7, 9, 10, 14, 15, 16, 17, 18, 21, 22, 24]);
    let p30 = prev29 ^ xor_set(&[3, 5, 6, 8, 9, 10, 11, 13, 15, 19, 22, 23, 24]);

    let word = (transmitted_data << 6)
        | ((p25 as u32) << 5)
        | ((p26 as u32) << 4)
        | ((p27 as u32) << 3)
        | ((p28 as u32) << 2)
        | ((p29 as u32) << 1)
        | (p30 as u32);
    (word, p29, p30)
}

/// Encode a word whose payload is 22 info bits, choosing the two
/// non-information bits so that D29 = D30 = 0 (IS-GPS-200 §20.3.3.1).
fn encode_zero_parity(info22: u32, prev29: u8, prev30: u8) -> u32 {
    for combo in 0..4u32 {
        let data24 = ((info22 & 0x3F_FFFF) << 2) | combo;
        let (word, d29, d30) = encode_word(data24, prev29, prev30);
        if d29 == 0 && d30 == 0 {
            return word;
        }
    }
    // Unreachable for well-formed input; fall back to the last candidate.
    let data24 = ((info22 & 0x3F_FFFF) << 2) | 3;
    encode_word(data24, prev29, prev30).0
}

/// Verify the parity of one word and recover its 24 source data bits.
pub fn decode_word(word: u32, prev29: u8, prev30: u8) -> Option<u32> {
    let transmitted = (word >> 6) & 0xFF_FFFF;
    let data = if prev30 != 0 {
        transmitted ^ 0xFF_FFFF
    } else {
        transmitted
    };
    let (reencoded, _, _) = encode_word(data, prev29, prev30);
    if reencoded == word {
        Some(data)
    } else {
        None
    }
}

fn extract_word(bits: &[u8; BITS_PER_SUBFRAME], index: usize) -> u32 {
    let mut word = 0u32;
    for b in 0..BITS_PER_WORD {
        word = (word << 1) | bits[index * BITS_PER_WORD + b] as u32;
    }
    word
}

/// Decode all ten words of a subframe, checking parity and inversion.
pub fn decode_subframe(
    bits: &[u8; BITS_PER_SUBFRAME],
) -> Result<[u32; WORDS_PER_SUBFRAME], String> {
    let mut out = [0u32; WORDS_PER_SUBFRAME];
    let mut prev29 = 0u8;
    let mut prev30 = 0u8;
    for (i, slot) in out.iter_mut().enumerate() {
        let word = extract_word(bits, i);
        let data = decode_word(word, prev29, prev30)
            .ok_or_else(|| format!("parity failure in word {}", i + 1))?;
        *slot = data;
        prev29 = ((word >> 1) & 1) as u8;
        prev30 = (word & 1) as u8;
    }
    Ok(out)
}

/// Per-satellite LNAV bit generator with a one-subframe cache.
#[derive(Clone, Debug)]
pub struct NavMessage {
    eph: Ephemeris,
    utc: UtcParams,
    iono: IonoParams,
    week: i32,
    almanac: Almanac,
    /// When set, subframes 4/5 carry the QZSS almanac page (Data ID 3).
    qzss_almanac: Option<Ephemeris>,
    cache: Option<Cache>,
}

#[derive(Clone, Debug)]
struct Cache {
    week: i32,
    frame_start_ms: i64,
    bits: Vec<u8>,
    next_prev: (u8, u8),
}

impl NavMessage {
    pub fn new(eph: Ephemeris, utc: UtcParams, iono: IonoParams, week: i32) -> Self {
        Self::new_with_almanac(eph, utc, iono, week, Almanac::default())
    }

    pub fn new_with_almanac(
        eph: Ephemeris,
        utc: UtcParams,
        iono: IonoParams,
        week: i32,
        almanac: Almanac,
    ) -> Self {
        Self {
            eph,
            utc,
            iono,
            week,
            almanac,
            qzss_almanac: None,
            cache: None,
        }
    }

    /// Build a QZSS L1 C/A message stream.  The same ephemeris is used for
    /// subframes 1-3 and for the QZSS almanac page (Data ID 3) in 4/5.
    pub fn new_qzss(
        eph: Ephemeris,
        utc: UtcParams,
        iono: IonoParams,
        week: i32,
        almanac: Almanac,
    ) -> Self {
        let qzss = eph.clone();
        Self {
            eph,
            utc,
            iono,
            week,
            almanac,
            qzss_almanac: Some(qzss),
            cache: None,
        }
    }

    /// Data bit (0/1) at absolute GPS transmission time `t_abs`.
    ///
    /// Time is quantised to milliseconds; one bit lasts 20 ms.  A complete
    /// 30 s frame is built at once so the GPS parity chain can continue across
    /// subframe (and frame) boundaries.
    pub fn bit_at(&mut self, t_abs: f64) -> u8 {
        const FRAME_BITS: usize = 5 * BITS_PER_SUBFRAME;
        let week = (t_abs / 604_800.0).floor() as i32;
        let sow = t_abs - week as f64 * 604_800.0;
        let sow_ms = (sow * 1000.0).round() as i64;
        let frame_start_ms = sow_ms.div_euclid(30_000) * 30_000;
        let bit_index = ((sow_ms - frame_start_ms) / 20) as usize;

        let rebuild = match &self.cache {
            Some(c) => c.week != week || c.frame_start_ms != frame_start_ms,
            None => true,
        };
        if rebuild {
            let prev = self
                .cache
                .as_ref()
                .filter(|c| c.week == week && c.frame_start_ms + 30_000 == frame_start_ms)
                .map(|c| c.next_prev)
                .unwrap_or((0, 0));
            let mut prev29 = prev.0;
            let mut prev30 = prev.1;
            let mut bits = Vec::with_capacity(FRAME_BITS);
            let frame_start_tow = frame_start_ms as f64 / 1000.0;
            // Offset the page sequence by PRN so different satellites deliver
            // different almanac pages in the same frame; a receiver can then
            // collect the whole almanac in a few frames instead of 12.5 min.
            let frame_index = frame_start_ms.div_euclid(30_000);
            let seq = ((frame_index + self.eph.prn as i64).rem_euclid(25) + 1) as u8;
            for k in 0..5u8 {
                let subframe = k + 1;
                let page = if self.qzss_almanac.is_some() {
                    // Cycle QZSS Data ID 3 pages: almanac (8), UTC (56) and
                    // ionosphere (61) all appear within four 30 s frames.
                    let q = frame_index.rem_euclid(4);
                    match subframe {
                        4 => [8u8, 56, 61, 8][q as usize],
                        5 => [51u8, 8, 51, 56][q as usize],
                        _ => 1,
                    }
                } else {
                    match subframe {
                        4 | 5 => seq,
                        _ => 1,
                    }
                };
                let (sf, next) = build_subframe_prev_alm(
                    &self.eph,
                    &self.utc,
                    &self.iono,
                    week,
                    subframe,
                    page,
                    frame_start_tow + 6.0 * k as f64,
                    prev29,
                    prev30,
                    &self.almanac,
                    self.qzss_almanac.as_ref(),
                );
                bits.extend_from_slice(&sf);
                prev29 = next.0;
                prev30 = next.1;
            }
            self.cache = Some(Cache {
                week,
                frame_start_ms,
                bits,
                next_prev: (prev29, prev30),
            });
        }
        self.cache.as_ref().unwrap().bits[bit_index.min(FRAME_BITS - 1)]
    }

    /// Week number used for the `WN` field when no time is supplied.
    pub fn week(&self) -> i32 {
        self.week
    }

    pub fn ephemeris(&self) -> &Ephemeris {
        &self.eph
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rinex::{RinexNav, SAMPLE_RINEX};

    fn sample_eph() -> Ephemeris {
        RinexNav::parse_str(SAMPLE_RINEX)
            .unwrap()
            .ephemerides
            .remove(0)
    }

    fn utc() -> UtcParams {
        UtcParams::from_header(
            Some(0.279396772385e-8),
            Some(0.0),
            Some(147_456),
            Some(2191),
            18,
        )
    }

    fn iono() -> IonoParams {
        IonoParams {
            alpha: [0.1211e-7, -0.7451e-8, -0.5960e-7, 0.1192e-6],
            beta: [0.1167e6, -0.2458e6, -0.6554e5, 0.1114e7],
        }
    }

    fn sf(subframe: u8, page: u8, start_tow: f64) -> [u8; BITS_PER_SUBFRAME] {
        build_subframe(
            &sample_eph(),
            &utc(),
            &iono(),
            2190,
            subframe,
            page,
            start_tow,
        )
    }

    /// Extract a field from a 24-bit data payload (D1 = bit 23).
    fn bits_of(word24: u32, start: usize, len: usize) -> u32 {
        (word24 >> (24 - start - len)) & ((1u32 << len) - 1)
    }

    #[test]
    fn gps_almanac_inclination_uses_delta_i_reference() {
        let eph = sample_eph();
        let (_, w1, w2, ..) = almanac_words(eph.prn, Some(&eph), 0.0);
        // delta-i occupies bits 38..54 of the 192-bit page: 10 bits in word 1
        // and the top 6 bits of word 2.
        let raw = (bits_of(w1, 14, 10) << 6) | bits_of(w2, 0, 6);
        let delta_i = sx(raw, 16) as f64 * 2f64.powi(-19);
        let expected = eph.i0 / PI - 0.30;
        assert!(
            (delta_i - expected).abs() < 2f64.powi(-19),
            "almanac delta-i {delta_i} != {expected} semicircles"
        );
        // Reconstructed inclination must stay near the physical value instead
        // of wrapping the 16-bit field.
        assert!((0.30 + delta_i - eph.i0 / PI).abs() < 2f64.powi(-18));
    }

    #[test]
    fn tlm_and_how_fields() {
        let bits = sf(1, 1, 0.0);
        let words = decode_subframe(&bits).unwrap();
        // TLM preamble.
        assert_eq!(bits_of(words[0], 0, 8), TLM_PREAMBLE);
        // HOW: next subframe starts at 6 s -> TOWC 1, ID 1.
        assert_eq!(bits_of(words[1], 0, 17), 1);
        assert_eq!(bits_of(words[1], 17, 1), 0); // alert
        assert_eq!(bits_of(words[1], 18, 1), 0); // A-S
        assert_eq!(bits_of(words[1], 19, 3), 1); // subframe ID
                                                 // Words 2 and 10 end in D29 = D30 = 0.
        for i in [1usize, 9] {
            let w = extract_word(&bits, i);
            assert_eq!(w & 0x3, 0, "word {} last two bits", i + 1);
        }
        // All parity checks already passed inside decode_subframe.

        let bits2 = sf(2, 1, 6.0);
        let words2 = decode_subframe(&bits2).unwrap();
        assert_eq!(bits_of(words2[1], 0, 17), 2);
        assert_eq!(bits_of(words2[1], 19, 3), 2);
        assert_eq!(extract_word(&bits2, 9) & 0x3, 0);
    }

    #[test]
    fn subframe1_matches_ephemeris_scaling() {
        let eph = sample_eph();
        let bits = sf(1, 1, 0.0);
        let w = decode_subframe(&bits).unwrap();
        assert_eq!(bits_of(w[2], 0, 10), 2190 % 1024); // week, modulo 1024
        assert_eq!(bits_of(w[2], 10, 2), eph.codes_l2 as u32);
        assert_eq!(bits_of(w[2], 12, 4), 0); // URA index for 2 m
        assert_eq!(bits_of(w[2], 16, 6), 0); // health
        let iodc = ((bits_of(w[2], 22, 2) << 8) | bits_of(w[7], 0, 8)) as u16;
        assert_eq!(iodc, eph.iodc);
        let toc = bits_of(w[7], 8, 16) as f64 * 16.0;
        assert!((toc - 518_400.0).abs() < 16.0);
        let af0 = sx(bits_of(w[9], 0, 22), 22) as f64 * 2f64.powi(-31);
        assert!((af0 - eph.af0).abs() < 2f64.powi(-31));
        let af1 = sx(bits_of(w[8], 8, 16), 16) as f64 * 2f64.powi(-43);
        assert!((af1 - eph.af1).abs() < 2f64.powi(-43));
        let tgd = sx(bits_of(w[6], 0, 8), 8) as f64 * 2f64.powi(-31);
        assert!((tgd - eph.tgd).abs() < 2f64.powi(-31));
    }

    #[test]
    fn subframe2_and_3_match_ephemeris() {
        let eph = sample_eph();
        let w2 = decode_subframe(&sf(2, 1, 6.0)).unwrap();
        assert_eq!(bits_of(w2[2], 0, 8), eph.iode as u32);
        let crs = sx(bits_of(w2[2], 8, 16), 16) as f64 * 2f64.powi(-5);
        assert!((crs - eph.crs).abs() < 2f64.powi(-5));
        let m0_raw = (bits_of(w2[3], 16, 8) << 24) | bits_of(w2[4], 0, 24);
        let m0 = sx(m0_raw, 32) as f64 * 2f64.powi(-31) * PI;
        assert!((m0 - eph.m0).abs() < 2f64.powi(-31) * PI);
        let sqrt_a_raw = (bits_of(w2[7], 16, 8) << 24) | bits_of(w2[8], 0, 24);
        let sqrt_a = sqrt_a_raw as f64 * 2f64.powi(-19);
        assert!((sqrt_a - eph.sqrt_a).abs() < 2f64.powi(-19));
        let toe = bits_of(w2[9], 0, 16) as f64 * 16.0;
        assert!((toe - 518_400.0).abs() < 16.0);
        // AODO is the low 5 bits of word 10 and must be "unused" (31), not 30.
        assert_eq!(bits_of(w2[9], 19, 5), 31);

        let w3 = decode_subframe(&sf(3, 1, 12.0)).unwrap();
        let omega0_raw = (bits_of(w3[2], 16, 8) << 24) | bits_of(w3[3], 0, 24);
        let omega0 = sx(omega0_raw, 32) as f64 * 2f64.powi(-31) * PI;
        assert!((omega0 - eph.omega0).abs() < 2f64.powi(-31) * PI);
        let i0_raw = (bits_of(w3[4], 16, 8) << 24) | bits_of(w3[5], 0, 24);
        let i0 = sx(i0_raw, 32) as f64 * 2f64.powi(-31) * PI;
        assert!((i0 - eph.i0).abs() < 2f64.powi(-31) * PI);
        let omega_dot = sx(bits_of(w3[8], 0, 24), 24) as f64 * 2f64.powi(-43) * PI;
        assert!((omega_dot - eph.omega_dot).abs() < 2f64.powi(-43) * PI);
    }

    #[test]
    fn page18_round_trips_default_daytime_iono() {
        let params = IonoParams::default_daytime();
        let bits = build_subframe(&sample_eph(), &utc(), &params, 2190, 4, 18, 18.0);
        let w = decode_subframe(&bits).unwrap();
        let a = |word: u32, start: usize| sx(bits_of(word, start, 8), 8) as f64;
        let alpha = [
            a(w[2], 8) * 2f64.powi(-30),
            a(w[2], 16) * 2f64.powi(-27),
            a(w[3], 0) * 2f64.powi(-24),
            a(w[3], 8) * 2f64.powi(-24),
        ];
        let beta = [
            a(w[3], 16) * 2f64.powi(11),
            a(w[4], 0) * 2f64.powi(14),
            a(w[4], 8) * 2f64.powi(16),
            a(w[4], 16) * 2f64.powi(16),
        ];
        for (got, want) in alpha.iter().zip(params.alpha.iter()) {
            assert!(
                (got - want).abs() <= 2f64.powi(-24),
                "alpha {got} != {want}"
            );
        }
        for (got, want) in beta.iter().zip(params.beta.iter()) {
            assert!((got - want).abs() <= 2f64.powi(16), "beta {got} != {want}");
        }
    }

    #[test]
    fn page18_carries_utc_and_iono() {
        let bits = sf(4, 18, 18.0);
        let w = decode_subframe(&bits).unwrap();
        assert_eq!(bits_of(w[2], 0, 2), 1); // data ID
        assert_eq!(bits_of(w[2], 2, 6), 56); // page/SV ID
        let alpha0 = sx(bits_of(w[2], 8, 8), 8) as f64 * 2f64.powi(-30);
        assert!((alpha0 - 0.1211e-7).abs() < 2f64.powi(-30));
        let dt_ls = bits_of(w[8], 0, 8) as u8;
        assert_eq!(dt_ls, 18);
        let tot = bits_of(w[7], 8, 8) * 4096;
        assert_eq!(tot, 147_456);
    }

    #[test]
    fn qzss_page56_and_61_carry_utc_and_iono() {
        let eph = sample_eph();
        let almanac = Almanac::default();
        for page in [56u8, 61u8] {
            let w = subframe4_data(&iono(), &utc(), page, 18.0, &almanac, Some(&eph));
            assert_eq!(bits_of(w.0, 0, 2), 3); // Data ID 3
            assert_eq!(bits_of(w.0, 2, 6), page as u32); // SV ID 56/61
            let alpha0 = sx(bits_of(w.0, 8, 8), 8) as f64 * 2f64.powi(-30);
            assert!((alpha0 - 0.1211e-7).abs() < 2f64.powi(-30));
            let tot = bits_of(w.5, 8, 8) * 4096;
            assert_eq!(tot, 147_456);
            let dt_ls = bits_of(w.6, 0, 8) as u8;
            assert_eq!(dt_ls, 18);

            let w5 = subframe5_data(2190, page, 18.0, &almanac, Some(&eph), &iono(), &utc());
            assert_eq!(bits_of(w5.0, 0, 2), 3);
            assert_eq!(bits_of(w5.0, 2, 6), page as u32);
        }
    }

    #[test]
    fn qzss_page_cycle_broadcasts_utc_and_iono() {
        let mut nav = NavMessage::new_qzss(sample_eph(), utc(), iono(), 2190, Almanac::default());
        // A frame boundary: 518400 is divisible by 30 s.
        let base = 2190.0 * 604_800.0 + 518_400.0;
        let mut seen = std::collections::HashSet::new();
        for frame in 0..4 {
            for subframe in [3usize, 4] {
                let t0 = base + frame as f64 * 30.0 + subframe as f64 * 6.0;
                let mut bits = [0u8; BITS_PER_SUBFRAME];
                for (i, bit) in bits.iter_mut().enumerate() {
                    *bit = nav.bit_at(t0 + i as f64 * 0.02);
                }
                let w = decode_subframe(&bits).unwrap();
                seen.insert((bits_of(w[2], 0, 2), bits_of(w[2], 2, 6)));
            }
        }
        assert!(seen.contains(&(3, 56)), "UTC page missing: {seen:?}");
        assert!(seen.contains(&(3, 61)), "iono page missing: {seen:?}");
    }

    #[test]
    fn parity_roundtrip_random_data() {
        let mut state = 0x1234_5678u32;
        for _ in 0..200 {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let data = state & 0xFF_FFFF;
            let prev29 = ((state >> 25) & 1) as u8;
            let prev30 = ((state >> 26) & 1) as u8;
            let (word, _, _) = encode_word(data, prev29, prev30);
            assert_eq!(decode_word(word, prev29, prev30), Some(data));
            // Flip one bit -> parity must fail (single-bit detection).
            let flipped = word ^ (1 << 10);
            assert_eq!(decode_word(flipped, prev29, prev30), None);
        }
    }

    #[test]
    fn bit_at_advances_by_twenty_ms() {
        let eph = sample_eph();
        let mut nav = NavMessage::new(eph.clone(), utc(), iono(), 2190);
        // TOW 518250 is a frame-1 / subframe-1 boundary (518250 = 25*30*691).
        let t0 = 2190.0 * 604_800.0 + 518_250.0;
        let (bits, prev) = build_subframe_prev(&eph, &utc(), &iono(), 2190, 1, 1, 518_250.0, 0, 0);
        assert_eq!(nav.bit_at(t0), bits[0]);
        assert_eq!(nav.bit_at(t0 + 0.019), bits[0]);
        assert_eq!(nav.bit_at(t0 + 0.020), bits[1]);

        // Subframe 2 starts six seconds later; its parity chain starts from the
        // last two bits of subframe 1.
        let (bits2, _) =
            build_subframe_prev(&eph, &utc(), &iono(), 2190, 2, 1, 518_256.0, prev.0, prev.1);
        assert_eq!(nav.bit_at(t0 + 6.0), bits2[0]);
    }

    #[test]
    fn empty_pages_are_legal() {
        for (sf_no, page) in [(4u8, 1u8), (4, 12), (4, 25), (5, 1), (5, 12), (5, 25)] {
            let bits = sf(sf_no, page, 18.0 + sf_no as f64 * 6.0);
            let words = decode_subframe(&bits).unwrap();
            assert_eq!(extract_word(&bits, 1) & 0x3, 0);
            assert_eq!(extract_word(&bits, 9) & 0x3, 0);
            // Subframe ID in HOW.
            assert_eq!(bits_of(words[1], 19, 3), sf_no as u32);
        }
    }

    /// Sign-extend a field of `bits` bits held in the low bits of `v`.
    fn sx(v: u32, bits: u32) -> i64 {
        let shift = 64 - bits;
        ((v as u64) << shift) as i64 >> shift
    }
}
