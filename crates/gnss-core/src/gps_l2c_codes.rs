//! GPS L2C spreading codes and the CM/CL chip multiplex.
//!
//! Clean-room implementation from IS-GPS-200M §3.2.1.4/§3.2.1.5 and
//! Tables 3-IIa/3-IIb (initial shift-register states).  Both the CM and the CL
//! code come from the same 27-stage linear generator
//!
//! ```text
//!   P(x) = 1 + x^3 + x^4 + x^5 + x^6 + x^9 + x^11 + x^13
//!            + x^16 + x^19 + x^21 + x^24 + x^27
//! ```
//!
//! clocked at 511.5 kchip/s.  The CM code is short-cycled every 10230 chips
//! (20 ms); the CL code every 767250 chips (1.5 s).  On the carrier the two
//! codes are time-multiplexed chip by chip at 1.023 Mchip/s: even chip slots
//! carry CM, odd slots carry CL, so the composite sequence repeats every
//! 1,534,500 slots (1.5 s).  Navigation data is modulo-2 added to the CM chips
//! only.
//!
//! Chips are returned as `+1`/`-1` (logical 0 -> +1, logical 1 -> -1), the
//! same convention as the C/A, L5 and BeiDou generators.
//!
//! The initial-state tables below were checked against three independent
//! sources: IS-GPS-200M Tables 3-IIa/3-IIb (octal), GNSS-SDR 0.0.22
//! `GPS_L2C.h`, and the GNSS-matlab / Gleason L2CM/L2CL generator.  The
//! first-chip vectors in the tests were produced by GNSS-SDR's CM generator
//! and by the independent GNSS-matlab implementation for the CL code.

/// L2 carrier frequency (Hz).
pub const L2C_CARRIER: f64 = 1_227_600_000.0;
/// Composite CM/CL chip-slot rate (slot/s), i.e. 1.023 Mchip/s.
pub const L2C_CHIP_RATE: f64 = 1_023_000.0;
/// CM chips in one 20 ms period.
pub const L2C_CM_CHIPS: usize = 10_230;
/// CL chips in one 1.5 s period.
pub const L2C_CL_CHIPS: usize = 767_250;
/// Composite chip slots in one 1.5 s period (2 x 767250).
pub const L2C_COMPOSITE_SLOTS: usize = 2 * L2C_CL_CHIPS;
/// Composite (CL) code period (s).
pub const L2C_CODE_PERIOD: f64 = 1.5;
/// CM code period (s).
pub const L2C_CM_PERIOD: f64 = 0.020;
/// Even composite slots carry the CM code (data component).
pub const L2C_CM_SLOT_PARITY: u8 = 0;

/// Feedback taps of the 27-stage generator, excluding the x^27 term.
///
/// In the register layout used here bit 0 is the output stage and bit 26 the
/// stage fed back, so the ICD polynomial terms x^3..x^24 map to bits 2..23.
/// (`0o445112474 & 0x03ff_ffff`; the full ICD constant is `0o445112474`.)
pub const L2C_POLY: u32 = 0x0094_953c;

/// CM initial states for PRN 1..=63 (IS-GPS-200M Table 3-IIa / Table 3-IIb,
/// octal).  PRN 33..=37 use the entries labelled 65..=69 in Table 3-IIa.
pub const L2C_CM_INIT: [u32; 63] = [
    0o742417664,
    0o756014035,
    0o002747144,
    0o066265724,
    0o601403471,
    0o703232733,
    0o124510070,
    0o617316361,
    0o047541621,
    0o733031046,
    0o713512145,
    0o024437606,
    0o021264003,
    0o230655351,
    0o001314400,
    0o222021506,
    0o540264026,
    0o205521705,
    0o064022144,
    0o120161274,
    0o044023533,
    0o724744327,
    0o045743577,
    0o741201660,
    0o700274134,
    0o010247261,
    0o713433445,
    0o737324162,
    0o311627434,
    0o710452007,
    0o722462133,
    0o050172213,
    0o500653703,
    0o755077436,
    0o136717361,
    0o756675453,
    0o435506112,
    0o771353753,
    0o226107701,
    0o022025110,
    0o402466344,
    0o752566114,
    0o702011164,
    0o041216771,
    0o047457275,
    0o266333164,
    0o713167356,
    0o060546335,
    0o355173035,
    0o617201036,
    0o157465571,
    0o767360553,
    0o023127030,
    0o431343777,
    0o747317317,
    0o045706125,
    0o002744276,
    0o060036467,
    0o217744147,
    0o603340174,
    0o326616775,
    0o063240065,
    0o111460621,
];

