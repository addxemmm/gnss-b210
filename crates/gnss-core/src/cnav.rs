//! GPS CNAV navigation message encoding (L5 / L2C payload).
//!
//! Clean-room implementation from IS-GPS-705J Appendix II (message content)
//! and §3.3.3 (FEC, 6 s messages, 100 sps).  A CNAV message is 300 bits:
//!
//! ```text
//!   1..=8    preamble 0x8B
//!   9..=14   PRN
//!  15..=20   message type
//!  21..=37   TOW count (17 bits, LSB = 6 s, time of the *next* message)
//!  38        alert flag
//!  39..=276  message-type specific payload
//! 277..=300  CRC-24Q over bits 1..=276
//! ```
//!
//! The 300 bits are convolutionally encoded at rate 1/2 (K=7, G1=171o,
//! G2=133o) into 600 symbols (100 sps).  Encoding is continuous across message
//! boundaries; there are no tail bits and no block interleaver (unlike the
//! Galileo I/NAV).  Each 10 ms symbol is further multiplied by the I5 NH10 code
//! (or by the Q5 NH20 code on the pilot channel).

use crate::gps_l5_codes::L5I_NH10;
use crate::rinex::{Ephemeris, IonoParams, UtcParams};

/// Bits in one CNAV message including CRC.
pub const CNAV_BITS: usize = 300;
/// Payload/C RC-input bits.
pub const CNAV_DATA_BITS: usize = 276;
/// CRC-24Q bits.
pub const CNAV_CRC_BITS: usize = 24;
/// FEC symbols in one message.
pub const CNAV_SYMBOLS: usize = 600;
/// Message duration (s).
pub const CNAV_MESSAGE_SECONDS: f64 = 6.0;
/// Symbol rate (symbol/s).
pub const CNAV_SYMBOL_RATE: f64 = 100.0;
/// CNAV preamble.
pub const CNAV_PREAMBLE: u8 = 0x8b;

/// Framing of one CNAV stream.
///
/// The 300-bit message and the rate-1/2 code are common to L5 and L2C; only
/// the message duration (6 s vs 12 s) and therefore the symbol rate (100 sps
/// vs 50 sps) differ.  The TOW count LSB is 6 s on both signals (IS-GPS-200M
/// Appendix III: TOW count x 6 = SV time at the start of the next message).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CnavTiming {
    /// Seconds per 300-bit message.
    pub message_seconds: f64,
    /// Channel symbols per second (600 symbols per message).
    pub symbol_rate: f64,
    /// TOW-count LSB in seconds.
    pub tow_lsb: f64,
}

/// L5 CNAV: 300 bits / 6 s, 100 sps.
pub const CNAV_L5_TIMING: CnavTiming = CnavTiming {
    message_seconds: 6.0,
    symbol_rate: 100.0,
    tow_lsb: 6.0,
};

/// L2C CNAV: 300 bits / 12 s, 50 sps (one symbol per 20 ms CM period).
pub const CNAV_L2C_TIMING: CnavTiming = CnavTiming {
    message_seconds: 12.0,
    symbol_rate: 50.0,
    tow_lsb: 6.0,
};

/// Semi-major-axis reference used by MT10 (IS-GPS-200M Table 30-I).
pub const CNAV_A_REF: f64 = 26_559_710.0;
/// Omega-dot reference used by MT11 (semicircles/s).
pub const CNAV_OMEGA_DOT_REF: f64 = -2.6e-9;

/// Ten-message (60 s) broadcast cycle.  MT10/MT11 are repeated so a receiver
/// starting anywhere collects a complete ephemeris within one cycle; MT30 and
/// MT33 provide the clock/group-delay and UTC sets.
pub const CNAV_CYCLE: [u8; 10] = [10, 11, 30, 10, 11, 33, 10, 11, 30, 33];

