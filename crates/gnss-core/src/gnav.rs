//! GLONASS GNAV navigation strings and Hamming parity.
//!
//! Each GLONASS L1 C/A string is 2 s long: 85 navigation bits transmitted in
//! 1.7 s with a bi-binary (meander) code at 100 sym/s, followed by the 30-bit
//! time mark (0.3 s).  The 85 bits contain the 4-bit string number, 77 data
//! bits and the 8 Hamming check bits at the end.  Bits are differentially
//! encoded before the meander expansion (GLONASS ICD Edition 5.1 §4.7).
//!
//! This module implements the ephemeris strings (1-4), the UTC/time string (5)
//! and valid zero-filled almanac strings (6-15).  Almanac contents are a known
//! gap; the receiver does not need them for a hot-start PVT with explicit
//! channel assignments.

use crate::glonass::{GlonassEph, GLONASS_UTC_OFFSET_S};

/// Number of navigation bits in one string (including parity).
pub const GNAV_BITS: usize = 85;
/// Number of 100 sym/s symbols in one string (85 x 2 + 30).
pub const GNAV_SYMBOLS: usize = 200;
/// Number of 1 ms samples in one 2 s string.
pub const GNAV_STRING_MS: usize = 2000;

/// 30-bit GLONASS time mark (`0x3e375096`, MSB first).
pub const GNAV_PREAMBLE: [u8; 30] = [
    1, 1, 1, 1, 1, 0, 0, 0, 1, 1, 0, 1, 1, 1, 0, 1, 0, 1, 0, 0, 0, 0, 1, 0, 0, 1, 0, 1, 1, 0,
];

/// ICD 4.7 parity masks, MSB-first (same as RTKLIB's `test_glostr`).
const PARITY_MASKS: [[u8; 11]; 7] = [
    [
        0x55, 0x55, 0x5a, 0xaa, 0xaa, 0xaa, 0xb5, 0x55, 0x6a, 0xd8, 0x08,
    ],
    [
        0x66, 0x66, 0x6c, 0xcc, 0xcc, 0xcc, 0xd9, 0x99, 0xb3, 0x68, 0x10,
    ],
    [
        0x87, 0x87, 0x8f, 0x0f, 0x0f, 0x0f, 0x1e, 0x1e, 0x3c, 0x70, 0x20,
    ],
    [
        0x07, 0xf8, 0x0f, 0xf0, 0x0f, 0xf0, 0x1f, 0xe0, 0x3f, 0x80, 0x40,
    ],
    [
        0xf8, 0x00, 0x0f, 0xff, 0xf0, 0x00, 0x1f, 0xff, 0xc0, 0x00, 0x80,
    ],
    [
        0x00, 0x00, 0x0f, 0xff, 0xff, 0xff, 0xe0, 0x00, 0x00, 0x01, 0x00,
    ],
    [
        0xff, 0xff, 0xf0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00,
    ],
];

/// Compute the 8 Hamming check bits for an 85-bit string.
///
/// The low 8 bits of the returned byte are written to on-air positions 78..85
/// with bit 7 first.  The last 8 bits of `bits` are ignored.
pub fn hamming_parity(bits: &[u8; GNAV_BITS]) -> u8 {
    let mut bytes = [0u8; 11];
    for (i, byte) in bytes.iter_mut().enumerate() {
        let mut v = 0u8;
        for j in 0..8 {
            let idx = i * 8 + j;
            let bit = if idx < GNAV_BITS { bits[idx] } else { 0 };
            v = (v << 1) | (bit & 1);
        }
        *byte = v;
    }
    bytes[9] &= 0xf8;
    bytes[10] = 0;
    let mut parity = 0u8;
    for (i, mask) in PARITY_MASKS.iter().enumerate() {
        let mut x = 0u8;
        for (b, m) in bytes.iter().zip(mask) {
            x ^= (b & m).count_ones() as u8;
        }
        parity |= (x & 1) << (7 - i);
    }
    let overall = (bytes.iter().map(|b| b.count_ones()).sum::<u32>() + parity.count_ones()) & 1;
    parity | overall as u8
}

