//! BeiDou B-CNAV2 navigation message encoding (B2a data component).
//!
//! Clean-room implementation from BDS-SIS-ICD-B2a-1.0 §6/§7.  One B-CNAV2
//! frame lasts 3 s and carries 600 symbols at 200 sps:
//!
//! ```text
//!   1..=24      preamble 0xE24DE8
//!  25..=600     96 six-bit LDPC(96,48) code symbols
//! ```
//!
//! The 288 bits before forward-error correction are
//!
//! ```text
//!   1..=6      PRN
//!   7..=12     message type
//!  13..=30     SOW (18 bits, 3 s LSB, BDT)
//!  31..=264    message data (234 bits)
//! 265..=288    CRC-24Q over the first 264 bits
//! ```
//!
//! The 48 information symbols (288 bits / 6) are encoded by a systematic
//! GF(64) LDPC(96,48) code into 96 symbols.  The broadcast order is
//! `10, 11, 30, 40, 10, 11, 31, 40, ...` over a 60 s (20 frame) cycle.
//!
//! Channel coding in B-CNAV2 has no block interleaver: the 96 code symbols
//! are transmitted in natural order directly after the preamble.

use crate::b2a_codes::B2A_DATA_SECONDARY;
use crate::beidou::{BeidouEph, BDT_SECOND_OFFSET};

/// Bits in one B-CNAV2 frame (preamble + coded symbols).
pub const B2A_FRAME_BITS: usize = 600;
/// Preamble length (bits).
pub const B2A_PREAMBLE_BITS: usize = 24;
/// B-CNAV2 preamble value.
pub const B2A_PREAMBLE: u32 = 0xe2_4d_e8;
/// Bits in one frame before LDPC coding.
pub const B2A_MESSAGE_BITS: usize = 288;
/// CRC-24Q bits.
pub const B2A_CRC_BITS: usize = 24;
/// Message-data bits (excluding header and CRC).
pub const B2A_MESSAGE_DATA_BITS: usize = 234;
/// Information symbols fed to the LDPC encoder.
pub const B2A_INFO_SYMBOLS: usize = 48;
/// Code symbols produced by the LDPC encoder.
pub const B2A_CODE_SYMBOLS: usize = 96;
/// Frame duration (s).
pub const B2A_FRAME_SECONDS: f64 = 3.0;
/// Channel symbol rate (symbol/s, one binary symbol every 5 ms).
pub const B2A_SYMBOL_RATE: f64 = 200.0;
/// Duration of one channel symbol (s).
pub const B2A_SYMBOL_SECONDS: f64 = 0.005;
/// Frames per 60 s broadcast cycle.
pub const B2A_CYCLE_FRAMES: usize = 20;

/// Broadcast order of message types over the 60 s cycle.
pub const B2A_MESSAGE_ORDER: [u8; B2A_CYCLE_FRAMES] = [
    10, 11, 30, 40, 10, 11, 31, 40, 10, 11, 32, 40, 10, 11, 33, 40, 10, 11, 34, 40,
];

/// Semi-major-axis reference used for MEO satellites (ICD §7.7.1).
const A_REF_MEO: f64 = 27_906_100.0;
/// Semi-major-axis reference used for IGSO/GEO satellites.
const A_REF_IGSO_GEO: f64 = 42_162_200.0;

/// Message type broadcast in frame `index` (relative 3 s frame count).
pub fn message_type_for_index(index: i64) -> u8 {
    B2A_MESSAGE_ORDER[index.rem_euclid(B2A_CYCLE_FRAMES as i64) as usize]
}

/// Seconds of the BDT week for a GPS-scale absolute time.
fn bdt_sow(t_abs: f64) -> f64 {
    (t_abs - BDT_SECOND_OFFSET).rem_euclid(604_800.0)
}

/// 3 s frame index for a GPS-scale absolute time.
pub fn frame_index_at(t_abs: f64) -> i64 {
    (bdt_sow(t_abs) / B2A_FRAME_SECONDS).floor() as i64
}

/// 18-bit SOW field (unit 3 s) for a frame index.
fn sow_field(frame_index: i64) -> u64 {
    frame_index.rem_euclid(201_600) as u64 & 0x3_ffff
}