/// Message type for a 6-second message index (absolute GPS time / 6 s).
pub fn message_type_for_index(index: i64) -> u8 {
    CNAV_CYCLE[index.rem_euclid(CNAV_CYCLE.len() as i64) as usize]
}

/// 17-bit TOW count for the message starting at absolute GPS time `t_abs`.
///
/// The count is the SV time at the start of the *next* message divided by the
/// 6 s LSB.  With 12 s L2C messages the count therefore advances by two each
/// message (it stays even), exactly as broadcast by the SV.
pub fn cnav_tow_count(t_abs: f64, timing: CnavTiming) -> u32 {
    let week = (t_abs / 604_800.0).floor();
    let sow = t_abs - week * 604_800.0;
    let step = (timing.message_seconds / timing.tow_lsb).round() as i64;
    let count = ((sow / timing.message_seconds).floor() as i64 + 1) * step;
    count.rem_euclid(100_800) as u32
}

/// A simple MSB-first bit writer for the 276-bit payload.
struct BitWriter {
    bits: Vec<u8>,
}

impl BitWriter {
    fn new(capacity: usize) -> Self {
        Self {
            bits: Vec::with_capacity(capacity),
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
        self.u64(value.rem_euclid(1i64 << n) as u64, n);
    }

    fn zeros(&mut self, n: usize) {
        self.bits.resize(self.bits.len() + n, 0);
    }
}

fn quantize(value: f64, lsb: f64) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    (value / lsb).round() as i64
}