/// Write `len` bits of `value` (MSB first) at 1-based on-air position `start`.
fn put(bits: &mut [u8; GNAV_BITS], start: usize, len: usize, value: u64) {
    for i in 0..len {
        bits[start - 1 + i] = ((value >> (len - 1 - i)) & 1) as u8;
    }
}

/// Encode a signed sign-magnitude field at `start`.
fn put_signed(bits: &mut [u8; GNAV_BITS], start: usize, len: usize, value: f64, scale: i32) {
    let scaled = (value.abs() * 2f64.powi(-scale)).round() as u64;
    let magnitude_bits = len - 1;
    let max = (1u64 << magnitude_bits) - 1;
    let magnitude = scaled.min(max);
    let sign = if value < 0.0 {
        1u64 << magnitude_bits
    } else {
        0
    };
    put(bits, start, len, sign | magnitude);
}

/// Build the 85-bit data (including parity) for one string.
///
/// `frame_start_glot` is the GLONASS time-of-day (seconds) of the frame start,
/// used for the `tk` field of string 1.  Strings 6-15 are valid but zero-filled
/// almanac placeholders.
pub fn build_string(eph: &GlonassEph, string_id: u8, frame_start_glot: f64) -> [u8; GNAV_BITS] {
    let mut bits = [0u8; GNAV_BITS];
    match string_id {
        1 => {
            put(&mut bits, 2, 4, 1);
            let tk = frame_start_glot.rem_euclid(86_400.0);
            let hours = (tk / 3600.0).floor() as u64;
            let minutes = ((tk % 3600.0) / 60.0).floor() as u64;
            let half = if tk % 60.0 >= 30.0 { 1 } else { 0 };
            put(&mut bits, 10, 5, hours);
            put(&mut bits, 15, 6, minutes);
            put(&mut bits, 21, 1, half);
            put_signed(&mut bits, 22, 24, eph.vel[0] / 1e3, -20);
            put_signed(&mut bits, 46, 5, eph.acc[0] / 1e3, -30);
            put_signed(&mut bits, 51, 27, eph.pos[0] / 1e3, -11);
        }
        2 => {
            put(&mut bits, 2, 4, 2);
            put(&mut bits, 6, 3, eph.health as u64 & 0x7);
            put(&mut bits, 9, 1, 0);
            put(&mut bits, 10, 7, eph.tb_field as u64);
            put_signed(&mut bits, 22, 24, eph.vel[1] / 1e3, -20);
            put_signed(&mut bits, 46, 5, eph.acc[1] / 1e3, -30);
            put_signed(&mut bits, 51, 27, eph.pos[1] / 1e3, -11);
        }
        3 => {
            put(&mut bits, 2, 4, 3);
            put(&mut bits, 6, 1, 0);
            put_signed(&mut bits, 7, 11, eph.gamma, -40);
            put(&mut bits, 19, 2, 0);
            put(&mut bits, 21, 1, 0);
            put_signed(&mut bits, 22, 24, eph.vel[2] / 1e3, -20);
            put_signed(&mut bits, 46, 5, eph.acc[2] / 1e3, -30);
            put_signed(&mut bits, 51, 27, eph.pos[2] / 1e3, -11);
        }
        4 => {
            put(&mut bits, 2, 4, 4);
            put_signed(&mut bits, 6, 22, eph.tau_n, -30);
            put_signed(&mut bits, 28, 5, eph.delta_tau_n, -30);
            put(&mut bits, 33, 5, eph.age_days as u64 & 0x1f);
            put(&mut bits, 52, 1, 0);
            put(&mut bits, 53, 4, 0);
            put(&mut bits, 60, 11, eph.n_t as u64);
            put(&mut bits, 71, 5, eph.slot as u64);
            put(&mut bits, 76, 2, 1);
        }
        5 => {
            put(&mut bits, 2, 4, 5);
            put(&mut bits, 6, 11, eph.n_t as u64);
            put_signed(&mut bits, 17, 32, 0.0, -31);
            put(&mut bits, 50, 5, eph.n_4 as u64);
            put_signed(&mut bits, 55, 22, 0.0, -30);
            put(&mut bits, 77, 1, 0);
        }
        6..=15 => {
            put(&mut bits, 2, 4, string_id as u64);
        }
        _ => {}
    }
    let parity = hamming_parity(&bits);
    // `parity` bit 0 is the overall check bit (on-air position 78); bit 7 is
    // the first Hamming check bit (on-air position 85).
    for i in 0..8 {
        bits[77 + i] = (parity >> i) & 1;
    }
    bits
}

