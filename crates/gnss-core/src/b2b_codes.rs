//! BeiDou B2b ranging code (single data component).
//!
//! Clean-room implementation from BDS-SIS-ICD-B2b-1.0 §5.  B2b has a single
//! specified component, B2b_I, which carries the navigation data.  There is no
//! pilot component and no secondary code in the ICD: the PPP-B2b document
//! describes a Q component only as "TBD" for later GEO satellites, and the
//! reference implementation also generates a pilot-less code.
//!
//! Each satellite uses a 10230-chip Gold code at 10.23 Mchip/s (1 ms period):
//!
//! ```text
//! g1(x) = 1 + x^9 + x^10 + x^13   (implementation G1 polynomial 0x192c)
//! g2(x) = 1 + x^3 + x^4 + x^6 + x^9 + x^12 + x^13  (0x1301)
//! ```
//!
//! Register 1 starts all-ones and is reset after chip 8190; register 2 starts
//! from the per-PRN state in ICD Table 5-1 (stored LSB-first).  Only PRN 6..=58
//! have a published B2b code (53 codes); the reference's GEO placeholder
//! (`PRN < 6 || PRN > 58` -> zero initial states) degenerates to an all-`+1`
//! sequence and is deliberately not emitted here.
//!
//! The code table was verified against the first and last 24 chips printed in
//! ICD Table 5-1 for all 53 PRNs (see the unit tests).

use crate::beidou_codes::Lfsr;

/// Chips in one B2b code period (1 ms).
pub const B2B_CHIPS: usize = 10230;
/// B2b chip rate (chip/s).
pub const B2B_CHIP_RATE: f64 = 10_230_000.0;
/// B2b code period (s).
pub const B2B_CODE_PERIOD: f64 = 1.0e-3;

/// B2b carrier frequency (Hz), shared with Galileo E5b.
pub const B2B_CARRIER: f64 = 1_207_140_000.0;
/// Minimum sample rate that preserves the BPSK(10) main lobe.
pub const B2B_MIN_SAMPLE_RATE: f64 = 20_460_000.0;

/// G1 feedback polynomial (implementation order, see module docs).
const B2B_G1_POLY: u16 = 0x192c;
/// G2 feedback polynomial.
const B2B_G2_POLY: u16 = 0x1301;
/// Fixed initial state of the G2 register (register 1 of the ICD).
const B2B_G2_INIT: u16 = 0x1fff;
/// Chip index at which G2 (register 1 of the ICD) is re-initialised.
const B2B_G2_RESET: usize = 8190;

/// First supported PRN.
pub const B2B_FIRST_PRN: u8 = 6;
/// Last supported PRN.
pub const B2B_LAST_PRN: u8 = 58;

/// Initial states of the G1 register for PRN 1..=63 (ICD Table 5-1, LSB-first).
///
/// Only indices 5..=57 (PRN 6..=58) are defined by the ICD; the surrounding
/// entries are zero in the reference table and are rejected by [`b2b_code`].
const B2B_INIT: [u16; 63] = [
    0x0000, 0x0000, 0x0000, 0x0000, 0x0000, 0x0eb1, 0x0ef1, 0x1bf1, 0x1299, 0x0b79, 0x1585, 0x0445,
    0x1545, 0x1b45, 0x0745, 0x18a5, 0x1de5, 0x1015, 0x0f95, 0x1ab5, 0x11b5, 0x194d, 0x08cd, 0x032d,
    0x0dad, 0x09ed, 0x1fed, 0x091d, 0x079d, 0x10bd, 0x027d, 0x057d, 0x1afd, 0x19fd, 0x1143, 0x0523,
    0x1da3, 0x1113, 0x1313, 0x1ab3, 0x11b3, 0x0973, 0x154b, 0x05cb, 0x1a6b, 0x1d5b, 0x0587, 0x1827,
    0x1a27, 0x18a7, 0x02a7, 0x1b97, 0x1d37, 0x024f, 0x052f, 0x132f, 0x0b6f, 0x03ef, 0x0000, 0x0000,
    0x0000, 0x0000, 0x0000,
];

/// True when `prn` has a published B2b ranging code.
pub fn is_b2b_prn(prn: u8) -> bool {
    (B2B_FIRST_PRN..=B2B_LAST_PRN).contains(&prn)
}

/// Generate the B2b ranging code for `prn` (6..=58).
///
/// Returns `+1`/`-1` chips (logical 0 -> `+1`, logical 1 -> `-1`).  GEO PRNs
/// (1..=5 and 59..=63) have no published B2b code and return `None`.
pub fn b2b_code(prn: u8) -> Option<Vec<i8>> {
    if !is_b2b_prn(prn) {
        return None;
    }
    let g1_init = B2B_INIT[prn as usize - 1];
    let mut g1 = Lfsr::new(g1_init, B2B_G1_POLY, 13);
    let mut g2 = Lfsr::new(B2B_G2_INIT, B2B_G2_POLY, 13);
    let mut code = Vec::with_capacity(B2B_CHIPS);
    for i in 0..B2B_CHIPS {
        if i == B2B_G2_RESET {
            g2.reset(B2B_G2_INIT);
        }
        let chip = g1.next_bit() ^ g2.next_bit();
        code.push(if chip == 1 { -1 } else { 1 });
    }
    Some(code)
}

/// Generate the B2b code as 0/1 logic chips.
pub fn b2b_code_bits(prn: u8) -> Option<Vec<u8>> {
    b2b_code(prn).map(|code| {
        code.into_iter()
            .map(|c| if c > 0 { 0 } else { 1 })
            .collect()
    })
}

