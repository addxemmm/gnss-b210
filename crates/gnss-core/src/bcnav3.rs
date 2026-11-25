//! BeiDou B-CNAV3 navigation message encoding (B2b data component).
//!
//! Clean-room implementation from BDS-SIS-ICD-B2b-1.0 §6/§7.
//!
//! A B-CNAV3 frame has 1000 symbols at 1000 sps, i.e. exactly one second:
//!
//! ```text
//!    1..=16      preamble 0xEB90
//!   17..=22      PRN (6 bits)
//!   23..=28      reserved (6 bits, zero)
//!   29..=1000    162 six-bit LDPC(162,81) code symbols (972 bits)
//! ```
//!
//! Each frame carries 486 information bits before coding:
//!
//! ```text
//!    1..=6       MesType (10, 30 or 40)
//!    7..=26      SOW (20 bits, 1 s, BDT)
//!   27..=462     message body (436 bits)
//!  463..=486     CRC-24Q over the first 462 bits
//! ```
//!
//! The 81 information symbols are encoded by a systematic 64-ary LDPC(162,81)
//! code over GF(2^6) with primitive polynomial `x^6 + x + 1`.  There is no
//! interleaver.  The generator matrix below reproduces the ICD Annex encoding
//! example bit for bit (see the `icd_encoding_example` test).
//!
//! Message types 10 (ephemeris), 30 (clock/UTC/ionosphere/EOP) and 40 (BGTO and
//! almanac) are broadcast in a 3 s cycle.  The body layouts follow ICD
//! Figures 6-3..6-5:
//!
//! ```text
//! MT10: Rev(4) EphI(203) EphII(222) DIFi(1) SIFi(1) AIFi(1) SISMA(4)
//! MT30: WN(13) Rev(4) Clock(69) TGDB2bI(12) Iono(74) BDT-UTC(97) EOP(138)
//!       SISAIoc(22) SISAIoe(5) HS(2)
//! MT40: BGTO(68) MidiAlmanac(156) WNa(13) toa(8) ReducedAlmanac(5x38)
//!       Rev(1)
//! ```
//!
//! Note: ICD Table 7-2 lists SOW as "18 bits, scale 3", which is a leftover
//! from B-CNAV2; Figures 6-3/6-4 allocate 20 bits and a 1 s frame needs 1 s
//! resolution.  This implementation follows the figures (20 bits, 1 s).

use crate::beidou::{BeidouEph, BDT_SECOND_OFFSET};

/// Symbols in one B-CNAV3 frame (1 s at 1000 sps).
pub const B2B_FRAME_SYMBOLS: usize = 1000;
/// Preamble length (bits).
pub const B2B_PREAMBLE_BITS: usize = 16;
/// B-CNAV3 preamble value.
pub const B2B_PREAMBLE: u32 = 0xeb90;
/// PRN field length (bits, in the frame header).
pub const B2B_PRN_BITS: usize = 6;
/// Reserved header bits.
pub const B2B_RESERVED_BITS: usize = 6;
/// Information symbols fed to the LDPC encoder.
pub const B2B_INFO_SYMBOLS: usize = 81;
/// Code symbols produced by the LDPC encoder.
pub const B2B_CODE_SYMBOLS: usize = 162;
/// Information bits per frame (before LDPC coding).
pub const B2B_INFO_BITS: usize = 486;
/// Message-data bits (excluding MesType, SOW and CRC).
pub const B2B_MESSAGE_DATA_BITS: usize = 436;
/// CRC-24Q bits.
pub const B2B_CRC_BITS: usize = 24;
/// Channel symbol rate (symbol/s, one binary symbol per millisecond).
pub const B2B_SYMBOL_RATE: f64 = 1000.0;
/// Frame duration (s).
pub const B2B_FRAME_SECONDS: f64 = 1.0;
/// Frames per broadcast cycle.
pub const B2B_CYCLE_FRAMES: usize = 3;

/// Broadcast order of message types over the 3 s cycle.
pub const B2B_MESSAGE_ORDER: [u8; B2B_CYCLE_FRAMES] = [10, 30, 40];

/// Semi-major-axis reference used for MEO satellites (ICD §7.6).
const A_REF_MEO: f64 = 27_906_100.0;
/// Semi-major-axis reference used for IGSO/GEO satellites.
const A_REF_IGSO_GEO: f64 = 42_162_200.0;

/// BDT-UTC time-offset parameters (ICD §7.11).
#[derive(Clone, Copy, Debug, Default)]
pub struct BdtUtc {
    /// A0UTC, seconds (16 bits, 2^-35 s).
    pub a0: f64,
    /// A1UTC, s/s (13 bits, 2^-51).
    pub a1: f64,
    /// A2UTC, s/s^2 (7 bits, 2^-68).
    pub a2: f64,
    /// Current leap-second count, seconds (8 bits).
    pub dt_ls: i32,
    /// Reference time of week, seconds (16 bits, 24 s LSB).
    pub tot: f64,
    /// Reference week number (13 bits).
    pub wn_tot: i32,
    /// Leap-second reference week number (13 bits).
    pub wn_lsf: i32,
    /// Leap-second reference day (3 bits).
    pub dn: i32,
    /// Future leap-second count (8 bits).
    pub dt_lsf: i32,
}

