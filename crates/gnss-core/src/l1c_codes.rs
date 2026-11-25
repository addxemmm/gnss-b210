//! GPS L1C spreading codes and pilot secondary codes.
//!
//! Clean-room implementation from IS-GPS-800 §3.2.2/§3.2.4.  The L1C primary
//! codes are 10,230-chip Weil codes clocked at 1.023 Mchip/s (10 ms period).
//! Each PRN has an independent data code and pilot code, both derived from a
//! 10,223-chip Legendre sequence with a seven-chip `0110100` insert.  The
//! pilot channel additionally carries a 1,800-chip secondary code at 100 sps
//! (one chip per 10 ms primary-code period, 18 s period).
//!
//! Chips are returned as `+1`/`-1` (logical 0 -> +1, logical 1 -> -1), the
//! same convention as the GPS C/A, L5 and BeiDou generators.

use crate::l1c_tables::{
    L1C_DATA_INSERT_INDEX, L1C_DATA_PHASE_DIFF, L1C_PILOT_INSERT_INDEX, L1C_PILOT_PHASE_DIFF,
    L1C_PILOT_SECONDARY,
};

/// Chips in one L1C primary-code period (10 ms).
pub const L1C_CHIPS: usize = 10230;
/// L1C primary-code chip rate (chip/s).
pub const L1C_CHIP_RATE: f64 = 1_023_000.0;
/// L1C primary-code period (s).
pub const L1C_CODE_PERIOD: f64 = 10.0e-3;
/// GPS L1 carrier shared by L1 C/A and L1C (Hz).
pub const L1C_CARRIER: f64 = 1_575_420_000.0;
/// Chips in the L1C pilot secondary code (18 s at 100 sps).
pub const L1C_SECONDARY_CHIPS: usize = 1800;
/// Secondary-code chip duration (s): one primary-code period.
pub const L1C_SECONDARY_CHIP_SECONDS: f64 = 10.0e-3;

/// Legendre sequence length used by the L1C Weil construction.
const L1C_LEGENDRE_LEN: usize = 10223;
/// Seven-chip insert sequence (IS-GPS-800 §3.2.2).
const L1C_INSERT: [u8; 7] = [0, 1, 1, 0, 1, 0, 0];

/// Generate the L1C data (`pilot == false`) or pilot (`pilot == true`) code.
///
/// PRNs 1..=63 are defined.  The code is returned as 10,230 `+1`/`-1` chips.
pub fn l1c_code(prn: u8, pilot: bool) -> Option<Vec<i8>> {
    if !(1..=63).contains(&prn) {
        return None;
    }
    let idx = (prn - 1) as usize;
    let (insert, phase) = if pilot {
        (L1C_PILOT_INSERT_INDEX[idx], L1C_PILOT_PHASE_DIFF[idx])
    } else {
        (L1C_DATA_INSERT_INDEX[idx], L1C_DATA_PHASE_DIFF[idx])
    };
    Some(weil_code(insert as usize, phase as usize))
}

/// Generate the L1C code as 0/1 logic chips (useful for tests/decoders).
pub fn l1c_code_bits(prn: u8, pilot: bool) -> Option<Vec<u8>> {
    l1c_code(prn, pilot).map(|code| {
        code.into_iter()
            .map(|c| u8::from(c < 0))
            .collect::<Vec<u8>>()
    })
}

/// Build the 10,230-chip Weil code for one PRN.
///
/// The 10,223-chip Legendre sequence is generated once; the seven-chip insert
/// is placed at `insert - 1 ..= insert + 5` and does not consume Legendre
/// chips, so the underlying sequence continues with a seven-chip offset after
/// the insertion point (IS-GPS-800 §3.2.2).
fn weil_code(insert: usize, phase: usize) -> Vec<i8> {
    let mut legendre = vec![0u8; L1C_LEGENDRE_LEN];
    // legendre[k] = 1 when k is a quadratic residue modulo 10223.
    for i in 1..L1C_LEGENDRE_LEN {
        legendre[(i * i) % L1C_LEGENDRE_LEN] = 1;
    }

    let mut out = Vec::with_capacity(L1C_CHIPS);
    let mut index1 = 0usize;
    let mut index2 = phase % L1C_LEGENDRE_LEN;
    for chip in 0..L1C_CHIPS {
        let bit = if chip + 1 >= insert && chip < insert + 6 {
            // Positions insert-1 ..= insert+5 hold the insert sequence.
            L1C_INSERT[chip + 1 - insert]
        } else {
            let value = legendre[index1] ^ legendre[index2];
            index1 += 1;
            index2 += 1;
            if index1 >= L1C_LEGENDRE_LEN {
                index1 -= L1C_LEGENDRE_LEN;
            }
            if index2 >= L1C_LEGENDRE_LEN {
                index2 -= L1C_LEGENDRE_LEN;
            }
            value
        };
        out.push(if bit == 0 { 1 } else { -1 });
    }
    out
}

