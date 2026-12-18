use super::beidou::align_b2a_time;
use super::common::{fill_geometry, plan_geometry};
use super::*;
use crate::trajectory::RxPath;
use gnss_core::atmo::{atmo_delays_s, AtmoConfig, IonoModel};
use gnss_core::b1c_codes::{B1C_CARRIER, B1C_CHIPS, B1C_CHIP_RATE};
use gnss_core::b2a_codes::{B2A_CARRIER, B2A_CHIPS, B2A_CHIP_RATE};
use gnss_core::b2b_codes::{B2B_CARRIER, B2B_CHIPS, B2B_CHIP_RATE};
use gnss_core::beidou::{BeidouEph, B1I_CHIPS, B1I_CHIP_RATE, B2I_CARRIER};
use gnss_core::galileo::{E5A_CARRIER, E5A_CHIPS, E5A_CHIP_RATE};
use gnss_core::glonass_codes::{GLONASS_CHIPS, GLONASS_CHIP_RATE};
use gnss_core::gps_l2c_codes::{
    L2C_CARRIER, L2C_CHIP_RATE, L2C_CM_SLOT_PARITY, L2C_COMPOSITE_SLOTS,
};
use gnss_core::gps_l5_codes::{L5_CARRIER, L5_CHIPS, L5_CHIP_RATE};
use gnss_core::l1c_codes::{L1C_CARRIER, L1C_CHIPS, L1C_CHIP_RATE};
use gnss_core::orbit::{doppler_from_delay_rate_at, solve_geometry};
use gnss_core::rinex::RinexNav;
use gnss_core::time::{from_gps_civil, GpsTime};

const SAMPLE_RINEX: &str = "\
     2              NAVIGATION DATA                         RINEX VERSION / TYPE
CCRINEXN V1.6.0 UX  CDDIS               02-JAN-22 18:31     PGM / RUN BY / DATE
IGS BROADCAST EPHEMERIS FILE                                COMMENT
    0.1211D-07 -0.7451D-08 -0.5960D-07  0.1192D-06          ION ALPHA
    0.1167D+06 -0.2458D+06 -0.6554D+05  0.1114D+07          ION BETA
    0.279396772385D-08 0.799360577730D-14   147456     2191 DELTA-UTC: A0,A1,T,W
    18                                                      LEAP SECONDS
                                                            END OF HEADER
 1 22  1  1  0  0  0.0 0.469126738608D-03-0.100044417195D-10 0.000000000000D+00
    0.390000000000D+02-0.141125000000D+03 0.398838041777D-08-0.624294238235D+00
   -0.736303627491D-05 0.112181392033D-01 0.469572842121D-05 0.515367499542D+04
    0.518400000000D+06-0.316649675369D-07-0.103661124009D+01 0.195577740669D-06
    0.986418769490D+00 0.299750000000D+03 0.884087601569D+00-0.813355308085D-08
   -0.377872882780D-09 0.100000000000D+01 0.219000000000D+04 0.000000000000D+00
    0.200000000000D+01 0.000000000000D+00 0.512227416039D-08 0.390000000000D+02
    0.511218000000D+06 0.400000000000D+01 0.000000000000D+00 0.000000000000D+00
 ";

fn l5_channels() -> Vec<Channel> {
    let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    build_gps_l5_channels(
        &nav,
        start,
        &path,
        0.005,
        20_460_000.0,
        18,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    )
    .unwrap()
}

#[test]
fn parallel_geometry_matches_serial() {
    // >1024 ms exercises the chunked geometry grid.
    let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let eph = nav.best_for_prn(1, &start).unwrap().clone();
    let rx = gnss_core::coords::lla_to_ecef(31.2304, 121.4737, 10.0);
    let g = solve_geometry(&eph, rx, start.absolute(), (31.2304, 121.4737));
    let setup = ChannelSetup {
        prn: 1,
        eph,
        az: g.az,
        el: g.el,
        range: g.range,
        range_rate: g.range_rate,
        doppler: doppler_from_delay_rate_at(gnss_core::rinex::F_L1, g.delay_rate),
        cn0_dbhz: 45.0,
    };
    let channels = build_channels(
        vec![setup],
        &nav,
        start,
        &path,
        2.0,
        1_023_000.0,
        18,
        AtmoConfig::default(),
    )
    .unwrap();
    let channel = &channels[0];
    let n_ms = 2_000;
    let start_abs = start.absolute();
    let parallel = plan_geometry(channel, start_abs, &path, n_ms);
    let mut serial = vec![(0.0, 0.0, 0.0); n_ms + 1];
    fill_geometry(&mut serial, 0, channel, start_abs, &path);
    assert_eq!(parallel, serial);
}

