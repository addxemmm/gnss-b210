//! GPS L5 spreading codes and Neumann-Hofman sequences.
//!
//! Clean-room implementation from IS-GPS-705J §3.3.2 and Table 3-Ia/3-Ib.
//! The I5 and Q5 codes are 10230-chip Gold codes clocked at 10.23 Mchip/s
//! (1 ms period).  Each code is the modulo-2 sum of two 13-stage sequences:
//!
//! * `XA`: fixed all-ones state, polynomial `1 + x^9 + x^10 + x^12 + x^13`,
//!   short-cycled after 8190 chips and re-initialised to all ones;
//! * `XBi`/`XBQi`: PRN-specific initial state, polynomial
//!   `1 + x + x^3 + x^4 + x^6 + x^7 + x^8 + x^12 + x^13`, running its natural
//!   8191-chip period without a short cycle.
//!
//! Chips are returned as `+1`/`-1` (logical 0 -> +1, logical 1 -> -1), the
//! same convention as the GPS C/A and BeiDou code generators.

/// Chips in one L5 code period (1 ms).
pub const L5_CHIPS: usize = 10230;
/// L5 primary-code chip rate (chip/s).
pub const L5_CHIP_RATE: f64 = 10_230_000.0;
/// L5 code period (s).
pub const L5_CODE_PERIOD: f64 = 1.0e-3;
/// GPS L5 carrier (Hz).
pub const L5_CARRIER: f64 = 1_176_450_000.0;

/// Chip index at which the XA sequence is short-cycled.
const L5_XA_RESET: usize = 8190;
/// XA feedback polynomial (taps 0, 8, 9, 11, 12 in the 13-bit register).
const L5_XA_POLY: u16 = 0x1b00;
/// XB feedback polynomial (taps 0, 2, 3, 5, 6, 7, 11, 12).
const L5_XB_POLY: u16 = 0x18ed;
/// XA always starts from all ones.
const L5_XA_INIT: u16 = 0x1fff;

/// I5 XB initial states for PRN 1..=32 (IS-GPS-705J Table 3-Ia/3-Ib).
const L5I_INIT: [u16; 32] = [
    0x04ea, 0x1583, 0x0202, 0x0c8d, 0x1d77, 0x0be6, 0x1f25, 0x04bd, 0x1a9f, 0x0f7e, 0x0b90, 0x13e7,
    0x0738, 0x1c82, 0x0b56, 0x1278, 0x1e32, 0x0f0f, 0x1f13, 0x16d6, 0x0204, 0x1ef7, 0x0fe1, 0x05a3,
    0x16cb, 0x0d35, 0x0f6a, 0x0d5e, 0x10fa, 0x1da1, 0x0f28, 0x13a0,
];

/// Q5 XB initial states for PRN 1..=32 (IS-GPS-705J Table 3-Ia/3-Ib).
const L5Q_INIT: [u16; 32] = [
    0x0669, 0x0de2, 0x188f, 0x0adc, 0x09bc, 0x12aa, 0x103f, 0x02d6, 0x185d, 0x0c24, 0x1408, 0x146a,
    0x14b2, 0x1f85, 0x1e3d, 0x1f4b, 0x0267, 0x04ed, 0x1b4c, 0x11c3, 0x0136, 0x0e34, 0x17d1, 0x19f6,
    0x1b22, 0x07aa, 0x0be1, 0x085f, 0x048a, 0x13c1, 0x14fa, 0x0a89,
];

/// I5 Neumann-Hofman code as a 10-bit word (bit 0 is transmitted first).
pub const L5I_NH10_WORD: u32 = 0x2b0;
/// Q5 Neumann-Hofman code as a 20-bit word (bit 0 is transmitted first).
pub const L5Q_NH20_WORD: u32 = 0x72b20;

/// I5 NH10 chips, first chip in time first (ICD: 0000110101).
pub const L5I_NH10: [i8; 10] = [1, 1, 1, 1, -1, -1, 1, -1, 1, -1];
/// Q5 NH20 chips, first chip in time first (ICD: 00000100110101001110).
pub const L5Q_NH20: [i8; 20] = [
    1, 1, 1, 1, 1, -1, 1, 1, -1, -1, 1, -1, 1, -1, 1, 1, -1, -1, -1, 1,
];

/// 13-stage Fibonacci LFSR used by the L5 XA/XB generators.
struct L5Lfsr {
    state: u16,
    poly: u16,
}

impl L5Lfsr {
    fn new(state: u16, poly: u16) -> Self {
        Self {
            state: state & 0x1fff,
            poly,
        }
    }

    fn reset(&mut self) {
        self.state = 0x1fff;
    }

    fn next_bit(&mut self) -> u8 {
        let out = ((self.state >> 12) & 1) as u8;
        let feedback = (self.state & self.poly).count_ones() & 1;
        self.state = ((self.state << 1) | feedback as u16) & 0x1fff;
        out
    }
}