/// CL initial states for PRN 1..=63 (IS-GPS-200M Table 3-IIa / Table 3-IIb,
/// octal).
pub const L2C_CL_INIT: [u32; 63] = [
    0o624145772,
    0o506610362,
    0o220360016,
    0o710406104,
    0o001143345,
    0o053023326,
    0o652521276,
    0o206124777,
    0o015563374,
    0o561522076,
    0o023163525,
    0o117776450,
    0o606516355,
    0o003037343,
    0o046515565,
    0o671511621,
    0o605402220,
    0o002576207,
    0o525163451,
    0o266527765,
    0o006760703,
    0o501474556,
    0o743747443,
    0o615534726,
    0o763621420,
    0o720727474,
    0o700521043,
    0o222567263,
    0o132765304,
    0o746332245,
    0o102300466,
    0o255231716,
    0o437661701,
    0o717047302,
    0o222614207,
    0o561123307,
    0o240713073,
    0o101232630,
    0o132525726,
    0o315216367,
    0o377046065,
    0o655351360,
    0o435776513,
    0o744242321,
    0o024346717,
    0o562646415,
    0o731455342,
    0o723352536,
    0o000013134,
    0o011566642,
    0o475432222,
    0o463506741,
    0o617127534,
    0o026050332,
    0o733774235,
    0o751477772,
    0o417631550,
    0o052247456,
    0o560404163,
    0o417751005,
    0o004302173,
    0o715005045,
    0o001154457,
];

/// 27-stage L2C generator in the ICD register layout.
///
/// Bit 0 is the stage shifted out as the next chip; bit 26 is the feedback
/// stage.  The tapped stages are XORed with the output bit as it is fed back,
/// which reproduces the polynomial realisation of IS-GPS-200M Figure 3-11.
struct L2cLfsr {
    state: u32,
}

impl L2cLfsr {
    fn new(state: u32) -> Self {
        Self {
            state: state & 0x07ff_ffff,
        }
    }

    fn next_bit(&mut self) -> u8 {
        let out = self.state & 1;
        self.state = (self.state >> 1) | (out << 26);
        if out == 1 {
            self.state ^= L2C_POLY;
        }
        out as u8
    }
}

fn prn_index(prn: u8) -> Option<usize> {
    if (1..=63).contains(&prn) {
        Some(prn as usize - 1)
    } else {
        None
    }
}

fn generate(init: u32, chips: usize) -> Vec<i8> {
    let mut lfsr = L2cLfsr::new(init);
    let mut code = Vec::with_capacity(chips);
    for _ in 0..chips {
        // Logical 1 is transmitted as -1, logical 0 as +1.
        code.push(if lfsr.next_bit() == 1 { -1 } else { 1 });
    }
    code
}

/// Generate the 10230-chip CM (data) code for `prn` (1..=63).
pub fn l2c_cm_code(prn: u8) -> Option<Vec<i8>> {
    let idx = prn_index(prn)?;
    Some(generate(L2C_CM_INIT[idx], L2C_CM_CHIPS))
}

/// Generate the 767250-chip CL (pilot) code for `prn` (1..=63).
pub fn l2c_cl_code(prn: u8) -> Option<Vec<i8>> {
    let idx = prn_index(prn)?;
    Some(generate(L2C_CL_INIT[idx], L2C_CL_CHIPS))
}

/// Interleave CM and CL chip by chip (even slots CM, odd slots CL).
pub fn l2c_composite_from(cm: &[i8], cl: &[i8]) -> Vec<i8> {
    let mut code = Vec::with_capacity(2 * cl.len());
    for i in 0..cl.len() {
        code.push(cm[i % cm.len()]);
        code.push(cl[i]);
    }
    code
}