/// L1C pilot secondary code for `prn` (1,800 `+1`/`-1` chips at 100 sps).
///
/// The reference table stores the chips LSB-first within each 32-bit word; the
/// final 24 bits of each 57-word block are padding and are not transmitted.
pub fn l1c_pilot_secondary(prn: u8) -> Option<[i8; L1C_SECONDARY_CHIPS]> {
    if !(1..=63).contains(&prn) {
        return None;
    }
    let words = &L1C_PILOT_SECONDARY[(prn - 1) as usize];
    let mut out = [1i8; L1C_SECONDARY_CHIPS];
    for (chip, slot) in out.iter_mut().enumerate() {
        let word = words[chip / 32];
        let bit = (word >> (chip % 32)) & 1;
        *slot = if bit == 0 { 1 } else { -1 };
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn primary_codes_have_length_and_balance() {
        for prn in 1..=63 {
            for pilot in [false, true] {
                let code = l1c_code(prn, pilot).unwrap();
                assert_eq!(code.len(), L1C_CHIPS, "PRN {prn} pilot {pilot}");
                let ones = code.iter().filter(|v| **v < 0).count();
                // The 10,230-chip Weil codes are exactly balanced.
                assert_eq!(
                    ones,
                    L1C_CHIPS / 2,
                    "PRN {prn} pilot {pilot} had {ones} one-chips"
                );
            }
        }
    }

    #[test]
    fn data_and_pilot_codes_differ() {
        for prn in 1..=63 {
            assert_ne!(
                l1c_code(prn, false).unwrap(),
                l1c_code(prn, true).unwrap(),
                "PRN {prn}"
            );
        }
    }

    #[test]
    fn all_prns_are_distinct() {
        let mut seen: Vec<Vec<i8>> = Vec::with_capacity(63);
        for prn in 1..=63 {
            let code = l1c_code(prn, false).unwrap();
            assert!(!seen.contains(&code), "duplicate data code for PRN {prn}");
            seen.push(code);
        }
    }

    #[test]
    fn known_first_chips() {
        // IS-GPS-800 Table 3.2-2: PRN 1 initial 24 chips are octal 77001425
        // for L1CD and octal 05752067 for L1CP.
        let data = l1c_code_bits(1, false).unwrap();
        assert_eq!(
            &data[..24],
            &[1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 1, 0, 1, 0, 1]
        );
        let pilot = l1c_code_bits(1, true).unwrap();
        assert_eq!(
            &pilot[..24],
            &[0, 0, 0, 1, 0, 1, 1, 1, 1, 1, 0, 1, 0, 1, 0, 0, 0, 0, 1, 1, 0, 1, 1, 1]
        );
    }

    #[test]
    fn autocorrelation_peak_is_at_zero_lag() {
        let code = l1c_code(7, false).unwrap();
        for lag in 1..L1C_CHIPS {
            let sum: i32 = (0..L1C_CHIPS)
                .map(|i| (code[i] * code[(i + lag) % L1C_CHIPS]) as i32)
                .sum();
            assert!(sum.abs() <= 1_000, "lag {lag} -> {sum}");
        }
        let peak: i32 = code.iter().map(|c| (*c as i32) * (*c as i32)).sum();
        assert_eq!(peak, L1C_CHIPS as i32);
    }

    #[test]
    fn secondary_codes_have_length_period_and_balance() {
        for prn in 1..=63 {
            let code = l1c_pilot_secondary(prn).unwrap();
            assert_eq!(code.len(), 1_800);
            let ones = code.iter().filter(|v| **v < 0).count();
            assert_eq!(ones, 900, "PRN {prn} secondary code balance");
        }
        // 1800 chips at 100 sps is 18 s.
        assert!((L1C_SECONDARY_CHIPS as f64 * L1C_SECONDARY_CHIP_SECONDS - 18.0).abs() < 1e-12);
    }

    #[test]
    fn secondary_code_prn1_matches_the_icd_lfsr() {
        // IS-GPS-800 Table 3.2-3: PRN 1 overlay code, S1 polynomial 5111
        // (octal), initial condition 3266 (octal), 1800 bits.  The first 24
        // bits below were produced by an independent 11-stage LFSR port and
        // also confirm the table's LSB-first packing.
        let code = l1c_pilot_secondary(1).unwrap();
        let bits: Vec<u8> = code.iter().map(|c| u8::from(*c < 0)).collect();
        assert_eq!(
            &bits[..24],
            &[1, 1, 0, 1, 0, 1, 1, 0, 1, 1, 0, 1, 0, 0, 0, 0, 1, 1, 1, 0, 1, 1, 0, 0]
        );
    }

    #[test]
    fn secondary_codes_are_distinct() {
        let mut seen: Vec<[i8; L1C_SECONDARY_CHIPS]> = Vec::with_capacity(63);
        for prn in 1..=63 {
            let code = l1c_pilot_secondary(prn).unwrap();
            assert!(
                !seen.contains(&code),
                "duplicate secondary code for PRN {prn}"
            );
            seen.push(code);
        }
    }

    #[test]
    fn rejects_bad_prn() {
        assert!(l1c_code(0, false).is_none());
        assert!(l1c_code(64, false).is_none());
        assert!(l1c_pilot_secondary(64).is_none());
    }
}
