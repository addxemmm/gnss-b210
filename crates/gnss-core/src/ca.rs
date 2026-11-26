//! GPS L1 C/A ranging codes.
//!
//! Clean-room implementation from IS-GPS-200 §3.2.1 and Table 3-I:
//! both 10-stage LFSRs start in the all-ones state; G1 uses
//! `x^10 + x^3 + 1`, G2 uses `x^10 + x^9 + x^8 + x^6 + x^3 + x^2 + 1`.
//! PRN assignment is the ICD G2 delay selection, expressed here as the
//! equivalent two-stage XOR of the G2 register (Table 3-I, "G2 delay").
//!
//! Chip values are returned as `+1`/`-1` of type `i8`, so that multiplying by
//! a data-bit sign directly produces the BPSK baseband waveform.

/// G2 stage pairs (1-based, stage 1 is the first register stage) for PRN 1..32.
/// IS-GPS-200 Table 3-I.
const G2_TAPS: [(u8, u8); 32] = [
    (2, 6),
    (3, 7),
    (4, 8),
    (5, 9),
    (1, 9),
    (2, 10),
    (1, 8),
    (2, 9),
    (3, 10),
    (2, 3),
    (3, 4),
    (5, 6),
    (6, 7),
    (7, 8),
    (8, 9),
    (9, 10),
    (1, 4),
    (2, 5),
    (3, 6),
    (4, 7),
    (5, 8),
    (6, 9),
    (1, 3),
    (4, 6),
    (5, 7),
    (6, 8),
    (7, 9),
    (8, 10),
    (1, 6),
    (2, 7),
    (3, 8),
    (4, 9),
];

/// Number of chips in one C/A code period.
pub const CA_CHIPS: usize = 1023;
/// C/A chip rate (chips per second).
pub const CA_CHIP_RATE: f64 = 1_023_000.0;
/// C/A code period (seconds).
pub const CA_PERIOD: f64 = 1e-3;

/// Generate the C/A code for `prn` (1..=32) as `+1/-1` chips.
pub fn ca_code(prn: u8) -> Result<[i8; CA_CHIPS], String> {
    if !(1..=32).contains(&prn) {
        return Err(format!("C/A PRN must be 1..=32, got {prn}"));
    }
    let (tap_a, tap_b) = G2_TAPS[(prn - 1) as usize];
    let mut g1 = [1u8; 10];
    let mut g2 = [1u8; 10];
    let mut out = [0i8; CA_CHIPS];

    for chip in out.iter_mut() {
        // Stage 10 output of G1 XOR the selected G2 stages.
        *chip = if g1[9] ^ g2[(tap_a - 1) as usize] ^ g2[(tap_b - 1) as usize] == 1 {
            -1
        } else {
            1
        };
        // G1 feedback: x^10 + x^3 + 1.
        let g1_fb = g1[9] ^ g1[2];
        // G2 feedback: x^10 + x^9 + x^8 + x^6 + x^3 + x^2 + 1.
        let g2_fb = g2[9] ^ g2[8] ^ g2[7] ^ g2[5] ^ g2[2] ^ g2[1];
        g1.copy_within(0..9, 1);
        g1[0] = g1_fb;
        g2.copy_within(0..9, 1);
        g2[0] = g2_fb;
    }
    Ok(out)
}

/// QZSS L1 C/A initial G2 settings (octal) for PRN 193..202.
/// IS-QZSS-PNT Table 3.2.2-2.  The G2 delay column is already encoded by
/// these initial states; no extra chip shift is needed.
const QZSS_INITIAL_G2: [u16; 10] = [
    0o1050, 0o1607, 0o1747, 0o1305, 0o0540, 0o1363, 0o0727, 0o0147, 0o1206, 0o1045,
];

/// Generate the QZSS L1 C/A code for PRN 193..=202 as `+1/-1` chips.
///
/// QZSS uses the same G1/G2 polynomials as GPS but a distinct initial G2
/// state per PRN, so the codes are not the GPS 1..10 codes.
pub fn ca_code_qzss(prn: u8) -> Result<[i8; CA_CHIPS], String> {
    if !(193..=202).contains(&prn) {
        return Err(format!("QZSS C/A PRN must be 193..=202, got {prn}"));
    }
    let init = QZSS_INITIAL_G2[(prn - 193) as usize];
    let mut g1 = [1u8; 10];
    let mut g2 = [0u8; 10];
    for (i, bit) in g2.iter_mut().enumerate() {
        *bit = ((init >> i) & 1) as u8;
    }
    let mut out = [0i8; CA_CHIPS];
    for chip in out.iter_mut() {
        *chip = if g1[9] ^ g2[9] == 1 { -1 } else { 1 };
        let g1_fb = g1[9] ^ g1[2];
        let g2_fb = g2[9] ^ g2[8] ^ g2[7] ^ g2[5] ^ g2[2] ^ g2[1];
        g1.copy_within(0..9, 1);
        g1[0] = g1_fb;
        g2.copy_within(0..9, 1);
        g2[0] = g2_fb;
    }
    Ok(out)
}

