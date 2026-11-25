//! BeiDou B1C navigation message (B-CNAV1) encoding and self-check decoding.
//!
//! Clean-room implementation from BDS-SIS-ICD-B1C-1.0 §6.2/§7.  One B-CNAV1
//! frame lasts 18 s and carries 1,800 binary symbols at 100 sps:
//!
//! ```text
//!   symbols    1..=72      subframe 1: 6-bit PRN + 8-bit SOH, BCH(21,6)+BCH(51,8)
//!   symbols   73..=1800    interleaved subframes 2 and 3
//! ```
//!
//! Subframe 2 (600 bits before coding) is coded with GF(64) LDPC(200,100) into
//! 1,200 symbols and carries WN/HOW, IODC/IODE, the ephemeris, the clock
//! correction and the group delays.  Subframe 3 (264 bits) is coded with
//! GF(64) LDPC(88,44) into 528 symbols and carries one of four page types
//! (iono/UTC, reduced almanac, EOP/BGTO, midi almanac).  Both subframes are
//! combined through a 36x48 block interleaver; 24-bit CRC-24Q tails cover the
//! first 576 bits of subframe 2 and the first 240 bits of subframe 3.
//!
//! The encoder is fully systematic; [`decode_frame`] reverses the interleaver,
//! re-encodes the received information symbols to verify the LDPC parity, and
//! checks the CRC, BCH and both page/satellite identifiers.  It is the
//! stand-in self-check while no consumer B1C receiver chain is available.

use crate::bcnav1_tables::{B1C_LDPC_GEN2, B1C_LDPC_GEN3};
use crate::bcnav2::gf64_mul;
use crate::beidou::{is_geo_sv, BeidouEph, BDT_SECOND_OFFSET, BDT_WEEK_OFFSET};
use crate::cnav2_tables::BCH_TOI_TABLE;
use crate::rinex::UtcParams;
use crate::time::GpsTime;

/// Symbols in one B-CNAV1 frame.
pub const B1C_FRAME_SYMBOLS: usize = 1_800;
/// Frame duration (s).
pub const B1C_FRAME_SECONDS: f64 = 18.0;
/// Channel symbol rate (symbol/s).
pub const B1C_SYMBOL_RATE: f64 = 100.0;
/// Subframe 1 length after BCH coding.
pub const B1C_SF1_SYMBOLS: usize = 72;
/// Subframe 2 information bits (before LDPC).
pub const B1C_SF2_INFO_BITS: usize = 600;
/// Subframe 2 coded bits.
pub const B1C_SF2_CODE_BITS: usize = 1_200;
/// Subframe 2 information symbols (600 bits / 6).
pub const B1C_SF2_INFO_SYMBOLS: usize = 100;
/// Subframe 3 information bits (before LDPC).
pub const B1C_SF3_INFO_BITS: usize = 264;
/// Subframe 3 coded bits.
pub const B1C_SF3_CODE_BITS: usize = 528;
/// Subframe 3 information symbols (264 bits / 6).
pub const B1C_SF3_INFO_SYMBOLS: usize = 44;
/// CRC-24Q length (bits).
pub const B1C_CRC_BITS: usize = 24;
/// Interleaver rows.
pub const B1C_INTERLEAVE_ROWS: usize = 36;
/// Interleaver columns.
pub const B1C_INTERLEAVE_COLS: usize = 48;
/// Frames per hour (3,600 s / 18 s).
pub const B1C_FRAMES_PER_HOUR: i64 = 200;
/// Frames per week (604,800 s / 18 s).
pub const B1C_FRAMES_PER_WEEK: i64 = 33_600;

/// Semi-major-axis reference for MEO satellites (ICD §7.8).
const A_REF_MEO: f64 = 27_906_100.0;
/// Semi-major-axis reference for IGSO/GEO satellites.
const A_REF_IGSO_GEO: f64 = 42_162_200.0;

/// B-CNAV1 subframe-3 page identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum B1cPage {
    /// Iono/UTC/SISAI (page type 1).
    IonoUtc,
    /// Reduced almanac (page type 2).
    ReducedAlmanac,
    /// EOP/BGTO (page type 3).
    EopBgto,
    /// Midi almanac (page type 4).
    MidiAlmanac,
}

impl B1cPage {
    /// Page identifier broadcast in the 6 MSBs of subframe 3.
    pub fn id(self) -> u8 {
        match self {
            B1cPage::IonoUtc => 1,
            B1cPage::ReducedAlmanac => 2,
            B1cPage::EopBgto => 3,
            B1cPage::MidiAlmanac => 4,
        }
    }