/// Build one 300-bit CNAV message (payload + CRC) for `message_type`.
///
/// `tow_count` is the transmitted 17-bit TOW count, i.e. the GPS second of
/// week at the start of the *next* 6 s message divided by 6.
#[allow(clippy::too_many_arguments)]
pub fn build_cnav_message(
    eph: &Ephemeris,
    utc: &UtcParams,
    iono: &IonoParams,
    week: i32,
    message_type: u8,
    tow_count: u32,
) -> [u8; CNAV_BITS] {
    let mut w = BitWriter::new(CNAV_DATA_BITS);
    w.u64(u64::from(CNAV_PREAMBLE), 8);
    w.u64(u64::from(eph.prn) & 0x3f, 6);
    w.u64(u64::from(message_type) & 0x3f, 6);
    w.u64(u64::from(tow_count) & 0x1ffff, 17);
    w.bit(0); // alert flag

    let toe_s = eph.toe.tow.rem_euclid(604_800.0);
    let toe_q = (toe_s / 300.0).round() as u32;
    let top_q = toe_q;
    let toc_s = eph.toc.tow.rem_euclid(604_800.0);
    let toc_q = (toc_s / 300.0).round() as u32;
    let a = eph.sqrt_a * eph.sqrt_a;

    match message_type {
        10 => {
            w.u64(week.rem_euclid(8192) as u64, 13); // WN
            w.u64(0, 3); // L5 / L2 / L1 health
            w.u64(u64::from(top_q) & 0x7ff, 11); // top
            w.u64(0, 5); // URAED index
            w.u64(u64::from(toe_q) & 0x7ff, 11); // toe
            w.i64(quantize(a - CNAV_A_REF, 2f64.powi(-9)), 26); // delta A
            w.i64(0, 25); // Adot
            w.i64(
                quantize(eph.delta_n / std::f64::consts::PI, 2f64.powi(-44)),
                17,
            );
            w.i64(0, 23); // delta n dot
            w.i64(quantize(eph.m0 / std::f64::consts::PI, 2f64.powi(-32)), 33);
            w.u64(quantize(eph.e, 2f64.powi(-34)).max(0) as u64, 33);
            w.i64(
                quantize(eph.omega / std::f64::consts::PI, 2f64.powi(-32)),
                33,
            );
            w.bit(0); // integrity status flag
            w.bit(0); // L2C phasing flag
            w.zeros(3); // reserved
        }
        11 => {
            w.u64(u64::from(toe_q) & 0x7ff, 11); // toe
            w.i64(
                quantize(eph.omega0 / std::f64::consts::PI, 2f64.powi(-32)),
                33,
            );
            w.i64(quantize(eph.i0 / std::f64::consts::PI, 2f64.powi(-32)), 33);
            w.i64(
                quantize(
                    eph.omega_dot / std::f64::consts::PI - CNAV_OMEGA_DOT_REF,
                    2f64.powi(-44),
                ),
                17,
            ); // delta omega dot
            w.i64(
                quantize(eph.idot / std::f64::consts::PI, 2f64.powi(-44)),
                15,
            );
            w.i64(quantize(eph.cis, 2f64.powi(-30)), 16);
            w.i64(quantize(eph.cic, 2f64.powi(-30)), 16);
            w.i64(quantize(eph.crs, 2f64.powi(-8)), 24);
            w.i64(quantize(eph.crc, 2f64.powi(-8)), 24);
            w.i64(quantize(eph.cus, 2f64.powi(-30)), 21);
            w.i64(quantize(eph.cuc, 2f64.powi(-30)), 21);
            w.zeros(7); // reserved
        }
        30 => {
            w.u64(u64::from(top_q) & 0x7ff, 11);
            w.u64(0, 5); // URA NED0
            w.u64(0, 3); // URA NED1
            w.u64(0, 3); // URA NED2
            w.u64(u64::from(toc_q) & 0x7ff, 11); // toc
            w.i64(quantize(eph.af0, 2f64.powi(-35)), 26);
            w.i64(quantize(eph.af1, 2f64.powi(-48)), 20);
            w.i64(quantize(eph.af2, 2f64.powi(-60)), 10);
            w.i64(quantize(eph.tgd, 2f64.powi(-35)), 13); // TGD
            w.i64(0, 13); // ISC L1
            w.i64(0, 13); // ISC L2
            w.i64(0, 13); // ISC L5I
            w.i64(0, 13); // ISC L5Q
            for (i, lsb) in [
                2f64.powi(-30),
                2f64.powi(-27),
                2f64.powi(-24),
                2f64.powi(-24),
            ]
            .iter()
            .enumerate()
            {
                w.i64(quantize(iono.alpha[i], *lsb), 8);
            }
            for (i, lsb) in [2f64.powi(11), 2f64.powi(14), 2f64.powi(16), 2f64.powi(16)]
                .iter()
                .enumerate()
            {
                w.i64(quantize(iono.beta[i], *lsb), 8);
            }
            w.u64((week.rem_euclid(256)) as u64, 8); // WNop
            w.zeros(12); // reserved
        }
        33 => {
            w.u64(u64::from(top_q) & 0x7ff, 11);
            w.u64(0, 5); // URA NED0
            w.u64(0, 3); // URA NED1
            w.u64(0, 3); // URA NED2
            w.u64(u64::from(toc_q) & 0x7ff, 11); // toc
            w.i64(quantize(eph.af0, 2f64.powi(-35)), 26);
            w.i64(quantize(eph.af1, 2f64.powi(-48)), 20);
            w.i64(quantize(eph.af2, 2f64.powi(-60)), 10);
            w.i64(quantize(utc.a0, 2f64.powi(-35)), 16);
            w.i64(quantize(utc.a1, 2f64.powi(-51)), 13);
            w.i64(0, 7); // A2 unavailable in the RINEX header
            w.i64(i64::from(utc.dt_ls), 8);
            w.u64(u64::from(utc.tot / 16), 16);
            w.u64(u64::from(utc.wn_t) & 0x1fff, 13);
            w.u64(u64::from(utc.wn_lsf) & 0x1fff, 13);
            w.u64(u64::from(utc.dn.clamp(0, 15) as u8), 4);
            w.i64(i64::from(utc.dt_lsf), 8);
            w.zeros(51); // reserved
        }
        _ => {
            // Default message type 0: alternating ones and zeros.
            for i in 0..(CNAV_DATA_BITS - w.bits.len()) {
                w.bit(if i % 2 == 0 { 1 } else { 0 });
            }
        }
    }

    debug_assert_eq!(w.bits.len(), CNAV_DATA_BITS);
    let mut payload = [0u8; CNAV_DATA_BITS];
    payload.copy_from_slice(&w.bits[..CNAV_DATA_BITS]);
    let crc = crate::galileo::crc24(&payload, &[]);
    let mut out = [0u8; CNAV_BITS];
    out[..CNAV_DATA_BITS].copy_from_slice(&payload);
    out[CNAV_DATA_BITS..].copy_from_slice(&crc);
    out
}