impl BdtUtc {
    /// UTC parameters implied by the leap-second count alone.
    ///
    /// BDT is a continuous time scale; `UTC = BDT - dt_ls` modulo the UTC
    /// reference.  Broadcasting A0/A1/A2 as zero is exact to within the
    /// sub-microsecond BDT-UTC drift for a synthetic scenario.
    pub fn from_leap_seconds(leap_seconds: i32, bdt_week: u16, bdt_sow: f64) -> Self {
        Self {
            a0: 0.0,
            a1: 0.0,
            a2: 0.0,
            dt_ls: leap_seconds,
            tot: bdt_sow.round(),
            wn_tot: i32::from(bdt_week),
            wn_lsf: i32::from(bdt_week),
            dn: 7,
            dt_lsf: leap_seconds,
        }
    }
}

/// Message type broadcast in frame `index` (relative 1 s frame count).
pub fn message_type_for_index(index: i64) -> u8 {
    B2B_MESSAGE_ORDER[index.rem_euclid(B2B_CYCLE_FRAMES as i64) as usize]
}

/// Seconds of the BDT week for a GPS-scale absolute time.
fn bdt_sow(t_abs: f64) -> f64 {
    (t_abs - BDT_SECOND_OFFSET).rem_euclid(604_800.0)
}

/// 1 s frame index for a GPS-scale absolute time.
pub fn frame_index_at(t_abs: f64) -> i64 {
    (bdt_sow(t_abs) / B2B_FRAME_SECONDS).floor() as i64
}