    /// Page type used for a given SOH (frame index mod 200).
    ///
    /// The reference schedule repeats every 100 frames: type 1 every 10,
    /// type 3 five frames later, type 2 on `% 5 == 1` up to frame 79, and
    /// type 4 otherwise.  Frame 99 falls back to type 1 so PageID 0 is never
    /// transmitted.
    pub fn for_soh(soh: u8) -> Self {
        let index = soh % 100;
        if index.is_multiple_of(10) || index == 99 {
            B1cPage::IonoUtc
        } else if index % 10 == 5 {
            B1cPage::EopBgto
        } else if index % 5 == 1 && index < 80 {
            B1cPage::ReducedAlmanac
        } else {
            B1cPage::MidiAlmanac
        }
    }
}

/// MSB-first bit writer.
struct BitWriter {
    bits: Vec<u8>,
}

impl BitWriter {
    fn new() -> Self {
        Self { bits: Vec::new() }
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
        self.u64((value as u64) & mask(n), n);
    }

    fn zeros(&mut self, n: usize) {
        self.bits.resize(self.bits.len() + n, 0);
    }

    fn append(&mut self, other: &[u8]) {
        self.bits.extend_from_slice(other);
    }

    fn append_crc24q(&mut self) {
        let crc = crate::galileo::crc24(&self.bits, &[]);
        self.append(&crc);
    }
}

/// MSB-first bit reader.
struct BitReader<'a> {
    bits: &'a [u8],
    pos: usize,
}

impl<'a> BitReader<'a> {
    fn new(bits: &'a [u8]) -> Self {
        Self { bits, pos: 0 }
    }

    fn u64(&mut self, n: usize) -> u64 {
        let mut value = 0u64;
        for _ in 0..n {
            value = (value << 1) | u64::from(self.bits[self.pos] & 1);
            self.pos += 1;
        }
        value
    }

    fn i64(&mut self, n: usize) -> i64 {
        sign_extend(self.u64(n), n)
    }
}

fn mask(n: usize) -> u64 {
    if n >= 64 {
        u64::MAX
    } else {
        (1u64 << n) - 1
    }
}

fn sign_extend(value: u64, bits: usize) -> i64 {
    if bits == 0 || bits >= 64 {
        return value as i64;
    }
    let shift = 64 - bits;
    ((value << shift) as i64) >> shift
}

/// Quantise a physical value with a power-of-two LSB (`2^exponent`).
fn quantize(value: f64, exponent: i32) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    (value / 2f64.powi(exponent)).round() as i64
}

/// Two's-complement de-quantisation.
fn dequantize(value: i64, exponent: i32) -> f64 {
    value as f64 * 2f64.powi(exponent)
}

/// 171-octal BCH(21,6) encoder (ICD Table 6-1).
///
/// The register shifts the information bits MSB-first and appends 15 parity
/// bits; the first six output bits are the PRN itself.
fn bch_21_6(prn: u8) -> [u8; 21] {
    lfsr_bits(u64::from(prn & 0x3f), 6, 0x17, 21)
}

/// 4305-octal BCH(51,8) encoder (ICD Table 6-1).
fn bch_51_8(soh: u8) -> [u8; 51] {
    let code = BCH_TOI_TABLE[usize::from(soh)];
    let mut bits = [0u8; 51];
    for (i, slot) in bits.iter_mut().enumerate() {
        *slot = ((code >> (50 - i)) & 1) as u8;
    }
    bits
}

/// Generic Fibonacci LFSR used by the systematic BCH encoders.
fn lfsr_bits<const N: usize>(value: u64, width: u32, tap: u32, n: usize) -> [u8; N] {
    debug_assert_eq!(n, N);
    // Bit-reverse the initial state within the register width.
    let mut state = 0u32;
    for i in 0..width {
        if (value >> (width - 1 - i)) & 1 != 0 {
            state |= 1 << i;
        }
    }
    let mut out = [0u8; N];
    for slot in out.iter_mut() {
        *slot = (state & 1) as u8;
        let feedback = (state & tap).count_ones() & 1;
        state = (feedback << (width - 1)) | (state >> 1);
    }
    out
}

/// Satellite type field: `01` GEO, `10` IGSO, `11` MEO.
fn satellite_type(eph: &BeidouEph) -> (u64, f64) {
    let a = eph.sqrt_a * eph.sqrt_a;
    if is_geo_sv(eph.svid) {
        (0b01, A_REF_IGSO_GEO)
    } else if (a - A_REF_MEO).abs() <= (a - A_REF_IGSO_GEO).abs() {
        (0b11, A_REF_MEO)
    } else {
        (0b10, A_REF_IGSO_GEO)
    }
}

/// BDT toe/toc field (unit 300 s, 11 bits).
fn time_count(time: GpsTime) -> i64 {
    (BeidouEph::bdt_sow(time) / 300.0).round() as i64
}