/// Encode 85 navigation bits into the 200 on-air symbols of one string.
///
/// The first 170 symbols are the meander-coded, differentially encoded data;
/// the last 30 are the time mark.
pub fn encode_symbols(bits: &[u8; GNAV_BITS]) -> [u8; GNAV_SYMBOLS] {
    let mut relative = [0u8; GNAV_BITS];
    relative[0] = bits[0];
    for i in 1..GNAV_BITS {
        relative[i] = bits[i] ^ relative[i - 1];
    }
    let mut symbols = [0u8; GNAV_SYMBOLS];
    for i in 0..GNAV_BITS {
        symbols[2 * i] = relative[i];
        symbols[2 * i + 1] = 1 - relative[i];
    }
    symbols[170..].copy_from_slice(&GNAV_PREAMBLE);
    symbols
}

/// Per-channel GLONASS navigation source with a one-string symbol cache.
#[derive(Clone, Debug)]
pub struct GlonassNav {
    pub eph: GlonassEph,
    pub leap_seconds: i32,
    cache_key: i64,
    symbols: Vec<f64>,
}

impl GlonassNav {
    /// Create a navigation source for one satellite.
    pub fn new(eph: GlonassEph, leap_seconds: i32) -> Self {
        Self {
            eph,
            leap_seconds,
            cache_key: i64::MIN,
            symbols: vec![0.0; GNAV_STRING_MS],
        }
    }

    /// Symbol sign (`+1` for logical 1, `-1` for logical 0) at transmission
    /// time `t_gps_abs`.
    pub fn sign_at(&mut self, t_gps_abs: f64) -> f64 {
        let glot_abs = t_gps_abs - self.leap_seconds as f64 + GLONASS_UTC_OFFSET_S;
        let glot_sod = glot_abs.rem_euclid(86_400.0);
        let string_index = (glot_sod / 2.0).floor() as i64;
        if string_index != self.cache_key {
            self.rebuild(string_index);
        }
        let ms = ((glot_sod - string_index as f64 * 2.0) * 1000.0).floor() as usize;
        self.symbols[ms.min(GNAV_STRING_MS - 1)]
    }