/// Render 24 chips as an octal string (MSB first), as printed in ICD Table 5-1.
#[cfg(test)]
fn octal24(chips: &[i8]) -> String {
    let value = chips
        .iter()
        .take(24)
        .fold(0u32, |acc, &c| (acc << 1) | u32::from(c < 0));
    format!("{value:08o}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_published_prn_has_a_10230_chip_balanced_code() {
        for prn in B2B_FIRST_PRN..=B2B_LAST_PRN {
            let code = b2b_code(prn).unwrap();
            assert_eq!(code.len(), B2B_CHIPS, "PRN {prn}");
            let ones = code.iter().filter(|c| **c < 0).count();
            assert!(
                (5000..=5250).contains(&ones),
                "PRN {prn} has {ones} ones of {B2B_CHIPS}"
            );
        }
    }

    #[test]
    fn first_and_last_24_chips_match_icd_table_5_1_for_all_53_codes() {
        // ICD Table 5-1: PRN, first 24 chips, last 24 chips (octal, MSB first).
        const ICD: [(u8, &str, &str); 53] = [
            (6, "42471422", "44530033"),
            (7, "42071026", "63454537"),
            (8, "10070621", "52114120"),
            (9, "32631660", "15654621"),
            (10, "51031210", "12615765"),
            (11, "24752203", "23740542"),
            (12, "67353533", "07467654"),
            (13, "25353617", "52575257"),
            (14, "11351722", "55226274"),
            (15, "61351343", "01160270"),
            (16, "16550441", "50756326"),
            (17, "04153547", "27542214"),
            (18, "37651752", "10640254"),
            (19, "40652553", "14350465"),
            (20, "12451253", "57452211"),
            (21, "34450664", "00071604"),
            (22, "15313657", "10263607"),
            (23, "56312563", "13020015"),
            (24, "71510447", "47474176"),
            (25, "44513562", "16076344"),
            (26, "54112445", "55540654"),
            (27, "00111432", "62507667"),
            (28, "55610115", "63416213"),
            (29, "60613030", "32014021"),
            (30, "36410161", "43533653"),
            (31, "73013021", "61313161"),
            (32, "65010372", "03246551"),
            (33, "12013173", "07756360"),
            (34, "14011703", "01251744"),
            (35, "35360744", "27367153"),
            (36, "65561461", "77223601"),
            (37, "04561533", "11666400"),
            (38, "35661303", "35322566"),
            (39, "31661552", "07107560"),
            (40, "12463623", "46612101"),
            (41, "34462214", "11231514"),
            (42, "55062742", "50710211"),
            (43, "25323543", "34555532"),
            (44, "64320656", "03034702"),
            (45, "13121550", "75766350"),
            (46, "05221747", "50550432"),
            (47, "64741521", "45030464"),
            (48, "17540076", "01547030"),
            (49, "13540627", "33762036"),
            (50, "16541066", "57616221"),
            (51, "72540775", "55327237"),
            (52, "10640752", "16072557"),
            (53, "05442537", "64716537"),
            (54, "73301542", "21130334"),
            (55, "65500312", "16343063"),
            (56, "31503365", "21304050"),
            (57, "51102623", "36574544"),
            (58, "70100474", "31701764"),
        ];
        for (prn, first, last) in ICD {
            let code = b2b_code(prn).unwrap();
            assert_eq!(octal24(&code[..24]), first, "PRN {prn} head");
            assert_eq!(octal24(&code[B2B_CHIPS - 24..]), last, "PRN {prn} tail");
        }
    }

    #[test]
    fn all_codes_are_distinct() {
        let mut seen = std::collections::HashSet::new();
        for prn in B2B_FIRST_PRN..=B2B_LAST_PRN {
            let code = b2b_code_bits(prn).unwrap();
            assert!(seen.insert(code), "PRN {prn} duplicates an earlier code");
        }
        assert_eq!(seen.len(), 53);
    }

    #[test]
    fn geo_prns_are_rejected_instead_of_emitting_a_placeholder() {
        // The reference maps PRN < 6 or > 58 to zero initial states, which
        // produces an all-+1 (constant) sequence.  That is a placeholder, not a
        // defined B2b code, so it must never reach the synthesizer.
        for prn in [0u8, 1, 2, 3, 4, 5, 59, 60, 61, 62, 63, 64] {
            assert!(!is_b2b_prn(prn), "PRN {prn} should be unsupported");
            assert!(b2b_code(prn).is_none(), "PRN {prn} should have no code");
            assert!(b2b_code_bits(prn).is_none());
        }
    }

    #[test]
    fn autocorrelation_peaks_at_zero_lag() {
        let code = b2b_code(30).unwrap();
        let (mut peak, mut peak_lag) = (0i32, 0usize);
        for lag in 0..B2B_CHIPS {
            let mut sum = 0i32;
            for i in 0..B2B_CHIPS {
                sum += (code[i] * code[(i + lag) % B2B_CHIPS]) as i32;
            }
            if sum.abs() > peak.abs() {
                peak = sum;
                peak_lag = lag;
            }
        }
        assert_eq!(peak_lag, 0);
        assert_eq!(peak, B2B_CHIPS as i32);
    }

    #[test]
    fn the_8190_chip_reset_is_not_a_global_period() {
        // Without the mid-period reset the second half would repeat the first
        // half's G2 state; the ICD requires a reset, so the two halves differ.
        let code = b2b_code(12).unwrap();
        assert_ne!(code[..1024], code[8190..8190 + 1024]);
    }
}