/// MSB-first bit writer.
struct BitWriter {
    bits: Vec<u8>,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bits: Vec::with_capacity(B2A_MESSAGE_BITS),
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
        self.u64((value as u64) & mask(n), n);
    }

    fn zeros(&mut self, n: usize) {
        self.bits.resize(self.bits.len() + n, 0);
    }
}

fn mask(n: usize) -> u64 {
    if n >= 64 {
        u64::MAX
    } else {
        (1u64 << n) - 1
    }
}

/// Quantise a physical value with a power-of-two LSB (`2^exponent`).
fn quantize(value: f64, exponent: i32) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    (value / 2f64.powi(exponent)).round() as i64
}

/// Broadcast satellite type (`11` MEO, `10` IGSO) and matching `A_ref`.
fn satellite_type(eph: &BeidouEph) -> (u64, f64) {
    let a = eph.sqrt_a * eph.sqrt_a;
    if (a - A_REF_MEO).abs() <= (a - A_REF_IGSO_GEO).abs() {
        (0b11, A_REF_MEO)
    } else {
        (0b10, A_REF_IGSO_GEO)
    }
}

/// Ephemeris reference-time field (`toe`/`toc`, unit 300 s, 11 bits).
fn time_count(time: crate::time::GpsTime) -> u64 {
    (BeidouEph::bdt_sow(time) / 300.0)
        .round()
        .rem_euclid(2048.0) as u64
}

/// Write the 203-bit Ephemeris-I block (ICD Table 7-8, items 3-9).
fn write_ephemeris1(w: &mut BitWriter, eph: &BeidouEph) {
    let (sat_type, a_ref) = satellite_type(eph);
    let a = eph.sqrt_a * eph.sqrt_a;
    w.u64(time_count(eph.toe), 11); // toe
    w.u64(sat_type, 2); // SatType
    w.i64(quantize(a - a_ref, -9), 26); // delta A
    w.i64(0, 25); // Adot (not broadcast in RINEX)
    w.i64(quantize(eph.delta_n / std::f64::consts::PI, -44), 17);
    w.i64(0, 23); // delta n dot
    w.i64(quantize(eph.m0 / std::f64::consts::PI, -32), 33);
    w.i64(quantize(eph.e, -34), 33);
    w.i64(quantize(eph.omega / std::f64::consts::PI, -32), 33);
}

/// Write the 222-bit Ephemeris-II block (ICD Table 7-8, items 10-19).
fn write_ephemeris2(w: &mut BitWriter, eph: &BeidouEph) {
    let pi = std::f64::consts::PI;
    w.i64(quantize(eph.omega0 / pi, -32), 33);
    w.i64(quantize(eph.i0 / pi, -32), 33);
    w.i64(quantize(eph.omega_dot / pi, -44), 19);
    w.i64(quantize(eph.idot / pi, -44), 15);
    w.i64(quantize(eph.cis, -30), 16);
    w.i64(quantize(eph.cic, -30), 16);
    w.i64(quantize(eph.crs, -8), 24);
    w.i64(quantize(eph.crc, -8), 24);
    w.i64(quantize(eph.cus, -30), 21);
    w.i64(quantize(eph.cuc, -30), 21);
}

/// Write the 69-bit clock block (toc, af0, af1, af2).
fn write_clock(w: &mut BitWriter, eph: &BeidouEph) {
    w.u64(time_count(eph.toc), 11);
    w.i64(quantize(eph.af0, -34), 25);
    w.i64(quantize(eph.af1, -50), 22);
    w.i64(quantize(eph.af2, -66), 11);
}