#[test]
fn gps_l5_builds_two_components_per_satellite() {
    let channels = l5_channels();
    assert_eq!(channels.len(), 2);
    let data = &channels[0];
    let pilot = &channels[1];
    assert_eq!(data.system, GnssSystem::Gps);
    assert_eq!(data.signal, "L5I");
    assert_eq!(pilot.signal, "L5Q");
    assert!(!data.is_pilot);
    assert!(pilot.is_pilot);
    assert_eq!(data.carrier_hz, L5_CARRIER);
    assert_eq!(pilot.carrier_hz, L5_CARRIER);
    assert_eq!(data.code_len, L5_CHIPS);
    assert_eq!(pilot.code_len, L5_CHIPS);
    assert_eq!(data.chip_rate, L5_CHIP_RATE);
    assert_eq!(pilot.chip_rate, L5_CHIP_RATE);
    assert_ne!(data.code, pilot.code);
    assert_eq!(data.carrier_phase_offset, 0.0);
    assert!((pilot.carrier_phase_offset - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    assert!((data.steps[0].code_span - L5_CHIPS as f64).abs() < 1.0);
}

#[test]
fn gps_l5_truth_rows_contain_only_the_data_component() {
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let channels = l5_channels();
    let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
    assert_eq!(rows.len(), 3);
    for row in &rows {
        assert_eq!(row.system, "GPS");
        assert_eq!(row.signal, "L5I");
        assert!(row.doppler_hz.abs() < 20_000.0);
    }
}

#[test]
fn gps_l5_retime_uses_the_300_second_cnav_grid() {
    let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
    let target = gnss_core::time::GpsTime {
        week: 2190,
        tow: 100_000.0,
    };
    let retimed = nav.retimed_to(target);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let channels = build_gps_l5_channels(
        &retimed,
        target,
        &path,
        0.005,
        20_460_000.0,
        18,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    )
    .unwrap();
    let toe = channels[0].setup.eph.toe.tow;
    assert!(
        (toe - 99900.0).abs() < 1e-6,
        "toe {toe} should be on the 300 s CNAV grid"
    );
}

#[test]
fn gps_l5_rejects_bad_prn_ranges() {
    assert!(gnss_core::gps_l5_codes::l5_code(33, false).is_none());
}

/// Minimal RINEX 3 Galileo file with one healthy record (SVID 2).
fn galileo_sample_rinex() -> String {
    let values = [
        0.469126738608e-3,   // af0
        -0.100044417195e-10, // af1
        0.0,                 // af2
        16.0,                // IODnav
        39.0,                // Crs
        0.398838041777e-8,   // delta_n
        -0.624294238235,     // M0
        -0.736303627491e-5,  // Cuc
        0.112181392033e-1,   // e
        0.469572842121e-5,   // Cus
        0.515367499542e4,    // sqrt(A)
        0.518400000000e6,    // toe (2022-01-01 00:00 GPST)
        -0.316649675369e-7,  // Cic
        -0.103661124009e1,   // Omega0
        0.195577740669e-6,   // Cis
        0.986418769490,      // i0
        0.299750000000e3,    // Crc
        0.884087601569,      // omega
        -0.813355308085e-8,  // Omega_dot
        -0.377872882780e-9,  // i_dot
        1.0,                 // data sources
        2190.0,              // GST week
        0.0,                 // spare
        0.2,                 // SISA
        0.0,                 // health
        0.512227416039e-8,   // BGD E5a/E1
        0.0,                 // BGD E5b/E1
        0.0,
        0.0,
        0.0,
        0.0,
    ];
    let mut s = String::from(
        "     3.03           N: GNSS NAV DATA    G: GALILEO         RINEX VERSION / TYPE\n\
             \x20                                                            END OF HEADER\n",
    );
    s.push_str("E02 2022 01 01 00 00 00");
    for v in &values[..3] {
        s.push_str(&format!("{v:19.12E}"));
    }
    s.push('\n');
    for line in 0..7 {
        s.push_str("    ");
        for v in &values[3 + line * 4..3 + line * 4 + 4] {
            s.push_str(&format!("{v:19.12E}"));
        }
        s.push('\n');
    }
    s
}

fn e5a_channels() -> Vec<Channel> {
    let nav = RinexNav::parse_str(&galileo_sample_rinex()).unwrap();
    assert_eq!(nav.galileo.len(), 1);
    let start = from_gps_civil(2022, 1, 1, 0, 0, 0.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    build_galileo_e5a_channels(
        &nav,
        start,
        &path,
        0.005,
        20_460_000.0,
        18,
        -90.0,
        1,
        45.0,
        false,
        AtmoConfig::default(),
    )
}

#[test]
fn galileo_e5a_builds_two_components_per_satellite() {
    let channels = e5a_channels();
    assert_eq!(channels.len(), 2);
    let data = &channels[0];
    let pilot = &channels[1];
    assert_eq!(data.system, GnssSystem::Galileo);
    assert_eq!(data.signal, "E5a-I");
    assert_eq!(pilot.signal, "E5a-Q");
    assert!(!data.is_pilot);
    assert!(pilot.is_pilot);
    assert_eq!(data.carrier_hz, E5A_CARRIER);
    assert_eq!(pilot.carrier_hz, E5A_CARRIER);
    assert_eq!(data.code_len, E5A_CHIPS);
    assert_eq!(pilot.code_len, E5A_CHIPS);
    assert_eq!(data.chip_rate, E5A_CHIP_RATE);
    assert_eq!(pilot.chip_rate, E5A_CHIP_RATE);
    assert_ne!(data.code, pilot.code);
    assert_eq!(data.carrier_phase_offset, 0.0);
    assert!((pilot.carrier_phase_offset - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    assert!((data.steps[0].code_span - E5A_CHIPS as f64).abs() < 1.0);
    assert_eq!(data.steps.len(), 5);
    // The E5a-I data channel carries the 20-chip secondary code, so its
    // sign changes within a 20 ms F/NAV symbol; the pilot's CS100 code is
    // one chip per ms as well.
    assert!(matches!(data.nav, NavSource::GalileoFnavData(_)));
    assert!(matches!(
        pilot.nav,
        NavSource::GalileoPilotSecondary { chip_ms: 1.0, .. }
    ));
}

#[test]
fn galileo_e5a_truth_rows_contain_only_the_data_component() {
    let start = from_gps_civil(2022, 1, 1, 0, 0, 0.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let channels = e5a_channels();
    let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
    assert_eq!(rows.len(), 3);
    for row in &rows {
        assert_eq!(row.system, "Galileo");
        assert_eq!(row.signal, "E5a-I");
        assert_eq!(row.prn, 2);
        assert!(row.doppler_hz.abs() < 20_000.0);
    }
}

#[test]
fn galileo_e5a_iq_has_a_correlation_peak() {
    let channels = e5a_channels();
    let fs = 20_460_000.0;
    let total = 2 * 20_460u64;
    let file = std::env::temp_dir().join("gnss_synth_e5a_iq_test.bin");
    let stats = crate::synth::generate_iq(&file, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
    assert_eq!(stats.samples, total);

    let bytes = std::fs::read(&file).unwrap();
    let sample = |i: usize| -> (f64, f64) {
        let o = i * 4;
        (
            i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64,
            i16::from_le_bytes([bytes[o + 2], bytes[o + 3]]) as f64,
        )
    };
    let ch = &channels[0];
    let st = &ch.steps[0];
    let spm = 20_460usize;
    let mut acc = (0.0f64, 0.0f64);
    for s in 0..spm {
        let frac = s as f64 / spm as f64;
        let idx = ((st.code0 + st.code_span * frac).floor() as i64).rem_euclid(ch.code_len as i64)
            as usize;
        let ph = st.phase0 + s as f64 * (st.dphase / spm as f64);
        let (sp, cp) = ph.sin_cos();
        let (i, q) = sample(s);
        let re = i * cp + q * sp;
        let im = -i * sp + q * cp;
        let replica = ch.code[idx] as f64 * st.bit_sign;
        acc.0 += re * replica;
        acc.1 += im * replica;
    }
    let peak = (acc.0 * acc.0 + acc.1 * acc.1).sqrt();
    let expected = ch.amplitude * spm as f64 * stats.scale;
    assert!(peak > 0.4 * expected, "peak {peak} expected {expected}");
    std::fs::remove_file(&file).ok();
}

fn l2c_channels() -> Vec<Channel> {
    let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    build_gps_l2c_channels(
        &nav,
        start,
        &path,
        0.005,
        2_046_000.0,
        18,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    )
    .unwrap()
}

fn l1c_channels(sample_rate: f64) -> Vec<Channel> {
    let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    build_gps_l1c_channels(
        &nav,
        start,
        &path,
        0.02,
        sample_rate,
        18,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    )
    .unwrap()
}

#[test]
fn gps_l1c_builds_two_components_per_satellite() {
    let channels = l1c_channels(20_460_000.0);
    assert_eq!(channels.len(), 2);
    let data = &channels[0];
    let pilot = &channels[1];
    assert_eq!(data.system, GnssSystem::Gps);
    assert_eq!(data.signal, "L1C-D");
    assert_eq!(pilot.signal, "L1C-P");
    assert!(!data.is_pilot);
    assert!(pilot.is_pilot);
    assert_eq!(data.carrier_hz, L1C_CARRIER);
    assert_eq!(pilot.carrier_hz, L1C_CARRIER);
    assert_eq!(data.code_len, L1C_CHIPS);
    assert_eq!(pilot.code_len, L1C_CHIPS);
    assert_eq!(data.chip_rate, L1C_CHIP_RATE);
    assert_eq!(pilot.chip_rate, L1C_CHIP_RATE);
    assert_ne!(data.code, pilot.code);
    assert_eq!(data.carrier_phase_offset, 0.0);
    assert!((pilot.carrier_phase_offset - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    assert_eq!(data.subcarrier, Subcarrier::Boc11);
    assert_eq!(pilot.subcarrier, Subcarrier::Tmboc);
    // The 1:3 power split gives the pilot sqrt(3) times the data amplitude.
    assert!((pilot.amplitude / data.amplitude - 3f64.sqrt()).abs() < 1e-12);
    // One millisecond advances a little over 1023 chips, and the 10 ms code
    // period wraps.
    assert!((data.steps[0].code_span - 1023.0).abs() < 2.0);
    let advance = (data.steps[1].code0 - data.steps[0].code0).rem_euclid(L1C_CHIPS as f64);
    assert!(
        (advance - 1023.0).abs() < 2.0,
        "code phase did not advance by one ms: {advance}"
    );
    let wrap = (data.steps[10].code0 - data.steps[0].code0).rem_euclid(L1C_CHIPS as f64);
    assert!(
        wrap < 2.0 || wrap > L1C_CHIPS as f64 - 2.0,
        "code period did not wrap after 10 ms: {wrap}"
    );
    assert_eq!(data.steps.len(), 20);
}

#[test]
fn gps_l1c_uses_boc11_at_low_sample_rates() {
    let channels = l1c_channels(5_000_000.0);
    assert_eq!(channels[0].subcarrier, Subcarrier::Boc11);
    assert_eq!(channels[1].subcarrier, Subcarrier::Boc11);
}

#[test]
fn gps_l1c_truth_rows_contain_only_the_data_component() {
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let channels = l1c_channels(5_000_000.0);
    let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
    assert_eq!(rows.len(), 3);
    for row in &rows {
        assert_eq!(row.system, "GPS");
        assert_eq!(row.signal, "L1C-D");
        assert!(row.doppler_hz.abs() < 10_000.0);
    }
}

#[test]
fn gps_l1c_pilot_secondary_code_changes_every_ten_ms() {
    let channels = l1c_channels(5_000_000.0);
    let pilot = &channels[1];
    match &pilot.nav {
        NavSource::GalileoPilotSecondary { code, chip_ms } => {
            assert_eq!(code.len(), 1800);
            assert_eq!(*chip_ms, 10.0);
        }
        other => panic!("expected pilot secondary source, got {other:?}"),
    }
    // The secondary code is held for ten 1 ms steps.  Over 20 ms there are
    // at most three chip transitions, and they are exactly 10 ms apart
    // (the absolute phase is shifted by the propagation delay).
    let changes: Vec<usize> = pilot
        .steps
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0].bit_sign != pair[1].bit_sign)
        .map(|(i, _)| i)
        .collect();
    assert!(changes.len() <= 3, "changes at {changes:?}");
    for pair in changes.windows(2) {
        assert_eq!(pair[1] - pair[0], 10, "changes at {changes:?}");
    }
}

#[test]
fn gps_l1c_data_uses_cnav2() {
    let channels = l1c_channels(5_000_000.0);
    assert!(matches!(channels[0].nav, NavSource::GpsL1cData(_)));
}

#[test]
fn gps_l2c_builds_one_component_per_satellite() {
    let channels = l2c_channels();
    assert_eq!(channels.len(), 1);
    let ch = &channels[0];
    assert_eq!(ch.system, GnssSystem::Gps);
    assert_eq!(ch.signal, "L2C");
    assert!(!ch.is_pilot);
    assert_eq!(ch.carrier_hz, L2C_CARRIER);
    assert_eq!(ch.code_len, L2C_COMPOSITE_SLOTS);
    assert_eq!(ch.chip_rate, L2C_CHIP_RATE);
    assert_eq!(ch.data_chip_parity, Some(L2C_CM_SLOT_PARITY));
    assert!(matches!(ch.nav, NavSource::GpsL2cData(_)));
    // Composite code: even slots CM, odd slots CL.
    let cm = gnss_core::gps_l2c_codes::l2c_cm_code(ch.setup.prn).unwrap();
    let cl = gnss_core::gps_l2c_codes::l2c_cl_code(ch.setup.prn).unwrap();
    assert_eq!(ch.code[0], cm[0]);
    assert_eq!(ch.code[1], cl[0]);
    assert_eq!(ch.code[2 * 10_230], cm[0]);
    assert_ne!(ch.code[1 + 2 * 10_230], cl[0]);
    // One millisecond advances ~1023 chip slots.
    assert!((ch.steps[0].code_span - L2C_CHIP_RATE * 1e-3).abs() < 1.0);
    assert_eq!(ch.steps.len(), 5);
}

#[test]
fn gps_l2c_truth_rows_use_the_l2c_signal_name() {
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let channels = l2c_channels();
    let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
    assert_eq!(rows.len(), 3);
    for row in &rows {
        assert_eq!(row.system, "GPS");
        assert_eq!(row.signal, "L2C");
        assert!(row.doppler_hz.abs() < 10_000.0);
    }
}

#[test]
fn gps_l2c_uses_the_twelve_second_cnav_framing() {
    let channels = l2c_channels();
    match &channels[0].nav {
        NavSource::GpsL2cData(nav) => {
            assert_eq!(nav.timing(), gnss_core::cnav::CNAV_L2C_TIMING);
            assert_eq!(nav.timing().message_seconds, 12.0);
            assert_eq!(nav.timing().symbol_rate, 50.0);
        }
        other => panic!("expected L2C CNAV source, got {other:?}"),
    }
}

const SAMPLE_RINEX_BDS: &str = "\
     3.04           NAVIGATION DATA     M                   RINEX VERSION / TYPE
BCEmerge            test                20250606 005005 GMT PGM / RUN BY / DATE
BDSA   2.4214e-08  1.2666e-07 -1.1325e-06  1.7881e-06       IONOSPHERIC CORR
BDSB   1.1674e+05 -1.6384e+05  2.0316e+06 -1.7695e+06       IONOSPHERIC CORR
                                                            END OF HEADER
C19 2025 06 05 00 00 00-9.510626550764e-04 2.678746113816e-12 0.000000000000e+00
     1.000000000000e+00-5.000000000000e-01 3.671224349802e-09-1.654736970140e+00
    -1.448206603527e-07 9.597035823390e-04 6.367918103933e-06 5.282626733780e+03
     3.456000000000e+05 1.443549990654e-08-3.039956879389e+00-4.004687070847e-08
     9.839670621548e-01 2.451562500000e+02-5.793013325115e-01-6.745280968027e-09
     3.267993267894e-10 0.000000000000e+00 1.013000000000e+03 0.000000000000e+00
     2.000000000000e+00 0.000000000000e+00 1.030000000000e-08 1.030000000000e-08
     3.456000000000e+05 1.000000000000e+00
";

fn b2a_channels() -> Vec<Channel> {
    let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
    let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    build_beidou_b2a_channels(
        &nav,
        start,
        &path,
        0.010,
        20_460_000.0,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    )
}

#[test]
fn b2a_builds_data_and_pilot_components() {
    let channels = b2a_channels();
    assert_eq!(channels.len(), 2);
    let data = &channels[0];
    let pilot = &channels[1];
    assert_eq!(data.system, GnssSystem::Beidou);
    assert_eq!(data.signal, "B2a-D");
    assert_eq!(pilot.signal, "B2a-P");
    assert!(!data.is_pilot);
    assert!(pilot.is_pilot);
    assert_eq!(data.carrier_hz, B2A_CARRIER);
    assert_eq!(pilot.carrier_hz, B2A_CARRIER);
    assert_eq!(data.code_len, B2A_CHIPS);
    assert_eq!(data.chip_rate, B2A_CHIP_RATE);
    assert_eq!(data.carrier_phase_offset, 0.0);
    assert!((pilot.carrier_phase_offset - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    assert!(matches!(data.nav, NavSource::B2aData(_)));
    assert!(matches!(pilot.nav, NavSource::GalileoPilotSecondary { .. }));
    // Equal power split between the two components.
    assert!((data.amplitude - pilot.amplitude).abs() < 1e-12);
    let expected = (10f64.powf(45.0 / 10.0) / 20_460_000.0).sqrt();
    assert!((data.amplitude - expected).abs() < 1e-12);
    // 10230 chips per millisecond, minus the delay-rate contribution.
    assert!((data.steps[0].code_span - B2A_CHIP_RATE * 1e-3).abs() < 1.0);
    assert_eq!(data.steps.len(), 10);
    // B-CNAV2 toe/toc must sit on the 300 s broadcast grid.
    let bdt_toe = BeidouEph::bdt_sow(data.setup.eph.toe);
    assert!((bdt_toe / 300.0 - (bdt_toe / 300.0).round()).abs() < 1e-9);
}

#[test]
fn b2a_aligns_the_ephemeris_to_the_300_second_grid() {
    let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
    let mut eph = nav.beidou[0].clone();
    // Move toe 100 s off the B-CNAV2 grid.
    eph.toe = gnss_core::time::GpsTime {
        week: eph.toe.week,
        tow: eph.toe.tow + 100.0,
    };
    let aligned = align_b2a_time(&eph);
    let sow = BeidouEph::bdt_sow(aligned.toe);
    assert!((sow - (sow / 300.0).round() * 300.0).abs() < 1e-6);
    // The broadcast toe field now matches the orbit-model reference time.
    assert_eq!(
        (sow / 300.0).round() as i64,
        (BeidouEph::bdt_sow(eph.toe) / 300.0).round() as i64
    );
}

fn b2b_channels() -> Vec<Channel> {
    let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
    let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    build_beidou_b2b_channels(
        &nav,
        start,
        &path,
        0.010,
        20_460_000.0,
        18,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    )
}

#[test]
fn b2b_builds_one_data_component_per_satellite() {
    let channels = b2b_channels();
    assert_eq!(channels.len(), 1, "B2b has no pilot component");
    let ch = &channels[0];
    assert_eq!(ch.system, GnssSystem::Beidou);
    assert_eq!(ch.signal, "B2b-D");
    assert!(!ch.is_pilot);
    assert_eq!(ch.carrier_hz, B2B_CARRIER);
    assert_eq!(ch.code_len, B2B_CHIPS);
    assert_eq!(ch.chip_rate, B2B_CHIP_RATE);
    assert_eq!(ch.carrier_phase_offset, 0.0);
    assert!(matches!(ch.nav, NavSource::B2bData(_)));
    // One BPSK component carries the whole satellite power.
    let expected = (2.0 * 10f64.powf(45.0 / 10.0) / 20_460_000.0).sqrt();
    assert!((ch.amplitude - expected).abs() < 1e-12);
    // 10230 chips per millisecond, minus the delay-rate contribution.
    assert!((ch.steps[0].code_span - B2B_CHIP_RATE * 1e-3).abs() < 1.0);
    assert_eq!(ch.steps.len(), 10);
    // B-CNAV3 toe/toc must sit on the 300 s broadcast grid.
    let bdt_toe = BeidouEph::bdt_sow(ch.setup.eph.toe);
    assert!((bdt_toe / 300.0 - (bdt_toe / 300.0).round()).abs() < 1e-9);
}

#[test]
fn b2b_truth_rows_only_include_the_data_component() {
    let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let channels = b2b_channels();
    let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
    assert_eq!(rows.len(), 3);
    for row in &rows {
        assert_eq!(row.system, "BeiDou");
        assert_eq!(row.signal, "B2b-D");
        assert!(row.doppler_hz.abs() < 10_000.0);
        // Doppler is computed at the B2b carrier, not the B1I carrier.
        let expected = -B2B_CARRIER * row.range_rate_mps / gnss_core::coords::C;
        assert!((row.doppler_hz - expected).abs() < 40.0);
    }
}

#[test]
fn b2b_uses_the_one_second_bcnav3_symbol_rate() {
    let channels = b2b_channels();
    match &channels[0].nav {
        NavSource::B2bData(nav) => {
            // The generator exposes the symbol rate through its constant;
            // 1000 sps means exactly one symbol per 1 ms code period.
            assert_eq!(gnss_core::bcnav3::B2B_SYMBOL_RATE, 1000.0);
            assert_eq!(gnss_core::bcnav3::B2B_FRAME_SECONDS, 1.0);
            let _ = nav;
        }
        other => panic!("expected B2b data source, got {other:?}"),
    }
}

#[test]
fn b2a_truth_rows_only_include_the_data_component() {
    let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let channels = b2a_channels();
    let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
    assert_eq!(rows.len(), 3);
    for row in &rows {
        assert_eq!(row.system, "BeiDou");
        assert_eq!(row.signal, "B2a-D");
        assert!(row.doppler_hz.abs() < 10_000.0);
        // Doppler is computed at the B2a carrier, not the B1I carrier.
        let expected = -B2A_CARRIER * row.range_rate_mps / gnss_core::coords::C;
        assert!((row.doppler_hz - expected).abs() < 40.0);
    }
}

fn b1c_channels(sample_rate: f64) -> Vec<Channel> {
    let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
    let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    build_beidou_b1c_channels(
        &nav,
        start,
        &path,
        0.010,
        sample_rate,
        18,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    )
}

#[test]
fn b1c_builds_data_and_pilot_components() {
    let channels = b1c_channels(20_460_000.0);
    assert_eq!(channels.len(), 2);
    let data = &channels[0];
    let pilot = &channels[1];
    assert_eq!(data.system, GnssSystem::Beidou);
    assert_eq!(data.signal, "B1C-D");
    assert_eq!(pilot.signal, "B1C-P");
    assert!(!data.is_pilot);
    assert!(pilot.is_pilot);
    assert_eq!(data.carrier_hz, B1C_CARRIER);
    assert_eq!(pilot.carrier_hz, B1C_CARRIER);
    assert_eq!(data.code_len, B1C_CHIPS);
    assert_eq!(pilot.code_len, B1C_CHIPS);
    assert_eq!(data.chip_rate, B1C_CHIP_RATE);
    assert_eq!(data.carrier_phase_offset, 0.0);
    assert!((pilot.carrier_phase_offset - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    assert_eq!(data.subcarrier, Subcarrier::Boc11);
    assert_eq!(pilot.subcarrier, Subcarrier::Qmboc);
    assert!(matches!(data.nav, NavSource::B1cData(_)));
    assert!(matches!(pilot.nav, NavSource::GalileoPilotSecondary { .. }));
    // ICD power split 1/4 data : 3/4 pilot; the QMBOC sub-carrier has unit
    // mean power, so A^2 is proportional to the component power.
    let cn0 = 10f64.powf(45.0 / 10.0);
    assert!((data.amplitude - (0.5 * cn0 / 20_460_000.0).sqrt()).abs() < 1e-12);
    assert!((pilot.amplitude - (1.5 * cn0 / 20_460_000.0).sqrt()).abs() < 1e-12);
    assert!(
        (pilot.amplitude * pilot.amplitude / (data.amplitude * data.amplitude) - 3.0).abs() < 1e-12
    );
    // 10230 chips per 10 ms code period, minus the delay-rate term.
    assert!((data.steps[0].code_span - B1C_CHIP_RATE * 1e-3).abs() < 1.0);
    assert_eq!(data.steps.len(), 10);
    // B-CNAV1 toe/toc sit on the 300 s BDT grid.
    let bdt_toe = BeidouEph::bdt_sow(data.setup.eph.toe);
    assert!((bdt_toe / 300.0 - (bdt_toe / 300.0).round()).abs() < 1e-9);
}

#[test]
fn b1c_uses_boc11_at_low_sample_rates() {
    let channels = b1c_channels(5_000_000.0);
    assert_eq!(channels[0].subcarrier, Subcarrier::Boc11);
    assert_eq!(channels[1].subcarrier, Subcarrier::Boc11);
}

#[test]
fn b1c_truth_rows_only_include_the_data_component() {
    let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let channels = b1c_channels(5_000_000.0);
    let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
    assert_eq!(rows.len(), 3);
    for row in &rows {
        assert_eq!(row.system, "BeiDou");
        assert_eq!(row.signal, "B1C-D");
        assert!(row.doppler_hz.abs() < 10_000.0);
        let expected = -B1C_CARRIER * row.range_rate_mps / gnss_core::coords::C;
        assert!((row.doppler_hz - expected).abs() < 40.0);
    }
}

#[test]
fn b1c_pilot_uses_ten_ms_secondary_chips() {
    let channels = b1c_channels(5_000_000.0);
    let pilot = &channels[1];
    match &pilot.nav {
        NavSource::GalileoPilotSecondary { code, chip_ms } => {
            assert_eq!(code.len(), 1800);
            assert_eq!(*chip_ms, 10.0);
        }
        other => panic!("expected pilot secondary code, got {other:?}"),
    }
    // A secondary chip spans ten 1 ms steps, so at most one transition
    // can fall inside any ten-step window.
    let changes = (1..10)
        .filter(|&k| pilot.steps[k].bit_sign != pilot.steps[k - 1].bit_sign)
        .count();
    assert!(
        changes <= 1,
        "secondary chip changed {changes} times in 10 ms"
    );
}

#[test]
fn b1c_data_symbols_are_ten_ms_long() {
    let channels = b1c_channels(5_000_000.0);
    let data = &channels[0];
    let changes = (1..10)
        .filter(|&k| data.steps[k].bit_sign != data.steps[k - 1].bit_sign)
        .count();
    assert!(
        changes <= 1,
        "B-CNAV1 symbol changed {changes} times in 10 ms"
    );
}

const SAMPLE_RINEX_GLO: &str = "\
     3.05           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE
BNC 2.13.9          rtproc              20241124 065301 UTC PGM / RUN BY / DATE
                                                            COMMENT
    18                                                      LEAP SECONDS
                                                            END OF HEADER
R01 2024 01 10 23 45 00  .742636620998E-04  .909494701773E-12  .344160000000E+06
      .236480644531E+05  .103614330292E+01  .279396772385E-08  .000000000000E+00
     -.567299414063E+04 -.241332054138E+00  .931322574615E-09  .100000000000E+01
     -.768567578125E+04  .336600685120E+01  .372529029846E-08  .000000000000E+00
";

fn glonass_channels() -> Vec<Channel> {
    let nav = RinexNav::parse_str(SAMPLE_RINEX_GLO).unwrap();
    let start = gnss_core::time::utc_str_to_gps("2024-01-10T23:45:00Z", 18).unwrap();
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    build_glonass_channels(
        &nav,
        start,
        &path,
        0.01,
        10_000_000.0,
        18,
        -90.0,
        4,
        45.0,
        AtmoConfig::default(),
    )
}

#[test]
fn glonass_builds_one_fdma_channel_per_satellite() {
    let channels = glonass_channels();
    assert_eq!(channels.len(), 1);
    let ch = &channels[0];
    assert_eq!(ch.system, GnssSystem::Glonass);
    assert_eq!(ch.signal, "G1 C/A");
    assert_eq!(ch.code_len, GLONASS_CHIPS);
    assert_eq!(ch.chip_rate, GLONASS_CHIP_RATE);
    assert_eq!(ch.code.len(), GLONASS_CHIPS);
    assert!(ch.glonass_eph.is_some());
    assert!(matches!(ch.nav, NavSource::GlonassData(_)));
    // Slot 1 uses frequency channel +1 in the RINEX record.
    assert!((ch.carrier_hz - 1_602_562_500.0).abs() < 1e-6);
    assert!((ch.baseband_offset_hz - 562_500.0).abs() < 1e-6);
    // 511 chips per millisecond at 10 Msps: the code span is ~511 chips.
    assert!((ch.steps[0].code_span - 511.0).abs() < 1.0);
    // The per-ms phase advance carries the FDMA offset plus the Doppler.
    let implied = ch.steps[0].dphase / (std::f64::consts::TAU * 1e-3);
    assert!((implied - ch.baseband_offset_hz).abs() < 10_000.0);
}

#[test]
fn glonass_truth_rows_use_the_glonass_solver() {
    let channels = glonass_channels();
    let start = gnss_core::time::utc_str_to_gps("2024-01-10T23:45:00Z", 18).unwrap();
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
    assert_eq!(rows.len(), 3);
    for row in &rows {
        assert_eq!(row.system, "GLONASS");
        assert_eq!(row.signal, "G1 C/A");
        assert_eq!(row.prn, 1);
        assert!(row.doppler_hz.abs() < 10_000.0);
        assert!((17.0e6..33.0e6).contains(&row.range_m));
    }
}

#[test]
fn glonass_g2_builds_l2_fdma_channels() {
    let nav = RinexNav::parse_str(SAMPLE_RINEX_GLO).unwrap();
    let start = gnss_core::time::utc_str_to_gps("2024-01-10T23:45:00Z", 18).unwrap();
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let channels = build_glonass_g2_channels(
        &nav,
        start,
        &path,
        0.01,
        10_000_000.0,
        18,
        -90.0,
        4,
        45.0,
        AtmoConfig::default(),
    );
    assert_eq!(channels.len(), 1);
    let ch = &channels[0];
    assert_eq!(ch.system, GnssSystem::Glonass);
    assert_eq!(ch.signal, "G2 C/A");
    assert_eq!(ch.code_len, GLONASS_CHIPS);
    assert_eq!(ch.chip_rate, GLONASS_CHIP_RATE);
    assert!(matches!(ch.nav, NavSource::GlonassData(_)));
    // Slot 1 uses frequency channel k = +1 -> 1246 MHz + 0.4375 MHz.
    assert!((ch.carrier_hz - 1_246_437_500.0).abs() < 1e-6);
    assert!((ch.baseband_offset_hz - 437_500.0).abs() < 1e-6);
    let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].system, "GLONASS");
    assert_eq!(rows[0].signal, "G2 C/A");
}

#[test]
fn b2i_prefers_bds2_sv_6_to_18_and_reuses_b1i_d1() {
    let mut nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
    // Add a BDS-2 SV (C08) with identical orbit so both are visible, and
    // verify SV 6..=18 is preferred over BDS-3 C19 when max_satellites = 1.
    let mut bds2 = nav.beidou[0].clone();
    bds2.svid = 8;
    nav.beidou.push(bds2);
    let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let channels = build_beidou_b2i_channels(
        &nav,
        start,
        &path,
        0.010,
        4_092_000.0,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    );
    assert_eq!(channels.len(), 1);
    let ch = &channels[0];
    assert_eq!(ch.setup.prn, 8);
    assert_eq!(ch.system, GnssSystem::Beidou);
    assert_eq!(ch.signal, "B2I");
    assert_eq!(ch.carrier_hz, B2I_CARRIER);
    assert_eq!(ch.code_len, B1I_CHIPS);
    assert_eq!(ch.chip_rate, B1I_CHIP_RATE);
    assert!(matches!(ch.nav, NavSource::BeidouData(_)));
    let rows = truth_rows(&channels, start, 0.2, &path, 0.1, 18);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].system, "BeiDou");
    assert_eq!(rows[0].signal, "B2I");
    let expected_dop = -B2I_CARRIER * rows[0].range_rate_mps / gnss_core::coords::C;
    assert!((rows[0].doppler_hz - expected_dop).abs() < 40.0);
}

fn gps_channel_at(atmo: AtmoConfig, start: GpsTime) -> (Channel, RxPath) {
    let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let eph = nav.best_for_prn(1, &start).unwrap().clone();
    let rx = gnss_core::coords::lla_to_ecef(31.2304, 121.4737, 10.0);
    let g = solve_geometry(&eph, rx, start.absolute(), (31.2304, 121.4737));
    let setup = ChannelSetup {
        prn: 1,
        eph,
        az: g.az,
        el: g.el,
        range: g.range,
        range_rate: g.range_rate,
        doppler: doppler_from_delay_rate_at(gnss_core::rinex::F_L1, g.delay_rate),
        cn0_dbhz: 45.0,
    };
    let channels =
        build_channels(vec![setup], &nav, start, &path, 0.02, 5_000_000.0, 18, atmo).unwrap();
    (channels.into_iter().next().unwrap(), path)
}

fn steps_equal(a: &[MsStep], b: &[MsStep]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.code0.to_bits() == y.code0.to_bits()
                && x.code_span.to_bits() == y.code_span.to_bits()
                && x.phase0.to_bits() == y.phase0.to_bits()
                && x.dphase.to_bits() == y.dphase.to_bits()
                && x.bit_sign.to_bits() == y.bit_sign.to_bits()
        })
}

#[test]
fn disabled_atmosphere_is_bit_identical() {
    let start = from_gps_civil(2022, 1, 1, 4, 56, 0.0);
    let (default_off, _) = gps_channel_at(AtmoConfig::default(), start);
    let with_params = AtmoConfig {
        iono: IonoModel::Off,
        tropo: gnss_core::atmo::TropoModel::Off,
        iono_params: gnss_core::rinex::IonoParams::default_daytime(),
    };
    let (explicit_off, _) = gps_channel_at(with_params, start);
    assert!(steps_equal(&default_off.steps, &explicit_off.steps));
}

#[test]
fn klobuchar_delays_code_and_advances_carrier() {
    let start = from_gps_civil(2022, 1, 1, 4, 56, 0.0);
    let (channel, path) = gps_channel_at(
        AtmoConfig {
            iono: IonoModel::Klobuchar,
            tropo: gnss_core::atmo::TropoModel::Off,
            iono_params: gnss_core::rinex::IonoParams::default(),
        },
        start,
    );
    let geoms = plan_geometry(&channel, start.absolute(), &path, 2);
    let (lat, lon, alt) = path.lla_at(0.0);
    let rx = gnss_core::coords::lla_to_ecef(lat, lon, alt);
    let g = solve_geometry(&channel.setup.eph, rx, start.absolute(), (lat, lon));
    let (iono, tropo) = atmo_delays_s(
        &channel.atmo,
        lat,
        lon,
        alt,
        g.az,
        g.el,
        start.absolute().rem_euclid(604_800.0),
        channel.carrier_hz,
    );
    assert!(iono > 0.0);
    assert_eq!(tropo, 0.0);
    assert_eq!(geoms[0].0, g.delay + tropo + iono);
    assert_eq!(geoms[0].1, g.delay + tropo - iono);
    assert!(geoms[0].0 > geoms[0].1);
}

#[test]
fn saastamoinen_shifts_code_and_carrier_identically() {
    let start = from_gps_civil(2022, 1, 1, 4, 56, 0.0);
    let (channel, path) = gps_channel_at(
        AtmoConfig {
            iono: IonoModel::Off,
            tropo: gnss_core::atmo::TropoModel::Saastamoinen,
            iono_params: gnss_core::rinex::IonoParams::default(),
        },
        start,
    );
    let geoms = plan_geometry(&channel, start.absolute(), &path, 2);
    let (lat, lon, alt) = path.lla_at(0.0);
    let rx = gnss_core::coords::lla_to_ecef(lat, lon, alt);
    let g = solve_geometry(&channel.setup.eph, rx, start.absolute(), (lat, lon));
    let (iono, tropo) = atmo_delays_s(
        &channel.atmo,
        lat,
        lon,
        alt,
        g.az,
        g.el,
        start.absolute().rem_euclid(604_800.0),
        channel.carrier_hz,
    );
    assert_eq!(iono, 0.0);
    assert!(tropo > 0.0);
    assert_eq!(geoms[0].0, g.delay + tropo + iono);
    assert_eq!(geoms[0].1, g.delay + tropo - iono);
    assert_eq!(geoms[0].0, geoms[0].1);
    assert!(geoms[0].0 > g.delay);
}

#[test]
fn atmosphere_is_reported_in_truth_rows() {
    let start = from_gps_civil(2022, 1, 1, 4, 56, 0.0);
    let (channel, path) = gps_channel_at(
        AtmoConfig {
            iono: IonoModel::Klobuchar,
            tropo: gnss_core::atmo::TropoModel::Saastamoinen,
            iono_params: gnss_core::rinex::IonoParams::default(),
        },
        start,
    );
    let rows = truth_rows(&[channel], start, 0.2, &path, 0.1, 18);
    assert_eq!(rows.len(), 3);
    for r in &rows {
        assert!(r.iono_m > 0.0 && r.iono_m < 100.0, "iono_m {}", r.iono_m);
        assert!(
            r.tropo_m > 1.0 && r.tropo_m < 500.0,
            "tropo_m {}",
            r.tropo_m
        );
    }
}

#[test]
fn klobuchar_broadcasts_effective_params_in_sf4_page18() {
    use gnss_core::lnav::decode_subframe;

    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    // GPS LNAV SF4 page 18 occurs when (frame_index + prn) % 25 == 17.
    let (mut channel, _) = gps_channel_at(
        AtmoConfig {
            iono: IonoModel::Klobuchar,
            tropo: gnss_core::atmo::TropoModel::Off,
            iono_params: gnss_core::rinex::IonoParams::default(),
        },
        start,
    );
    let NavSource::Gps(nav) = &mut channel.nav else {
        panic!("expected GPS LNAV");
    };
    let sf4_start = 2190.0 * 604_800.0 + 480.0 + 18.0;
    let mut bits = [0u8; gnss_core::lnav::BITS_PER_SUBFRAME];
    for (i, bit) in bits.iter_mut().enumerate() {
        *bit = nav.bit_at(sf4_start + i as f64 * 0.02);
    }
    let w = decode_subframe(&bits).unwrap();
    let alpha0 = (((w[2] >> 8) & 0xFF) as i32) as f64;
    let alpha0 = if (alpha0 as i32) & 0x80 != 0 {
        (alpha0 as i32 - 256) as f64
    } else {
        alpha0
    } * 2f64.powi(-30);
    let expected = gnss_core::rinex::IonoParams::default_daytime().alpha[0];
    assert!((alpha0 - expected).abs() < 2f64.powi(-30));
    assert_ne!(alpha0, 0.0);
}