/// Generate the C/A code as 0/1 logic chips (useful for tests/decoders).
pub fn ca_code_bits(prn: u8) -> Result<[u8; CA_CHIPS], String> {
    let code = ca_code(prn)?;
    let mut bits = [0u8; CA_CHIPS];
    for (b, c) in bits.iter_mut().zip(code.iter()) {
        *b = if *c > 0 { 0 } else { 1 };
    }
    Ok(bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_first_chips() {
        // Published first chips of the C/A codes (IS-GPS-200 assignments).
        let prn1 = ca_code_bits(1).unwrap();
        assert_eq!(
            &prn1[0..20],
            &[1, 1, 0, 0, 1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 1, 0, 1, 0, 0]
        );
        let prn2 = ca_code_bits(2).unwrap();
        assert_eq!(
            &prn2[0..20],
            &[1, 1, 1, 0, 0, 1, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1]
        );
        let prn3 = ca_code_bits(3).unwrap();
        assert_eq!(
            &prn3[0..20],
            &[1, 1, 1, 1, 0, 0, 1, 0, 0, 0, 1, 1, 1, 0, 0, 0, 1, 0, 0, 0]
        );
    }

    #[test]
    fn balance_and_period() {
        for prn in 1..=32 {
            let code = ca_code(prn).unwrap();
            let positive = code.iter().filter(|&&c| c > 0).count();
            // Gold codes are balanced: 512 of one polarity, 511 of the other.
            assert!(
                positive == 511 || positive == 512,
                "PRN {prn} balance {positive}"
            );
            // Re-running must reproduce the period.
            let again = ca_code(prn).unwrap();
            assert_eq!(code, again);
        }
    }

    #[test]
    fn autocorrelation_peak() {
        let code = ca_code(7).unwrap();
        let (mut peak, mut peak_lag) = (0i32, 0usize);
        for lag in 0..CA_CHIPS {
            let mut sum = 0i32;
            for i in 0..CA_CHIPS {
                sum += (code[i] * code[(i + lag) % CA_CHIPS]) as i32;
            }
            if sum.abs() > peak.abs() {
                peak = sum;
                peak_lag = lag;
            }
        }
        assert_eq!(peak_lag, 0);
        assert_eq!(peak, 1023);
        // Off-peak autocorrelation is at most 65 for a Gold code.
        for lag in 1..CA_CHIPS {
            let mut sum = 0i32;
            for i in 0..CA_CHIPS {
                sum += (code[i] * code[(i + lag) % CA_CHIPS]) as i32;
            }
            assert!(sum.abs() <= 65, "lag {lag} -> {sum}");
        }
    }

    #[test]
    fn cross_correlation_bounded() {
        let a = ca_code(1).unwrap();
        let b = ca_code(2).unwrap();
        let mut max = 0i32;
        for lag in 0..CA_CHIPS {
            let mut sum = 0i32;
            for i in 0..CA_CHIPS {
                sum += (a[i] * b[(i + lag) % CA_CHIPS]) as i32;
            }
            max = max.max(sum.abs());
        }
        assert!(max <= 65, "cross-correlation {max}");
    }

    #[test]
    fn qzss_first_chips_match_icd() {
        // IS-QZSS-PNT Table 3.2.2-2 "First 10 chips (Octal)".
        let cases = [
            (193u8, 0o0727u16),
            (194, 0o0170),
            (195, 0o0030),
            (196, 0o0472),
            (197, 0o1237),
            (198, 0o0414),
            (199, 0o1050),
            (200, 0o1630),
            (201, 0o0571),
            (202, 0o0732),
        ];
        for (prn, expected) in cases {
            let code = ca_code_qzss(prn).unwrap();
            let mut first = 0u16;
            for &chip in &code[..10] {
                first = (first << 1) | u16::from(chip < 0);
            }
            assert_eq!(first, expected, "QZSS PRN {prn}");
        }
    }

    #[test]
    fn qzss_codes_are_not_gps_codes() {
        let qzss = ca_code_qzss(200).unwrap();
        let gps = ca_code(8).unwrap();
        assert_ne!(qzss, gps);
    }

    #[test]
    fn rejects_bad_qzss_prn() {
        assert!(ca_code_qzss(192).is_err());
        assert!(ca_code_qzss(203).is_err());
    }
}