/// Rate-1/2, K=7 convolutional encoder used by CNAV (continuous state).
///
/// Unlike the Galileo I/NAV encoder, the CNAV G2 branch is *not* inverted.
/// `state` carries the last six input bits across message boundaries.
pub fn cnav_conv_encode(input: &[u8], state: &mut u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() * 2);
    for &b in input {
        let reg = (*state | ((b as u16 & 1) << 6)) & 0x7f;
        let g1 = (reg & 0o171).count_ones() & 1;
        let g2 = (reg & 0o133).count_ones() & 1;
        out.push(g1 as u8);
        out.push(g2 as u8);
        *state = (reg >> 1) & 0x3f;
    }
    out
}

/// Per-satellite CNAV symbol generator with a contiguous message cache.
#[derive(Clone, Debug)]
pub struct CnavMessage {
    eph: Ephemeris,
    utc: UtcParams,
    iono: IonoParams,
    timing: CnavTiming,
    cache: Option<Cache>,
}

#[derive(Clone, Debug)]
struct Cache {
    start_index: i64,
    messages: usize,
    symbols: Vec<u8>,
}

const CACHE_MESSAGES: usize = 12;

impl CnavMessage {
    /// L5 CNAV generator (6 s messages, 100 sps).
    pub fn new(eph: Ephemeris, utc: UtcParams, iono: IonoParams) -> Self {
        Self::with_timing(eph, utc, iono, CNAV_L5_TIMING)
    }

    /// CNAV generator with an explicit framing (L5 or L2C).
    pub fn with_timing(
        eph: Ephemeris,
        utc: UtcParams,
        iono: IonoParams,
        timing: CnavTiming,
    ) -> Self {
        Self {
            eph,
            utc,
            iono,
            timing,
            cache: None,
        }
    }

    /// Framing in use (for tests and manifest bookkeeping).
    pub fn timing(&self) -> CnavTiming {
        self.timing
    }

    /// Encoded symbol (0/1) for the navigation symbol covering absolute GPS
    /// time `t_abs`.  L5 symbols are 10 ms long, L2C symbols 20 ms.
    pub fn symbol_at(&mut self, t_abs: f64) -> u8 {
        let message = (t_abs / self.timing.message_seconds).floor() as i64;
        let rebuild = match &self.cache {
            Some(c) => message < c.start_index || message >= c.start_index + c.messages as i64,
            None => true,
        };
        if rebuild {
            self.rebuild(message - 1);
        }
        let cache = self.cache.as_ref().unwrap();
        let offset = (message - cache.start_index) as usize;
        let within = ((t_abs - message as f64 * self.timing.message_seconds)
            * self.timing.symbol_rate)
            .floor()
            .clamp(0.0, (CNAV_SYMBOLS - 1) as f64) as usize;
        cache.symbols[offset * CNAV_SYMBOLS + within]
    }

    /// Navigation symbol as `+1`/`-1` (no NH overlay).
    pub fn symbol_sign(&mut self, t_abs: f64) -> f64 {
        if self.symbol_at(t_abs) == 0 {
            1.0
        } else {
            -1.0
        }
    }