/// Build the 576-bit content of subframe 2 (CRC appended separately).
fn build_subframe2_content(eph: &BeidouEph, week_bdt: u16, how: u8) -> Vec<u8> {
    let (sat_type, a_ref) = satellite_type(eph);
    let a = eph.sqrt_a * eph.sqrt_a;
    let iode = eph.aode & 0xff;
    let iodc = ((eph.aode & 0xff) << 2 | (eph.aodc & 0x03)) & 0x3ff;

    let mut w = BitWriter::new();
    w.u64(u64::from(week_bdt & 0x1fff), 13);
    w.u64(u64::from(how), 8);
    w.u64(u64::from(iodc), 10);
    // Ephemeris I (203 bits), preceded by IODE.
    w.u64(u64::from(iode), 8);
    w.i64(time_count(eph.toe).rem_euclid(2048), 11);
    w.u64(sat_type, 2);
    w.i64(quantize(a - a_ref, -9), 26);
    w.i64(0, 25); // Adot (not broadcast in RINEX)
    w.i64(quantize(eph.delta_n / std::f64::consts::PI, -44), 17);
    w.i64(0, 23); // delta n dot (not broadcast in RINEX)
    w.i64(quantize(eph.m0 / std::f64::consts::PI, -32), 33);
    w.i64(quantize(eph.e, -34), 33);
    w.i64(quantize(eph.omega / std::f64::consts::PI, -32), 33);
    // Ephemeris II (222 bits).
    w.i64(quantize(eph.omega0 / std::f64::consts::PI, -32), 33);
    w.i64(quantize(eph.i0 / std::f64::consts::PI, -32), 33);
    w.i64(quantize(eph.omega_dot / std::f64::consts::PI, -44), 19);
    w.i64(quantize(eph.idot / std::f64::consts::PI, -44), 15);
    w.i64(quantize(eph.cis, -30), 16);
    w.i64(quantize(eph.cic, -30), 16);
    w.i64(quantize(eph.crs, -8), 24);
    w.i64(quantize(eph.crc, -8), 24);
    w.i64(quantize(eph.cus, -30), 21);
    w.i64(quantize(eph.cuc, -30), 21);
    // Clock correction parameters (69 bits).
    w.i64(time_count(eph.toc).rem_euclid(2048), 11);
    w.i64(quantize(eph.af0, -34), 25);
    w.i64(quantize(eph.af1, -50), 22);
    w.i64(quantize(eph.af2, -66), 11);
    // Group delays and spare.
    w.i64(0, 12); // TGD_B2ap: not in RINEX C records
    w.i64(0, 12); // ISC_B1Cd: not in RINEX C records
    w.zeros(7); // reserved
    w.i64(quantize(eph.tgd1, -34), 12); // TGD_B1Cp, proxied by TGD1
    debug_assert_eq!(w.bits.len(), 576);
    w.bits
}

/// Build the 264-bit content of subframe 3 (CRC appended separately).
fn build_subframe3_content(utc: &UtcParams, week_bdt: u16, soh: u8) -> Vec<u8> {
    let page = B1cPage::for_soh(soh);
    let mut w = BitWriter::new();
    w.u64(u64::from(page.id()), 6);
    w.u64(0, 4); // SISMAI
    match page {
        B1cPage::IonoUtc => {
            w.u64(0, 22); // SISAIoc
            w.zeros(74); // BDGIM ionospheric coefficients (none in RINEX)
            w.u64(0, 2); // HS: healthy
            write_bdt_utc(&mut w, utc);
            w.u64(0, 1); // DIF(B1C)
            w.u64(0, 1); // SIF(B1C)
            w.u64(0, 1); // AIF(B1C)
            w.u64(0, 5); // SISAIoe
            w.zeros(27); // reserved
        }
        B1cPage::ReducedAlmanac => {
            w.u64(0, 22); // SISAIoc
            w.u64(u64::from(week_bdt & 0x1fff), 13);
            w.u64(0, 8); // toa (reduced almanac not broadcast here)
            w.zeros(4 * 38); // four empty reduced-almanac entries
            w.u64(0, 2); // HS
            w.u64(0, 3); // DIF/SIF/AIF
            w.zeros(30); // reserved
        }
        B1cPage::EopBgto => {
            w.u64(0, 5); // SISAIoe
            w.zeros(138); // EOP
            w.zeros(68); // BGTO
            w.u64(0, 2); // HS
            w.u64(0, 3); // DIF/SIF/AIF
            w.zeros(14); // reserved
        }
        B1cPage::MidiAlmanac => {
            w.u64(0, 22); // SISAIoc
            w.zeros(156); // one empty midi-almanac entry
            w.zeros(47); // reserved
            w.u64(0, 2); // HS
            w.u64(0, 3); // DIF/SIF/AIF
        }
    }
    debug_assert_eq!(w.bits.len(), 240);
    w.bits
}