/// Build the 288 pre-FEC bits (header + message data + CRC-24Q) for one frame.
pub fn build_bcnav2_message(eph: &BeidouEph, frame_index: i64) -> [u8; B2A_MESSAGE_BITS] {
    let message_type = message_type_for_index(frame_index);
    let mut w = BitWriter::new();
    w.u64(u64::from(eph.svid) & 0x3f, 6);
    w.u64(u64::from(message_type), 6);
    w.u64(sow_field(frame_index), 18);

    match message_type {
        10 => {
            w.u64(u64::from(eph.bdt_week()) & 0x1fff, 13); // WN
            w.u64(0, 3); // DIF/SIF/AIF B2a
            w.u64(0, 4); // SISMAI
            w.u64(0, 3); // DIF/SIF/AIF B1C
            w.u64(u64::from(eph.aode) & 0xff, 8); // IODE
            write_ephemeris1(&mut w, eph);
        }
        11 => {
            w.zeros(2); // HS
            w.u64(0, 3); // DIF/SIF/AIF B2a
            w.u64(0, 4); // SISMAI
            w.u64(0, 3); // DIF/SIF/AIF B1C
            write_ephemeris2(&mut w, eph);
        }
        30 => {
            w.zeros(2); // HS
            w.u64(0, 3); // DIF/SIF/AIF B2a
            w.u64(0, 4); // SISMAI
            w.u64(0, 3); // DIF/SIF/AIF B1C
            write_clock(&mut w, eph);
            w.u64(u64::from(eph.aodc) & 0x3ff, 10); // IODC
            w.i64(0, 12); // TGD_B2ap (not in RINEX 3.05)
            w.i64(0, 12); // ISC_B2ad
            w.zeros(74); // BDGIM ionosphere (not in RINEX 3.05)
            w.i64(0, 12); // TGD_B1Cp
            w.zeros(33); // reserved
        }
        31 => {
            w.zeros(2); // HS
            w.u64(0, 3);
            w.u64(0, 4);
            w.u64(0, 3);
            write_clock(&mut w, eph);
            w.u64(u64::from(eph.aodc) & 0x3ff, 10); // IODC
            w.u64(u64::from(eph.bdt_week()) & 0x1fff, 13); // WNa
            w.u64(0, 8); // toa
            w.zeros(38 * 3); // three reduced almanac entries (invalid)
            w.zeros(8); // reserved
        }
        32 => {
            w.zeros(2); // HS
            w.u64(0, 3);
            w.u64(0, 4);
            w.u64(0, 3);
            write_clock(&mut w, eph);
            w.u64(u64::from(eph.aodc) & 0x3ff, 10); // IODC
            w.zeros(138); // EOP (not available)
            w.zeros(5); // reserved
        }
        33 => {
            w.zeros(2); // HS
            w.u64(0, 3);
            w.u64(0, 4);
            w.u64(0, 3);
            write_clock(&mut w, eph);
            w.zeros(68); // BGTO (not available)
            w.zeros(38); // one reduced almanac entry (invalid)
            w.u64(u64::from(eph.aodc) & 0x3ff, 10); // IODC
            w.u64(u64::from(eph.bdt_week()) & 0x1fff, 13); // WNa
            w.u64(0, 8); // toa
            w.zeros(16); // reserved
        }
        34 => {
            w.zeros(2); // HS
            w.u64(0, 3);
            w.u64(0, 4);
            w.u64(0, 3);
            w.zeros(22); // SISAIoc
            write_clock(&mut w, eph);
            w.u64(u64::from(eph.aodc) & 0x3ff, 10); // IODC
            w.zeros(97); // BDT-UTC (RINEX UTC header not wired through yet)
            w.zeros(24); // reserved
        }
        40 => {
            w.zeros(2); // HS
            w.u64(0, 3);
            w.u64(0, 4);
            w.u64(0, 3);
            w.zeros(5); // SISAIoe
            w.zeros(22); // SISAIoc
            w.zeros(156); // midi almanac (invalid)
            w.zeros(39); // reserved
        }
        _ => w.zeros(B2A_MESSAGE_BITS - B2A_CRC_BITS - w.bits.len()),
    }

    debug_assert_eq!(w.bits.len(), B2A_MESSAGE_BITS - B2A_CRC_BITS);
    let crc = crate::galileo::crc24(&w.bits, &[]);
    w.bits.extend_from_slice(&crc);

    let mut out = [0u8; B2A_MESSAGE_BITS];
    out.copy_from_slice(&w.bits[..B2A_MESSAGE_BITS]);
    out
}

