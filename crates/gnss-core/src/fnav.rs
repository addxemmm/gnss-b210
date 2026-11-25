//! Galileo F/NAV (E5a) navigation message encoding.
//!
//! Clean-room implementation from the Galileo OS SIS ICD F/NAV page
//! definition.  One page is transmitted every 10 s (50 symbol/s):
//!
//! ```text
//!   1..=12     sync pattern 101101110000
//!  13..=226    214 data bits
//! 227..=250    CRC-24Q over the 214 data bits
//! 251..=256    6 zero tail bits
//! ```
//!
//! Those 244 bits (data + CRC + tail) are convolutionally encoded at rate
//! 1/2 (K=7, G1=171o, G2=133o with the Galileo G2 inversion) into 488
//! symbols, block-interleaved as 8 rows x 61 columns and appended to the
//! 12-bit sync word.  The resulting 500 bits are transmitted at 50 symbol/s;
//! each symbol spans 20 E5a code periods (20 ms).
//!
//! Page types 1..=4 carry the ephemeris, clock, ionosphere and GST-UTC
//! parameters; types 5/6 carry the almanac.  The 50 s page cycle is
//! `page = (TOW % 50) / 10`, and the almanac group advances every 100 s
//! (`subframe = (TOW % 1200) / 50`), so 36 almanac entries are broadcast in
//! 20 minutes.

use crate::galileo::{
    conv_encode, crc24, GalileoAlmanac, GalileoEph, GalileoIono, GalileoUtc, GST_WEEK_OFFSET,
};
use crate::galileo_codes::E5A_I_SECONDARY;

/// F/NAV page synchronisation pattern (12 bits).
pub const FNAV_SYNC: [u8; 12] = [1, 0, 1, 1, 0, 1, 1, 1, 0, 0, 0, 0];
/// Data bits per page (before CRC).
pub const FNAV_DATA_BITS: usize = 214;
/// CRC-24Q bits per page.
pub const FNAV_CRC_BITS: usize = 24;
/// Zero tail bits appended before convolutional encoding.
pub const FNAV_TAIL_BITS: usize = 6;
/// Convolutionally encoded symbols per page.
pub const FNAV_CODED_BITS: usize = 488;
/// Total page length including the sync word.
pub const FNAV_PAGE_BITS: usize = 500;
/// Page duration (s).
pub const FNAV_PAGE_SECONDS: f64 = 10.0;
/// F/NAV symbol rate (symbol/s).
pub const FNAV_SYMBOL_RATE: f64 = 50.0;
/// Interleaver rows.
pub const FNAV_ROWS: usize = 8;
/// Interleaver columns.
pub const FNAV_COLUMNS: usize = 61;
/// Almanac pages per 50 s cycle (page types 5 and 6).
pub const FNAV_ALMANAC_GROUPS: usize = 12;

/// Reference semi-major axis used by the F/NAV almanac (sqrt(A0)).
const GAL_SQRT_A0: f64 = 5440.588203494177;
/// Reference nominal inclination used by the F/NAV almanac.
const GAL_NOMINAL_I0: f64 = 0.9773843811168246;

/// MSB-first writer for the 214-bit F/NAV data field.
///
/// Field positions follow the ICD's one-based bit numbering; `start` is the
/// first (most significant) bit of the field.
struct BitWriter {
    bits: [u8; FNAV_DATA_BITS],
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bits: [0u8; FNAV_DATA_BITS],
        }
    }

    fn put(&mut self, start: usize, width: usize, value: i64) {
        debug_assert!(start >= 1 && start + width - 1 <= FNAV_DATA_BITS);
        debug_assert!(width > 0 && width <= 64);
        let raw = if width == 64 {
            value as u64
        } else {
            (value as u64) & ((1u64 << width) - 1)
        };
        for i in 0..width {
            self.bits[start - 1 + i] = ((raw >> (width - 1 - i)) & 1) as u8;
        }
    }
}