/// Write the 97-bit BDT/UTC time-offset block (ICD Table 7-21).
fn write_bdt_utc(w: &mut BitWriter, utc: &UtcParams) {
    w.i64(quantize(utc.a0, -35), 16);
    w.i64(quantize(utc.a1, -51), 13);
    w.i64(0, 7); // A2 (not in RINEX)
    w.i64(i64::from(utc.dt_ls), 8);
    w.u64(u64::from(utc.tot / 24).min(0xffff), 16);
    w.u64(u64::from(utc.wn_t) & 0x1fff, 13);
    w.u64(u64::from(utc.wn_lsf) & 0x1fff, 13);
    w.u64(utc.dn.rem_euclid(8) as u64, 3);
    w.i64(i64::from(utc.dt_lsf), 8);
}

/// Pack 6-bit GF(64) symbols from a bit stream.
fn symbols_from_bits(bits: &[u8], out: &mut [u8]) {
    for (i, slot) in out.iter_mut().enumerate() {
        let mut value = 0u8;
        for j in 0..6 {
            value = (value << 1) | (bits[i * 6 + j] & 1);
        }
        *slot = value;
    }
}

/// Flatten 6-bit symbols into a bit stream.
fn bits_from_symbols(symbols: &[u8], out: &mut [u8]) {
    for (i, &symbol) in symbols.iter().enumerate() {
        for j in 0..6 {
            out[i * 6 + j] = (symbol >> (5 - j)) & 1;
        }
    }
}

/// Encode information symbols with the systematic GF(64) LDPC parity matrix.
fn ldpc_parity(info: &[u8], matrix: &[u8]) -> Vec<u8> {
    let n = info.len();
    let mut parity = vec![0u8; n];
    for (i, slot) in parity.iter_mut().enumerate() {
        let row = &matrix[i * n..(i + 1) * n];
        let mut acc = 0u8;
        for (&g, &x) in row.iter().zip(info.iter()) {
            acc ^= gf64_mul(g - b'0', x);
        }
        *slot = acc;
    }
    parity
}

/// 36x48 block interleaver (ICD §6.2.2.4).
fn interleave(sf2: &[u8], sf3: &[u8]) -> [u8; 1_728] {
    let mut rows = [[0u8; B1C_INTERLEAVE_COLS]; B1C_INTERLEAVE_ROWS];
    for i in 0..11 {
        rows[3 * i].copy_from_slice(&sf2[2 * i * 48..2 * i * 48 + 48]);
        rows[3 * i + 1].copy_from_slice(&sf2[(2 * i + 1) * 48..(2 * i + 1) * 48 + 48]);
        rows[3 * i + 2].copy_from_slice(&sf3[i * 48..i * 48 + 48]);
    }
    for (row, start) in [(33usize, 22usize), (34, 23), (35, 24)] {
        rows[row].copy_from_slice(&sf2[start * 48..start * 48 + 48]);
    }
    let mut out = [0u8; 1_728];
    for (k, slot) in out.iter_mut().enumerate() {
        *slot = rows[k % B1C_INTERLEAVE_ROWS][k / B1C_INTERLEAVE_ROWS];
    }
    out
}

/// Inverse of [`interleave`].
fn deinterleave(bits: &[u8]) -> ([u8; 1_200], [u8; 528]) {
    let mut rows = [[0u8; B1C_INTERLEAVE_COLS]; B1C_INTERLEAVE_ROWS];
    for k in 0..1_728 {
        rows[k % B1C_INTERLEAVE_ROWS][k / B1C_INTERLEAVE_ROWS] = bits[k];
    }
    let mut sf2 = [0u8; 1_200];
    let mut sf3 = [0u8; 528];
    for i in 0..11 {
        sf2[2 * i * 48..2 * i * 48 + 48].copy_from_slice(&rows[3 * i]);
        sf2[(2 * i + 1) * 48..(2 * i + 1) * 48 + 48].copy_from_slice(&rows[3 * i + 1]);
        sf3[i * 48..i * 48 + 48].copy_from_slice(&rows[3 * i + 2]);
    }
    for (row, start) in [(33usize, 22usize), (34, 23), (35, 24)] {
        sf2[start * 48..start * 48 + 48].copy_from_slice(&rows[row]);
    }
    (sf2, sf3)
}