/// Generate the I5 (data) or Q5 (pilot) code for `prn` (1..=32).
///
/// Q5 uses the same XA sequence as I5 but the PRN-specific Q5 XB state; the
/// two codes are therefore independent.
pub fn l5_code(prn: u8, pilot: bool) -> Option<Vec<i8>> {
    if !(1..=32).contains(&prn) {
        return None;
    }
    let init = if pilot {
        L5Q_INIT[prn as usize - 1]
    } else {
        L5I_INIT[prn as usize - 1]
    };
    let mut xa = L5Lfsr::new(L5_XA_INIT, L5_XA_POLY);
    let mut xb = L5Lfsr::new(init, L5_XB_POLY);
    let mut code = Vec::with_capacity(L5_CHIPS);
    for i in 0..L5_CHIPS {
        if i == L5_XA_RESET {
            xa.reset();
        }
        let chip = xa.next_bit() ^ xb.next_bit();
        // Logical 1 is transmitted as -1, logical 0 as +1.
        code.push(if chip == 1 { -1 } else { 1 });
    }
    Some(code)
}

/// Decode an NH word transmitted LSB-first into `+1`/`-1` chips.
fn nh_from_word(word: u32, len: usize) -> Vec<i8> {
    (0..len)
        .map(|i| if (word >> i) & 1 == 1 { -1 } else { 1 })
        .collect()
}

/// I5 NH10 chips, recomputed from the transmitted word (tests/build helpers).
pub fn l5i_nh10() -> Vec<i8> {
    nh_from_word(L5I_NH10_WORD, 10)
}

/// Q5 NH20 chips, recomputed from the transmitted word (tests/build helpers).
pub fn l5q_nh20() -> Vec<i8> {
    nh_from_word(L5Q_NH20_WORD, 20)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// First 13 chips of the XB sequence for PRN 1 I5, from IS-GPS-705J
    /// Table 3-Ia.  The table's rightmost bit is the first bit out.
    const PRN1_I5_XB: [u8; 13] = [0, 0, 1, 0, 0, 1, 1, 1, 0, 1, 0, 1, 0];
    /// First 13 chips for PRN 31 I5 (Table 3-Ia, sheet 2).
    const PRN31_I5_XB: [u8; 13] = [0, 1, 1, 1, 1, 0, 0, 1, 0, 1, 0, 0, 0];

    #[test]
    fn l5_codes_have_the_right_length_and_balance() {
        for prn in 1..=32u8 {
            for pilot in [false, true] {
                let code = l5_code(prn, pilot).unwrap();
                assert_eq!(code.len(), L5_CHIPS);
                let ones = code.iter().filter(|c| **c < 0).count();
                assert!(
                    (4950..=5300).contains(&ones),
                    "PRN {prn} pilot={pilot} has {ones} logical ones"
                );
            }
        }
        assert!(l5_code(0, false).is_none());
        assert!(l5_code(33, false).is_none());
    }

    #[test]
    fn l5_codes_are_distinct_and_orthogonal() {
        let mut seen = std::collections::HashSet::new();
        for prn in 1..=32u8 {
            let i = l5_code(prn, false).unwrap();
            let q = l5_code(prn, true).unwrap();
            assert_ne!(i, q, "PRN {prn} I5 equals Q5");
            assert!(seen.insert(i), "PRN {prn} I5 duplicates an earlier code");
            assert!(seen.insert(q), "PRN {prn} Q5 duplicates an earlier code");
        }
    }

    #[test]
    fn l5_zero_lag_autocorrelation_is_full_length() {
        for prn in 1..=32u8 {
            for pilot in [false, true] {
                let code = l5_code(prn, pilot).unwrap();
                let corr: i32 = code.iter().map(|c| i32::from(*c) * i32::from(*c)).sum();
                assert_eq!(corr, L5_CHIPS as i32);
            }
        }
    }

    #[test]
    fn l5_first_chips_match_the_icd_tables() {
        // The code is XA XOR XB; the first 13 XA chips are all ones, so the
        // first 13 code chips are the complement of the XB chips.
        for (prn, xb) in [(1u8, PRN1_I5_XB), (31u8, PRN31_I5_XB)] {
            let code = l5_code(prn, false).unwrap();
            for (i, b) in xb.iter().enumerate() {
                let expected = if *b == 1 { 1 } else { -1 };
                assert_eq!(code[i], expected, "PRN {prn} chip {i}");
            }
        }
    }

    #[test]
    fn nh_words_decode_to_the_icd_sequences() {
        assert_eq!(
            l5i_nh10(),
            vec![1, 1, 1, 1, -1, -1, 1, -1, 1, -1],
            "I5 NH10"
        );
        assert_eq!(
            l5q_nh20(),
            vec![1, 1, 1, 1, 1, -1, 1, 1, -1, -1, 1, -1, 1, -1, 1, 1, -1, -1, -1, 1],
            "Q5 NH20"
        );
        assert_eq!(l5i_nh10().as_slice(), &L5I_NH10);
        assert_eq!(l5q_nh20().as_slice(), &L5Q_NH20);
    }
}