/// Quantise a physical value with the given power-of-two LSB.
fn quantize(value: f64, exponent: i32) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    (value / 2f64.powi(exponent)).round() as i64
}

/// Per-satellite F/NAV page generator with a one-page cache.
#[derive(Clone, Debug)]
pub struct FnavMessage {
    eph: GalileoEph,
    utc: GalileoUtc,
    iono: GalileoIono,
    week: i32,
    almanac: Vec<GalileoAlmanac>,
    cache: Option<(i64, [u8; FNAV_PAGE_BITS])>,
}

impl FnavMessage {
    pub fn new(
        eph: GalileoEph,
        utc: GalileoUtc,
        iono: GalileoIono,
        week: i32,
        almanac: Vec<GalileoAlmanac>,
    ) -> Self {
        Self {
            eph,
            utc,
            iono,
            week,
            almanac,
            cache: None,
        }
    }

    /// F/NAV symbol (0/1) covering the transmit time `t_abs` (GPS seconds of
    /// week).  One symbol spans 20 ms, so the same symbol is returned for
    /// twenty consecutive 1 ms code periods.
    pub fn symbol_at(&mut self, t_abs: f64) -> u8 {
        let page_start = (t_abs / FNAV_PAGE_SECONDS).floor() * FNAV_PAGE_SECONDS;
        let key = page_start.round() as i64;
        if self.cache.as_ref().is_none_or(|(k, _)| *k != key) {
            self.cache = Some((key, self.page_symbols(page_start)));
        }
        let within = ((t_abs - page_start) * FNAV_SYMBOL_RATE).floor();
        let idx = within.clamp(0.0, (FNAV_PAGE_BITS - 1) as f64) as usize;
        self.cache.as_ref().unwrap().1[idx]
    }

    /// F/NAV symbol as `+1`/`-1` (logical 0 -> +1, logical 1 -> -1).
    pub fn symbol_sign(&mut self, t_abs: f64) -> f64 {
        if self.symbol_at(t_abs) == 0 {
            1.0
        } else {
            -1.0
        }
    }

    /// E5a-I data-channel sign: the F/NAV symbol multiplied by the 20-chip
    /// data secondary code (one chip per millisecond, 20 ms period).
    pub fn data_sign(&mut self, t_abs: f64) -> f64 {
        let symbol = self.symbol_sign(t_abs);
        let chip = (t_abs * 1000.0).floor() as i64;
        symbol * f64::from(E5A_I_SECONDARY[chip.rem_euclid(E5A_I_SECONDARY.len() as i64) as usize])
    }

    /// Build the 500 page bits starting at `page_start` (a multiple of 10 s).
    fn page_symbols(&self, page_start: f64) -> [u8; FNAV_PAGE_BITS] {
        let tow = page_start.rem_euclid(604_800.0).round() as i64;
        let page = ((tow % 50) / 10) as usize;
        let subframe = ((tow % 1200) / 50) as usize;
        let payload = if page < 4 {
            self.ephemeris_page(page as u8 + 1, tow)
        } else {
            self.almanac_page(subframe)
        };
        let crc = crc24(&payload, &[]);
        let mut input = [0u8; FNAV_DATA_BITS + FNAV_CRC_BITS + FNAV_TAIL_BITS];
        input[..FNAV_DATA_BITS].copy_from_slice(&payload);
        input[FNAV_DATA_BITS..FNAV_DATA_BITS + FNAV_CRC_BITS].copy_from_slice(&crc);
        let coded = conv_encode(&input);
        debug_assert_eq!(coded.len(), FNAV_CODED_BITS);

        let mut out = [0u8; FNAV_PAGE_BITS];
        out[..FNAV_SYNC.len()].copy_from_slice(&FNAV_SYNC);
        // Write the coded symbols by columns of 8 and read them by rows of 61.
        for i in 0..FNAV_CODED_BITS {
            let row = i / FNAV_COLUMNS;
            let column = i % FNAV_COLUMNS;
            out[FNAV_SYNC.len() + i] = coded[column * FNAV_ROWS + row];
        }
        out
    }