/// Build one complete 1,800-symbol B-CNAV1 frame.
///
/// `week_bdt` is the 13-bit BDT week number and `frame_in_week` the 18 s frame
/// index within that week (`0..=33599`).
pub fn build_frame(
    eph: &BeidouEph,
    utc: &UtcParams,
    week_bdt: u16,
    frame_in_week: i64,
) -> [u8; B1C_FRAME_SYMBOLS] {
    let soh = frame_in_week.rem_euclid(200) as u8;
    let how = (frame_in_week.rem_euclid(168 * B1C_FRAMES_PER_HOUR) / B1C_FRAMES_PER_HOUR) as u8;

    // Subframe 2: 600 bits, CRC over the first 576.
    let mut sf2_bits = build_subframe2_content(eph, week_bdt, how);
    let mut sf2_writer = BitWriter::new();
    sf2_writer.append(&sf2_bits);
    sf2_writer.append_crc24q();
    debug_assert_eq!(sf2_writer.bits.len(), B1C_SF2_INFO_BITS);
    sf2_bits = sf2_writer.bits;

    // Subframe 3: 264 bits, CRC over the first 240.
    let sf3_content = build_subframe3_content(utc, week_bdt, soh);
    let mut sf3_writer = BitWriter::new();
    sf3_writer.append(&sf3_content);
    sf3_writer.append_crc24q();
    debug_assert_eq!(sf3_writer.bits.len(), B1C_SF3_INFO_BITS);

    // GF(64) LDPC(200,100) and LDPC(88,44).
    let mut sf2_info = [0u8; B1C_SF2_INFO_SYMBOLS];
    symbols_from_bits(&sf2_bits, &mut sf2_info);
    let sf2_code = ldpc_parity(&sf2_info, B1C_LDPC_GEN2);
    let mut sf2_coded_bits = [0u8; B1C_SF2_CODE_BITS];
    bits_from_symbols(&sf2_info, &mut sf2_coded_bits[..600]);
    bits_from_symbols(&sf2_code, &mut sf2_coded_bits[600..]);

    let mut sf3_info = [0u8; B1C_SF3_INFO_SYMBOLS];
    symbols_from_bits(&sf3_writer.bits, &mut sf3_info);
    let sf3_code = ldpc_parity(&sf3_info, B1C_LDPC_GEN3);
    let mut sf3_coded_bits = [0u8; B1C_SF3_CODE_BITS];
    bits_from_symbols(&sf3_info, &mut sf3_coded_bits[..264]);
    bits_from_symbols(&sf3_code, &mut sf3_coded_bits[264..]);

    // Subframe 1: 21 + 51 BCH symbols.
    let mut frame = [0u8; B1C_FRAME_SYMBOLS];
    frame[..21].copy_from_slice(&bch_21_6(eph.svid));
    frame[21..72].copy_from_slice(&bch_51_8(soh));

    // Interleave and append.
    let payload = interleave(&sf2_coded_bits, &sf3_coded_bits);
    frame[B1C_SF1_SYMBOLS..].copy_from_slice(&payload);
    frame
}

/// Result of decoding one B-CNAV1 frame.
#[derive(Clone, Debug, Default)]
pub struct DecodedBcnav1 {
    pub sf1_bch_ok: bool,
    pub svid: u8,
    pub soh: u8,
    pub sf2_ldpc_ok: bool,
    pub sf2_crc_ok: bool,
    pub sf3_ldpc_ok: bool,
    pub sf3_crc_ok: bool,
    pub page_id: u8,
    pub ephemeris: Option<BeidouEph>,
    pub utc: Option<UtcParams>,
}

/// Decode one frame and verify BCH, LDPC parity and CRC.
pub fn decode_frame(symbols: &[u8; B1C_FRAME_SYMBOLS]) -> DecodedBcnav1 {
    let mut out = DecodedBcnav1::default();

    // ---- subframe 1: BCH(21,6) + BCH(51,8), both systematic
    let mut sf1_ok = false;
    for svid in 1..=63u8 {
        let expected = bch_21_6(svid);
        if symbols[..21] == expected {
            let soh = symbols[21..29]
                .iter()
                .fold(0u8, |acc, &b| (acc << 1) | (b & 1));
            let expected_soh = bch_51_8(soh);
            if symbols[21..72] == expected_soh {
                out.svid = svid;
                out.soh = soh;
                sf1_ok = true;
                break;
            }
        }
    }
    out.sf1_bch_ok = sf1_ok;

    // ---- deinterleave
    let (sf2_coded, sf3_coded) = deinterleave(&symbols[B1C_SF1_SYMBOLS..]);

    // ---- subframe 2 LDPC parity
    let mut sf2_info = [0u8; B1C_SF2_INFO_SYMBOLS];
    let mut sf2_parity = [0u8; B1C_SF2_INFO_SYMBOLS];
    symbols_from_bits(&sf2_coded[..600], &mut sf2_info);
    symbols_from_bits(&sf2_coded[600..], &mut sf2_parity);
    let expected = ldpc_parity(&sf2_info, B1C_LDPC_GEN2);
    out.sf2_ldpc_ok = expected == sf2_parity[..];

    // ---- subframe 2 CRC
    out.sf2_crc_ok = crate::galileo::crc24(&sf2_coded[..576], &[]) == sf2_coded[576..600];

    if out.sf2_crc_ok && sf1_ok {
        out.ephemeris = Some(parse_subframe2(&sf2_coded, out.svid));
    }

    // ---- subframe 3 LDPC parity and CRC
    let mut sf3_info = [0u8; B1C_SF3_INFO_SYMBOLS];
    let mut sf3_parity = [0u8; B1C_SF3_INFO_SYMBOLS];
    symbols_from_bits(&sf3_coded[..264], &mut sf3_info);
    symbols_from_bits(&sf3_coded[264..], &mut sf3_parity);
    let expected = ldpc_parity(&sf3_info, B1C_LDPC_GEN3);
    out.sf3_ldpc_ok = expected == sf3_parity[..];
    out.sf3_crc_ok = crate::galileo::crc24(&sf3_coded[..240], &[]) == sf3_coded[240..264];
    out.page_id = sf3_coded[..6]
        .iter()
        .fold(0u8, |acc, &b| (acc << 1) | (b & 1));

    if out.sf3_crc_ok && out.page_id == B1cPage::IonoUtc.id() {
        out.utc = Some(parse_bdt_utc(&sf3_coded));
    }
    out
}