/// MSB-first bit writer.
struct BitWriter {
    bits: Vec<u8>,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bits: Vec::with_capacity(B2B_INFO_BITS),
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

/// Broadcast satellite type (11 MEO, 10 IGSO) and the matching `A_ref`.
fn satellite_type(eph: &BeidouEph) -> (u64, f64) {
    let a = eph.sqrt_a * eph.sqrt_a;
    if (a - A_REF_MEO).abs() <= (a - A_REF_IGSO_GEO).abs() {
        (0b11, A_REF_MEO)
    } else {
        (0b10, A_REF_IGSO_GEO)
    }
}

/// Ephemeris/clock reference-time field (unit 300 s, 11 bits).
fn time_count(time: crate::time::GpsTime) -> u64 {
    (BeidouEph::bdt_sow(time) / 300.0)
        .round()
        .rem_euclid(2048.0) as u64
}

/// Write the 203-bit Ephemeris-I block (ICD Figure 6-6).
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

/// Write the 222-bit Ephemeris-II block (ICD Figure 6-7).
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

/// Write the 69-bit clock block: toc, a0, a1, a2 (ICD Figure 6-8).
fn write_clock(w: &mut BitWriter, eph: &BeidouEph) {
    w.u64(time_count(eph.toc), 11);
    w.i64(quantize(eph.af0, -34), 25);
    w.i64(quantize(eph.af1, -50), 22);
    w.i64(quantize(eph.af2, -66), 11);
}

/// Write the 97-bit BDT-UTC block (ICD Figure 6-11).
fn write_bdt_utc(w: &mut BitWriter, utc: &BdtUtc) {
    w.i64(quantize(utc.a0, -35), 16);
    w.i64(quantize(utc.a1, -51), 13);
    w.i64(quantize(utc.a2, -68), 7);
    w.i64(i64::from(utc.dt_ls), 8);
    w.u64(quantize(utc.tot, 24).rem_euclid(1 << 16) as u64, 16);
    w.u64((utc.wn_tot as u64) & 0x1fff, 13);
    w.u64((utc.wn_lsf as u64) & 0x1fff, 13);
    w.u64((utc.dn as u64) & 0x7, 3);
    w.i64(i64::from(utc.dt_lsf), 8);
}

/// Write the 74-bit BDGIM ionosphere block (all coefficients zero).
fn write_iono(w: &mut BitWriter) {
    w.zeros(10); // alpha1
    w.zeros(8 * 8); // alpha2..alpha9
}

/// Write the 138-bit EOP block (not available in RINEX: zero-filled).
fn write_eop(w: &mut BitWriter) {
    w.zeros(16); // tEOP
    w.zeros(21); // X_PM
    w.zeros(15); // X_PM_dot
    w.zeros(21); // Y_PM
    w.zeros(15); // Y_PM_dot
    w.zeros(31); // UT1-UTC
    w.zeros(19); // UT1-UTC dot
}

/// Write the 68-bit BGTO block.  GNSS ID 0 means "not available".
fn write_bgto(w: &mut BitWriter) {
    w.zeros(3); // GNSS ID = 0 (not available)
    w.zeros(13); // WN_BGTO
    w.zeros(16); // t_BGTO
    w.zeros(16); // A0_BGTO
    w.zeros(13); // A1_BGTO
    w.zeros(7); // A2_BGTO
}

/// Write the 156-bit midi almanac block (invalid entry: PRN 0, zeros).
fn write_midi_almanac(w: &mut BitWriter) {
    w.zeros(156);
}

/// Write the 38-bit reduced almanac block (invalid entry: PRN 0, zeros).
fn write_reduced_almanac(w: &mut BitWriter) {
    w.zeros(38);
}

/// Build the 486 pre-FEC bits (MesType + SOW + body + CRC-24Q).
pub fn build_bcnav3_message(
    eph: &BeidouEph,
    frame_index: i64,
    utc: &BdtUtc,
) -> [u8; B2B_INFO_BITS] {
    let message_type = message_type_for_index(frame_index);
    let mut w = BitWriter::new();
    w.u64(u64::from(message_type), 6);
    w.u64(frame_index.rem_euclid(604_800) as u64 & 0xf_ffff, 20); // SOW

    match message_type {
        10 => {
            w.zeros(4); // Rev
            write_ephemeris1(&mut w, eph);
            write_ephemeris2(&mut w, eph);
            w.zeros(1); // DIFi
            w.zeros(1); // SIFi
            w.zeros(1); // AIFi
            w.zeros(4); // SISMA
        }
        30 => {
            w.u64(u64::from(eph.bdt_week()) & 0x1fff, 13); // WN
            w.zeros(4); // Rev
            write_clock(&mut w, eph);
            w.i64(0, 12); // TGD_B2bI (not in RINEX 3 C records)
            write_iono(&mut w);
            write_bdt_utc(&mut w, utc);
            write_eop(&mut w);
            w.zeros(22); // SISAIoc
            w.zeros(5); // SISAIoe
            w.zeros(2); // HS (healthy)
        }
        40 => {
            write_bgto(&mut w);
            write_midi_almanac(&mut w);
            w.u64(u64::from(eph.bdt_week()) & 0x1fff, 13); // WNa
            w.zeros(8); // toa
            for _ in 0..5 {
                write_reduced_almanac(&mut w);
            }
            w.zeros(1); // Rev
        }
        _ => w.zeros(B2B_INFO_BITS - B2B_CRC_BITS - w.bits.len()),
    }

    debug_assert_eq!(w.bits.len(), B2B_INFO_BITS - B2B_CRC_BITS);
    let crc = crate::galileo::crc24(&w.bits, &[]);
    w.bits.extend_from_slice(&crc);

    let mut out = [0u8; B2B_INFO_BITS];
    out.copy_from_slice(&w.bits[..B2B_INFO_BITS]);
    out
}

/// GF(64) exponential/logarithm tables for the primitive polynomial
/// `x^6 + x + 1` (0x43), matching the B-CNAV3 field definition.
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

/// Generator matrix of the systematic B-CNAV3 LDPC(162,81) code over GF(64).
///
/// Row `i` maps the 81 information symbols to parity symbol `i`: each byte is
/// an element value 0..=63 stored as ASCII `'0'..='o'`.  The 81 rows are
/// concatenated, 81 symbols per row.  Reproduces the ICD Annex example.
const B2B_LDPC_GEN: &[u8] = concat!(
    "nXGb3[3O=iTXeNSoUElQT5ORV7NkfXXf4cY?je6GhghdCLgg`UViO>0DegkheCFEYO68^:@A\\kimGdkZZ",
    "ITMHn67]^=W_G6lbP_idWU]H7e6H>E8d?lS@@`eje2VA@`Uh9NL=LQhD`M9V`ZAc4]oGh2M5RTkgj:JXM",
    ">N:P]^LE_79\\]JPUZSjD9TfnS=_g5\\9;AE4E246o644HKd>D95:f:JDF87g>oKoXIWhfDJ7b^NN?DaT58",
    "XF5@>HmD3?VFg_ZCG`Ml^2DbKW_jieFl[[]\\1g^5^2dC\\J2QUEK?a=0Wg24dg3n`]DLA:T1IojGV5bj=S",
    "adnR`Yjl<21P5YFQkQ:81W6RjKYSgP18^l>l97KoKBB_;?WI=;]2]VIcTn=o73Hb?iS6IVnKYd\\Joh4UT",
    "FLeDZ2\\aCLMbZdDmQl[YMg=OlnJE6bb6BaGa`ZCeCSF?WmSYMkeLeo0I5SEF<W@AGOK=Yh;^2EL>e6Ek5",
    "1Em>DR]e`846DRK2Y2XW4@H>]_R:I64Pne;eTL_i_;;j\\liWd\\b8bNW9FmdiL<L=lQ:HWNm_REE[WU@BF",
    ":PQGcmDKOP?Yc>GFfiL1jl2BiT7hWYYW`KU7dcOQO[:oAF[[?aQPQ;0eE[h:cA]2UBXR1359IhP@QohaE",
    "[H=X1I9djGZHC:7E>b8OL\\dXSl:XBoHOA7V`FCL=L\\YE`C\\;@RSGTk0lC\\KYCmcbVd2iJ6F?U_>J=NXkW",
    "3o4]lU@LC4<:lU]6h6?Z<`XBdbCN[:<S1LML_Mb8bMM=g78Z<gEXERZKj4O8TDTG7Y3XZR4eUoonZ\\`[j",
    "H2od`^`iE2KN7Yd9;OA8KCihkceRgNNg3T>eb7SoEWHGl9WWD;o2iU0?=WRH7l_O>hSHmV<LMR21oGRnn",
    "7WYZK[6RFhLkG[2>4kMUL5RZJ8[Z<BWUQ2^==G8Y85a>=G5`j1HhHg0oG5:aGTPkbRf;jIeO3X4AYncme",
    "UYVH=m9O]cFM=ZHGnXb?FKgaXE]WCMFfLOJOP3SQS33:jGU?FCVYVZ?_63WUQjQNJ[Bg?ZcdmYYe?4KC6",
    "_a\\hETEfUgVaP4nMC;8IVof<1H4@eaae=:3QRPZ\\575BQS77OD1gY`0iP7>5PQN;3fZJKmd6l@gj\\B@FF",
    "7XeZK[6RFhLk;[2>J>MUL5RZ68[Z<BWUQ=^==G8Y8IaP=G5`:1HhHI`oGe:YGTPSbRf;`IeO3X4AYncme",
    "7?5@gG>[3?UFg_@JE`M:UBKb`WfjKFFTY[][1235327<\\J2:US5?5=:;42j7a\\nD]bLK:=RIGj?V5iBS4",
    "J6bKagc=_E[6DSAdR]5G7;=VH?S:UC6GneX<TDQb7;kd<l;B4YHE9N03D;FkD_L]X=QoWPmCh:R[bV:II",
    "Ul>ogO5ZMTBKIO39G9bFBV_o5<O=:KEFRZiZZm<L<88`P[VX?PDTDdX1m>?LmfjC[c]_Xd>aOl6NLQ;2>",
    "9Zhk]7]UY;HZinJB<>o\\HdU1^2nmDQZ\\_PaGViIhH?@RG8??=3^;X40Ei?N@iGS>aUIMc[jQ5m<ThRmLL",
    "h?ROMG`Lf9UAKG@cEc]TUXLO`3GbSFdTY[o[[n37322<[nX:C8595=:anRC7n\\<DJLjK:=RmG?P>7iBQR",
    "YXH2_[A=FeLB_I2bJ6K`Lc;Z6]Ff;BBUl=M=ia8H8aaPTbY`L<HXHI`9QafYGTGSMgR;`Iej[fXD`nc<Q",
    "`4m[SOSaZ4Xl>A[BFnR@fVacnUY7]ll]6;LYW>5mZ=`^kB==XFm4m90NJ=7`>kMnLc5`i8Hhj742m^7oo",
    "Hc3FkTZ<N5Sc\\TW`=@ADSo<F9MTFGCcDIWKUU\\J3Jo]`U\\oORb^5^j0M\\om]\\V[@h<e?RLnfEa=63_:jP",
    "EM=>8DdSQ^Gm8D>Z5Z2FGOaCBhD4TmGnbSASYAhJhAAU7HJFG7;^;<FkR=fJViV\\H3EaF<=hDMM_FlOTR",
    "YXH2_[A=8eLB_\\2bJ6K`Lc;Z6]Ff;BBUl=M=ia8H8aYPTba`L<HXHI`9QafYGTGSMgR;`Iej[fXD`nc<Q",
    "c[>NjAShkB6[o^PU3RO;6=haZQ^n5i[;K8mEXog>6C4UE2CDb@ZB:10doCV4oEHRmhgfLJ_i`n39>Yn77",
    "k`V=Bb4gUAYC;bme]eF7Y6l=4abK8Lj7XgdggJa?aOO1oM6P<o@A@_PZJV<?Jh13MlTcP_V[b`iN?ERGV",
    "Ggd?PCE:2nOaPCh^D^8KOo1?;UC@FaOm=:7:RNU[U77BLS[KOL\\n\\`KY>dM[NQNfSZG1K`dUCggjKeoA>",
    "PiGbe[3O=i`XeNbLUElQT5ORE7?kfXXf4cY?je=G=gPdCLgg`UGiG>0D]gkPeCFOYR6P^a@A\\kimGdkZ]",
    "ZSdV4WTE1O^S?XLGh=Po^fEV:eXV;iSo7LN5K?cdcfRG5?f\\3>FOFY0e?f_R?a9=NE8Q3HKlBjh[dkVYJ",
    "X@Sjh_m\\R?Veh_ZCKCclVNAjm^_LieVlH\\]\\Jg^5^ddnE;5Q4Ea?aTQW[S45gYg1;DLAQTS^_@G85bN=[",
    "7?5@gH>[3?UFg_@JE`M:UBDb`WfjiFFiY[][1g35327<\\J22US5?5=0;42j7g\\nD]bLK:NRIGj?V5ijS4",
    "T^UabLXBR\\F^QmH;`hifSlBan8maCM^f661ONQSUSl3;OQl?d<n\\V@08Qlk3Qj:h1BWg9ZN2Da`FU4a@c",
    "7WeZK[6RFhLk;[2>4kMUL5RZ68[Z<BWUQ2^==G8Y8Ia>=G5`:1HhHg`oGe:aGTPkbRf;`IeO3X4AYncme",
    "nJO;SeoN6OQ@SC;alaH]Q23AMX6`j@Q4GN9NU9\\R\\99fTVn]Qjg3gC]8BO`nRPRIVDm3]CO:eJJ=]L2jB",
    "e9<1YPY`4D[9fFLI=3\\C[h`jTgFKO99ONW_;mfA<bie@BIii>=TD`]0UfiKbfBZ3_jAlHckMGKD:<@K66",
    ":4H[>KS;YHXl>9[DFDRiXVe_nUY7olX?6;=;W=Z`Z==^dB`iXdmem9iNJH7`MkMaBc:ei9HhK442i]VoJ",
    "H2od`^`iE2KN7YX9;OA8KCihkcYRgNNg3T>eb7SoEWHGl9WWD;o2iU0?7WRB7l_O>hSHmV<LMR21oGRnn",
    "7WYZK[6RFhLk;[2>4kMUL5RZ68[Z<BWUQ2^==G8Y85a>=G5`j1HhHg`oGe:aGTPkbRf;jIeO3X4AYncme",
    "@R2OCa=8o63R9hjPgQcH]Z8;>FhUJTRH__B7E9V2]ZfP7KZ[lM>6d\\0A9ZGf9obQB8V:4YDTWUg32;U\\1",
    "nbZk3NKC@im2<N9oVoHQmg8kKTNSf2mQ[CYCCeTGThhFUDgM]U_i_:M7eZ]Ge4PjDO68M:ZANbBIGRa>c",
    "fURVO@_2NU]JOZVQ4YG7]b[mYiE^[JJ`F2n2:DNRNDfkdQD7]ARURa7=XD^fSd6>nmM[7aKo@^UcR`^AX",
    "UMVH9D9NSYiM=I\\knXbRiKN[gEIW4MM4LOJ]P=BV^3U:jG33FngYNZ0_=3W^=jQXJNBh?fcd1WYeV:WCC",
    "E`=C2DB[Q^GWaD>Z5W@nGK[CBhDCTm`nR>?SSVhJh<AZSVKFf7;^;3FkV=fAViU\\H[4aF<=N9MLdJlOe=",
    "2O1j?h47D13S?YjP>=C[3<:U=eDVJS3Ha7f7Kf]9]ffbMA2[3Jd:dY[`_1V2959ENk8:[Y1lhOO^[;<J_",
    "i?nAHGMm[1Q?Re;aF^Y4\\bmLlheAj@?4BB7NIR\\n\\b9aNRb]:Tl1gc0hRbW9R[f^7m`3oCI>_AFQnLAcO",
    "A:l[KJPbT>7UKJQRWRfh7`B[P2J\\3U7h?bZboE2k2mm8a]k<Sa6>6g<OilSkE9;H]Y\\B<gl2J:15k^Lni",
    "I\\UYQLb6R\\d^QmYP<hi9dEn4h8oaC^^Cj616NQRURlI>OPlldcU\\U@0GklaIVO:B14Wn9K]2`a\\FUCack",
    "HaPFYT6UN5SCYTW`9`AOS:?FZJTeGCSD8U]Ug\\J3J]][bh3OSb^5^LOMIPm3\\V\\nh<e?OLPJTaaiO_:jI",
    "AC`4M6R5@ChTMK4Wd<fSZU5]<I\\_oTTokJj\\aM@`@QA3;WQQhd`C`b0B1Q_AM;^5j]7FSVYgO_CX`3_H1",
    "8A1cXiW4:3PAULM@ja?<gE4c7;Lc=`A<fM9R[Ug1gEK@RUEdN_J3JF0;UEZKUSIa94C52e[Bb^j21TcFQ",
    "X@SZh_:\\R?Veh_ZCKC>QVNAjm^RLieVlH\\d\\Jd^5^ddnE;5QVEa?aTQW[S45gYg1;9XAQTSU_@@8QbNi[",
    "LlD3hShC<lBKIj3[G5gen;C=_JM]QKKQRZbM4IcD<8L`f[88BGDlDd0\\@8]LIfm5b=cLXF>Wi]lND`]::",
    ";O9QWiCTIK\\O1i`FScd_\\kTQo5iQVjO_<`2nn1595k6Fn1kN[H?K?P0@1ke61gDc^T=][GU4XASB98fPU",
    ";O9QWiCTIK\\c]i`FScd_\\kTQo5iQVjO_<`2nn1595k6Fn1kN[H?K?EN@1ke61gDc^T=][GU4XASB98fPU",
    "9kL6bncGjLTfb[6B^B]CTFMm:HjIDfT\\7G@G8@HhH@@S3EhCT3XMX[CKPLNhi_iVEJ9MC[L=nkklC1FDP",
    "?`@mN2N3a`WL;9AM]4B5WR3KcfUTELLEXgFU^;l@aO?1hMOOY]@`3_0>;OT?;hJ4FKl?P7V\\dT`H@1T88",
    "_97?nPM4ZfIdnQ?]8A^>IWE6AaZORdI=\\4o4DXl<lXXe[1_>IR797Q>JCfO_<[<LoijE>QfmP99U>SWRC",
    "8A1^XiX4n3gAULl@_ah<gk4T7;Lc=AA=Sf9R[UC1KEKmR\\EEN_73JF0YUEcKURIa94C52e:Bbc3P1mcQQ",
    "EM=C2DB[Q^GWaD>Z5W@nGK[CBhDCTm`nRS?SSVhJh<AUSVKFf7;^;<FkV=fAViU\\H[4aF<=N9MLdJlOe=",
    "FLeDZ2\\aC;MbZdDmQl[YMg=OlnJE=bb]BaGa`SCeCSF?WmSYMkeLeoYI5SEF@W@AGOK=Yo;^2EL>e6gk5",
    "ODZIPd\\^WmBDk?Un9[NaBj^ACR?lKYDa2heXMk3ZBjLnX>j_HcCmf70:kjgLkX;[e^34G58YFl9oZAlEE",
    "_hF@E4kQdgj;G4XM1M^Ij7J@kV4neWaITQ3QQPV\\V55NDi7A>DYgYmAHPF>\\P=NRifZJAmF64hCL\\<]`F",
    "MQKcZ;Z_9]?Q38CjVF@b?m_H2`8PY<QbJD6173GK?>:j15>>nX2]AS0a3>L:31lF6_Gdfi[<kPVgKTP\\\\",
    "FR91=aV;bfKUdaS\\m\\[MKe;1V:aZ?gnMco4oo2:B:<<X`2elY`NfN^lP29YB2]XkO;JIl^98aR5TB@_39",
    "JM;>8DdSQ=Gm81>H5B2FGOaCB6Q4ammnbS@SYAh;hAJUiHJFGT;M;<FoRA4JViV\\@3[aF<=PD4M_FlOTR",
    "l53a\\8k<15Rc\\Tagb@;DJ><_@MBFGccGVIKBn\\e31ol4UgooRb353j0hmoFl\\U[<K_el6:NfEF5S34FPP",
    "C\\:gL`iX7N?\\]MGV^SUk?4Xgf=MgaY\\kEGIKK]O:O4[VK]419ZQNQJ0=]48[]AoSIXhR9;2bmP^D:WlJ5",
    "4GahC>1A5P@HC>_8R8DJ@3Shbj>XWH@6mA\\AF\\jQj\\\\]feQJ@f=P=kJTKaEQc`cde24SJkaj>GGZJB3WK",
    ";O9QWiCTIK\\c]i`FScd_\\kTQC5iQVjO_<`2nn1595G6Fn1kN[H?K?EN@1Ue61gDc^T=]NGU4XASB98fPU",
    "Y5Na\\=kIBNRc\\jaAbA;6R>9d@MBFPcRLVIoIno1[1oo4igl6Ri393j6hmNFl[U[<g_e96jNf=55S6G>Pm",
    ";>k:F?FYX>2IEJMoaNdh2jY^WOJ[3II39iZ=HE\\km`;Vbo``_ak>Yn0]E`[mEb8NZ^\\BegTG@[>7kV[ll",
    "fL;8[2lKJjMT=2D_Q_G]MRK8lC28kbi]BaPaa@CFCSS?a@RY7:ejeoY<@;7F@W?AmKE=Yo;3NLX\\F6gH;",
    "JM;>8DdSQ=Gm8<>H5B2FGOaCB6Q4TmmnbS@SYAh;hAAUiHJFGT;M;<FoRA4JViV\\@3[aF<=PDMM_FlOTR",
    "WP]FmMmbKdAP5H2=Yj`EA4bX6CHShPPE^l:395i]ABN_3?BB1k6dcV0@5BTN537j:biOI8nD>SdJ]_Sgg",
    "i?nAHGMm[1Q?Re;aF^Y4\\bmAlheAj@?4B;7NIR\\n\\b9aNRb]:Tl1gc0hRbW9RPf^7m`3oCI>_JFQnLAcO",
    "7XeZ_[6=FhLB_[2>J>MULc;Z68[f<BLUl=a=iG8Y8aaP1bY`:1HhHI`oQe:YGTGSbRf;`Ie8[XXDYncmQ",
    "fURVOe_2NU]JOZVQ4YG7]b>mYiE^`JJ`F2nE:ONRNDfkdQDD]ARURa0=XD^fOd6>nmM[79Ko<^UcR`^AX",
    "Gb_9<N^CTbm2<P9DVK3Mma8SK5@6822R[CHCL<T_ThGF4DhMmf_b_:01ch6G74ejHSO8M:Z`N6bI_R6fc",
    "egNSTC8k:RAgdWiYaV=>Q<kZIGWJ@Eg>oo[]6dQNQ<nY]O<3KmIRP^0Gd<Hnd:2V[k;UlM9E4JaANZJ^?",
    ":4H_RKn;YCXl>K[DFDL?XQe_nZKcolX?6;j;WMZ`Z==^dBQi1dmCm9iIJH1`MkAaB57ei9HgK4E2`]VbJ",
)
.as_bytes();

/// Compute the 81 parity symbols for one 81-symbol information block.
pub fn ldpc_parity(info: &[u8; B2B_INFO_SYMBOLS]) -> [u8; B2B_INFO_SYMBOLS] {
    let mut parity = [0u8; B2B_INFO_SYMBOLS];
    for (i, slot) in parity.iter_mut().enumerate() {
        let row = &B2B_LDPC_GEN[i * B2B_INFO_SYMBOLS..(i + 1) * B2B_INFO_SYMBOLS];
        let mut acc = 0u8;
        for (&g, &x) in row.iter().zip(info.iter()) {
            acc ^= gf64_mul(g - b'0', x);
        }
        *slot = acc;
    }
    parity
}

/// Systematic LDPC(162,81) encoding: `[info, parity]`.
pub fn ldpc_encode(info: &[u8; B2B_INFO_SYMBOLS]) -> [u8; B2B_CODE_SYMBOLS] {
    let mut code = [0u8; B2B_CODE_SYMBOLS];
    code[..B2B_INFO_SYMBOLS].copy_from_slice(info);
    code[B2B_INFO_SYMBOLS..].copy_from_slice(&ldpc_parity(info));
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

/// Build the complete 1000-bit frame (header + LDPC code) for a frame index.
pub fn build_bcnav3_frame(
    eph: &BeidouEph,
    frame_index: i64,
    utc: &BdtUtc,
) -> [u8; B2B_FRAME_SYMBOLS] {
    let message = build_bcnav3_message(eph, frame_index, utc);
    let mut info = [0u8; B2B_INFO_SYMBOLS];
    for (i, slot) in info.iter_mut().enumerate() {
        *slot = bits_to_u8(&message[i * 6..i * 6 + 6]);
    }
    let code = ldpc_encode(&info);
    let mut frame = [0u8; B2B_FRAME_SYMBOLS];
    write_bits_msb(&mut frame[..B2B_PREAMBLE_BITS], u64::from(B2B_PREAMBLE), 16);
    write_bits_msb(
        &mut frame[B2B_PREAMBLE_BITS..B2B_PREAMBLE_BITS + B2B_PRN_BITS],
        u64::from(eph.svid & 0x3f),
        6,
    );
    // The 6 reserved bits stay zero.
    let start = B2B_PREAMBLE_BITS + B2B_PRN_BITS + B2B_RESERVED_BITS;
    for (i, &symbol) in code.iter().enumerate() {
        let offset = start + i * 6;
        write_bits_msb(&mut frame[offset..offset + 6], u64::from(symbol), 6);
    }
    frame
}

/// Per-satellite B-CNAV3 symbol generator with a small contiguous cache.
#[derive(Clone, Debug)]
pub struct Bcnav3Message {
    eph: BeidouEph,
    utc: BdtUtc,
    cache: Option<Cache>,
}

#[derive(Clone, Debug)]
struct Cache {
    start: i64,
    frames: usize,
    bits: Vec<u8>,
}

const CACHE_FRAMES: usize = 4;

impl Bcnav3Message {
    pub fn new(eph: BeidouEph, utc: BdtUtc) -> Self {
        Self {
            eph,
            utc,
            cache: None,
        }
    }

    /// B-CNAV3 channel symbol (0/1) covering GPS-scale absolute time `t_abs`.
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
        let within_frame = sow - frame as f64 * B2B_FRAME_SECONDS;
        let index = ((within_frame * B2B_SYMBOL_RATE) + 1e-9)
            .floor()
            .clamp(0.0, (B2B_FRAME_SYMBOLS - 1) as f64) as usize;
        let offset = (frame - cache.start) as usize;
        cache.bits[offset * B2B_FRAME_SYMBOLS + index]
    }

    /// Channel symbol as `+1`/`-1` (logical 0 -> +1, logical 1 -> -1).
    ///
    /// B2b has no secondary code, so this is also the data sign.
    pub fn symbol_sign(&mut self, t_abs: f64) -> f64 {
        if self.symbol_at(t_abs) == 0 {
            1.0
        } else {
            -1.0
        }
    }

    fn rebuild(&mut self, start: i64) {
        let mut bits = Vec::with_capacity(CACHE_FRAMES * B2B_FRAME_SYMBOLS);
        for frame in start..start + CACHE_FRAMES as i64 {
            bits.extend_from_slice(&build_bcnav3_frame(&self.eph, frame, &self.utc));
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
    use crate::bcnav3_decode::{decode_frame, DecodeError};
    use crate::time::GpsTime;

    fn sample_eph() -> BeidouEph {
        let week = 2446;
        BeidouEph {
            svid: 30,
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
    fn gf64_field_properties() {
        assert_eq!(gf64_mul(0, 42), 0);
        assert_eq!(gf64_mul(1, 42), 42);
        assert_eq!(gf64_mul(2, 3), 6);
        assert_eq!(gf64_mul(2, 32), 3);
        assert_eq!(gf64_mul(63, 63), 42);
        for a in 1..64u8 {
            for b in 1..64u8 {
                assert_eq!(gf64_mul(a, b), gf64_mul(b, a));
                assert_ne!(gf64_mul(a, b), 0);
            }
        }
    }

    #[test]
    fn icd_encoding_example() {
        // BDS-SIS-ICD-B2b-1.0 Annex: 81 information symbols -> 162 symbols.
        const INFO: [u8; 81] = [
            10, 50, 19, 33, 10, 38, 16, 41, 44, 47, 28, 5, 14, 58, 9, 52, 34, 63, 5, 28, 6, 61, 0,
            49, 52, 55, 5, 25, 16, 51, 27, 58, 11, 16, 9, 8, 55, 37, 35, 9, 54, 39, 22, 32, 25, 4,
            15, 7, 11, 15, 26, 3, 57, 60, 31, 31, 21, 57, 23, 7, 49, 24, 15, 25, 6, 8, 60, 61, 36,
            3, 15, 22, 52, 0, 2, 10, 41, 46, 41, 28, 35,
        ];
        const PARITY: [u8; 81] = [
            36, 46, 57, 0, 55, 1, 22, 45, 50, 9, 27, 9, 26, 3, 11, 41, 21, 31, 13, 43, 30, 13, 61,
            31, 20, 8, 6, 36, 3, 45, 12, 57, 59, 23, 10, 43, 45, 63, 1, 60, 15, 47, 10, 6, 40, 56,
            24, 2, 19, 19, 46, 43, 19, 61, 26, 1, 7, 61, 11, 55, 48, 43, 49, 44, 50, 27, 31, 27,
            12, 60, 51, 58, 15, 6, 29, 61, 39, 38, 5, 53, 34,
        ];
        assert_eq!(ldpc_parity(&INFO), PARITY);
    }

    #[test]
    fn preamble_prn_and_crc_are_present() {
        let eph = sample_eph();
        let utc = BdtUtc::from_leap_seconds(18, eph.bdt_week(), 100_200.0);
        let frame = build_bcnav3_frame(&eph, 100, &utc);
        let preamble = frame[..16]
            .iter()
            .fold(0u32, |acc, &b| (acc << 1) | u32::from(b));
        assert_eq!(preamble, B2B_PREAMBLE);
        assert_eq!(B2B_PREAMBLE, 0xeb90);
        let message = build_bcnav3_message(&eph, 100, &utc);
        let crc = crate::galileo::crc24(&message[..B2B_INFO_BITS - B2B_CRC_BITS], &[]);
        assert_eq!(&message[B2B_INFO_BITS - B2B_CRC_BITS..], &crc[..]);
        assert_eq!(
            frame[16..22].iter().fold(0u8, |a, &b| (a << 1) | b),
            eph.svid
        );
    }

    #[test]
    fn every_message_type_round_trips() {
        let eph = sample_eph();
        let utc = BdtUtc::from_leap_seconds(18, eph.bdt_week(), 100_200.0);
        let mut seen = std::collections::HashSet::new();
        for frame_index in 0..6i64 {
            let frame = build_bcnav3_frame(&eph, frame_index, &utc);
            let decoded = decode_frame(&frame).unwrap();
            assert_eq!(decoded.prn, eph.svid);
            assert_eq!(decoded.message_type, message_type_for_index(frame_index));
            assert_eq!(decoded.sow, frame_index as u32);
            seen.insert(decoded.message_type);
        }
        assert_eq!(seen, [10u8, 30, 40].into_iter().collect());
    }

    #[test]
    fn decoded_ephemeris_and_clock_survive_quantisation() {
        let eph = sample_eph();
        let utc = BdtUtc::from_leap_seconds(18, eph.bdt_week(), 100_200.0);
        // MT10 at frame 0.
        let decoded = decode_frame(&build_bcnav3_frame(&eph, 0, &utc)).unwrap();
        let info = &decoded.info_bits;
        // Body starts after MesType (6) + SOW (20): Rev(4) then Ephemeris I.
        let toe = bits_to_u64(&info[30..41]) as i64;
        assert_eq!(toe, time_count(eph.toe) as i64);
        let sat_type = bits_to_u64(&info[41..43]);
        assert_eq!(sat_type, 0b11); // MEO
        let delta_a = signed(&info[43..69]) as f64 * 2f64.powi(-9);
        let expected = eph.sqrt_a * eph.sqrt_a - A_REF_MEO;
        assert!((delta_a - expected).abs() < 1.0);
        let m0 = signed(&info[69 + 25 + 17 + 23..69 + 25 + 17 + 23 + 33]) as f64
            * 2f64.powi(-32)
            * std::f64::consts::PI;
        assert!((m0 - eph.m0).abs() < 1e-7);

        // MT30 at frame 1.
        let decoded = decode_frame(&build_bcnav3_frame(&eph, 1, &utc)).unwrap();
        let info = &decoded.info_bits;
        let wn = bits_to_u64(&info[26..39]);
        assert_eq!(wn, u64::from(eph.bdt_week()));
        // Rev(4) -> Clock at bit 43: toc(11), a0(25), a1(22), a2(11).
        let toc = bits_to_u64(&info[43..54]) as i64;
        assert_eq!(toc, time_count(eph.toc) as i64);
        let af0 = signed(&info[54..79]) as f64 * 2f64.powi(-34);
        assert!((af0 - eph.af0).abs() < 2f64.powi(-34));
        let af1 = signed(&info[79..101]) as f64 * 2f64.powi(-50);
        assert!((af1 - eph.af1).abs() < 2f64.powi(-50));
        // BDT-UTC block starts at 43+69+12+74 = 198.
        let dt_ls = signed(&info[198 + 16 + 13 + 7..198 + 16 + 13 + 7 + 8]);
        assert_eq!(dt_ls, 18);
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
    fn sow_is_a_one_second_count() {
        let week = 2446.0 * 604_800.0;
        // 100 s of GPS time is 86 s of BDT, i.e. frame 86.
        assert_eq!(frame_index_at(week + 100.0), 86);
        let eph = sample_eph();
        let utc = BdtUtc::from_leap_seconds(18, eph.bdt_week(), 86.0);
        let message = build_bcnav3_message(&eph, 86, &utc);
        assert_eq!(bits_to_u64(&message[6..26]), 86);
    }

    #[test]
    fn symbols_are_held_for_one_millisecond() {
        let eph = sample_eph();
        let utc = BdtUtc::from_leap_seconds(18, eph.bdt_week(), 100_010.0);
        let mut msg = Bcnav3Message::new(eph, utc);
        let t0 = 2446.0 * 604_800.0 + 100_010.0;
        let a = msg.symbol_at(t0);
        assert_eq!(msg.symbol_at(t0 + 0.0009), a);
        let mut changed = false;
        for k in 1..1000 {
            if msg.symbol_at(t0 + k as f64 * 0.001) != a {
                changed = true;
                break;
            }
        }
        assert!(changed, "B-CNAV3 symbols never changed over a frame");
    }

    #[test]
    fn corrupted_frames_are_rejected() {
        let eph = sample_eph();
        let utc = BdtUtc::from_leap_seconds(18, eph.bdt_week(), 100_200.0);
        let frame = build_bcnav3_frame(&eph, 0, &utc);
        let mut bad = frame;
        bad[100] ^= 1;
        assert!(decode_frame(&bad).is_err());

        let mut bad_preamble = frame;
        bad_preamble[0] ^= 1;
        assert_eq!(decode_frame(&bad_preamble), Err(DecodeError::Preamble));
    }
}