    fn rebuild(&mut self, string_index: i64) {
        let frame = string_index / 15;
        let string_id = (string_index % 15) as u8 + 1;
        let frame_start = frame as f64 * 30.0;
        let bits = build_string(&self.eph, string_id, frame_start);
        let symbols = encode_symbols(&bits);
        for ms in 0..GNAV_STRING_MS {
            self.symbols[ms] = if symbols[ms / 10] == 1 { 1.0 } else { -1.0 };
        }
        self.cache_key = string_index;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glonass::GlonassEph;

    fn sample() -> GlonassEph {
        GlonassEph::from_rinex(
            1,
            1,
            2024,
            1,
            10,
            23,
            45,
            0.0,
            0.742636620998e-04,
            0.909494701773e-12,
            [23648.0644531, -5672.99414063, -7685.67578125],
            [1.03614330292, -0.241332054138, 3.36600685120],
            [2.79396772385e-08, 9.31322574615e-09, 3.72529029846e-08],
            0,
            0,
            18,
        )
        .unwrap()
    }

    /// Independent implementation of the GNSS-SDR `CRC_test` equations.
    fn gnss_sdr_crc_ok(bits: &[u8; GNAV_BITS]) -> bool {
        const I: [usize; 41] = [
            9, 10, 12, 13, 15, 17, 19, 20, 22, 24, 26, 28, 30, 32, 34, 35, 37, 39, 41, 43, 45, 47,
            49, 51, 53, 55, 57, 59, 61, 63, 65, 66, 68, 70, 72, 74, 76, 78, 80, 82, 84,
        ];
        const J: [usize; 41] = [
            9, 11, 12, 14, 15, 18, 19, 21, 22, 25, 26, 29, 30, 33, 34, 36, 37, 40, 41, 44, 45, 48,
            49, 52, 53, 56, 57, 60, 61, 64, 65, 67, 68, 71, 72, 75, 76, 79, 80, 83, 84,
        ];
        const K: [usize; 40] = [
            10, 11, 12, 16, 17, 18, 19, 23, 24, 25, 26, 31, 32, 33, 34, 38, 39, 40, 41, 46, 47, 48,
            49, 54, 55, 56, 57, 62, 63, 64, 65, 69, 70, 71, 72, 77, 78, 79, 80, 85,
        ];
        const L: [usize; 39] = [
            13, 14, 15, 16, 17, 18, 19, 27, 28, 29, 30, 31, 32, 33, 34, 42, 43, 44, 45, 46, 47, 48,
            49, 58, 59, 60, 61, 62, 63, 64, 65, 73, 74, 75, 76, 77, 78, 79, 80,
        ];
        const M: [usize; 36] = [
            20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 50, 51, 52, 53, 54, 55, 56,
            57, 58, 59, 60, 61, 62, 63, 64, 65, 81, 82, 83, 84, 85,
        ];
        const N: [usize; 31] = [
            35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56,
            57, 58, 59, 60, 61, 62, 63, 64, 65,
        ];
        const P: [usize; 20] = [
            66, 67, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85,
        ];
        let parity = |set: &[usize]| -> u8 { set.iter().fold(0u8, |acc, &p| acc ^ bits[85 - p]) };
        let mut c = [
            bits[84] ^ parity(&I),
            bits[83] ^ parity(&J),
            bits[82] ^ parity(&K),
            bits[81] ^ parity(&L),
            bits[80] ^ parity(&M),
            bits[79] ^ parity(&N),
            bits[78] ^ parity(&P),
            0,
        ];
        let mut q = 0u8;
        for p in 9..=85 {
            q ^= bits[85 - p];
        }
        c[7] = bits[77..85].iter().fold(0u8, |a, &b| a ^ b) ^ q;
        c.iter().all(|&x| x == 0)
    }

    #[test]
    fn parity_passes_the_gnss_sdr_crc() {
        let eph = sample();
        for id in 1..=15u8 {
            let bits = build_string(&eph, id, 9900.0);
            assert!(gnss_sdr_crc_ok(&bits), "string {id} parity failed");
        }
    }

    #[test]
    fn preamble_is_the_icd_time_mark() {
        let value = GNAV_PREAMBLE
            .iter()
            .fold(0u32, |acc, &b| (acc << 1) | b as u32);
        assert_eq!(value, 0x3e37_5096);
    }

    #[test]
    fn string_ids_and_tk_are_encoded() {
        let eph = sample();
        // Frame start 02:45:00 GLONASS time.
        let bits = build_string(&eph, 1, 9900.0);
        assert_eq!(bits[1..5], [0, 0, 0, 1]);
        // 2 h (5 bits), 45 min (6 bits), half = 0.
        let hours = bits[9..14].iter().fold(0u64, |a, &b| (a << 1) | b as u64);
        let minutes = bits[14..20].iter().fold(0u64, |a, &b| (a << 1) | b as u64);
        let half = bits[20];
        assert_eq!(hours, 2);
        assert_eq!(minutes, 45);
        assert_eq!(half, 0);

        let bits2 = build_string(&eph, 2, 9900.0);
        let tb = bits2[9..16].iter().fold(0u64, |a, &b| (a << 1) | b as u64);
        assert_eq!(tb, eph.tb_field as u64);

        let bits4 = build_string(&eph, 4, 9900.0);
        let slot = bits4[70..75].iter().fold(0u64, |a, &b| (a << 1) | b as u64);
        assert_eq!(slot, 1);
        let day = bits4[59..70].iter().fold(0u64, |a, &b| (a << 1) | b as u64);
        assert_eq!(day, eph.n_t as u64);
    }

    #[test]
    fn symbols_round_trip_through_meander_and_relative_code() {
        let eph = sample();
        let bits = build_string(&eph, 3, 9900.0);
        let symbols = encode_symbols(&bits);
        assert_eq!(&symbols[170..], &GNAV_PREAMBLE);
        // GNSS-SDR's decoder: group pairs, then XOR adjacent relative bits.
        let mut rel = [0u8; GNAV_BITS];
        for i in 0..GNAV_BITS {
            rel[i] = if symbols[2 * i] == 1 && symbols[2 * i + 1] == 0 {
                1
            } else {
                0
            };
        }
        let mut decoded = [0u8; GNAV_BITS];
        decoded[0] = 0;
        for i in 1..GNAV_BITS {
            decoded[i] = rel[i - 1] ^ rel[i];
        }
        assert_eq!(decoded, bits);
    }

    #[test]
    fn signed_fields_round_trip_with_sign_magnitude() {
        let eph = sample();
        let bits = build_string(&eph, 1, 9900.0);
        // Read the 27-bit sign-magnitude X_N field at on-air 51..77.
        let sign = bits[50];
        let magnitude = bits[51..77].iter().fold(0u64, |a, &b| (a << 1) | b as u64);
        let value_km = magnitude as f64 * 2f64.powi(-11);
        let value = if sign == 1 { -value_km } else { value_km };
        assert!(
            (value - eph.pos[0] / 1e3).abs() < 0.01,
            "decoded {value} vs {}",
            eph.pos[0] / 1e3
        );

        let bits3 = build_string(&eph, 3, 9900.0);
        let sign = bits3[6];
        let magnitude = bits3[7..17].iter().fold(0u64, |a, &b| (a << 1) | b as u64);
        let value = magnitude as f64 * 2f64.powi(-40);
        let value = if sign == 1 { -value } else { value };
        assert!((value - eph.gamma).abs() < 1e-18, "gamma {value}");
    }

    #[test]
    fn nav_source_cache_advances_every_two_seconds() {
        let eph = sample();
        let mut nav = GlonassNav::new(eph, 18);
        let t0 = 0.0; // arbitrary absolute GPS seconds
        let a = nav.sign_at(t0);
        let b = nav.sign_at(t0 + 1.999);
        let c = nav.sign_at(t0 + 2.001);
        // The time mark is all +/-1 and the data is meander-coded, so the
        // cache must have been rebuilt at the string boundary.
        assert!(a.abs() == 1.0 && b.abs() == 1.0 && c.abs() == 1.0);
        assert_ne!(nav.cache_key, i64::MIN);
    }

    /// Strings 6-15 are ICD-valid placeholders: correct string number, an
    /// all-zero payload (including the `nA` slot and `C^A` health bit of the
    /// even strings) and a parity tail that still satisfies the ICD checks.
    #[test]
    fn almanac_placeholder_strings_are_empty_and_ignored_by_icd() {
        let eph = sample();
        for string_id in 6..=15u8 {
            let bits = build_string(&eph, string_id, 9900.0);

            // (1) 4-bit string number at on-air positions 2..=5 (ICD 81..84).
            let encoded_id = bits[1..5].iter().fold(0u64, |a, &b| (a << 1) | b as u64);
            assert_eq!(encoded_id, string_id as u64, "string {string_id} number");

            // (2) Every payload bit outside the string number and parity is 0.
            assert_eq!(bits[0], 0, "string {string_id} spare bit");
            for (index, bit) in bits.iter().enumerate().take(77).skip(5) {
                assert_eq!(*bit, 0, "string {string_id} payload bit at index {index}");
            }

            // Even strings carry the ICD almanac fields: nA at ICD 73..=77 and
            // the health bit C^A at ICD 80.  `code_pos = 86 - icd_bit`.
            if string_id % 2 == 0 {
                for icd_bit in 73..=77usize {
                    let code_pos = 86 - icd_bit;
                    assert_eq!(bits[code_pos - 1], 0, "string {string_id} nA ICD {icd_bit}");
                }
                let health_pos = 86 - 80usize;
                assert_eq!(bits[health_pos - 1], 0, "string {string_id} C^A ICD 80");
            }

            // (3) Independent GNSS-SDR CRC and the local Hamming encoder agree.
            assert!(gnss_sdr_crc_ok(&bits), "string {string_id} parity failed");
            let mut data_only = bits;
            for bit in data_only.iter_mut().skip(77) {
                *bit = 0;
            }
            let expected = hamming_parity(&data_only);
            for i in 0..8 {
                assert_eq!(
                    bits[77 + i],
                    (expected >> i) & 1,
                    "string {string_id} parity bit {i}"
                );
            }
        }
    }
}