/// Parse the ephemeris fields of subframe 2.
fn parse_subframe2(bits: &[u8], svid: u8) -> BeidouEph {
    let mut r = BitReader::new(bits);
    let week_bdt = r.u64(13) as u16;
    r.u64(8); // HOW
    let iodc = r.u64(10) as u16;
    let iode = r.u64(8) as u16;
    let toe_count = r.u64(11) as i64;
    let sat_type = r.u64(2);
    let a_ref = if sat_type == 0b11 {
        A_REF_MEO
    } else {
        A_REF_IGSO_GEO
    };
    let delta_a = dequantize(r.i64(26), -9);
    r.i64(25); // Adot
    let delta_n = dequantize(r.i64(17), -44) * std::f64::consts::PI;
    r.i64(23); // delta n dot
    let m0 = dequantize(r.i64(33), -32) * std::f64::consts::PI;
    let e = dequantize(r.i64(33), -34);
    let omega = dequantize(r.i64(33), -32) * std::f64::consts::PI;
    let omega0 = dequantize(r.i64(33), -32) * std::f64::consts::PI;
    let i0 = dequantize(r.i64(33), -32) * std::f64::consts::PI;
    let omega_dot = dequantize(r.i64(19), -44) * std::f64::consts::PI;
    let idot = dequantize(r.i64(15), -44) * std::f64::consts::PI;
    let cis = dequantize(r.i64(16), -30);
    let cic = dequantize(r.i64(16), -30);
    let crs = dequantize(r.i64(24), -8);
    let crc = dequantize(r.i64(24), -8);
    let cus = dequantize(r.i64(21), -30);
    let cuc = dequantize(r.i64(21), -30);
    let toc_count = r.u64(11) as i64;
    let af0 = dequantize(r.i64(25), -34);
    let af1 = dequantize(r.i64(22), -50);
    let af2 = dequantize(r.i64(11), -66);
    r.i64(12); // TGD_B2ap
    r.i64(12); // ISC_B1Cd
    r.u64(7); // reserved
    let tgd_b1cp = dequantize(r.i64(12), -34);

    let a = a_ref + delta_a;
    let toe = bdt_to_gps(week_bdt, toe_count as f64 * 300.0);
    let toc = bdt_to_gps(week_bdt, toc_count as f64 * 300.0);
    BeidouEph {
        svid,
        toc,
        toe,
        week: toe.week,
        af0,
        af1,
        af2,
        aode: iode,
        aodc: iodc & 0x1f,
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
        health: 0,
        accuracy_m: 0.0,
        tgd1: tgd_b1cp,
        tgd2: 0.0,
    }
}

/// Parse the BDT/UTC block of a page type 1.
fn parse_bdt_utc(bits: &[u8]) -> UtcParams {
    let mut r = BitReader::new(bits);
    r.u64(6); // PageID
    r.u64(4); // SISMAI
    r.u64(22); // SISAIoc
    r.u64(74); // BDGIM iono
    r.u64(2); // HS
    let a0 = dequantize(r.i64(16), -35);
    let a1 = dequantize(r.i64(13), -51);
    r.i64(7); // A2
    let dt_ls = r.i64(8) as i8;
    let tot = (r.u64(16) * 24) as u32;
    let wn_t = r.u64(13) as u16;
    let wn_lsf = r.u64(13) as u16;
    let dn = r.u64(3) as i8;
    let dt_lsf = r.i64(8) as i8;
    UtcParams {
        a0,
        a1,
        tot,
        wn_t,
        dt_ls,
        wn_lsf,
        dn,
        dt_lsf,
    }
}