/// GF(64) exponential/logarithm tables for the primitive polynomial
/// `x^6 + x + 1` (0x43), matching the B-CNAV2 encoding tables.
const fn gf_tables() -> ([u8; 128], [u8; 64]) {
    let mut exp = [0u8; 128];
    let mut log = [0u8; 64];
    let mut x = 1u8;
    let mut i = 0usize;
    while i < 63 {
        exp[i] = x;
        log[x as usize] = i as u8;
        x <<= 1;
        if x & 0x40 != 0 {
            x ^= 0x43;
        }
        i += 1;
    }
    let mut j = 63usize;
    while j < 128 {
        exp[j] = exp[j - 63];
        j += 1;
    }
    (exp, log)
}

const GF_TABLES: ([u8; 128], [u8; 64]) = gf_tables();

/// Multiply two GF(64) symbols.
pub fn gf64_mul(a: u8, b: u8) -> u8 {
    if a == 0 || b == 0 {
        return 0;
    }
    let (exp, log) = &GF_TABLES;
    exp[log[a as usize] as usize + log[b as usize] as usize]
}

/// Generator matrix of the systematic B-CNAV2 LDPC(96,48) code over GF(64).
///
/// Row `i` maps the 48 information symbols to parity symbol `i`: each byte is
/// an element value 0..=63 (stored as ASCII `'0'..='o'`).  The 48 rows are
/// concatenated, 48 symbols per row.
const B2A_LDPC_GEN: &[u8] = concat!(
    "h[0G@Y0<JiVK0c0^KI40hKN0DNVh]i0JKN<F[0Jo0C0UFYo9", // 00
    "K`C0QKa0ggDVR0T0S70^VV0EW1>i^R20[;aG09YT>0c0GbQN", // 01
    "8KZ0>810<<jIZ0Q0nH0<110V5L`RlZW0C1]N0i[Q^0=0\\SIW", // 02
    "kg0_mX0EMEHc0e0WR9`0CRS03SHCFE0FcS1Yg0Md0<0XL`dN", // 03
    "O`T0VOC0aaDVQ0R0h]0g;;0EW1Ii`gN0[ZCG0hMEo0=0HbV\\", // 04
    "Z60`Yj0>PCMQ0K0jn2j0=ng0KgM=1C0Png9^j0PD0F0dijD[", // 05
    "U8H0^UL0FF6`?0>0@N0F``0I_OlZ=?i0]LGW0RC>l0Y0Wf`5", // 06
    "RW0d1N0OIO:T070[TMD0RTX0`X:R_O0OTX@9W0IG050>9NGY", // 07
    "O`05Ud0A<A]40M0Ii@I0[ib0Mb][8A0<ib;oI0:e0g0Z1IeG", // 08
    "kKZ0>810<7jI>0Z0nH0<110V5L`Rl<W0C?]N0n[Q^0:0\\SIW", // 09
    "m:\\0lmN022VK40L09W0bKK02d8=1:be0GON50Z]^a0[05Jl_", // 10
    "jm0Q5U0CnPR[0>0UbZU0\\bG0>9c\\EP0nb9C]m0n80R0fJU8_", // 11
    "kKQ0>81077jI>0Z0nH0<110V5L`Rl<W0C?]N0n[VY0:0\\SIW", // 12
    "8l0YMi0T?hG50[0^6D^0a6O0[OGa:T0?6OIP^0?90J01`^92", // 13
    ":cI0No^01?T\\I0G0J201^^0H@l4V51f0<^FS0JgGW0_0h8\\f", // 14
    "`>0h=@0MRMaN0S0FDkQ0PD10o1aPlM0RN1E5Q0cf0i0@VQf<", // 15
    "en10beN0>>a2H0?0:`0>NN0FUWS]fH[0;N1K0C6?S0@0Oc28", // 16
    "RW0d1N0OIO:T070[TFD0lhX0`X:R_O0OTX@>W0IG050N9DGY", // 17
    ">]0WiC02jZ`U050=UKC0eUf05V`e\\Z0jU52h]0j[0`0ATC[R", // 18
    "o5F0No?011T\\20G0Ub0I\\\\01J4WV5Ik0<^?S0EgGi0d0S=Nf", // 19
    "Rj0IoD0Q_[<h0`0bhFO0lh`0``<l;[0_h`Q>j0_J060e9DJY", // 20
    "nS;0?nV0QQBF10Z0cI0SFF0<82bCS]l06GV`0[jZb0J0`W?K", // 21
    "NFi0RNj0AA_gR0[0^603aa0X`7<Y?3I0DCjV0^@Xk0S0;Hg1", // 22
    "8l0YFi0_?hG50[0^6D^0a6O0[OGa:T0?6OIP^0?>0J01`^>2", // 23
    "h260Zh70TTP<C0R0l;0T770gKG?[bC`0j76I0YDR?0S01\\<`", // 24
    "TO0mHL04G4eg0;0iKIY0hKA0NAeTJ40JgA:FO0G10k0LMY19", // 25
    "TO0mHL04G4eg0;0igdY0TKA0NAeTJ404gA:MO0G10k0FMY19", // 26
    "K`C0QK;0ggDVR0T0S70g;V0EW1>i^R@0[;aG09YT>0c0HbVN", // 27
    "Jk>0`JH0GGRLF0I0e\\0GLL01oSK<8F50QbH40gTIK0M04nLc", // 28
    "]803NK0Y259Z0I06ZiB0]ZT0hT9]m502ZTY[802`0U0b[K`j", // 29
    "gi01:90Vo37W0f02WGS0KWL0LL7KZ30oWLVIi0o@0R0_I9@M", // 30
    "2?j0R2A033_g[0i0\\E0?gg0X`<ZY?[>0DaAV0oJiZ0O0VHRI", // 31
    "3YW0c3h0SSI=50K0jn0O==0Si:o`YO90N8he01G4<0a0emcd", // 32
    "Z60`Yj0>PCFn0K0jn2j0=n40KgM=1C0PnK>^60PD0F0dijD[", // 33
    "Pe0RKn0jlU[D0Z0nHCn01Ho0ZoO1XU0lHoj6n0lh0[045nh8", // 34
    "8l]0>870<<AIH0;0fG0ZII0Qn`^6lZh0a17N0f[QP0o0NO>W", // 35
    "Fo0^Sc0@[@AI0\\0Q_WR0U_70k7AU[@0[I7XKR0O40Y0cgR4T", // 36
    "kO<0Ik?07]i1<0V05>07??0;cbLgK<40T?Q\\053V`080^h14", // 37
    "5h09d30g>g1k0i02CY206C40i416eg0>C4GD20>M0Q0HN2M`", // 38
    "FZD0j?X0YMnij0P0HA0YXX09>gR_;YQ0UBmT0H8960L0E7iQ", // 39
    "kK0MmX0oFWHc030`R9`0CRS03SHCUE0FRS1Y`0Fd0@0?L`IN", // 40
    "LI30T`[0BBJET0i02C0X660AN;V9>XG0YR[702oAc0l0]?EH", // 41
    "fO<0Ik?07]i1I0V05>07??0;cbLgK740TFQ\\053V`080^h14", // 42
    "NF0Kn:0dTd6L0@0IYc<0DYH0@H6Dhd0TYHak<0f=030:7<=V", // 43
    "=l70H=I0ZZA>;0]0kF0ZII0Qn`\\64;D0aI<20jB]\\0c0NO>h", // 44
    "g40P?\\0S1SUE0]03Em90KWB0LBUgoS0SEBed401H0c0\\d9HM", // 45
    "T[0G@Y0<JiVK0N0^KI40hKb0NNVh]i0JKN<F[0Jo0V0UMYo9", // 46
    "@kI0L@>0HHgb`010_^0kbb0H:SO7kGc0V2>l0aE130m0lnL=", // 47
)
.as_bytes();

