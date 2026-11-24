//! BeiDou B1I ranging codes.
//!
//! Clean-room implementation from the BDS-SIS-ICD-B1I (version 3.0), §5.1:
//! every satellite uses a 2046-chip Gold code with a period of one millisecond
//! at 2.046 Mchip/s.  Both component sequences are produced by 11-stage
//! linear-feedback shift registers; G1 starts from a PRN-specific state, G2
//! from the fixed state `0x2aa`.  The G1 register uses
//! `x^11 + x^9 + x^8 + x^6 + x^5 + x^4 + x^2 + 1` (`0x59f`) and G2 uses
//! `x^11 + x^10 + x^9 + x^8 + x^6 + x^5 + x^2 + 1` (`0x7c1`).
//!
//! Chip values are returned as `+1`/`-1`, the same convention as the GPS C/A
//! generator, so the synthesiser can multiply them straight into the baseband.

/// Chips in one B1I code period (1 ms).
pub const B1I_CHIPS: usize = 2046;
/// B1I primary-code chip rate (chip/s).
pub const B1I_CHIP_RATE: f64 = 2_046_000.0;
/// B1I code period (s).
pub const B1I_CODE_PERIOD: f64 = 1.0e-3;

/// G1 initial states for PRN 1..=63 (BDS-SIS-ICD-B1I Table 5-2).
const G1_INIT: [u16; 63] = [
    0x187, 0x639, 0x1e6, 0x609, 0x605, 0x1f8, 0x606, 0x1f9, 0x704, 0x7be, 0x061, 0x78e, 0x782, 0x07f,
    0x781, 0x07e, 0x7df, 0x030, 0x03c, 0x7c1, 0x03f, 0x7c0, 0x7ef, 0x7e3, 0x01e, 0x7e0, 0x01f, 0x00c,
    0x7f1, 0x00f, 0x7f0, 0x7fd, 0x003, 0x7fc, 0x7fe, 0x001, 0x7ff, 0x457, 0x4ed, 0x4dd, 0x4d1, 0x4d2,
    0x32d, 0x48c, 0x492, 0x4bc, 0x4b0, 0x4b3, 0x34c, 0x4a2, 0x4ae, 0x4ad, 0x352, 0x5d0, 0x5b1, 0x5af,
    0x50b, 0x515, 0x53b, 0x537, 0x534, 0x2cb, 0x525,
];

/// Feedback polynomial of the G1 register.
const G1_POLY: u16 = 0x59f;
/// Fixed initial state of the G2 register.
const G2_INIT: u16 = 0x2aa;
/// Feedback polynomial of the G2 register.
const G2_POLY: u16 = 0x7c1;

/// 11-stage Fibonacci LFSR, output taken from the most significant stage.
struct Lfsr {
    state: u16,
    poly: u16,
}

impl Lfsr {
    fn new(state: u16, poly: u16) -> Self {
        Self {
            state: state & 0x7ff,
            poly,
        }
    }

    /// Emit the current output bit and advance one chip.
    fn next_bit(&mut self) -> u8 {
        let out = ((self.state >> 10) & 1) as u8;
        let feedback = (self.state & self.poly).count_ones() & 1;
        self.state = ((self.state << 1) | feedback as u16) & 0x7ff;
        out
    }
}

/// Generate the B1I code for `prn` (1..=63) as `+1`/`-1` chips.
pub fn b1i_code(prn: u8) -> Option<Vec<i8>> {
    if !(1..=63).contains(&prn) {
        return None;
    }
    let mut g1 = Lfsr::new(G1_INIT[prn as usize - 1], G1_POLY);
    let mut g2 = Lfsr::new(G2_INIT, G2_POLY);
    let mut code = Vec::with_capacity(B1I_CHIPS);
    for _ in 0..B1I_CHIPS {
        // Logical 1 is transmitted as -1, logical 0 as +1.
        let chip = g1.next_bit() ^ g2.next_bit();
        code.push(if chip == 1 { -1 } else { 1 });
    }
    Some(code)
}

/// Generate the B1I code as 0/1 logic chips (useful for tests/decoders).
pub fn b1i_code_bits(prn: u8) -> Option<Vec<u8>> {
    b1i_code(prn).map(|code| {
        code.into_iter()
            .map(|c| if c > 0 { 0 } else { 1 })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_have_the_right_length_and_balance() {
        for prn in 1..=63u8 {
            let code = b1i_code(prn).unwrap();
            assert_eq!(code.len(), B1I_CHIPS, "PRN {prn}");
            let ones = code.iter().filter(|c| **c < 0).count();
            // The truncated Gold code is close to balanced.
            assert!(
                (950..=1100).contains(&ones),
                "PRN {prn} has {ones} ones of {B1I_CHIPS}"
            );
        }
        assert!(b1i_code(0).is_none());
        assert!(b1i_code(64).is_none());
    }

    #[test]
    fn every_prn_has_a_distinct_code() {
        let mut seen = std::collections::HashSet::new();
        for prn in 1..=63u8 {
            let code = b1i_code_bits(prn).unwrap();
            assert!(seen.insert(code), "PRN {prn} duplicates an earlier code");
        }
        assert_eq!(seen.len(), 63);
    }

    #[test]
    fn cross_correlation_is_low() {
        // Gold codes from a preferred pair have three-valued periodic
        // correlation; for this 2046-chip truncation the peaks stay small.
        let a = b1i_code(1).unwrap();
        for prn in [2u8, 5, 17, 33, 63] {
            let b = b1i_code(prn).unwrap();
            let mut sum = 0i32;
            for i in 0..B1I_CHIPS {
                sum += (a[i] * b[i]) as i32;
            }
            assert!(
                sum.abs() < 420,
                "PRN 1 vs {prn} zero-lag correlation {sum}"
            );
        }
    }

    #[test]
    fn autocorrelation_peaks_at_zero_lag() {
        let code = b1i_code(12).unwrap();
        let (mut peak, mut peak_lag) = (0i32, 0usize);
        for lag in 0..B1I_CHIPS {
            let mut sum = 0i32;
            for i in 0..B1I_CHIPS {
                sum += (code[i] * code[(i + lag) % B1I_CHIPS]) as i32;
            }
            if sum.abs() > peak.abs() {
                peak = sum;
                peak_lag = lag;
            }
        }
        assert_eq!(peak_lag, 0);
        assert_eq!(peak, B1I_CHIPS as i32);
    }
}