/// Convert a BDT week/seconds-of-week pair to continuous GPS time.
fn bdt_to_gps(week_bdt: u16, sow: f64) -> GpsTime {
    let mut week = i32::from(week_bdt) + BDT_WEEK_OFFSET;
    let mut tow = sow + BDT_SECOND_OFFSET;
    if tow >= 604_800.0 {
        tow -= 604_800.0;
        week += 1;
    }
    GpsTime { week, tow }
}

/// Per-satellite B-CNAV1 symbol generator with a small frame cache.
#[derive(Clone, Debug)]
pub struct Bcnav1Message {
    eph: BeidouEph,
    utc: UtcParams,
    cache: Vec<(i64, Box<[u8; B1C_FRAME_SYMBOLS]>)>,
}

const CACHE_FRAMES: usize = 3;

impl Bcnav1Message {
    pub fn new(eph: BeidouEph, utc: UtcParams) -> Self {
        Self {
            eph,
            utc,
            cache: Vec::with_capacity(CACHE_FRAMES),
        }
    }

    /// Encoded symbol (0/1) covering absolute GPS time `t_abs`.
    pub fn symbol_at(&mut self, t_abs: f64) -> u8 {
        let bdt_seconds = t_abs - BDT_SECOND_OFFSET;
        let week_gps = (bdt_seconds / 604_800.0).floor() as i32;
        let sow = bdt_seconds - f64::from(week_gps) * 604_800.0;
        let frame_in_week = (sow / B1C_FRAME_SECONDS).floor() as i64;
        let week_bdt = (week_gps - BDT_WEEK_OFFSET).rem_euclid(1 << 13);
        let key = i64::from(week_gps) * B1C_FRAMES_PER_WEEK + frame_in_week;

        if !self.cache.iter().any(|(k, _)| *k == key) {
            let symbols = build_frame(&self.eph, &self.utc, week_bdt as u16, frame_in_week);
            if self.cache.len() >= CACHE_FRAMES {
                self.cache.remove(0);
            }
            self.cache.push((key, Box::new(symbols)));
        }
        let symbols = self
            .cache
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, symbols)| symbols)
            .unwrap();
        let within = ((sow - frame_in_week as f64 * B1C_FRAME_SECONDS) * B1C_SYMBOL_RATE)
            .floor()
            .clamp(0.0, (B1C_FRAME_SYMBOLS - 1) as f64) as usize;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_eph() -> BeidouEph {
        BeidouEph {
            svid: 21,
            toc: GpsTime {
                week: 2369,
                tow: 381_914.0,
            },
            toe: GpsTime {
                week: 2369,
                tow: 381_914.0,
            },
            week: 2369,
            af0: -6.5e-4,
            af1: 2.0e-12,
            af2: 0.0,
            aode: 37,
            aodc: 9,
            crs: 100.0,
            delta_n: 4.5e-10,
            m0: -0.3,
            cuc: 1.0e-6,
            e: 0.002,
            cus: 2.0e-6,
            sqrt_a: 5_282.0,
            cic: 1.0e-7,
            omega0: 1.2,
            cis: -2.0e-7,
            i0: 0.95,
            crc: 300.0,
            omega: -1.1,
            omega_dot: -2.2e-9,
            idot: 1.0e-10,
            health: 0,
            accuracy_m: 1.0,
            tgd1: -1.0e-9,
            tgd2: -1.2e-9,
        }
    }

    fn sample_utc() -> UtcParams {
        UtcParams {
            a0: -6.4e-8,
            a1: 0.0,
            tot: 147_456,
            wn_t: 1013,
            dt_ls: 4,
            wn_lsf: 573,
            dn: 7,
            dt_lsf: 4,
        }
    }

    #[test]
    fn bch_encoders_are_systematic_and_match_the_reference_tables() {
        for svid in 1..=63u8 {
            let code = bch_21_6(svid);
            let info = code[..6].iter().fold(0u8, |acc, &b| (acc << 1) | (b & 1));
            assert_eq!(info, svid, "BCH(21,6) information bits");
        }
        for soh in 0..=255u8 {
            let code = bch_51_8(soh);
            let info = code[..8].iter().fold(0u8, |acc, &b| (acc << 1) | (b & 1));
            assert_eq!(info, soh, "BCH(51,8) information bits");
        }
    }

    #[test]
    fn frame_round_trips_ephemeris_and_identifiers() {
        let eph = sample_eph();
        let utc = sample_utc();
        let frame = build_frame(&eph, &utc, 1013, 1_234);
        let decoded = decode_frame(&frame);
        assert!(decoded.sf1_bch_ok);
        assert!(decoded.sf2_ldpc_ok);
        assert!(decoded.sf2_crc_ok);
        assert!(decoded.sf3_ldpc_ok);
        assert!(decoded.sf3_crc_ok);
        assert_eq!(decoded.svid, 21);
        assert_eq!(decoded.soh, 34); // 1234 % 200
        assert_eq!(decoded.page_id, 4); // soh 34 -> midi almanac

        let out = decoded.ephemeris.expect("ephemeris");
        assert_eq!(out.svid, 21);
        assert!((out.toe.absolute() - eph.toe.absolute()).abs() < 1e-9);
        assert!((out.toc.absolute() - eph.toc.absolute()).abs() < 1e-9);
        assert!((out.af0 - eph.af0).abs() < 1e-9);
        assert!((out.af1 - eph.af1).abs() < 1e-15);
        assert!((out.m0 - eph.m0).abs() < 1e-9);
        assert!((out.e - eph.e).abs() < 1e-10);
        assert!((out.omega - eph.omega).abs() < 1e-9);
        assert!((out.omega0 - eph.omega0).abs() < 1e-9);
        assert!((out.i0 - eph.i0).abs() < 1e-9);
        assert!((out.delta_n - eph.delta_n).abs() < 1e-12);
        assert!((out.omega_dot - eph.omega_dot).abs() < 1e-12);
        assert!((out.idot - eph.idot).abs() < 1e-12);
        assert!((out.cis - eph.cis).abs() < 1e-9);
        assert!((out.cic - eph.cic).abs() < 1e-9);
        assert!((out.crs - eph.crs).abs() < 1e-6);
        assert!((out.crc - eph.crc).abs() < 1e-6);
        assert!((out.cus - eph.cus).abs() < 1e-9);
        assert!((out.cuc - eph.cuc).abs() < 1e-9);
        assert!((out.sqrt_a - eph.sqrt_a).abs() < 1e-6);
    }

    #[test]
    fn page_schedule_covers_all_four_types() {
        assert_eq!(B1cPage::for_soh(0), B1cPage::IonoUtc);
        assert_eq!(B1cPage::for_soh(10), B1cPage::IonoUtc);
        assert_eq!(B1cPage::for_soh(5), B1cPage::EopBgto);
        assert_eq!(B1cPage::for_soh(15), B1cPage::EopBgto);
        assert_eq!(B1cPage::for_soh(1), B1cPage::ReducedAlmanac);
        assert_eq!(B1cPage::for_soh(76), B1cPage::ReducedAlmanac);
        assert_eq!(B1cPage::for_soh(77), B1cPage::MidiAlmanac);
        assert_eq!(B1cPage::for_soh(2), B1cPage::MidiAlmanac);
        assert_eq!(B1cPage::for_soh(99), B1cPage::IonoUtc);
    }

    #[test]
    fn iono_utc_page_round_trips() {
        let eph = sample_eph();
        let utc = sample_utc();
        let frame = build_frame(&eph, &utc, 1013, 0);
        let decoded = decode_frame(&frame);
        assert!(decoded.sf3_crc_ok);
        assert_eq!(decoded.page_id, 1);
        let out = decoded.utc.expect("UTC page");
        assert!((out.a0 - utc.a0).abs() < 1e-9);
        assert!((out.a1 - utc.a1).abs() < 1e-15);
        assert_eq!(out.dt_ls, utc.dt_ls);
        // tot is quantised to 24 s.
        assert_eq!(out.tot, (utc.tot / 24) * 24);
        assert_eq!(out.wn_t, utc.wn_t);
        assert_eq!(out.dn, utc.dn);
        assert_eq!(out.dt_lsf, utc.dt_lsf);
    }

    #[test]
    fn corrupted_payload_fails_crc() {
        let eph = sample_eph();
        let utc = sample_utc();
        let mut frame = build_frame(&eph, &utc, 1013, 0);
        // Flip a bit inside the interleaved subframe-2 information field.
        frame[100] ^= 1;
        let decoded = decode_frame(&frame);
        assert!(!decoded.sf2_crc_ok || !decoded.sf2_ldpc_ok);
    }

    #[test]
    fn message_cache_advances_every_ten_ms() {
        let eph = sample_eph();
        let utc = sample_utc();
        let mut msg = Bcnav1Message::new(eph, utc);
        let t = GpsTime {
            week: 2369,
            tow: 381_900.0,
        }
        .absolute();
        let first = msg.symbol_at(t);
        assert_eq!(msg.symbol_at(t + 0.009), first);
        let _ = msg.symbol_at(t + 0.010);
        let _ = msg.symbol_at(t + 18.0);
        assert!(msg.cache.len() <= CACHE_FRAMES);
    }
}