/// Compute the 48 parity symbols for one 48-symbol information block.
pub fn ldpc_parity(info: &[u8; B2A_INFO_SYMBOLS]) -> [u8; B2A_INFO_SYMBOLS] {
    let mut parity = [0u8; B2A_INFO_SYMBOLS];
    for (i, slot) in parity.iter_mut().enumerate() {
        let row = &B2A_LDPC_GEN[i * B2A_INFO_SYMBOLS..(i + 1) * B2A_INFO_SYMBOLS];
        let mut acc = 0u8;
        for (&g, &x) in row.iter().zip(info.iter()) {
            acc ^= gf64_mul(g - b'0', x);
        }
        *slot = acc;
    }
    parity
}

/// Systematic LDPC(96,48) encoding: `[info, parity]`.
pub fn ldpc_encode(info: &[u8; B2A_INFO_SYMBOLS]) -> [u8; B2A_CODE_SYMBOLS] {
    let mut code = [0u8; B2A_CODE_SYMBOLS];
    code[..B2A_INFO_SYMBOLS].copy_from_slice(info);
    code[B2A_INFO_SYMBOLS..].copy_from_slice(&ldpc_parity(info));
    code
}

fn write_bits_msb(out: &mut [u8], value: u64, n: usize) {
    debug_assert_eq!(out.len(), n);
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = ((value >> (n - 1 - i)) & 1) as u8;
    }
}