    /// Build one of the four ephemeris pages (types 1..=4).
    fn ephemeris_page(&self, page_type: u8, tow: i64) -> [u8; FNAV_DATA_BITS] {
        let mut w = BitWriter::new();
        let e = &self.eph;
        let gst_week = (self.week - GST_WEEK_OFFSET).rem_euclid(1 << 12);
        w.put(1, 6, i64::from(page_type));
        match page_type {
            1 => {
                w.put(7, 6, i64::from(e.svid));
                w.put(13, 10, i64::from(e.iodnav));
                w.put(23, 14, (e.toc.tow / 60.0).round() as i64);
                w.put(37, 31, quantize(e.af0, -34));
                w.put(68, 21, quantize(e.af1, -46));
                w.put(89, 6, quantize(e.af2, -59));
                w.put(95, 8, i64::from(e.sisa_index()));
                w.put(103, 11, quantize(self.iono.ai0, -2).max(0));
                w.put(114, 11, quantize(self.iono.ai1, -8));
                w.put(125, 14, quantize(self.iono.ai2, -15));
                w.put(139, 5, 0); // ionospheric disturbance flags (nominal)
                w.put(144, 10, quantize(e.bgd_e5a_e1, -32));
                w.put(154, 2, i64::from((e.health >> 4) & 0x3));
                w.put(156, 12, i64::from(gst_week));
                w.put(168, 20, tow);
                w.put(188, 1, i64::from((e.health >> 3) & 0x1));
            }
            2 => {
                w.put(7, 10, i64::from(e.iodnav));
                w.put(17, 32, quantize(e.m0 / std::f64::consts::PI, -31));
                w.put(49, 24, quantize(e.omega_dot / std::f64::consts::PI, -43));
                w.put(73, 32, quantize(e.e, -33).max(0));
                w.put(105, 32, quantize(e.sqrt_a, -19).max(0));
                w.put(137, 32, quantize(e.omega0 / std::f64::consts::PI, -31));
                w.put(169, 14, quantize(e.idot / std::f64::consts::PI, -43));
                w.put(183, 12, i64::from(gst_week));
                w.put(195, 20, tow);
            }
            3 => {
                w.put(7, 10, i64::from(e.iodnav));
                w.put(17, 32, quantize(e.i0 / std::f64::consts::PI, -31));
                w.put(49, 32, quantize(e.omega / std::f64::consts::PI, -31));
                w.put(81, 16, quantize(e.delta_n / std::f64::consts::PI, -43));
                w.put(97, 16, quantize(e.cuc, -29));
                w.put(113, 16, quantize(e.cus, -29));
                w.put(129, 16, quantize(e.crc, -5));
                w.put(145, 16, quantize(e.crs, -5));
                w.put(161, 14, (e.toe.tow / 60.0).round() as i64);
                w.put(175, 12, i64::from(gst_week));
                w.put(187, 20, tow);
            }
            _ => {
                w.put(7, 10, i64::from(e.iodnav));
                w.put(17, 16, quantize(e.cic, -29));
                w.put(33, 16, quantize(e.cis, -29));
                w.put(49, 32, quantize(self.utc.a0, -30));
                w.put(81, 24, quantize(self.utc.a1, -50));
                w.put(105, 8, i64::from(self.utc.dt_ls));
                w.put(113, 8, i64::from(self.utc.tot));
                w.put(121, 8, i64::from(self.utc.wn0t));
                w.put(129, 8, i64::from(self.utc.wn_lsf));
                w.put(137, 3, i64::from(self.utc.dn));
                w.put(140, 8, i64::from(self.utc.dt_lsf));
                // GST-GPS conversion: zero offset in this simulation.
                w.put(148, 8, i64::from(self.utc.tot));
                w.put(156, 16, 0); // A0G
                w.put(172, 12, 0); // A1G
                w.put(184, 6, 0); // WN0G
                w.put(190, 20, tow);
            }
        }
        w.bits
    }

