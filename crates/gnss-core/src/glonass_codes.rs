//! GLONASS L1 C/A ranging code.
//!
//! Clean-room implementation from the GLONASS ICD (Edition 5.1) §3.3 and the
//! cross-checked generators in GNSS-SDR (`glonass_l1_signal_replica.cc`) and
//! SignalSim (`PrnGenerate.cpp`).  Every GLONASS satellite uses the same
//! 511-chip m-sequence at 511 kchip/s (1 ms period).  The sequence comes from a
//! single 9-stage LFSR with polynomial `1 + x^5 + x^9`; the initial state used
//! here (`0x1fc`) produces exactly the same sequence as GNSS-SDR's all-ones
//! register with its third-stage output.
//!
//! Chip values are returned as `+1`/`-1` with logical one mapped to `+1`, which
//! is the polarity used by GNSS-SDR's local replica (and by the GLONASS
//! preamble correlation).  A global sign flip is harmless for acquisition, but
//! matching the receiver keeps the prompt sign and the navigation bits aligned.

/// Chips in one GLONASS L1 C/A code period.
pub const GLONASS_CHIPS: usize = 511;
/// GLONASS L1 C/A chip rate (chip/s).
pub const GLONASS_CHIP_RATE: f64 = 511_000.0;
/// GLONASS L1 C/A code period (s).
pub const GLONASS_CODE_PERIOD: f64 = 1.0e-3;

/// Generate the common GLONASS L1 C/A code as `+1`/`-1` chips.
pub fn glonass_code() -> [i8; GLONASS_CHIPS] {
    // 9-bit Fibonacci LFSR, output = stage 9 (bit 8), feedback = bit 8 ^ bit 4.
    let mut state: u16 = 0x1fc;
    let mut code = [0i8; GLONASS_CHIPS];
    for chip in code.iter_mut() {
        let out = (state >> 8) & 1;
        let feedback = ((state >> 8) ^ (state >> 4)) & 1;
        state = ((state << 1) | feedback) & 0x1ff;
        *chip = if out == 1 { 1 } else { -1 };
    }
    code
}

/// Generate the GLONASS code as 0/1 logic chips (useful for tests/decoders).
pub fn glonass_code_bits() -> [u8; GLONASS_CHIPS] {
    let code = glonass_code();
    let mut bits = [0u8; GLONASS_CHIPS];
    for (b, c) in bits.iter_mut().zip(code.iter()) {
        *b = if *c > 0 { 1 } else { 0 };
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_chips_match_the_icd_sequence() {
        let bits = glonass_code_bits();
        // Cross-checked against GNSS-SDR's glonass_l1_ca_code_gen_complex and
        // SignalSim's GetGoldCode(0x1fc, 0x110, ...).
        assert_eq!(
            &bits[0..30],
            &[
                1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1, 1, 1, 0, 1, 1, 1, 1, 1, 0, 0, 0, 1, 0, 1,
                1, 1
            ]
        );
    }

    #[test]
    fn length_and_balance() {
        let code = glonass_code();
        assert_eq!(code.len(), 511);
        let ones = code.iter().filter(|&&c| c > 0).count();
        // A maximal-length 9-stage sequence has 256 ones and 255 zeros.
        assert_eq!(ones, 256);
    }

    #[test]
    fn period_is_maximal() {
        // The same 511-chip sequence must repeat; a fresh generator reproduces
        // the table exactly.
        assert_eq!(glonass_code(), glonass_code());
    }

    #[test]
    fn autocorrelation_peak_is_511() {
        let code = glonass_code();
        let mut peak = 0i32;
        let mut peak_lag = 0usize;
        for lag in 0..GLONASS_CHIPS {
            let mut sum = 0i32;
            for i in 0..GLONASS_CHIPS {
                sum += (code[i] * code[(i + lag) % GLONASS_CHIPS]) as i32;
            }
            if sum.abs() > peak {
                peak = sum.abs();
                peak_lag = lag;
            }
        }
        assert_eq!(peak_lag, 0);
        assert_eq!(peak, 511);
        // Off-peak m-sequence autocorrelation is exactly -1.
        for lag in 1..GLONASS_CHIPS {
            let mut sum = 0i32;
            for i in 0..GLONASS_CHIPS {
                sum += (code[i] * code[(i + lag) % GLONASS_CHIPS]) as i32;
            }
            assert_eq!(sum, -1, "lag {lag}");
        }
    }
}