fn bits_to_u8(bits: &[u8]) -> u8 {
    bits.iter().fold(0u8, |acc, &b| (acc << 1) | (b & 1))
}

/// Build the complete 600-symbol frame (preamble + LDPC code) for a frame.
pub fn build_bcnav2_frame(eph: &BeidouEph, frame_index: i64) -> [u8; B2A_FRAME_BITS] {
    let message = build_bcnav2_message(eph, frame_index);
    let mut info = [0u8; B2A_INFO_SYMBOLS];
    for (i, slot) in info.iter_mut().enumerate() {
        *slot = bits_to_u8(&message[i * 6..i * 6 + 6]);
    }
    let code = ldpc_encode(&info);
    let mut frame = [0u8; B2A_FRAME_BITS];
    write_bits_msb(
        &mut frame[..B2A_PREAMBLE_BITS],
        u64::from(B2A_PREAMBLE),
        B2A_PREAMBLE_BITS,
    );
    for (i, &symbol) in code.iter().enumerate() {
        let start = B2A_PREAMBLE_BITS + i * 6;
        write_bits_msb(&mut frame[start..start + 6], u64::from(symbol), 6);
    }
    frame
}

/// Per-satellite B-CNAV2 symbol generator with a small contiguous frame cache.
#[derive(Clone, Debug)]
pub struct Bcnav2Message {
    eph: BeidouEph,
    cache: Option<Cache>,
}

#[derive(Clone, Debug)]
struct Cache {
    start: i64,
    frames: usize,
    bits: Vec<u8>,
}

const CACHE_FRAMES: usize = 4;

impl Bcnav2Message {
    pub fn new(eph: BeidouEph) -> Self {
        Self { eph, cache: None }
    }

    /// B-CNAV2 channel symbol (0/1) covering GPS-scale absolute time `t_abs`.
    pub fn symbol_at(&mut self, t_abs: f64) -> u8 {
        let frame = frame_index_at(t_abs);
        let rebuild = self
            .cache
            .as_ref()
            .map(|c| frame < c.start || frame >= c.start + c.frames as i64)
            .unwrap_or(true);
        if rebuild {
            self.rebuild(frame);
        }
        let cache = self.cache.as_ref().unwrap();
        let sow = bdt_sow(t_abs);
        let within_frame = sow - frame as f64 * B2A_FRAME_SECONDS;
        let index = ((within_frame * B2A_SYMBOL_RATE) + 1e-9)
            .floor()
            .clamp(0.0, (B2A_FRAME_BITS - 1) as f64) as usize;
        let offset = (frame - cache.start) as usize;
        cache.bits[offset * B2A_FRAME_BITS + index]
    }

    /// Channel symbol as `+1`/`-1` (logical 0 -> +1, logical 1 -> -1).
    pub fn symbol_sign(&mut self, t_abs: f64) -> f64 {
        if self.symbol_at(t_abs) == 0 {
            1.0
        } else {
            -1.0
        }
    }