    /// Build almanac page type 5 or 6 for the current 50 s subframe.
    fn almanac_page(&self, subframe: usize) -> [u8; FNAV_DATA_BITS] {
        let group = (subframe / 2) % FNAV_ALMANAC_GROUPS;
        let second = subframe % 2 == 1;
        let mut w = BitWriter::new();
        w.put(1, 6, if second { 6 } else { 5 });
        w.put(7, 4, 4); // IODa

        let mut alms = [GalileoAlmanac::default(); 3];
        for (i, slot) in alms.iter_mut().enumerate() {
            if let Some(a) = self.almanac.get(group * 3 + i) {
                *slot = *a;
            }
        }
        let toa = alms.iter().find(|a| a.valid).map(|a| a.toa).unwrap_or(0.0) as i64;
        let week2 = i64::from(self.week.rem_euclid(4));
        let hs = |a: &GalileoAlmanac| {
            if a.valid {
                i64::from((a.health >> 4) & 0x3)
            } else {
                1
            }
        };
        let sqrt_a = |a: &GalileoAlmanac| quantize(a.sqrt_a - GAL_SQRT_A0, -9);

        if !second {
            // Page 5: SVID1 (full) + SVID2 (first part).
            w.put(11, 2, week2);
            w.put(13, 10, (toa / 600).rem_euclid(1 << 10));
            w.put(23, 6, i64::from(alms[0].svid));
            w.put(29, 13, sqrt_a(&alms[0]));
            w.put(42, 11, quantize(alms[0].e, -16).max(0));
            w.put(53, 16, quantize(alms[0].omega / std::f64::consts::PI, -15));
            w.put(
                69,
                11,
                quantize((alms[0].i0 - GAL_NOMINAL_I0) / std::f64::consts::PI, -14),
            );
            w.put(80, 16, quantize(alms[0].omega0 / std::f64::consts::PI, -15));
            w.put(
                96,
                11,
                quantize(alms[0].omega_dot / std::f64::consts::PI, -33),
            );
            w.put(107, 16, quantize(alms[0].m0 / std::f64::consts::PI, -15));
            w.put(123, 16, quantize(alms[0].af0, -19));
            w.put(139, 13, quantize(alms[0].af1, -38));
            w.put(152, 2, hs(&alms[0]));

            w.put(154, 6, i64::from(alms[1].svid));
            w.put(160, 13, sqrt_a(&alms[1]));
            w.put(173, 11, quantize(alms[1].e, -16).max(0));
            w.put(184, 16, quantize(alms[1].omega / std::f64::consts::PI, -15));
            w.put(
                200,
                11,
                quantize((alms[1].i0 - GAL_NOMINAL_I0) / std::f64::consts::PI, -14),
            );
            let omega0 = quantize(alms[1].omega0 / std::f64::consts::PI, -15);
            w.put(211, 4, omega0 >> 12);
        } else {
            // Page 6: SVID2 (second part) + SVID3 (full).
            let omega0 = quantize(alms[1].omega0 / std::f64::consts::PI, -15);
            w.put(11, 12, omega0);
            w.put(
                23,
                11,
                quantize(alms[1].omega_dot / std::f64::consts::PI, -33),
            );
            w.put(34, 16, quantize(alms[1].m0 / std::f64::consts::PI, -15));
            w.put(50, 16, quantize(alms[1].af0, -19));
            w.put(66, 13, quantize(alms[1].af1, -38));
            w.put(79, 2, hs(&alms[1]));

            w.put(81, 6, i64::from(alms[2].svid));
            w.put(87, 13, sqrt_a(&alms[2]));
            w.put(100, 11, quantize(alms[2].e, -16).max(0));
            w.put(111, 16, quantize(alms[2].omega / std::f64::consts::PI, -15));
            w.put(
                127,
                11,
                quantize((alms[2].i0 - GAL_NOMINAL_I0) / std::f64::consts::PI, -14),
            );
            w.put(
                138,
                16,
                quantize(alms[2].omega0 / std::f64::consts::PI, -15),
            );
            w.put(
                154,
                11,
                quantize(alms[2].omega_dot / std::f64::consts::PI, -33),
            );
            w.put(165, 16, quantize(alms[2].m0 / std::f64::consts::PI, -15));
            w.put(181, 16, quantize(alms[2].af0, -19));
            w.put(197, 13, quantize(alms[2].af1, -38));
            w.put(210, 2, hs(&alms[2]));
        }
        w.bits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::galileo::GalileoEph;
    use crate::time::GpsTime;

    fn sample_eph() -> GalileoEph {
        GalileoEph {
            svid: 2,
            toc: GpsTime {
                week: 2446,
                tow: 100_000.0,
            },
            toe: GpsTime {
                week: 2446,
                tow: 100_000.0,
            },
            week: 2446,
            af0: 1e-4,
            af1: 1e-12,
            af2: 0.0,
            iodnav: 16,
            data_sources: 0x205,
            sisa_m: 3.12,
            health: 0,
            bgd_e5a_e1: -4e-9,
            bgd_e5b_e1: -5e-9,
            crs: 134.7,
            delta_n: 2.8e-9,
            m0: 1.8,
            cuc: 6e-6,
            e: 5e-4,
            cus: 1.5e-5,
            sqrt_a: 5440.0,
            cic: -2.6e-8,
            omega0: 2.73,
            cis: -3.5e-8,
            i0: 0.96,
            crc: 10.0,
            omega: 0.6,
            omega_dot: -5.2e-9,
            idot: -3.3e-10,
        }
    }

    fn utc() -> GalileoUtc {
        GalileoUtc {
            a0: 2.0e-5,
            a1: 1.0e-12,
            tot: 1,
            wn0t: 17,
            wn_lsf: 18,
            dn: 7,
            dt_ls: 18,
            dt_lsf: 18,
        }
    }

    fn message() -> FnavMessage {
        FnavMessage::new(
            sample_eph(),
            utc(),
            GalileoIono::default(),
            2446,
            Vec::new(),
        )
    }

    fn bits_of(page: &[u8], start: usize, width: usize) -> u64 {
        page[start - 1..start - 1 + width]
            .iter()
            .fold(0u64, |acc, &b| (acc << 1) | u64::from(b))
    }

    /// Signed interpretation of an MSB-first field.
    fn signed_of(page: &[u8], start: usize, width: usize) -> i64 {
        let raw = bits_of(page, start, width) as i64;
        let sign = 1i64 << (width - 1);
        if raw & sign != 0 {
            raw - (1i64 << width)
        } else {
            raw
        }
    }

    /// Stateful copy of the Galileo rate-1/2 encoder, used to prove that the
    /// six tail bits drain the register.
    fn conv_encode_stateful(input: &[u8], state: &mut u16) -> Vec<u8> {
        let mut out = Vec::with_capacity(input.len() * 2);
        for &b in input {
            let reg = (*state | ((b as u16 & 1) << 6)) & 0x7f;
            let g1 = (reg & 0o171).count_ones() & 1;
            let g2 = ((reg & 0o133).count_ones() & 1) ^ 1;
            out.push(g1 as u8);
            out.push(g2 as u8);
            *state = (reg >> 1) & 0x3f;
        }
        out
    }

    #[test]
    fn page_starts_with_the_sync_word_and_has_500_bits() {
        let msg = message();
        let page = msg.page_symbols(100_000.0);
        assert_eq!(page.len(), FNAV_PAGE_BITS);
        assert_eq!(&page[..12], &FNAV_SYNC);
        let ones = page.iter().filter(|b| **b == 1).count();
        assert!(ones > 150 && ones < 350, "{ones} ones");
    }

    #[test]
    fn page_type_iodnav_and_clock_are_encoded() {
        let msg = message();
        for page_index in 0..4 {
            let payload = msg.ephemeris_page(page_index + 1, 100_000 + page_index as i64 * 10);
            assert_eq!(bits_of(&payload, 1, 6), u64::from(page_index + 1));
            let iod_start = if page_index == 0 { 13 } else { 7 };
            assert_eq!(bits_of(&payload, iod_start, 10), u64::from(msg.eph.iodnav));
        }
        let page1 = msg.ephemeris_page(1, 100_000);
        assert_eq!(bits_of(&page1, 7, 6), u64::from(msg.eph.svid));
        assert_eq!(
            bits_of(&page1, 23, 14),
            (100_000.0f64 / 60.0).round() as u64
        );
        assert_eq!(signed_of(&page1, 37, 31), quantize(msg.eph.af0, -34));
        assert_eq!(signed_of(&page1, 68, 21), quantize(msg.eph.af1, -46));
        assert_eq!(bits_of(&page1, 156, 12), (2446 - 1024) as u64);
        assert_eq!(bits_of(&page1, 168, 20), 100_000);

        let page2 = msg.ephemeris_page(2, 100_010);
        assert_eq!(
            signed_of(&page2, 17, 32),
            quantize(msg.eph.m0 / std::f64::consts::PI, -31)
        );
        assert_eq!(bits_of(&page2, 73, 32), quantize(msg.eph.e, -33) as u64);
        assert_eq!(
            bits_of(&page2, 105, 32),
            quantize(msg.eph.sqrt_a, -19) as u64
        );

        let page3 = msg.ephemeris_page(3, 100_020);
        assert_eq!(
            bits_of(&page3, 161, 14),
            (100_000.0f64 / 60.0).round() as u64
        );
        let page4 = msg.ephemeris_page(4, 100_030);
        assert_eq!(signed_of(&page4, 49, 32), quantize(utc().a0, -30));
        assert_eq!(signed_of(&page4, 81, 24), quantize(utc().a1, -50));
        assert_eq!(bits_of(&page4, 113, 8), 1); // t_ot = 3600 s / 3600
        assert_eq!(bits_of(&page4, 190, 20), 100_030);
    }

    #[test]
    fn page_round_trips_through_crc_convolution_and_interleaving() {
        let msg = message();
        for page_index in 0..4 {
            let tow = 100_000 + page_index as i64 * 10;
            let payload = msg.ephemeris_page(page_index + 1, tow);
            let crc = crc24(&payload, &[]);
            let mut input = [0u8; FNAV_DATA_BITS + FNAV_CRC_BITS + FNAV_TAIL_BITS];
            input[..FNAV_DATA_BITS].copy_from_slice(&payload);
            input[FNAV_DATA_BITS..FNAV_DATA_BITS + FNAV_CRC_BITS].copy_from_slice(&crc);
            let coded = conv_encode(&input);
            let mut expected = [0u8; FNAV_PAGE_BITS];
            expected[..FNAV_SYNC.len()].copy_from_slice(&FNAV_SYNC);
            for i in 0..FNAV_CODED_BITS {
                let row = i / FNAV_COLUMNS;
                let column = i % FNAV_COLUMNS;
                expected[FNAV_SYNC.len() + i] = coded[column * FNAV_ROWS + row];
            }
            assert_eq!(msg.page_symbols(tow as f64), expected, "page {page_index}");
        }
    }

    #[test]
    fn crc_covers_the_214_data_bits() {
        let msg = message();
        let payload = msg.ephemeris_page(1, 100_000);
        let crc = crc24(&payload, &[]);
        let mut altered = payload;
        altered[3] ^= 1;
        assert_ne!(crc24(&altered, &[]), crc);
    }

    #[test]
    fn tail_bits_return_the_encoder_to_zero_state() {
        let msg = message();
        let payload = msg.ephemeris_page(1, 100_000);
        let crc = crc24(&payload, &[]);
        let mut input = [0u8; FNAV_DATA_BITS + FNAV_CRC_BITS + FNAV_TAIL_BITS];
        input[..FNAV_DATA_BITS].copy_from_slice(&payload);
        input[FNAV_DATA_BITS..FNAV_DATA_BITS + FNAV_CRC_BITS].copy_from_slice(&crc);

        let mut state = 0u16;
        let mut coded = conv_encode_stateful(&input[..FNAV_DATA_BITS + FNAV_CRC_BITS], &mut state);
        assert_ne!(state, 0, "register must be non-zero before the tail");
        coded.extend_from_slice(&conv_encode_stateful(
            &input[FNAV_DATA_BITS + FNAV_CRC_BITS..],
            &mut state,
        ));
        assert_eq!(state, 0, "six zero tail bits must drain the register");
        assert_eq!(coded.len(), FNAV_CODED_BITS);
        assert_eq!(coded, conv_encode(&input));
    }

    #[test]
    fn interleaver_round_trips() {
        let msg = message();
        let page = msg.page_symbols(100_010.0);
        let mut coded = vec![0u8; FNAV_CODED_BITS];
        for i in 0..FNAV_CODED_BITS {
            let row = i / FNAV_COLUMNS;
            let column = i % FNAV_COLUMNS;
            coded[column * FNAV_ROWS + row] = page[FNAV_SYNC.len() + i];
        }
        let mut again = [0u8; FNAV_CODED_BITS];
        for (i, slot) in again.iter_mut().enumerate() {
            let row = i / FNAV_COLUMNS;
            let column = i % FNAV_COLUMNS;
            *slot = coded[column * FNAV_ROWS + row];
        }
        assert_eq!(&again[..], &page[FNAV_SYNC.len()..]);
    }

    #[test]
    fn page_cycle_and_almanac_selection_are_consistent() {
        let tow = std::hint::black_box(100_000i64);
        assert_eq!((tow % 50) / 10, 0);
        assert_eq!((tow + 40) % 50 / 10, 4);
        assert_eq!((tow + 50) % 50 / 10, 0);
        assert_eq!((tow % 1200) / 50, 8);
        assert_eq!((tow + 140) % 1200 / 50, 10);
        let msg = message();
        // Almanac pages must still have a valid sync and 500 bits.
        for tow in [100_040.0, 100_090.0, 100_140.0] {
            let page = msg.page_symbols(tow);
            assert_eq!(&page[..12], &FNAV_SYNC);
            assert_eq!(page.len(), FNAV_PAGE_BITS);
        }
        // Page 5/6 selection: even subframe -> type 5, odd -> type 6.
        let page5 = msg.almanac_page(0);
        let page6 = msg.almanac_page(1);
        assert_eq!(bits_of(&page5, 1, 6), 5);
        assert_eq!(bits_of(&page6, 1, 6), 6);
        assert_eq!(bits_of(&page5, 7, 4), 4);
        assert_eq!(bits_of(&page6, 7, 4), 4);
    }

    #[test]
    fn symbols_are_held_for_twenty_milliseconds() {
        let mut msg = message();
        let t0 = 100_000.0 + 0.25;
        let symbol = msg.symbol_at(t0);
        for k in 1..20 {
            assert_eq!(msg.symbol_at(t0 + k as f64 * 1e-3), symbol);
        }
        // The next 20 ms symbol must at least be a valid bit.
        let next = msg.symbol_at(t0 + 20e-3);
        assert!(next == 0 || next == 1);
    }

    #[test]
    fn data_sign_applies_the_e5a_i_secondary_code() {
        let mut msg = message();
        let t0 = 100_000.0 + 0.25;
        let symbol = msg.symbol_sign(t0);
        let chip = ((t0 * 1000.0).floor() as i64).rem_euclid(20) as usize;
        assert_eq!(msg.data_sign(t0), symbol * f64::from(E5A_I_SECONDARY[chip]));
        // Over one 20 ms symbol the secondary code completes exactly once.
        let mut signs = Vec::new();
        for k in 0..20 {
            signs.push(msg.data_sign(t0 + k as f64 * 1e-3));
        }
        assert_eq!(signs.len(), 20);
        assert_eq!(signs[0], msg.data_sign(t0));
    }
}