/// Generate the composite 1,534,500-slot CM/CL sequence for `prn` (1..=63).
///
/// Even slot indices carry CM chips, odd slot indices carry CL chips.  The
/// sequence repeats after 1.5 s (75 CM periods).
pub fn l2c_composite_code(prn: u8) -> Option<Vec<i8>> {
    let cm = l2c_cm_code(prn)?;
    let cl = l2c_cl_code(prn)?;
    Some(l2c_composite_from(&cm, &cl))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// First 24 CM chips (logical bits) for PRNs 1, 2, 12, 31.
    ///
    /// Produced by GNSS-SDR 0.0.22's independent CM generator
    /// (`gps_l2c_m_code_gen_float`) and reproduced by the ICD table above.
    const CM_FIRST: [(u8, &str); 4] = [
        (1, "001010111101111000011110"),
        (2, "101000011111000000100011"),
        (12, "011010001011110101000011"),
        (31, "110010101101011010110010"),
    ];

    /// First 24 CL chips (logical bits) for PRNs 1, 2, 12, 31, from the
    /// GNSS-matlab / Gleason L2CL generator (same ICD tables).
    const CL_FIRST: [(u8, &str); 4] = [
        (1, "010100110111110001000100"),
        (2, "010000000010010111011010"),
        (12, "000101111101000010011001"),
        (31, "011001001101111110100100"),
    ];

    fn bits(code: &[i8], n: usize) -> String {
        code[..n]
            .iter()
            .map(|c| if *c < 0 { '1' } else { '0' })
            .collect()
    }

    #[test]
    fn l2c_codes_have_the_right_length_and_balance() {
        for prn in 1..=63u8 {
            let cm = l2c_cm_code(prn).unwrap();
            let cl = l2c_cl_code(prn).unwrap();
            assert_eq!(cm.len(), L2C_CM_CHIPS);
            assert_eq!(cl.len(), L2C_CL_CHIPS);
            // Maximal-length sequences are balanced to within one chip.
            let cm_ones = cm.iter().filter(|c| **c < 0).count();
            let cl_ones = cl.iter().filter(|c| **c < 0).count();
            assert!(
                (L2C_CM_CHIPS / 2 - 1..=L2C_CM_CHIPS / 2 + 1).contains(&cm_ones),
                "PRN {prn} CM has {cm_ones} ones"
            );
            assert!(
                (L2C_CL_CHIPS / 2 - 1..=L2C_CL_CHIPS / 2 + 1).contains(&cl_ones),
                "PRN {prn} CL has {cl_ones} ones"
            );
        }
        assert!(l2c_cm_code(0).is_none());
        assert!(l2c_cl_code(64).is_none());
    }

    #[test]
    fn l2c_cm_and_cl_are_distinct_and_prn_unique() {
        let mut seen = std::collections::HashSet::new();
        for prn in 1..=63u8 {
            let cm = l2c_cm_code(prn).unwrap();
            let cl = l2c_cl_code(prn).unwrap();
            assert_ne!(cm, cl, "PRN {prn} CM equals CL");
            assert!(seen.insert(cm), "PRN {prn} CM duplicates an earlier code");
            // CL codes are far longer, so compare only the first CM-length
            // window when looking for duplicates.
            assert!(
                seen.insert(cl[..L2C_CM_CHIPS].to_vec()),
                "PRN {prn} CL duplicates an earlier code"
            );
        }
    }

    #[test]
    fn l2c_zero_lag_autocorrelation_is_full_length() {
        for prn in 1..=63u8 {
            let cm = l2c_cm_code(prn).unwrap();
            let corr: i32 = cm.iter().map(|c| i32::from(*c) * i32::from(*c)).sum();
            assert_eq!(corr, L2C_CM_CHIPS as i32);
        }
    }

    #[test]
    fn l2c_first_chips_match_the_independent_generators() {
        for (prn, want) in CM_FIRST {
            let code = l2c_cm_code(prn).unwrap();
            assert_eq!(bits(&code, 24), want, "PRN {prn} CM");
        }
        for (prn, want) in CL_FIRST {
            let code = l2c_cl_code(prn).unwrap();
            assert_eq!(bits(&code, 24), want, "PRN {prn} CL");
        }
    }

    #[test]
    fn l2c_composite_interleaves_cm_and_cl() {
        let prn = 7;
        let cm = l2c_cm_code(prn).unwrap();
        let cl = l2c_cl_code(prn).unwrap();
        let composite = l2c_composite_code(prn).unwrap();
        assert_eq!(composite.len(), L2C_COMPOSITE_SLOTS);
        for i in 0..L2C_COMPOSITE_SLOTS {
            let want = if i.is_multiple_of(2) {
                cm[(i / 2) % L2C_CM_CHIPS]
            } else {
                cl[i / 2]
            };
            assert_eq!(composite[i], want, "slot {i}");
        }
    }

    #[test]
    fn l2c_composite_periods_are_20_ms_and_1_5_s() {
        let prn = 1;
        let composite = l2c_composite_code(prn).unwrap();
        // The CM chips (even slots) repeat every 10230 chips = 20460 slots.
        for k in [1usize, 2, 37, 74] {
            let off = k * 2 * L2C_CM_CHIPS;
            for j in 0..L2C_CM_CHIPS {
                assert_eq!(
                    composite[off + 2 * j],
                    composite[2 * j],
                    "CM epoch {k} chip {j}"
                );
            }
        }
        // The CL chips (odd slots) do not repeat within one composite period.
        assert_ne!(composite[1], composite[1 + 2 * L2C_CM_CHIPS]);
        // The whole composite is 1.5 s at 1.023 Mchip/s.
        assert_eq!(L2C_COMPOSITE_SLOTS, 1_534_500);
        assert!(
            (L2C_COMPOSITE_SLOTS as f64 / L2C_CHIP_RATE - L2C_CODE_PERIOD).abs() < 1e-12,
            "composite period"
        );
        assert!(
            (L2C_CM_CHIPS as f64 / (L2C_CHIP_RATE / 2.0) - L2C_CM_PERIOD).abs() < 1e-12,
            "CM period"
        );
    }
}