    /// Data-component sign: the channel symbol multiplied by the fixed
    /// 5-chip secondary code `00010` (one chip per millisecond, 5 ms period).
    pub fn data_sign(&mut self, t_abs: f64) -> f64 {
        let symbol = self.symbol_sign(t_abs);
        let ms = (t_abs * 1000.0).floor() as i64;
        let chip = B2A_DATA_SECONDARY[ms.rem_euclid(B2A_DATA_SECONDARY.len() as i64) as usize];
        symbol * f64::from(chip)
    }

    fn rebuild(&mut self, start: i64) {
        let mut bits = Vec::with_capacity(CACHE_FRAMES * B2A_FRAME_BITS);
        for frame in start..start + CACHE_FRAMES as i64 {
            bits.extend_from_slice(&build_bcnav2_frame(&self.eph, frame));
        }
        self.cache = Some(Cache {
            start,
            frames: CACHE_FRAMES,
            bits,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bcnav2_decode::{decode_frame, DecodeError};
    use crate::time::GpsTime;

    fn sample_eph() -> BeidouEph {
        let week = 2446;
        BeidouEph {
            svid: 12,
            toc: GpsTime {
                week,
                tow: 100_200.0,
            },
            toe: GpsTime {
                week,
                tow: 100_200.0,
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
    fn gf64_tables_match_the_bcnav2_field() {
        assert_eq!(gf64_mul(0, 42), 0);
        assert_eq!(gf64_mul(1, 42), 42);
        assert_eq!(gf64_mul(2, 3), 6);
        assert_eq!(gf64_mul(2, 32), 3);
        assert_eq!(gf64_mul(63, 63), 42);
    }

    #[test]
    fn ldpc_parity_matches_the_reference_generator_matrix() {
        let mut info = [0u8; B2A_INFO_SYMBOLS];
        for (k, slot) in info.iter_mut().enumerate() {
            *slot = ((k * 7 + 3) % 64) as u8;
        }
        let parity = ldpc_parity(&info);
        let expected: [u8; 48] = [
            28, 15, 54, 29, 25, 31, 32, 44, 44, 31, 17, 37, 16, 60, 17, 53, 37, 42, 41, 58, 6, 24,
            25, 33, 52, 22, 17, 21, 31, 25, 43, 29, 59, 13, 36, 47, 5, 2, 14, 1, 43, 6, 8, 40, 4,
            53, 28, 52,
        ];
        assert_eq!(parity, expected);
    }

    #[test]
    fn preamble_and_crc_are_present() {
        let eph = sample_eph();
        let frame = build_bcnav2_frame(&eph, 100);
        let preamble = frame[..24]
            .iter()
            .fold(0u32, |acc, &b| (acc << 1) | u32::from(b));
        assert_eq!(preamble, B2A_PREAMBLE);
        assert_eq!(B2A_PREAMBLE.to_be_bytes()[1..], [0xE2, 0x4D, 0xE8]);
        let message = build_bcnav2_message(&eph, 100);
        let crc = crate::galileo::crc24(&message[..264], &[]);
        assert_eq!(&message[264..], &crc[..]);
    }

    #[test]
    fn every_message_type_round_trips() {
        let eph = sample_eph();
        let mut seen = std::collections::HashSet::new();
        for frame_index in 0..20i64 {
            let frame = build_bcnav2_frame(&eph, frame_index);
            let decoded = decode_frame(&frame).unwrap();
            assert_eq!(decoded.svid, eph.svid);
            assert_eq!(decoded.message_type, message_type_for_index(frame_index));
            assert_eq!(decoded.sow, frame_index as u32);
            seen.insert(decoded.message_type);
        }
        assert_eq!(
            seen,
            [10u8, 11, 30, 31, 32, 33, 34, 40].into_iter().collect()
        );
    }

    #[test]
    fn decoded_ephemeris_and_clock_survive_quantisation() {
        let eph = sample_eph();
        let frame = build_bcnav2_frame(&eph, 0); // MT10
        let decoded = decode_frame(&frame).unwrap();
        let info = &decoded.info_bits;
        let toe = bits_to_u64(&info[61..72]) as i64;
        assert_eq!(toe, time_count(eph.toe) as i64);
        let iode = bits_to_u64(&info[53..61]);
        assert_eq!(iode, u64::from(eph.aode));

        // MT11 starts at frame 1.
        let frame = build_bcnav2_frame(&eph, 1);
        let decoded = decode_frame(&frame).unwrap();
        let info = &decoded.info_bits;
        let omega0 = signed(&info[42..75]) as f64 * 2f64.powi(-32) * std::f64::consts::PI;
        assert!(
            (omega0 - eph.omega0).abs() < 1e-7,
            "{omega0} vs {}",
            eph.omega0
        );
        let i0 = signed(&info[75..108]) as f64 * 2f64.powi(-32) * std::f64::consts::PI;
        assert!((i0 - eph.i0).abs() < 1e-7);
        let cis = signed(&info[142..158]) as f64 * 2f64.powi(-30);
        assert!((cis - eph.cis).abs() < 2f64.powi(-30));

        // MT30 starts at frame 2.
        let frame = build_bcnav2_frame(&eph, 2);
        let decoded = decode_frame(&frame).unwrap();
        let info = &decoded.info_bits;
        let toc = bits_to_u64(&info[42..53]) as i64;
        assert_eq!(toc, time_count(eph.toc) as i64);
        let af0 = signed(&info[53..78]) as f64 * 2f64.powi(-34);
        assert!((af0 - eph.af0).abs() < 2f64.powi(-34));
        let af1 = signed(&info[78..100]) as f64 * 2f64.powi(-50);
        assert!((af1 - eph.af1).abs() < 2f64.powi(-50));
        // MT30 layout: Clock (69) then IODC (10).
        let iodc = bits_to_u64(&info[111..121]);
        assert_eq!(iodc, u64::from(eph.aodc));
    }

    fn bits_to_u64(bits: &[u8]) -> u64 {
        bits.iter().fold(0u64, |acc, &b| (acc << 1) | u64::from(b))
    }

    fn signed(bits: &[u8]) -> i64 {
        let n = bits.len();
        let raw = bits_to_u64(bits);
        if raw & (1 << (n - 1)) != 0 {
            raw as i64 - (1i64 << n)
        } else {
            raw as i64
        }
    }

    #[test]
    fn sow_is_a_three_second_count() {
        let week = 2446.0 * 604_800.0;
        // 100 s of GPS time is 86 s of BDT, i.e. frame 28.
        assert_eq!(frame_index_at(week + 100.0), 28);
        let eph = sample_eph();
        let message = build_bcnav2_message(&eph, 28);
        assert_eq!(bits_to_u64(&message[12..30]), 28);
    }

    #[test]
    fn symbols_are_held_for_five_milliseconds() {
        let eph = sample_eph();
        let mut msg = Bcnav2Message::new(eph);
        let t0 = 2446.0 * 604_800.0 + 100_010.0;
        let a = msg.symbol_at(t0);
        assert_eq!(msg.symbol_at(t0 + 0.0049), a);
        let mut changed = false;
        for k in 1..600 {
            if msg.symbol_at(t0 + k as f64 * 0.005) != a {
                changed = true;
                break;
            }
        }
        assert!(changed, "B-CNAV2 symbols never changed over a frame");
    }

    #[test]
    fn data_sign_applies_the_five_chip_secondary_code() {
        let eph = sample_eph();
        let mut msg = Bcnav2Message::new(eph);
        let t0 = 2446.0 * 604_800.0 + 200_000.0;
        let bit = msg.symbol_at(t0);
        let ms = (t0 * 1000.0).floor() as i64;
        let chip = B2A_DATA_SECONDARY[ms.rem_euclid(5) as usize];
        let expected = if bit == 0 {
            f64::from(chip)
        } else {
            -f64::from(chip)
        };
        assert_eq!(msg.data_sign(t0), expected);
    }

    #[test]
    fn corrupted_frames_are_rejected() {
        let eph = sample_eph();
        let frame = build_bcnav2_frame(&eph, 0);
        let mut bad = frame;
        bad[30] ^= 1;
        assert!(decode_frame(&bad).is_err());

        let mut bad_preamble = frame;
        bad_preamble[0] ^= 1;
        assert_eq!(decode_frame(&bad_preamble), Err(DecodeError::Preamble));
    }
}