    /// Data-channel sign including the I5 NH10 overlay (one chip per 1 ms).
    pub fn data_sign(&mut self, t_abs: f64) -> f64 {
        let bit = self.symbol_at(t_abs);
        let ms = (t_abs * 1000.0).floor() as i64;
        let nh = L5I_NH10[ms.rem_euclid(10) as usize];
        if bit == 0 {
            f64::from(nh)
        } else {
            -f64::from(nh)
        }
    }

    fn rebuild(&mut self, start_index: i64) {
        let mut state = 0u16;
        let mut symbols = Vec::with_capacity(CACHE_MESSAGES * CNAV_SYMBOLS);
        for index in start_index..start_index + CACHE_MESSAGES as i64 {
            let t = index as f64 * self.timing.message_seconds;
            let week = (t / 604_800.0).floor() as i32;
            let message_type = message_type_for_index(index);
            let tow_count = cnav_tow_count(t, self.timing);
            let message = build_cnav_message(
                &self.eph,
                &self.utc,
                &self.iono,
                week,
                message_type,
                tow_count,
            );
            let encoded = cnav_conv_encode(&message, &mut state);
            debug_assert_eq!(encoded.len(), CNAV_SYMBOLS);
            symbols.extend_from_slice(&encoded);
        }
        self.cache = Some(Cache {
            start_index,
            messages: CACHE_MESSAGES,
            symbols,
        });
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

    fn bits_of(word: &[u8], start: usize, len: usize) -> u32 {
        word[start..start + len]
            .iter()
            .fold(0u32, |acc, &b| (acc << 1) | u32::from(b))
    }

    #[test]
    fn header_and_tow_are_encoded() {
        let eph = sample_eph();
        let bits = build_cnav_message(&eph, &utc(), &iono(), 2190, 10, 86_401);
        assert_eq!(bits_of(&bits, 0, 8), u32::from(CNAV_PREAMBLE));
        assert_eq!(bits_of(&bits, 8, 6), u32::from(eph.prn));
        assert_eq!(bits_of(&bits, 14, 6), 10);
        assert_eq!(bits_of(&bits, 20, 17), 86_401);
        assert_eq!(bits[37], 0); // alert
    }

    #[test]
    fn crc24q_covers_the_first_276_bits() {
        let eph = sample_eph();
        for message_type in [10u8, 11, 30, 33] {
            let bits = build_cnav_message(&eph, &utc(), &iono(), 2190, message_type, 1000);
            let payload = &bits[..CNAV_DATA_BITS];
            let crc = crate::galileo::crc24(payload, &[]);
            assert_eq!(&bits[CNAV_DATA_BITS..], &crc[..], "MT{message_type} CRC");
            // Any single-bit flip in the payload must change the CRC.
            let mut altered = bits;
            altered[10] ^= 1;
            let crc2 = crate::galileo::crc24(&altered[..CNAV_DATA_BITS], &[]);
            assert_ne!(&altered[CNAV_DATA_BITS..], &crc2[..]);
        }
    }

    #[test]
    fn message_type_cycle_has_ephemeris_and_clock() {
        let cycle: Vec<u8> = (0..CNAV_CYCLE.len() as i64)
            .map(message_type_for_index)
            .collect();
        assert!(cycle.contains(&10));
        assert!(cycle.contains(&11));
        assert!(cycle.contains(&30));
        assert!(cycle.contains(&33));
        assert_eq!(message_type_for_index(10), message_type_for_index(0));
    }

    #[test]
    fn encoder_is_rate_half_and_continuous() {
        let input = [1u8; CNAV_BITS];
        let mut state_a = 0u16;
        let first = cnav_conv_encode(&input, &mut state_a);
        assert_eq!(first.len(), CNAV_SYMBOLS);
        let state_after_first = state_a;
        let second = cnav_conv_encode(&input, &mut state_a);
        assert_eq!(second.len(), CNAV_SYMBOLS);
        // State advanced, so the second message is not a copy of the first.
        assert_ne!(state_after_first, 0);
        assert_ne!(first, second);
        // A fresh encoder restarts identically.
        let mut state_b = 0u16;
        assert_eq!(cnav_conv_encode(&input, &mut state_b), first);
    }

    #[test]
    fn symbols_are_held_for_ten_milliseconds() {
        let eph = sample_eph();
        let mut msg = CnavMessage::new(eph, utc(), iono());
        let t0 = 2190.0 * 604_800.0 + 100_002.0;
        let a = msg.symbol_at(t0);
        assert_eq!(msg.symbol_at(t0 + 0.009), a);
        // The next 10 ms symbol is generally different, but must at least be a
        // valid bit; use a long run to make sure the index advances.
        let mut changed = false;
        for k in 1..600 {
            if msg.symbol_at(t0 + k as f64 * 0.010) != a {
                changed = true;
                break;
            }
        }
        assert!(changed, "CNAV symbols never changed over a message");
    }

    #[test]
    fn data_sign_applies_the_i5_nh10_overlay() {
        let eph = sample_eph();
        let mut msg = CnavMessage::new(eph, utc(), iono());
        let t0 = 2190.0 * 604_800.0 + 200_000.0;
        // The NH overlay is applied chip-by-chip at 1 kHz; the symbol is held
        // for 10 ms, so the first 10 ms sign is symbol XOR NH10.
        let bit = msg.symbol_at(t0);
        let nh = L5I_NH10[((t0 * 1000.0).floor() as i64).rem_euclid(10) as usize];
        let expected = if bit == 0 {
            f64::from(nh)
        } else {
            -f64::from(nh)
        };
        assert_eq!(msg.data_sign(t0), expected);
    }

    #[test]
    fn l2c_framing_is_twelve_seconds_at_fifty_sps() {
        assert_eq!(CNAV_L2C_TIMING.message_seconds, 12.0);
        assert_eq!(CNAV_L2C_TIMING.symbol_rate, 50.0);
        assert_eq!(CNAV_L2C_TIMING.tow_lsb, 6.0);
        // 600 symbols at 50 sps span exactly 12 s.
        assert_eq!(CNAV_SYMBOLS as f64 / CNAV_L2C_TIMING.symbol_rate, 12.0);

        let eph = sample_eph();
        let mut msg = CnavMessage::with_timing(eph, utc(), iono(), CNAV_L2C_TIMING);
        assert_eq!(msg.timing(), CNAV_L2C_TIMING);
        let t0 = 2190.0 * 604_800.0 + 300_000.0;
        let a = msg.symbol_at(t0);
        // One L2C symbol covers 20 ms (one CM code period).
        assert_eq!(msg.symbol_at(t0 + 0.019), a);
        let mut changed = false;
        for k in 1..600 {
            if msg.symbol_at(t0 + k as f64 * 0.020) != a {
                changed = true;
                break;
            }
        }
        assert!(changed, "L2C CNAV symbols never changed over a message");
    }

    #[test]
    fn tow_count_uses_a_six_second_lsb() {
        let week = 2190.0 * 604_800.0;
        // 100 s into the week: the L5 message covering 96..102 s is followed
        // by the message starting at 102 s, so the count is 102/6 = 17.
        assert_eq!(cnav_tow_count(week + 100.0, CNAV_L5_TIMING), 17);
        // L2C messages are 12 s: the message covering 96..108 s is followed by
        // the one starting at 108 s, so the count is 108/6 = 18 (even).
        assert_eq!(cnav_tow_count(week + 100.0, CNAV_L2C_TIMING), 18);
        assert_eq!(cnav_tow_count(week + 100.0, CNAV_L2C_TIMING) % 2, 0);
        // The last second of the week rolls the 17-bit count over to zero.
        assert_eq!(cnav_tow_count(week + 604_799.0, CNAV_L2C_TIMING), 0);
        assert_eq!(cnav_tow_count(week + 604_799.0, CNAV_L5_TIMING), 0);
    }
}
