use super::*;
use crate::manifest::metadata_labels;
use crate::plan::{select_channels, Channel, ChannelSetup};
use crate::trajectory::RxPath;
use gnss_core::ca::ca_code;
use gnss_core::orbit::solve_geometry;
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

fn sample_setup() -> (RinexNav, ChannelSetup) {
    let nav = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
    let eph = nav.ephemerides[0].clone();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let rx = gnss_core::coords::lla_to_ecef(31.2304, 121.4737, 10.0);
    let g = solve_geometry(&eph, rx, start.absolute(), (31.2304, 121.4737));
    let setup = ChannelSetup {
        prn: eph.prn,
        eph,
        az: g.az,
        el: g.el,
        range: g.range,
        range_rate: g.range_rate,
        doppler: gnss_core::doppler_from_delay_rate(g.delay_rate),
        cn0_dbhz: 45.0,
    };
    (nav, setup)
}

#[derive(Clone, Copy)]
struct Complex {
    re: f64,
    im: f64,
}
impl Complex {
    fn mul(self, o: Complex) -> Complex {
        Complex {
            re: self.re * o.re - self.im * o.im,
            im: self.re * o.im + self.im * o.re,
        }
    }
    fn norm(&self) -> f64 {
        (self.re * self.re + self.im * self.im).sqrt()
    }
}

#[test]
fn generates_nonzero_iq_and_has_a_correlation_peak() {
    let (nav, setup) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    // 1.023 Msps makes exactly one sample per C/A chip; this also exercises
    // the per-ms interpolation boundary.
    let fs = 1_023_000.0;
    let duration = 0.002;
    let channels = build_channels(
        vec![setup],
        &nav,
        start,
        &path,
        duration,
        fs,
        18,
        AtmoConfig::default(),
    )
    .unwrap();
    assert_eq!(channels.len(), 1);
    assert_eq!(channels[0].steps.len(), 2);
    let total = (duration * fs).round() as u64;
    let file = std::env::temp_dir().join("gnss_synth_iq_test.bin");
    let stats = crate::synth::generate_iq(&file, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
    assert_eq!(stats.samples, total);
    assert_eq!(std::fs::metadata(&file).unwrap().len(), total * 4);
    assert_eq!(stats.clipped_samples, 0);

    let bytes = std::fs::read(&file).unwrap();
    let sample = |i: usize| -> (f64, f64) {
        let o = i * 4;
        (
            i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64,
            i16::from_le_bytes([bytes[o + 2], bytes[o + 3]]) as f64,
        )
    };

    // At least some non-zero energy.
    let rms: f64 = (0..1023)
        .map(|i| {
            let (a, b) = sample(i);
            (a * a + b * b).sqrt()
        })
        .sum::<f64>()
        / 1023.0;
    assert!(rms > 500.0, "rms {rms}");

    // Correlate the first millisecond with a locally reconstructed replica
    // built from the published C/A code and the planned code/carrier phase.
    let ch = &channels[0];
    let st = &ch.steps[0];
    let spm = 1023usize;
    let mut acc = Complex { re: 0.0, im: 0.0 };
    let mut wrong = Complex { re: 0.0, im: 0.0 };
    let wrong_code = ca_code(2).unwrap();
    for s in 0..spm {
        let frac = s as f64 / spm as f64;
        let idx = ((st.code0 + st.code_span * frac).floor() as i64).rem_euclid(1023) as usize;
        let ph = st.phase0 + s as f64 * (st.dphase / spm as f64);
        let (sp, cp) = ph.sin_cos();
        let (i, q) = sample(s);
        let iq = Complex { re: i, im: q };
        let derot = Complex { re: cp, im: -sp };
        let replica = ch.code[idx] as f64 * st.bit_sign;
        let wrong_replica = wrong_code[idx] as f64 * st.bit_sign;
        let a = iq.mul(derot);
        acc.re += a.re * replica;
        acc.im += a.im * replica;
        wrong.re += a.re * wrong_replica;
        wrong.im += a.im * wrong_replica;
    }
    // Expected amplitude ~ A * N; noise contributes ~sqrt(N).
    let expected = ch.amplitude * spm as f64 * stats.scale;
    assert!(
        acc.norm() > 0.4 * expected,
        "peak {} expected {}",
        acc.norm(),
        expected
    );
    assert!(
        wrong.norm() < 0.25 * acc.norm(),
        "wrong PRN peak {} vs {}",
        wrong.norm(),
        acc.norm()
    );
    std::fs::remove_file(&file).ok();
}

#[test]
fn plan_matches_doppler_and_code_sign() {
    let (nav, setup) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let channels = build_channels(
        vec![setup],
        &nav,
        start,
        &path,
        0.01,
        5_000_000.0,
        18,
        AtmoConfig::default(),
    )
    .unwrap();
    let ch = &channels[0];
    let st = &ch.steps[0];

    let rx = gnss_core::coords::lla_to_ecef(31.2304, 121.4737, 10.0);
    let g0 = solve_geometry(&ch.setup.eph, rx, start.absolute(), (31.2304, 121.4737));
    let g1 = solve_geometry(
        &ch.setup.eph,
        rx,
        start.absolute() + 1e-3,
        (31.2304, 121.4737),
    );
    let truth_dop = gnss_core::doppler_from_delay_rate(g0.delay_rate);
    let implied_dop = st.dphase / (std::f64::consts::TAU * 1e-3);
    assert!(
        (implied_dop - truth_dop).abs() < 1.0,
        "implied Doppler {implied_dop} vs truth {truth_dop}"
    );

    let expected_code0 = (-gnss_core::ca::CA_CHIP_RATE * g0.delay).rem_euclid(1023.0);
    let dc = (st.code0 - expected_code0).abs();
    assert!(dc < 1e-6 || (dc - 1023.0).abs() < 1e-6);
    let expected_span = gnss_core::ca::CA_CHIP_RATE * (1e-3 - (g1.delay - g0.delay));
    assert!((st.code_span - expected_span).abs() < 1e-6);
}

#[test]
fn synthetic_tone_frequency_is_correct() {
    let (nav, setup) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let mut channels = build_channels(
        vec![setup],
        &nav,
        start,
        &path,
        0.010,
        5_000_000.0,
        18,
        AtmoConfig::default(),
    )
    .unwrap();
    let ch = &mut channels[0];
    ch.code = vec![1i8; 1023];
    ch.amplitude = 10.0;
    let dp = std::f64::consts::TAU * 814.0 * 1e-3;
    for k in 0..ch.steps.len() {
        let ph = (k as f64 * dp).rem_euclid(std::f64::consts::TAU);
        ch.steps[k].phase0 = ph;
        ch.steps[k].code0 = 0.0;
        ch.steps[k].code_span = 1023.0;
        ch.steps[k].bit_sign = 1.0;
        ch.steps[k].dphase = dp;
    }

    let file = std::env::temp_dir().join("gnss_synth_tone.bin");
    crate::synth::generate_iq(&file, &channels, 5000 * 10, 5_000_000.0, 1, 3000.0, |_| {}).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    let n = 5000 * 10;
    let power = |freq: f64| -> f64 {
        let mut re = 0.0;
        let mut im = 0.0;
        for i in 0..n {
            let o = i * 4;
            let x = i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64;
            let y = i16::from_le_bytes([bytes[o + 2], bytes[o + 3]]) as f64;
            let ph = std::f64::consts::TAU * freq * i as f64 / 5_000_000.0;
            let (s, c) = ph.sin_cos();
            re += x * c + y * s;
            im += -x * s + y * c;
        }
        re * re + im * im
    };
    let p814 = power(814.0);
    let p1189 = power(1189.0);
    assert!(
        p814 > 100.0 * p1189,
        "814 Hz power {p814:.3e} vs 1189 Hz {p1189:.3e}"
    );
    std::fs::remove_file(&file).ok();
}

#[test]
fn gps_l5_iq_has_a_correlation_peak() {
    use crate::plan::build_gps_l5_channels;
    let (nav, _) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 20_460_000.0;
    let duration = 0.002;
    let channels = build_gps_l5_channels(
        &nav,
        start,
        &path,
        duration,
        fs,
        18,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    )
    .unwrap();
    assert_eq!(channels.len(), 2);
    let total = (duration * fs).round() as u64;
    let file = std::env::temp_dir().join("gnss_synth_l5_iq_test.bin");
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
    let mut acc = Complex { re: 0.0, im: 0.0 };
    for s in 0..spm {
        let frac = s as f64 / spm as f64;
        let idx = ((st.code0 + st.code_span * frac).floor() as i64).rem_euclid(ch.code_len as i64)
            as usize;
        let ph = st.phase0 + s as f64 * (st.dphase / spm as f64);
        let (sp, cp) = ph.sin_cos();
        let (i, q) = sample(s);
        let iq = Complex { re: i, im: q };
        let derot = Complex { re: cp, im: -sp };
        let replica = ch.code[idx] as f64 * st.bit_sign;
        let a = iq.mul(derot);
        acc.re += a.re * replica;
        acc.im += a.im * replica;
    }
    let expected = ch.amplitude * spm as f64 * stats.scale;
    assert!(
        acc.norm() > 0.4 * expected,
        "peak {} expected {}",
        acc.norm(),
        expected
    );
    std::fs::remove_file(&file).ok();
}

#[test]
fn truth_rows_are_consistent() {
    let (nav, setup) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let channels = build_channels(
        vec![setup],
        &nav,
        start,
        &path,
        0.3,
        1_023_000.0,
        18,
        AtmoConfig::default(),
    )
    .unwrap();
    let rows = truth_rows(&channels, start, 0.3, &path, 0.1, 18);
    assert_eq!(rows.len(), 4);
    for r in &rows {
        assert!((r.range_m - 31.0e6).abs() < 2.0e6);
        assert!((-90.0..=90.0).contains(&r.el_deg));
        assert!(r.doppler_hz.abs() < 6000.0);
        assert_eq!(r.vel_enu, [0.0, 0.0, 0.0]);
        assert_eq!(r.iono_m, 0.0);
        assert_eq!(r.tropo_m, 0.0);
    }
    // Times advance by 0.1 s.
    assert!((rows[1].elapsed_s - 0.1).abs() < 1e-12);
    assert!((rows[1].tow - rows[0].tow - 0.1).abs() < 1e-6);
}

#[test]
fn selection_respects_elevation_mask() {
    let (nav, _) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    // PRN 1 is below the horizon for this site; a high mask must fail.
    let err = select_channels(&nav, start, &path, 80.0, 12, 45.0).unwrap_err();
    assert!(err.to_string().contains("no healthy GPS satellites"));
    // With a permissive mask it is selected.
    let setups = select_channels(&nav, start, &path, -90.0, 12, 45.0).unwrap();
    assert_eq!(setups.len(), 1);
    assert_eq!(setups[0].prn, 1);
}

#[test]
fn rejects_bad_sample_rate() {
    let (nav, _) = sample_setup();
    let cfg = SimConfig {
        nav,
        rinex_path: "test.n".into(),
        start: from_gps_civil(2022, 1, 1, 0, 0, 18.0),
        start_utc: "2022-01-01T00:00:00Z".into(),
        duration: 0.01,
        sample_rate: 2_500_001.0,
        rf_freq: 1_575_420_000.0,
        out_dir: std::env::temp_dir().join("gnss_synth_bad_fs"),
        rx: RxPath::static_lla(31.2304, 121.4737, 10.0),
        cn0_dbhz: 45.0,
        elevation_mask_deg: -90.0,
        max_satellites: 1,
        reuse_out: false,
        galileo: false,
        galileo_e5a: false,
        galileo_e5b: false,
        gps_l5: false,
        gps_l2c: false,
        gps_l1c: false,
        glonass: false,
        glonass_g2: false,
        qzss: false,
        qzss_ignore_health: false,
        with_gps: false,
        no_gps: false,
        gal_simple_clock: false,
        galileo_max_satellites: 0,
        beidou: false,
        wideband_b1i_l1: false,
        beidou_b3i: false,
        beidou_b2i: false,
        beidou_b2a: false,
        beidou_b1c: false,
        beidou_b2b: false,
        beidou_max_satellites: 0,
        seed: 1,
        agc_target_rms: 3000.0,
        digital_atten_db: 0.0,
        leap_seconds: 18,
        iono_model: gnss_core::atmo::IonoModel::Off,
        tropo_model: gnss_core::atmo::TropoModel::Off,
        outage_windows: Vec::new(),
        impairments: Impairments::default(),
        spoof_ramp: None,
    };
    let err = run(&cfg, |_, _| {}).unwrap_err();
    assert!(err.to_string().contains("multiple of 1000"));
}

#[test]
fn per_chip_data_gating_applies_the_sign_to_cm_slots_only() {
    let (nav, setup) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 2_046_000.0;
    let mut ch = build_channels(
        vec![setup],
        &nav,
        start,
        &path,
        0.002,
        fs,
        18,
        AtmoConfig::default(),
    )
    .unwrap()
    .remove(0);
    // Flat code, flat carrier, and a negative data sign on even slots.
    ch.code = vec![1i8; 1023];
    ch.code_len = 1023;
    ch.chip_rate = 1_023_000.0;
    ch.data_chip_parity = Some(0);
    ch.amplitude = 100.0;
    for st in &mut ch.steps {
        st.code0 = 0.0;
        st.code_span = 1023.0;
        st.phase0 = 0.0;
        st.dphase = 0.0;
        st.bit_sign = -1.0;
    }
    let channels = vec![ch];
    let total = 2 * 2046u64;
    let file = std::env::temp_dir().join("gnss_synth_gating_test.bin");
    let stats = crate::synth::generate_iq(&file, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    let sample_i = |i: usize| -> f64 {
        let o = i * 4;
        i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64
    };
    // Two samples per chip slot; average even and odd chip slots.
    let mut even = 0.0;
    let mut odd = 0.0;
    let mut even_n = 0.0;
    let mut odd_n = 0.0;
    for chip in 0..1023usize {
        let a = sample_i(2 * chip);
        let b = sample_i(2 * chip + 1);
        if chip.is_multiple_of(2) {
            even += a + b;
            even_n += 2.0;
        } else {
            odd += a + b;
            odd_n += 2.0;
        }
    }
    even /= even_n;
    odd /= odd_n;
    let expected = 100.0 * stats.scale;
    assert!(
        even < -0.5 * expected,
        "even (CM) slots should carry the -1 data sign, got {even}"
    );
    assert!(
        odd > 0.5 * expected,
        "odd (CL) slots must stay data-free, got {odd}"
    );
    std::fs::remove_file(&file).ok();
}

#[test]
fn gps_l1c_iq_has_a_data_correlation_peak() {
    use crate::plan::build_gps_l1c_channels;
    let (nav, _) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 5_000_000.0;
    let duration = 0.002;
    let channels = build_gps_l1c_channels(
        &nav,
        start,
        &path,
        duration,
        fs,
        18,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    )
    .unwrap();
    assert_eq!(channels.len(), 2);
    let total = (duration * fs).round() as u64;
    let file = std::env::temp_dir().join("gnss_synth_l1c_iq_test.bin");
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
    // Correlate the second millisecond so the 10 ms code period and the
    // continuous code-phase plan are both exercised.
    let st = &ch.steps[1];
    let spm = 5000usize;
    let mut acc = Complex { re: 0.0, im: 0.0 };
    for s in 0..spm {
        let frac = s as f64 / spm as f64;
        let code_phase = st.code0 + st.code_span * frac;
        let idx = (code_phase.floor() as i64).rem_euclid(ch.code_len as i64) as usize;
        let ph = st.phase0 + s as f64 * (st.dphase / spm as f64);
        let (sp, cp) = ph.sin_cos();
        let (i, q) = sample(spm + s);
        let iq = Complex { re: i, im: q };
        let derot = Complex { re: cp, im: -sp };
        // BOC(1,1) on the continuous code phase, matching the synthesizer.
        let frac_chip = code_phase - code_phase.floor();
        let sub = if frac_chip < 0.5 { 1.0 } else { -1.0 };
        let replica = ch.code[idx] as f64 * st.bit_sign * sub;
        let a = iq.mul(derot);
        acc.re += a.re * replica;
        acc.im += a.im * replica;
    }
    let expected = ch.amplitude * spm as f64 * stats.scale;
    assert!(
        acc.norm() > 0.4 * expected,
        "peak {} expected {}",
        acc.norm(),
        expected
    );
    // The recovered I-phase sign must match the planned CNAV-2 symbol.
    assert!(
        acc.re * st.bit_sign > 0.0,
        "data sign mismatch: corr {:.1} bit_sign {:.0}",
        acc.re,
        st.bit_sign
    );
    std::fs::remove_file(&file).ok();
}

#[test]
fn tmboc_uses_six_subcarrier_half_periods_on_selected_chips() {
    // Chip 0 of each 33-chip block uses BOC(6,1); chip 1 uses BOC(1,1).
    use crate::plan::build_gps_l1c_channels;
    let (nav, _) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 20_460_000.0;
    let mut channels = build_gps_l1c_channels(
        &nav,
        start,
        &path,
        0.001,
        fs,
        18,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    )
    .unwrap();
    let mut pilot = channels.remove(1);
    assert_eq!(pilot.subcarrier, crate::plan::Subcarrier::Tmboc);
    pilot.code = vec![1i8; pilot.code_len];
    pilot.amplitude = 10.0;
    for step in &mut pilot.steps {
        step.code0 = 0.0;
        step.code_span = 1023.0;
        step.phase0 = 0.0;
        step.dphase = 0.0;
        step.bit_sign = 1.0;
    }
    let channels = vec![pilot];
    let file = std::env::temp_dir().join("gnss_synth_l1c_tmboc_test.bin");
    let total = 20_460u64;
    crate::synth::generate_iq(&file, &channels, total, fs, 1, 3000.0, |_| {}).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    let sample_i = |i: usize| -> f64 {
        let o = i * 4;
        i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64
    };
    let changes = |from: usize, to: usize| -> usize {
        (from + 1..to)
            .filter(|&i| (sample_i(i) > 0.0) != (sample_i(i - 1) > 0.0))
            .count()
    };
    // 20 samples per chip at 20.46 Msps.
    let boc6 = changes(0, 20);
    let boc1 = changes(20, 40);
    assert!(boc6 >= 6, "BOC(6,1) chip had only {boc6} sign changes");
    assert_eq!(boc1, 1, "BOC(1,1) chip had {boc1} sign changes");
    std::fs::remove_file(&file).ok();
}

#[test]
fn gps_l2c_iq_has_a_composite_correlation_peak() {
    use crate::plan::build_gps_l2c_channels;
    let (nav, _) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 2_046_000.0;
    let duration = 0.020;
    let channels = build_gps_l2c_channels(
        &nav,
        start,
        &path,
        duration,
        fs,
        18,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    )
    .unwrap();
    assert_eq!(channels.len(), 1);
    let total = (duration * fs).round() as u64;
    let file = std::env::temp_dir().join("gnss_synth_l2c_iq_test.bin");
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
    let spm = 2046usize;
    let mut acc = Complex { re: 0.0, im: 0.0 };
    for s in 0..spm {
        let frac = s as f64 / spm as f64;
        let idx = ((st.code0 + st.code_span * frac).floor() as i64).rem_euclid(ch.code_len as i64)
            as usize;
        let ph = st.phase0 + s as f64 * (st.dphase / spm as f64);
        let (sp, cp) = ph.sin_cos();
        let (i, q) = sample(s);
        let iq = Complex { re: i, im: q };
        let derot = Complex { re: cp, im: -sp };
        // Replica: data sign on CM (even) slots only.
        let data = if idx.is_multiple_of(2) {
            st.bit_sign
        } else {
            1.0
        };
        let replica = ch.code[idx] as f64 * data;
        let a = iq.mul(derot);
        acc.re += a.re * replica;
        acc.im += a.im * replica;
    }
    let expected = ch.amplitude * spm as f64 * stats.scale;
    assert!(
        acc.norm() > 0.4 * expected,
        "peak {} expected {}",
        acc.norm(),
        expected
    );
    std::fs::remove_file(&file).ok();
}

#[test]
fn wideband_offsets_land_in_ms_steps() {
    use crate::plan::{build_beidou_channels, build_channels, replan_with_baseband_offset};

    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 20_460_000.0;
    let bds = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
    let bstart = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
    let mut b1i = build_beidou_channels(
        &bds,
        bstart,
        &path,
        0.04,
        fs,
        -90.0,
        1,
        45.0,
        false,
        AtmoConfig::default(),
    );
    let (gnav, setup) = sample_setup();
    let gstart = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let mut gps = build_channels(
        vec![setup],
        &gnav,
        gstart,
        &path,
        0.04,
        fs,
        18,
        AtmoConfig::default(),
    )
    .unwrap();
    assert!(!b1i.is_empty() && !gps.is_empty());

    for (channel, offset, start) in [
        (&mut b1i[0], -7_161_000.0, bstart),
        (&mut gps[0], 7_161_000.0, gstart),
    ] {
        let n_ms = channel.steps.len();
        replan_with_baseband_offset(channel, offset, start, &path, n_ms);
        assert!((channel.baseband_offset_hz - offset).abs() < 1.0);
        let estimated_hz = channel.steps[0].dphase / (std::f64::consts::TAU * 1.0e-3);
        assert!(
            (estimated_hz - offset).abs() < 6_000.0,
            "offset {offset} estimated {estimated_hz}"
        );
    }
}

#[test]
fn per_system_retime_aligns_gps_gal_bds_grids() {
    let gps = RinexNav::parse_str(SAMPLE_RINEX).unwrap();
    let gal = RinexNav::parse_str(SAMPLE_RINEX_GAL).unwrap();
    let bds = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
    let mut nav = gps.clone();
    nav.galileo = gal.galileo;
    nav.beidou = bds.beidou;
    let anchor = from_gps_civil(2026, 12, 1, 0, 0, 3.0);

    for (gps_lsb, bds_lsb) in [(16.0, 8.0), (300.0, 300.0)] {
        let out = nav.retimed_per_system(anchor, gps_lsb, bds_lsb);
        let g = &out.ephemerides[0];
        assert!(
            g.toe.tow.rem_euclid(gps_lsb) < 1e-9,
            "GPS toe {} on {} s grid",
            g.toe.tow,
            gps_lsb
        );
        let e = &out.galileo[0];
        assert!(e.toe.tow.rem_euclid(60.0) < 1e-9, "GAL toe {}", e.toe.tow);
        let b = &out.beidou[0];
        assert!(
            (b.toe.tow - 14.0).rem_euclid(bds_lsb) < 1e-9,
            "BDS toe {} on {} s BDT grid",
            b.toe.tow,
            bds_lsb
        );
    }
}

#[test]
fn wideband_metadata_labels_composite() {
    let (nav, _) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let mut cfg = base_cfg(
        nav,
        start,
        "2022-01-01T00:00:00Z",
        std::env::temp_dir().join("gnss_synth_meta_label"),
    );
    cfg.wideband_b1i_l1 = true;
    cfg.beidou = true;
    cfg.galileo = true;
    cfg.with_gps = true;
    assert_eq!(
        metadata_labels(&cfg, true),
        ("BDS+GPS+Galileo", "B1I+L1 C/A+E1")
    );
    cfg.wideband_b1i_l1 = false;
    assert_eq!(metadata_labels(&cfg, true), ("BeiDou", "B1I"));
}

#[allow(clippy::too_many_arguments)]
fn correlation_at(
    bytes: &[u8],
    channel: &Channel,
    spm: usize,
    fs: f64,
    external_shift_hz: f64,
    doppler_hz: f64,
    code_shift: i64,
    blocks: usize,
) -> f64 {
    let mut total = 0.0;
    for ms in 0..blocks {
        let st = &channel.steps[ms];
        let mut re = 0.0;
        let mut im = 0.0;
        for s in 0..spm {
            let sample_index = ms * spm + s;
            let o = sample_index * 4;
            let i = i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64;
            let q = i16::from_le_bytes([bytes[o + 2], bytes[o + 3]]) as f64;
            let t = sample_index as f64 / fs;
            let phase = std::f64::consts::TAU * (external_shift_hz + doppler_hz) * t;
            let (sp, cp) = phase.sin_cos();
            let dr = i * cp + q * sp;
            let di = q * cp - i * sp;
            let frac = s as f64 / spm as f64;
            let idx = ((st.code0 + st.code_span * frac).floor() as i64 + code_shift)
                .rem_euclid(channel.code_len as i64) as usize;
            let code = channel.code[idx] as f64;
            re += dr * code;
            im += di * code;
        }
        total += (re * re + im * im).sqrt();
    }
    total
}

/// Peak-to-noise ratio of a channel at `external_shift_hz`.
///
/// The numerator is the best correlation over a Doppler grid, so the null
/// estimate must be the best-over-the-same-grid value for shifted codes.
/// Comparing a max-of-17 scan against single-bin shifted correlations
/// underestimates the null spread and made this metric flap when the noise
/// realization changed.
fn correlation_z(
    bytes: &[u8],
    channel: &Channel,
    spm: usize,
    fs: f64,
    external_shift_hz: f64,
) -> f64 {
    let dopplers: Vec<f64> = (-6_000..=6_000).step_by(750).map(|d| d as f64).collect();
    let mut best_peak = 0.0f64;
    for &dop in &dopplers {
        let peak = correlation_at(bytes, channel, spm, fs, external_shift_hz, dop, 0, 10);
        best_peak = best_peak.max(peak);
    }
    let mut noise = Vec::new();
    for k in 1..=8 {
        let mut peak = 0.0f64;
        for &dop in &dopplers {
            peak = peak.max(correlation_at(
                bytes,
                channel,
                spm,
                fs,
                external_shift_hz,
                dop,
                k * 97,
                10,
            ));
        }
        noise.push(peak);
    }
    let mean = noise.iter().sum::<f64>() / noise.len() as f64;
    let var = noise.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / noise.len() as f64;
    (best_peak - mean) / var.sqrt().max(1e-9)
}

#[test]
fn wideband_iq_correlation_peaks_at_group_offsets() {
    use crate::plan::{build_beidou_channels, build_channels, replan_with_baseband_offset};

    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 20_460_000.0;
    let spm = (fs / 1000.0) as usize;
    let bds = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
    let bstart = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
    let mut b1i = build_beidou_channels(
        &bds,
        bstart,
        &path,
        0.01,
        fs,
        -90.0,
        1,
        45.0,
        false,
        AtmoConfig::default(),
    );
    let (gnav, setup) = sample_setup();
    let gstart = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let mut gps = build_channels(
        vec![setup],
        &gnav,
        gstart,
        &path,
        0.01,
        fs,
        18,
        AtmoConfig::default(),
    )
    .unwrap();
    let n_ms = b1i[0].steps.len();
    replan_with_baseband_offset(&mut b1i[0], -7_161_000.0, bstart, &path, n_ms);
    let n_ms_gps = gps[0].steps.len();
    replan_with_baseband_offset(&mut gps[0], 7_161_000.0, gstart, &path, n_ms_gps);
    let mut channels = b1i;
    channels.extend(gps);

    let file = std::env::temp_dir().join("gnss_synth_wideband_corr.iq");
    let total = (0.01 * fs).round() as u64;
    crate::synth::generate_iq(&file, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
    let bytes = std::fs::read(&file).unwrap();

    let b1i_z = correlation_z(&bytes, &channels[0], spm, fs, -7_161_000.0);
    let gps_z = correlation_z(&bytes, &channels[1], spm, fs, 7_161_000.0);
    let b1i_zero = correlation_z(&bytes, &channels[0], spm, fs, 0.0);
    let gps_zero = correlation_z(&bytes, &channels[1], spm, fs, 0.0);
    assert!(b1i_z > 5.0, "B1I z after +7.161 MHz = {b1i_z}");
    assert!(gps_z > 5.0, "GPS z after -7.161 MHz = {gps_z}");
    assert!(b1i_zero < 3.5, "B1I z at 0 Hz = {b1i_zero}");
    assert!(gps_zero < 3.5, "GPS z at 0 Hz = {gps_zero}");
    std::fs::remove_file(&file).ok();
}

fn correlation_peak(channels: &[Channel], total: u64, fs: f64, spm: usize, file_name: &str) {
    let file = std::env::temp_dir().join(file_name);
    let stats = crate::synth::generate_iq(&file, channels, total, fs, 7, 3000.0, |_| {}).unwrap();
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
    let mut acc = Complex { re: 0.0, im: 0.0 };
    for s in 0..spm {
        let frac = s as f64 / spm as f64;
        let idx = ((st.code0 + st.code_span * frac).floor() as i64).rem_euclid(ch.code_len as i64)
            as usize;
        let ph = st.phase0 + s as f64 * (st.dphase / spm as f64);
        let (sp, cp) = ph.sin_cos();
        let (i, q) = sample(s);
        let iq = Complex { re: i, im: q };
        let derot = Complex { re: cp, im: -sp };
        let replica = ch.code[idx] as f64 * st.bit_sign;
        let a = iq.mul(derot);
        acc.re += a.re * replica;
        acc.im += a.im * replica;
    }
    let expected = ch.amplitude * spm as f64 * stats.scale;
    assert!(
        acc.norm() > 0.4 * expected,
        "peak {} expected {}",
        acc.norm(),
        expected
    );
    std::fs::remove_file(&file).ok();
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

const SAMPLE_RINEX_GAL: &str = "\
     3.04           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE
                                                            END OF HEADER
E02 2022 01 01 00 00 00 1.234000000000E-04 0.000000000000E+00 0.000000000000E+00
     1.000000000000E+01 1.800000000000E+01 4.100000000000E-09-1.000000000000E+00
    -2.000000000000E-06 1.121813920330E-02 4.695728421210E-06 5.153674995420E+03
     5.184000000000E+05-3.166496753690E-08-1.036611240090E+00 1.955777406690E-06
     9.864187694900E-01 2.997500000000E+02 8.840876015690E-01-8.133553080850E-09
    -3.778728827800E-10 1.000000000000E+00 2.190000000000E+03 0.000000000000E+00
     2.000000000000E-01 0.000000000000E+00 5.122274160390E-09 0.000000000000E+00
     0.000000000000E+00 0.000000000000E+00 0.000000000000E+00 0.000000000000E+00
";

#[test]
fn beidou_b2a_iq_has_a_data_correlation_peak() {
    use crate::plan::build_beidou_b2a_channels;
    let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
    let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 20_460_000.0;
    let duration = 0.002;
    let channels = build_beidou_b2a_channels(
        &nav,
        start,
        &path,
        duration,
        fs,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    );
    assert_eq!(channels.len(), 2);
    let total = (duration * fs).round() as u64;
    correlation_peak(&channels, total, fs, 20_460, "gnss_synth_b2a_iq_test.bin");
}

#[test]
fn beidou_b1c_iq_has_a_data_correlation_peak() {
    use crate::plan::build_beidou_b1c_channels;
    let nav_bds = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
    let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 5_000_000.0;
    let duration = 0.002;
    let channels = build_beidou_b1c_channels(
        &nav_bds,
        start,
        &path,
        duration,
        fs,
        18,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    );
    assert_eq!(channels.len(), 2);
    let total = (duration * fs).round() as u64;
    let file = std::env::temp_dir().join("gnss_synth_b1c_iq_test.bin");
    let stats = crate::synth::generate_iq(&file, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    let sample = |i: usize| -> (f64, f64) {
        let o = i * 4;
        (
            i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64,
            i16::from_le_bytes([bytes[o + 2], bytes[o + 3]]) as f64,
        )
    };
    let ch = &channels[0];
    let st = &ch.steps[1];
    let spm = 5000usize;
    let mut acc = Complex { re: 0.0, im: 0.0 };
    for s in 0..spm {
        let frac = s as f64 / spm as f64;
        let code_phase = st.code0 + st.code_span * frac;
        let idx = (code_phase.floor() as i64).rem_euclid(ch.code_len as i64) as usize;
        let ph = st.phase0 + s as f64 * (st.dphase / spm as f64);
        let (sp, cp) = ph.sin_cos();
        let (i, q) = sample(spm + s);
        let iq = Complex { re: i, im: q };
        let derot = Complex { re: cp, im: -sp };
        let frac_chip = code_phase - code_phase.floor();
        let sub = if frac_chip < 0.5 { 1.0 } else { -1.0 };
        let replica = ch.code[idx] as f64 * sub;
        let a = iq.mul(derot);
        acc.re += a.re * replica;
        acc.im += a.im * replica;
    }
    let expected = ch.amplitude * spm as f64 * stats.scale;
    assert!(
        acc.norm() > 0.4 * expected,
        "peak {} expected {}",
        acc.norm(),
        expected
    );
    assert!(
        acc.re * st.bit_sign > 0.0,
        "data sign mismatch: corr {:.1} bit_sign {:.0}",
        acc.re,
        st.bit_sign
    );
    std::fs::remove_file(&file).ok();
}

#[test]
fn qmboc_puts_boc6_on_the_in_phase_axis_and_boc1_on_quadrature() {
    use crate::plan::build_beidou_b1c_channels;
    let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
    let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 20_460_000.0;
    let mut channels = build_beidou_b1c_channels(
        &nav,
        start,
        &path,
        0.001,
        fs,
        18,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    );
    let mut pilot = channels.remove(1);
    assert_eq!(pilot.subcarrier, crate::plan::Subcarrier::Qmboc);
    pilot.code = vec![1i8; pilot.code_len];
    pilot.amplitude = 10.0;
    for step in &mut pilot.steps {
        step.code0 = 0.0;
        step.code_span = 1023.0;
        // Keep the planned quadrature offset; only reset the geometry.
        step.phase0 = std::f64::consts::FRAC_PI_2;
        step.dphase = 0.0;
        step.bit_sign = 1.0;
    }
    let file = std::env::temp_dir().join("gnss_synth_b1c_qmboc_test.bin");
    crate::synth::generate_iq(&file, &[pilot], 20_460, fs, 1, 3000.0, |_| {}).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    let component = |i: usize, q: bool| -> f64 {
        let o = i * 4 + if q { 2 } else { 0 };
        i16::from_le_bytes([bytes[o], bytes[o + 1]]) as f64
    };
    let changes = |q: bool, from: usize, to: usize| -> usize {
        (from + 1..to)
            .filter(|&i| (component(i, q) > 0.0) != (component(i - 1, q) > 0.0))
            .count()
    };
    // 20 samples per chip at 20.46 Msps.  The BOC(6,1) half-period is
    // shorter than a sample, so count sign changes over a 20-sample chip
    // in I (BOC(6,1), phase 0) and Q (BOC(1,1), phase 90 deg).
    let i_changes = changes(false, 0, 20);
    let q_changes = changes(true, 0, 20);
    assert!(
        i_changes >= 6,
        "BOC(6,1) on I had only {i_changes} sign changes"
    );
    assert!(
        (1..=3).contains(&q_changes),
        "BOC(1,1) on Q had {q_changes} sign changes"
    );
    std::fs::remove_file(&file).ok();
}

#[test]
fn beidou_b2b_iq_has_a_data_correlation_peak() {
    use crate::plan::build_beidou_b2b_channels;
    let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
    let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 20_460_000.0;
    let duration = 0.002;
    let channels = build_beidou_b2b_channels(
        &nav,
        start,
        &path,
        duration,
        fs,
        18,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    );
    assert_eq!(channels.len(), 1);
    let total = (duration * fs).round() as u64;
    correlation_peak(&channels, total, fs, 20_460, "gnss_synth_b2b_iq_test.bin");
}

#[test]
fn glonass_iq_has_an_fdma_correlation_peak() {
    use crate::plan::build_glonass_channels;
    const GLO: &str = "\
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
    let nav = RinexNav::parse_str(GLO).unwrap();
    let start = gnss_core::time::utc_str_to_gps("2024-01-10T23:45:00Z", 18).unwrap();
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 10_000_000.0;
    let duration = 0.002;
    let channels = build_glonass_channels(
        &nav,
        start,
        &path,
        duration,
        fs,
        18,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    );
    assert_eq!(channels.len(), 1);
    let total = (duration * fs).round() as u64;
    correlation_peak(&channels, total, fs, 10_000, "gnss_synth_glo_iq_test.bin");
}

#[test]
fn wideband_offsets_are_symmetric_around_centre() {
    let b1i = gnss_core::beidou::B1I_CARRIER - WIDEBAND_CENTRE_HZ;
    let l1 = gnss_core::rinex::F_L1 - WIDEBAND_CENTRE_HZ;
    assert!((b1i + WIDEBAND_OFFSET_HZ).abs() < 1.0, "b1i offset {b1i}");
    assert!((l1 - WIDEBAND_OFFSET_HZ).abs() < 1.0, "l1 offset {l1}");
    const {
        assert!(WIDEBAND_MIN_FS >= 2.0 * WIDEBAND_OFFSET_HZ);
    }
}

fn base_cfg(nav: RinexNav, start: GpsTime, start_utc: &str, out_dir: PathBuf) -> SimConfig {
    SimConfig {
        nav,
        rinex_path: "test.rnx".into(),
        start,
        start_utc: start_utc.into(),
        duration: 0.01,
        sample_rate: 2_500_000.0,
        rf_freq: 1_575_420_000.0,
        out_dir,
        reuse_out: false,
        rx: RxPath::static_lla(31.2304, 121.4737, 10.0),
        cn0_dbhz: 45.0,
        elevation_mask_deg: -90.0,
        max_satellites: 12,
        galileo: false,
        galileo_e5a: false,
        galileo_e5b: false,
        gps_l5: false,
        gps_l2c: false,
        gps_l1c: false,
        glonass: false,
        glonass_g2: false,
        qzss: false,
        qzss_ignore_health: false,
        with_gps: false,
        no_gps: false,
        gal_simple_clock: false,
        galileo_max_satellites: 0,
        beidou: false,
        wideband_b1i_l1: false,
        beidou_b3i: false,
        beidou_b2i: false,
        beidou_b2a: false,
        beidou_b1c: false,
        beidou_b2b: false,
        beidou_max_satellites: 0,
        seed: 1,
        agc_target_rms: 3000.0,
        digital_atten_db: 0.0,
        leap_seconds: 18,
        iono_model: gnss_core::atmo::IonoModel::Off,
        tropo_model: gnss_core::atmo::TropoModel::Off,
        outage_windows: Vec::new(),
        impairments: Impairments::default(),
        spoof_ramp: None,
    }
}

#[test]
fn glonass_run_sets_glonass_sigmf_metadata() {
    const GLO: &str = "\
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
    let nav = RinexNav::parse_str(GLO).unwrap();
    let start = gnss_core::time::utc_str_to_gps("2024-01-10T23:45:00Z", 18).unwrap();
    let out_dir = std::env::temp_dir().join("gnss_synth_glo_sigmf_test");
    let _ = std::fs::remove_dir_all(&out_dir);
    let mut cfg = base_cfg(nav, start, "2024-01-10T23:45:00Z", out_dir.clone());
    cfg.sample_rate = 10_000_000.0;
    cfg.rf_freq = 1_602_000_000.0;
    cfg.glonass = true;
    let summary = run(&cfg, |_, _| {}).unwrap();
    let meta: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&summary.sigmf_path).unwrap()).unwrap();
    assert_eq!(meta["global"]["gnss:constellation"], "GLONASS");
    assert_eq!(meta["global"]["gnss:signal"], "G1 C/A");
    let _ = std::fs::remove_dir_all(&out_dir);
}

#[test]
fn atmosphere_manifest_and_truth_follow_the_models() {
    let (nav, _) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let out_off = std::env::temp_dir().join("gnss_synth_atmo_off");
    let out_on = std::env::temp_dir().join("gnss_synth_atmo_on");
    let _ = std::fs::remove_dir_all(&out_off);
    let _ = std::fs::remove_dir_all(&out_on);

    let cfg_off = base_cfg(nav.clone(), start, "2022-01-01T00:00:00Z", out_off.clone());
    let off = run(&cfg_off, |_, _| {}).unwrap();
    let m_off: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&off.manifest_path).unwrap()).unwrap();
    assert_eq!(m_off["atmosphere"]["iono"], "off");
    assert_eq!(m_off["atmosphere"]["tropo"], "off");
    assert_eq!(m_off["atmosphere"]["iono_alpha"][0], 0.0);
    assert_eq!(m_off["atmosphere"]["iono_beta"][0], 0.0);
    let truth_off = std::fs::read_to_string(&off.truth_path).unwrap();
    assert!(truth_off.lines().skip(1).all(|l| l.ends_with(",0.0,0.0")));

    let mut cfg_on = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_on.clone());
    cfg_on.iono_model = gnss_core::atmo::IonoModel::Klobuchar;
    cfg_on.tropo_model = gnss_core::atmo::TropoModel::Saastamoinen;
    let on = run(&cfg_on, |_, _| {}).unwrap();
    let m_on: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&on.manifest_path).unwrap()).unwrap();
    assert_eq!(m_on["atmosphere"]["iono"], "klobuchar");
    assert_eq!(m_on["atmosphere"]["tropo"], "saastamoinen");
    // SAMPLE_RINEX carries ION ALPHA 0.1211e-7, so the RINEX set is used.
    let alpha0 = m_on["atmosphere"]["iono_alpha"][0].as_f64().unwrap();
    assert!((alpha0 - 0.1211e-7).abs() < 1e-18);
    let truth_on = std::fs::read_to_string(&on.truth_path).unwrap();
    for line in truth_on.lines().skip(1) {
        let mut fields = line.rsplitn(3, ',');
        let tropo: f64 = fields.next().unwrap().parse().unwrap();
        let iono: f64 = fields.next().unwrap().parse().unwrap();
        assert!(iono > 0.0, "iono_m {iono}");
        assert!(tropo > 0.0, "tropo_m {tropo}");
    }
    let _ = std::fs::remove_dir_all(&out_off);
    let _ = std::fs::remove_dir_all(&out_on);
}

#[test]
fn qzss_with_gps_combines_gps_and_qzss_on_l1() {
    let (mut nav, setup) = sample_setup();
    let mut qz = setup.eph.clone();
    qz.prn = 2;
    qz.health = 0;
    nav.qzss.push(qz);
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let out_dir_combo = std::env::temp_dir().join("gnss_synth_qzss_gps_combo");
    let out_dir_solo = std::env::temp_dir().join("gnss_synth_qzss_solo");
    let _ = std::fs::remove_dir_all(&out_dir_combo);
    let _ = std::fs::remove_dir_all(&out_dir_solo);

    let mut cfg = base_cfg(
        nav.clone(),
        start,
        "2022-01-01T00:00:00Z",
        out_dir_combo.clone(),
    );
    cfg.qzss = true;
    cfg.with_gps = true;
    let combo = run(&cfg, |_, _| {}).unwrap();
    let truth_combo = std::fs::read_to_string(&combo.truth_path).unwrap();
    assert!(truth_combo.contains("GPS,L1 C/A,1"));
    assert!(truth_combo.contains("QZSS,L1 C/A,194"));
    let meta_combo: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&combo.sigmf_path).unwrap()).unwrap();
    assert_eq!(meta_combo["global"]["gnss:constellation"], "GPS+QZSS");
    assert_eq!(meta_combo["global"]["gnss:signal"], "L1 C/A");

    let mut cfg_solo = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_dir_solo.clone());
    cfg_solo.qzss = true;
    let solo = run(&cfg_solo, |_, _| {}).unwrap();
    let truth_solo = std::fs::read_to_string(&solo.truth_path).unwrap();
    assert!(!truth_solo.contains("GPS,L1 C/A"));
    assert!(truth_solo.contains("QZSS,L1 C/A,194"));
    let meta_solo: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&solo.sigmf_path).unwrap()).unwrap();
    assert_eq!(meta_solo["global"]["gnss:constellation"], "QZSS");

    let _ = std::fs::remove_dir_all(&out_dir_combo);
    let _ = std::fs::remove_dir_all(&out_dir_solo);
}

#[test]
fn with_gps_requires_qzss_and_gps_enabled() {
    let (nav, _) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let out_dir = std::env::temp_dir().join("gnss_synth_with_gps_err");

    let mut cfg = base_cfg(nav.clone(), start, "2022-01-01T00:00:00Z", out_dir.clone());
    cfg.with_gps = true;
    assert!(run(&cfg, |_, _| {}).is_err());

    let mut cfg_no_gps = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_dir);
    cfg_no_gps.qzss = true;
    cfg_no_gps.with_gps = true;
    cfg_no_gps.no_gps = true;
    assert!(run(&cfg_no_gps, |_, _| {}).is_err());
}

#[test]
fn glonass_g2_iq_has_fdma_peak_and_sigmf_metadata() {
    use crate::plan::build_glonass_g2_channels;
    const GLO: &str = "\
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
    let nav = RinexNav::parse_str(GLO).unwrap();
    let start = gnss_core::time::utc_str_to_gps("2024-01-10T23:45:00Z", 18).unwrap();
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 10_000_000.0;
    let duration = 0.002;
    let channels = build_glonass_g2_channels(
        &nav,
        start,
        &path,
        duration,
        fs,
        18,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    );
    assert_eq!(channels.len(), 1);
    let total = (duration * fs).round() as u64;
    correlation_peak(
        &channels,
        total,
        fs,
        10_000,
        "gnss_synth_glo_g2_iq_test.bin",
    );

    let out_dir = std::env::temp_dir().join("gnss_synth_glo_g2_sigmf_test");
    let _ = std::fs::remove_dir_all(&out_dir);
    let mut cfg = base_cfg(nav, start, "2024-01-10T23:45:00Z", out_dir.clone());
    cfg.sample_rate = 10_000_000.0;
    cfg.rf_freq = gnss_core::glonass::GLONASS_L2_FREQ_HZ;
    cfg.glonass_g2 = true;
    let summary = run(&cfg, |_, _| {}).unwrap();
    let meta: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&summary.sigmf_path).unwrap()).unwrap();
    assert_eq!(meta["global"]["gnss:constellation"], "GLONASS");
    assert_eq!(meta["global"]["gnss:signal"], "G2 C/A");

    // Rejects sample rate below 10 Msps.
    cfg.sample_rate = 5_000_000.0;
    assert!(run(&cfg, |_, _| {}).is_err());

    // Rejects combining with another system.
    cfg.sample_rate = 10_000_000.0;
    cfg.glonass = true;
    assert!(run(&cfg, |_, _| {}).is_err());
    let _ = std::fs::remove_dir_all(&out_dir);
}

#[test]
fn beidou_b2i_iq_has_peak_sigmf_and_fs_guard() {
    use crate::plan::build_beidou_b2i_channels;
    let nav = RinexNav::parse_str(SAMPLE_RINEX_BDS).unwrap();
    let start = from_gps_civil(2025, 6, 5, 0, 0, 14.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 4_092_000.0;
    let duration = 0.002;
    let channels = build_beidou_b2i_channels(
        &nav,
        start,
        &path,
        duration,
        fs,
        -90.0,
        1,
        45.0,
        AtmoConfig::default(),
    );
    assert_eq!(channels.len(), 1);
    let total = (duration * fs).round() as u64;
    correlation_peak(&channels, total, fs, 4092, "gnss_synth_b2i_iq_test.bin");

    let out_dir = std::env::temp_dir().join("gnss_synth_b2i_sigmf_test");
    let _ = std::fs::remove_dir_all(&out_dir);
    let mut cfg = base_cfg(nav, start, "2025-06-05T00:00:00Z", out_dir.clone());
    cfg.sample_rate = fs;
    cfg.rf_freq = gnss_core::beidou::B2I_CARRIER;
    cfg.beidou_b2i = true;
    cfg.beidou_max_satellites = 1;
    let summary = run(&cfg, |_, _| {}).unwrap();
    let meta: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&summary.sigmf_path).unwrap()).unwrap();
    assert_eq!(meta["global"]["gnss:constellation"], "BeiDou");
    assert_eq!(meta["global"]["gnss:signal"], "B2I");

    // Rejects sample rate below 4.092 Msps.
    cfg.sample_rate = 2_500_000.0;
    assert!(run(&cfg, |_, _| {}).is_err());

    // Rejects combining with another system.
    cfg.sample_rate = fs;
    cfg.beidou = true;
    assert!(run(&cfg, |_, _| {}).is_err());
    let _ = std::fs::remove_dir_all(&out_dir);
}

#[test]
fn gps_galileo_qzss_composite_on_l1() {
    let gal_rinex = SAMPLE_RINEX_GAL;
    let (gps_nav, setup) = sample_setup();
    let mut nav = RinexNav::parse_str(gal_rinex).unwrap();
    nav.ephemerides = gps_nav.ephemerides;
    let mut qz = setup.eph.clone();
    qz.prn = 2;
    qz.health = 0;
    nav.qzss.push(qz);

    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let out_dual = std::env::temp_dir().join("gnss_synth_m71_gps_gal");
    let out_tri = std::env::temp_dir().join("gnss_synth_m71_gps_gal_qz");
    let _ = std::fs::remove_dir_all(&out_dual);
    let _ = std::fs::remove_dir_all(&out_tri);

    let mut cfg_dual = base_cfg(nav.clone(), start, "2022-01-01T00:00:00Z", out_dual.clone());
    cfg_dual.sample_rate = 5_000_000.0;
    cfg_dual.galileo = true;
    cfg_dual.with_gps = true;
    cfg_dual.galileo_max_satellites = 4;
    let dual = run(&cfg_dual, |_, _| {}).unwrap();
    assert_eq!(dual.clipped_samples, 0);
    let truth_dual = std::fs::read_to_string(&dual.truth_path).unwrap();
    assert!(truth_dual.contains("GPS,L1 C/A"));
    assert!(truth_dual.contains("Galileo,E1"));
    let meta_dual: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&dual.sigmf_path).unwrap()).unwrap();
    assert_eq!(meta_dual["global"]["gnss:constellation"], "GPS+Galileo");

    let mut cfg_tri = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_tri.clone());
    cfg_tri.sample_rate = 5_000_000.0;
    cfg_tri.galileo = true;
    cfg_tri.qzss = true;
    cfg_tri.with_gps = true;
    cfg_tri.galileo_max_satellites = 4;
    let tri = run(&cfg_tri, |_, _| {}).unwrap();
    assert_eq!(tri.clipped_samples, 0);
    let truth_tri = std::fs::read_to_string(&tri.truth_path).unwrap();
    assert!(truth_tri.contains("GPS,L1 C/A"));
    assert!(truth_tri.contains("Galileo,E1"));
    assert!(truth_tri.contains("QZSS,L1 C/A"));
    let meta_tri: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&tri.sigmf_path).unwrap()).unwrap();
    assert_eq!(meta_tri["global"]["gnss:constellation"], "GPS+Galileo+QZSS");

    let _ = std::fs::remove_dir_all(&out_dual);
    let _ = std::fs::remove_dir_all(&out_tri);
}

#[test]
fn outage_window_suppresses_signal_and_resumes_phase_continuity() {
    let (nav, _) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let out_ref = std::env::temp_dir().join("gnss_synth_m81_outage_ref");
    let out_cut = std::env::temp_dir().join("gnss_synth_m81_outage_cut");
    let _ = std::fs::remove_dir_all(&out_ref);
    let _ = std::fs::remove_dir_all(&out_cut);

    let mut cfg_ref = base_cfg(nav.clone(), start, "2022-01-01T00:00:00Z", out_ref.clone());
    cfg_ref.cn0_dbhz = 55.0; // high C/N0 so outage vs active difference is unmistakable
    let ref_sum = run(&cfg_ref, |_, _| {}).unwrap();

    let mut cfg_cut = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_cut.clone());
    cfg_cut.cn0_dbhz = 55.0;
    cfg_cut.outage_windows = vec![OutageWindow {
        start_s: 0.002,
        end_s: 0.006,
    }];
    let cut_sum = run(&cfg_cut, |_, _| {}).unwrap();

    let bytes_ref = std::fs::read(&ref_sum.iq_path).unwrap();
    let bytes_cut = std::fs::read(&cut_sum.iq_path).unwrap();
    assert_eq!(bytes_ref.len(), bytes_cut.len());

    let spm_bytes = 2500 * 4;
    // Pre-outage [0..2 ms) and post-outage [6..10 ms) are bit-exact with phase/noise continuity.
    assert_eq!(&bytes_ref[..2 * spm_bytes], &bytes_cut[..2 * spm_bytes]);
    assert_eq!(&bytes_ref[6 * spm_bytes..], &bytes_cut[6 * spm_bytes..]);
    // Inside outage [2..6 ms), signal energy is zeroed while thermal noise stays active.
    assert_ne!(
        &bytes_ref[2 * spm_bytes..6 * spm_bytes],
        &bytes_cut[2 * spm_bytes..6 * spm_bytes]
    );
    let max_outage_i: i16 = bytes_cut[2 * spm_bytes..6 * spm_bytes]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| i16::from_le_bytes([c[0], c[1]]).abs())
        .max()
        .unwrap_or(0);
    assert!(
        max_outage_i > 100,
        "thermal noise must remain during outage"
    );

    let _ = std::fs::remove_dir_all(&out_ref);
    let _ = std::fs::remove_dir_all(&out_cut);
}

// ---------------------------------------------------------------- M15-2
fn iq_pairs(path: &Path) -> Vec<(f64, f64)> {
    let bytes = std::fs::read(path).unwrap();
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| {
            (
                i16::from_le_bytes([c[0], c[1]]) as f64,
                i16::from_le_bytes([c[2], c[3]]) as f64,
            )
        })
        .collect()
}

/// Coherent correlation of one millisecond against a delayed replica.
#[allow(clippy::needless_range_loop)]
fn correlate_shift(
    samples: &[(f64, f64)],
    ch: &Channel,
    step: &crate::plan::MsStep,
    code_shift_chips: f64,
    extra_phase: f64,
    spm: usize,
) -> f64 {
    let mut re = 0.0f64;
    let mut im = 0.0f64;
    for s in 0..spm {
        let frac = s as f64 / spm as f64;
        let idx = ((step.code0 - code_shift_chips + step.code_span * frac).floor() as i64)
            .rem_euclid(ch.code_len as i64) as usize;
        let ph = step.phase0 + extra_phase + s as f64 * (step.dphase / spm as f64);
        let (sp, cp) = ph.sin_cos();
        let (i, q) = samples[s];
        let derot_re = i * cp + q * sp;
        let derot_im = q * cp - i * sp;
        let replica = ch.code[idx] as f64 * step.bit_sign;
        re += derot_re * replica;
        im += derot_im * replica;
    }
    (re * re + im * im).sqrt()
}

/// Coherent amplitude of a complex tone at `offset_hz` over `n` samples.
fn tone_amplitude(
    samples: &[(f64, f64)],
    offset_hz: f64,
    start_sample: usize,
    n: usize,
    fs: f64,
) -> f64 {
    let mut re = 0.0f64;
    let mut im = 0.0f64;
    for s in 0..n {
        let t = (start_sample + s) as f64 / fs;
        let ph = std::f64::consts::TAU * offset_hz * t;
        let (sp, cp) = ph.sin_cos();
        let (i, q) = samples[start_sample + s];
        re += i * cp + q * sp;
        im += q * cp - i * sp;
    }
    (re * re + im * im).sqrt() / n as f64
}

#[test]
fn impairments_off_are_bit_identical_and_keep_manifest_keys() {
    let (nav, setup) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 2_046_000.0;
    let duration = 0.004;
    let channels = build_channels(
        vec![setup],
        &nav,
        start,
        &path,
        duration,
        fs,
        18,
        AtmoConfig::default(),
    )
    .unwrap();
    assert!(channels[0].steps.iter().all(|s| s.amp_scale == 1.0));

    let total = (duration * fs).round() as u64;
    let file_old = std::env::temp_dir().join("gnss_synth_m15_baseline_old.bin");
    let file_new = std::env::temp_dir().join("gnss_synth_m15_baseline_new.bin");
    let stats_old =
        crate::synth::generate_iq(&file_old, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
    let stats_new = crate::synth::generate_iq_with_impairments(
        &file_new,
        &channels,
        total,
        fs,
        7,
        3000.0,
        &[],
        false,
        &Impairments::default(),
        |_| {},
    )
    .unwrap();
    assert_eq!(
        std::fs::read(&file_old).unwrap(),
        std::fs::read(&file_new).unwrap()
    );
    assert_eq!(stats_old.scale.to_bits(), stats_new.scale.to_bits());
    assert_eq!(stats_old.max_abs, stats_new.max_abs);

    // A default run still writes every pre-existing manifest key.
    let out_dir = std::env::temp_dir().join("gnss_synth_m15_manifest_keys");
    let _ = std::fs::remove_dir_all(&out_dir);
    let mut cfg = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_dir.clone());
    cfg.sample_rate = fs;
    let summary = run(&cfg, |_, _| {}).unwrap();
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&summary.manifest_path).unwrap()).unwrap();
    for key in [
        "schema",
        "generator",
        "inputs",
        "timing",
        "atmosphere",
        "satellites",
        "outputs",
        "agc",
        "models",
        "impairments",
    ] {
        assert!(manifest.get(key).is_some(), "missing manifest key {key}");
    }
    assert_eq!(manifest["impairments"]["elev_cn0_model"], "off");
    assert_eq!(
        manifest["impairments"]["multipath"],
        serde_json::Value::Null
    );
    assert_eq!(
        manifest["impairments"]["jammers"].as_array().unwrap().len(),
        0
    );
    assert_eq!(
        manifest["impairments"]["horizon_profile"],
        serde_json::Value::Null
    );
    assert_eq!(manifest["spoof_ramp"], serde_json::Value::Null);
    let _ = std::fs::remove_dir_all(&out_dir);
    let _ = std::fs::remove_file(&file_old);
    let _ = std::fs::remove_file(&file_new);
}

#[test]
fn hemisphere_gain_is_applied_per_millisecond() {
    let (nav, setup) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let mut channels = build_channels(
        vec![setup],
        &nav,
        start,
        &path,
        0.002,
        2_046_000.0,
        18,
        AtmoConfig::default(),
    )
    .unwrap();
    let el = channels[0].setup.el;
    let imp = Impairments {
        elev_cn0_model: ElevCn0Model::Hemisphere,
        ..Impairments::default()
    };
    let report =
        crate::impairments::apply_channel_impairments(&mut channels, &imp, start.absolute(), &path);
    let expected = ElevCn0Model::Hemisphere.gain_linear(el);
    assert!(expected < 1.0);
    assert!(channels[0]
        .steps
        .iter()
        .all(|s| (s.amp_scale - expected as f32).abs() < 1e-7));
    assert_eq!(report.len(), 1);
    assert_eq!(report[0].masked_ms, 0);
    let mean_db = report[0].mean_gain_db.unwrap();
    assert!((mean_db - 20.0 * expected.log10()).abs() < 1e-6);
}

#[test]
fn mask_sector_zeroes_iq_and_is_recorded_in_manifest() {
    let (nav, _) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let out_dir = std::env::temp_dir().join("gnss_synth_m15_mask");
    let _ = std::fs::remove_dir_all(&out_dir);
    let mut cfg = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_dir.clone());
    cfg.impairments.mask_sectors = vec![
        MaskSector::parse("330:30:90").unwrap(),
        MaskSector::parse("30:330:90").unwrap(),
    ];
    let summary = run(&cfg, |_, _| {}).unwrap();
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&summary.manifest_path).unwrap()).unwrap();
    let imp = &manifest["impairments"];
    assert_eq!(imp["mask_sectors"].as_array().unwrap().len(), 2);
    assert_eq!(imp["mask_sectors"][0]["wrap_around"], true);
    assert_eq!(imp["mask_sectors"][1]["wrap_around"], false);
    let svs = imp["satellites"].as_array().unwrap();
    assert_eq!(svs.len(), 1);
    assert_eq!(svs[0]["total_ms"], 10);
    assert_eq!(svs[0]["masked_ms"], 10);
    assert_eq!(svs[0]["visible_fraction"], 0.0);
    assert_eq!(svs[0]["mean_gain_db"], serde_json::Value::Null);

    // Signal components are fully masked; only thermal noise remains.
    let pairs = iq_pairs(&summary.iq_path);
    let rms = (pairs.iter().map(|(i, q)| i * i + q * q).sum::<f64>() / pairs.len() as f64).sqrt();
    assert!(rms < 6000.0, "masked IQ must be noise only, rms {rms}");
    let _ = std::fs::remove_dir_all(&out_dir);
}

#[test]
fn two_ray_multipath_adds_a_delayed_correlation_peak() {
    let (nav, setup) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 2_046_000.0;
    let duration = 0.002;
    let channels = build_channels(
        vec![setup],
        &nav,
        start,
        &path,
        duration,
        fs,
        18,
        AtmoConfig::default(),
    )
    .unwrap();
    let spm = 2046usize;
    let total = (duration * fs).round() as u64;
    let file_base = std::env::temp_dir().join("gnss_synth_m15_mp_base.bin");
    let file_iso = std::env::temp_dir().join("gnss_synth_m15_mp_iso.bin");
    let file_short = std::env::temp_dir().join("gnss_synth_m15_mp_short.bin");
    let base_stats =
        crate::synth::generate_iq(&file_base, &channels, total, fs, 7, 3000.0, |_| {}).unwrap();
    let base = iq_pairs(&file_base);
    let st = &channels[0].steps[0];

    // A 1.5-chip echo is outside the C/A autocorrelation main lobe, so the
    // delayed replica can be correlated in isolation.
    let mp_iso = MultipathConfig::parse("1.5:0:0").unwrap();
    let iso_stats = crate::synth::generate_iq_with_impairments(
        &file_iso,
        &channels,
        total,
        fs,
        7,
        3000.0,
        &[],
        false,
        &Impairments {
            multipath: Some(mp_iso),
            ..Impairments::default()
        },
        |_| {},
    )
    .unwrap();
    let echoed = iq_pairs(&file_iso);
    let echo_hyp_base = correlate_shift(
        &base,
        &channels[0],
        st,
        1.5,
        std::f64::consts::FRAC_PI_2,
        spm,
    );
    let echo_hyp_mp = correlate_shift(
        &echoed,
        &channels[0],
        st,
        1.5,
        std::f64::consts::FRAC_PI_2,
        spm,
    );
    assert!(
        echo_hyp_mp > 4.0 * echo_hyp_base,
        "delayed replica missing: echo {echo_hyp_mp} vs baseline {echo_hyp_base}"
    );
    // The echo is a full-amplitude delayed copy (0 dB attenuation).
    let expected_echo = channels[0].amplitude * spm as f64 * iso_stats.scale;
    assert!(
        echo_hyp_mp > 0.4 * expected_echo,
        "echo peak {echo_hyp_mp} vs expected {expected_echo}"
    );
    assert_ne!(base, echoed);

    // A 0.5-chip echo overlaps the direct correlation triangle and
    // measurably distorts the direct peak.
    let mp_short = MultipathConfig::parse("0.5:0:0").unwrap();
    let short_stats = crate::synth::generate_iq_with_impairments(
        &file_short,
        &channels,
        total,
        fs,
        7,
        3000.0,
        &[],
        false,
        &Impairments {
            multipath: Some(mp_short),
            ..Impairments::default()
        },
        |_| {},
    )
    .unwrap();
    let short = iq_pairs(&file_short);
    let direct_base = correlate_shift(&base, &channels[0], st, 0.0, 0.0, spm);
    let direct_mp = correlate_shift(&short, &channels[0], st, 0.0, 0.0, spm);
    assert!(
        (direct_mp - direct_base).abs() > 0.03 * direct_base,
        "direct peak not distorted: {direct_mp} vs {direct_base}"
    );
    let echo_hyp_short = correlate_shift(
        &short,
        &channels[0],
        st,
        0.5,
        std::f64::consts::FRAC_PI_2,
        spm,
    );
    let echo_hyp_short_base = correlate_shift(
        &base,
        &channels[0],
        st,
        0.5,
        std::f64::consts::FRAC_PI_2,
        spm,
    );
    assert!(echo_hyp_short > 1.5 * echo_hyp_short_base);

    // Early/late discriminator: the baseline triangle is symmetric while
    // the in-phase echo pulls the late correlator up, i.e. a measurable
    // code-phase (pseudorange) bias.
    let corr = |samples: &[(f64, f64)], shift: f64| {
        correlate_shift(samples, &channels[0], st, shift, 0.0, spm)
    };
    let base_asym = ((corr(&base, -0.5) - corr(&base, 0.5)) / direct_base).abs();
    let mp_asym = ((corr(&short, -0.5) - corr(&short, 0.5)) / direct_mp).abs();
    assert!(
        mp_asym > 3.0 * base_asym + 0.05,
        "no DLL bias: baseline asymmetry {base_asym:.3}, multipath {mp_asym:.3}"
    );

    let _ = std::fs::remove_file(&file_base);
    let _ = std::fs::remove_file(&file_iso);
    let _ = std::fs::remove_file(&file_short);
    let _ = (base_stats, short_stats);
}

#[test]
fn cw_jammer_peak_jsr_window_and_agc() {
    let (nav, setup) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 1_023_000.0;
    let duration = 0.004;
    let channels = build_channels(
        vec![setup],
        &nav,
        start,
        &path,
        duration,
        fs,
        18,
        AtmoConfig::default(),
    )
    .unwrap();
    let total = (duration * fs).round() as u64;
    let spm = 1023usize;
    let offset_hz = 100_000.0;
    let jsr_db = 10.0;
    let imp = Impairments {
        jammers: vec![JammerSpec::parse(&format!("cw:{offset_hz}:{jsr_db}:0.001:0.003")).unwrap()],
        ..Impairments::default()
    };
    let file = std::env::temp_dir().join("gnss_synth_m15_cw.bin");
    let stats = crate::synth::generate_iq_with_impairments(
        &file,
        &channels,
        total,
        fs,
        7,
        3000.0,
        &[],
        false,
        &imp,
        |_| {},
    )
    .unwrap();
    assert_eq!(stats.clipped_samples, 0, "jammer must not clip int16");
    let samples = iq_pairs(&file);

    let amp_ms = |ms: usize| tone_amplitude(&samples, offset_hz, ms * spm, spm, fs);
    let outside = amp_ms(0).max(amp_ms(3));
    let inside = amp_ms(1).min(amp_ms(2));
    assert!(
        inside > 4.0 * outside,
        "window scoping failed: inside {inside} outside {outside}"
    );

    // Measured J/S in the float domain: the composite signal power times
    // the AGC scale^2 is the signal power in LSB.
    let signal_power: f64 = channels.iter().map(|c| c.amplitude * c.amplitude).sum();
    let measured_jsr = inside * inside / (signal_power * stats.scale * stats.scale);
    assert!(
        (measured_jsr / 10f64.powf(jsr_db / 10.0) - 1.0).abs() < 0.15,
        "measured J/S {measured_jsr:.3} vs expected {}",
        10f64.powf(jsr_db / 10.0)
    );
    let _ = std::fs::remove_file(&file);

    // A strong CW jammer still fits the AGC budget.
    let strong = Impairments {
        jammers: vec![JammerSpec::parse("cw:-200000:20:0:0.004").unwrap()],
        ..Impairments::default()
    };
    let file_strong = std::env::temp_dir().join("gnss_synth_m15_cw_strong.bin");
    let strong_stats = crate::synth::generate_iq_with_impairments(
        &file_strong,
        &channels,
        total,
        fs,
        7,
        3000.0,
        &[],
        false,
        &strong,
        |_| {},
    )
    .unwrap();
    assert_eq!(strong_stats.clipped_samples, 0);
    let _ = std::fs::remove_file(&file_strong);
}

#[test]
fn band_jammer_is_deterministic_and_windowed() {
    let (nav, setup) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 1_023_000.0;
    let duration = 0.004;
    let channels = build_channels(
        vec![setup],
        &nav,
        start,
        &path,
        duration,
        fs,
        18,
        AtmoConfig::default(),
    )
    .unwrap();
    let total = (duration * fs).round() as u64;
    let imp = Impairments {
        jammers: vec![JammerSpec::parse("band:50000:30:0.001:0.003").unwrap()],
        ..Impairments::default()
    };
    let file_a = std::env::temp_dir().join("gnss_synth_m15_band_a.bin");
    let file_b = std::env::temp_dir().join("gnss_synth_m15_band_b.bin");
    crate::synth::generate_iq_with_impairments(
        &file_a,
        &channels,
        total,
        fs,
        7,
        3000.0,
        &[],
        false,
        &imp,
        |_| {},
    )
    .unwrap();
    crate::synth::generate_iq_with_impairments(
        &file_b,
        &channels,
        total,
        fs,
        7,
        3000.0,
        &[],
        false,
        &imp,
        |_| {},
    )
    .unwrap();
    assert_eq!(
        std::fs::read(&file_a).unwrap(),
        std::fs::read(&file_b).unwrap()
    );
    let samples = iq_pairs(&file_a);
    let spm = 1023usize;
    let power = |ms: usize| {
        samples[ms * spm..(ms + 1) * spm]
            .iter()
            .map(|(i, q)| i * i + q * q)
            .sum::<f64>()
            / spm as f64
    };
    let outside = power(0).max(power(3));
    let inside = power(1).min(power(2));
    assert!(
        inside > 10.0 * outside,
        "band jammer window not honoured: inside {inside} outside {outside}"
    );
    let _ = std::fs::remove_file(&file_a);
    let _ = std::fs::remove_file(&file_b);
}

// ---------------------------------------------------------------- W19 advanced
/// Geodetic site where the sample satellite sits at a mid-sky elevation.
fn visible_site_for_sample() -> (f64, f64, f64) {
    let (_, setup) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let rx = gnss_core::coords::lla_to_ecef(31.2304, 121.4737, 10.0);
    let g = solve_geometry(&setup.eph, rx, start.absolute(), (31.2304, 121.4737));
    let (sat_lat, sat_lon, _) = gnss_core::coords::ecef_to_lla(g.sat_pos);
    let lon = ((sat_lon + 30.0 + 180.0).rem_euclid(360.0)) - 180.0;
    (sat_lat.clamp(-85.0, 85.0), lon, 0.0)
}

#[test]
fn selective_multipath_targets_only_selected_svs() {
    let (nav, setup) = sample_setup();
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let path = RxPath::static_lla(31.2304, 121.4737, 10.0);
    let fs = 2_046_000.0;
    let duration = 0.002;
    let mut setup2 = setup.clone();
    setup2.prn = 2;
    let mut channels = build_channels(
        vec![setup, setup2],
        &nav,
        start,
        &path,
        duration,
        fs,
        18,
        AtmoConfig::default(),
    )
    .unwrap();
    assert_eq!(channels.len(), 2);
    assert_eq!(channels[0].system, crate::plan::GnssSystem::Gps);
    assert_eq!(channels[0].setup.prn, 1);
    assert_eq!(channels[1].setup.prn, 2);

    let mp = MultipathConfig::parse("0.5:0:0")
        .unwrap()
        .with_selector(MultipathSelector::parse("G02").unwrap());
    let imp = Impairments {
        multipath: Some(mp.clone()),
        ..Impairments::default()
    };
    crate::impairments::apply_channel_impairments(&mut channels, &imp, start.absolute(), &path);
    assert!(channels[0].steps.iter().all(|s| s.mp_scale == 0.0));
    assert!(channels[1].steps.iter().all(|s| s.mp_scale == 1.0));

    let spm = 2046usize;
    let total = (duration * fs).round() as u64;
    let render = |name: &str, ch: &[Channel], imp: &Impairments| -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("gnss_synth_w19_mp_{name}.bin"));
        crate::synth::generate_iq_with_impairments(
            &p,
            ch,
            total,
            fs,
            7,
            3000.0,
            &[],
            false,
            imp,
            |_| {},
        )
        .unwrap();
        p
    };
    let off = Impairments::default();
    let non_targeted_base = render("non_base", &channels[..1], &off);
    let non_targeted_mp = render("non_mp", &channels[..1], &imp);
    assert_eq!(
        std::fs::read(&non_targeted_base).unwrap(),
        std::fs::read(&non_targeted_mp).unwrap(),
        "non-targeted SV must be distortion-free"
    );

    let targeted_base = render("tgt_base", &channels[1..], &off);
    let targeted_mp = render("tgt_mp", &channels[1..], &imp);
    let base_pairs = iq_pairs(&targeted_base);
    let mp_pairs = iq_pairs(&targeted_mp);
    assert_ne!(base_pairs, mp_pairs);
    let ch = &channels[1];
    let st = &ch.steps[0];
    let direct_base = correlate_shift(&base_pairs, ch, st, 0.0, 0.0, spm);
    let direct_mp = correlate_shift(&mp_pairs, ch, st, 0.0, 0.0, spm);
    assert!(
        (direct_mp - direct_base).abs() > 0.03 * direct_base,
        "targeted direct peak not distorted: {direct_mp} vs {direct_base}"
    );
    let early = correlate_shift(&mp_pairs, ch, st, -0.5, 0.0, spm);
    let late = correlate_shift(&mp_pairs, ch, st, 0.5, 0.0, spm);
    let asym_mp = ((early - late) / direct_mp).abs();
    let base_early = correlate_shift(&base_pairs, ch, st, -0.5, 0.0, spm);
    let base_late = correlate_shift(&base_pairs, ch, st, 0.5, 0.0, spm);
    let asym_base = ((base_early - base_late) / direct_base).abs();
    assert!(
        asym_mp > 3.0 * asym_base + 0.05,
        "no DLL bias: base {asym_base:.3}, mp {asym_mp:.3}"
    );

    // Elevation-threshold selector on a visible satellite:
    // `elev<el+1` selects it, `elev<el-1` leaves its IQ bit-identical.
    let (vlat, vlon, valt) = visible_site_for_sample();
    let vis_path = RxPath::static_lla(vlat, vlon, valt);
    let (nav_v, setup_v) = sample_setup();
    let vis_channels = build_channels(
        vec![setup_v],
        &nav_v,
        start,
        &vis_path,
        duration,
        fs,
        18,
        AtmoConfig::default(),
    )
    .unwrap();
    let (_, el) = crate::plan::satellite_az_el(&vis_channels[0], start.absolute(), &vis_path, 0.0);
    assert!(el > 5.0 && el < 85.0, "unexpected test elevation {el}");
    let mut upper = vis_channels.clone();
    let mp_high = MultipathConfig::parse("0.5:0:0")
        .unwrap()
        .with_selector(MultipathSelector::parse(&format!("elev<{}", el + 1.0)).unwrap());
    crate::impairments::apply_channel_impairments(
        &mut upper,
        &Impairments {
            multipath: Some(mp_high),
            ..Impairments::default()
        },
        start.absolute(),
        &vis_path,
    );
    assert!(
        upper[0].steps.iter().all(|s| s.mp_scale == 1.0),
        "elev < el+1 must select the SV"
    );

    let mut lower = vis_channels.clone();
    let mp_low = MultipathConfig::parse("0.5:0:0")
        .unwrap()
        .with_selector(MultipathSelector::parse(&format!("elev<{}", el - 1.0)).unwrap());
    let low_imp = Impairments {
        multipath: Some(mp_low),
        ..Impairments::default()
    };
    crate::impairments::apply_channel_impairments(
        &mut lower,
        &low_imp,
        start.absolute(),
        &vis_path,
    );
    assert!(
        lower[0].steps.iter().all(|s| s.mp_scale == 0.0),
        "elev < el-1 must not select the SV"
    );
    let low_base = render("low_base", &lower[..1], &off);
    let low_mp = render("low_mp", &lower[..1], &low_imp);
    assert_eq!(
        std::fs::read(&low_base).unwrap(),
        std::fs::read(&low_mp).unwrap(),
        "elevation-unselected SV must be distortion-free"
    );

    for p in [
        non_targeted_base,
        non_targeted_mp,
        targeted_base,
        targeted_mp,
        low_base,
        low_mp,
    ] {
        let _ = std::fs::remove_file(p);
    }
}

#[test]
fn multipath_selector_is_recorded_and_selects_channels_in_full_run() {
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let out_base = std::env::temp_dir().join("gnss_synth_w19_mpfull_base");
    let out_other = std::env::temp_dir().join("gnss_synth_w19_mpfull_other");
    let out_match = std::env::temp_dir().join("gnss_synth_w19_mpfull_match");
    let out_elev = std::env::temp_dir().join("gnss_synth_w19_mpfull_elev");
    for d in [&out_base, &out_other, &out_match, &out_elev] {
        let _ = std::fs::remove_dir_all(d);
    }

    let (nav, _) = sample_setup();
    let cfg_base = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_base.clone());
    let base = run(&cfg_base, |_, _| {}).unwrap();
    let base_iq = std::fs::read(&base.iq_path).unwrap();
    let base_truth = std::fs::read(&base.truth_path).unwrap();

    // G02 does not match the only satellite (PRN 1): rf.iq and truth.csv stay
    // byte-identical, while the selector is recorded in the manifest.
    let (nav2, _) = sample_setup();
    let mut cfg_other = base_cfg(nav2, start, "2022-01-01T00:00:00Z", out_other.clone());
    cfg_other.impairments.multipath = Some(
        MultipathConfig::parse("0.5:0:0")
            .unwrap()
            .with_selector(MultipathSelector::parse("G02").unwrap()),
    );
    let other = run(&cfg_other, |_, _| {}).unwrap();
    assert_eq!(std::fs::read(&other.iq_path).unwrap(), base_iq);
    assert_eq!(std::fs::read(&other.truth_path).unwrap(), base_truth);
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&other.manifest_path).unwrap()).unwrap();
    assert_eq!(manifest["impairments"]["multipath"]["selector"], "G02");
    assert_eq!(
        manifest["impairments"]["multipath"]["selector_kind"],
        "sv_list"
    );
    assert_eq!(
        manifest["impairments"]["multipath"]["target_svs"],
        serde_json::json!(["G02"])
    );

    // G01 matches PRN 1 and distorts the signal.
    let (nav3, _) = sample_setup();
    let mut cfg_match = base_cfg(nav3, start, "2022-01-01T00:00:00Z", out_match.clone());
    cfg_match.impairments.multipath = Some(
        MultipathConfig::parse("0.5:0:0")
            .unwrap()
            .with_selector(MultipathSelector::parse("G01").unwrap()),
    );
    let matched = run(&cfg_match, |_, _| {}).unwrap();
    assert_ne!(std::fs::read(&matched.iq_path).unwrap(), base_iq);
    let manifest_m: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&matched.manifest_path).unwrap()).unwrap();
    assert_eq!(manifest_m["impairments"]["multipath"]["selector"], "G01");

    // Elevation selector: at the default site PRN 1 is at -54.9 deg, so
    // `elev<0` selects it per millisecond and populates the SV summary.
    let (nav4, _) = sample_setup();
    let mut cfg_elev = base_cfg(nav4, start, "2022-01-01T00:00:00Z", out_elev.clone());
    cfg_elev.impairments.multipath = Some(
        MultipathConfig::parse("0.5:0:0")
            .unwrap()
            .with_selector(MultipathSelector::parse("elev<0").unwrap()),
    );
    let elev = run(&cfg_elev, |_, _| {}).unwrap();
    let manifest_e: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&elev.manifest_path).unwrap()).unwrap();
    assert_eq!(manifest_e["impairments"]["multipath"]["selector"], "elev<0");
    assert_eq!(
        manifest_e["impairments"]["multipath"]["selector_kind"],
        "elev_below"
    );
    assert_eq!(manifest_e["impairments"]["multipath"]["max_elev_deg"], 0.0);
    let svs = manifest_e["impairments"]["satellites"].as_array().unwrap();
    assert_eq!(svs.len(), 1);
    assert_eq!(svs[0]["multipath_ms"], 10);
    assert_ne!(std::fs::read(&elev.iq_path).unwrap(), base_iq);

    for d in [&out_base, &out_other, &out_match, &out_elev] {
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn horizon_profile_masks_iq_and_is_recorded_in_manifest() {
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let out_dir = std::env::temp_dir().join("gnss_synth_w19_horizon");
    let _ = std::fs::remove_dir_all(&out_dir);
    let (vlat, vlon, valt) = visible_site_for_sample();
    let (nav, _) = sample_setup();
    let mut cfg = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_dir.clone());
    cfg.rx = RxPath::static_lla(vlat, vlon, valt);
    // A 90-degree skyline hides every satellite regardless of azimuth; the
    // zero-elevation sector must not interfere (horizon is applied on top).
    cfg.impairments.horizon_profile =
        Some(HorizonProfile::parse("0:90,90:90,180:90,270:90").unwrap());
    cfg.impairments.mask_sectors = vec![MaskSector::parse("0:360:0").unwrap()];
    let summary = run(&cfg, |_, _| {}).unwrap();
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&summary.manifest_path).unwrap()).unwrap();
    let imp = &manifest["impairments"];
    assert_eq!(
        imp["horizon_profile"]["points"].as_array().unwrap().len(),
        4
    );
    assert_eq!(imp["horizon_profile"]["points"][0]["az_deg"], 0.0);
    assert_eq!(imp["horizon_profile"]["points"][0]["min_elev_deg"], 90.0);
    let svs = imp["satellites"].as_array().unwrap();
    assert_eq!(svs.len(), 1);
    assert_eq!(svs[0]["total_ms"], 10);
    assert_eq!(svs[0]["masked_ms"], 10);
    assert_eq!(svs[0]["visible_fraction"], 0.0);
    assert_eq!(svs[0]["mean_gain_db"], serde_json::Value::Null);
    let pairs = iq_pairs(&summary.iq_path);
    let rms = (pairs.iter().map(|(i, q)| i * i + q * q).sum::<f64>() / pairs.len() as f64).sqrt();
    assert!(
        rms < 6000.0,
        "horizon-masked IQ must be noise only, rms {rms}"
    );
    let _ = std::fs::remove_dir_all(&out_dir);

    // A skyline below the satellite elevation leaves it visible.
    let (nav2, _) = sample_setup();
    let mut cfg2 = base_cfg(nav2, start, "2022-01-01T00:00:00Z", out_dir.clone());
    cfg2.rx = RxPath::static_lla(vlat, vlon, valt);
    cfg2.impairments.horizon_profile = Some(HorizonProfile::parse("0:0").unwrap());
    let summary2 = run(&cfg2, |_, _| {}).unwrap();
    let manifest2: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&summary2.manifest_path).unwrap()).unwrap();
    let svs2 = manifest2["impairments"]["satellites"].as_array().unwrap();
    assert_eq!(svs2[0]["masked_ms"], 0);
    assert_eq!(svs2[0]["visible_fraction"], 1.0);
    let _ = std::fs::remove_dir_all(&out_dir);
}

#[test]
fn spoof_ramp_shifts_truth_and_iq_only_after_hold() {
    let start = from_gps_civil(2022, 1, 1, 0, 0, 18.0);
    let fs = 2_046_000.0;
    let duration = 0.2;
    let out_base = std::env::temp_dir().join("gnss_synth_w19_spoof_base");
    let out_ramp = std::env::temp_dir().join("gnss_synth_w19_spoof_ramp");
    let _ = std::fs::remove_dir_all(&out_base);
    let _ = std::fs::remove_dir_all(&out_ramp);

    let (nav, _) = sample_setup();
    let mut cfg_base = base_cfg(nav, start, "2022-01-01T00:00:00Z", out_base.clone());
    cfg_base.duration = duration;
    cfg_base.sample_rate = fs;
    let base_summary = run(&cfg_base, |_, _| {}).unwrap();
    let base_truth = std::fs::read_to_string(&base_summary.truth_path).unwrap();
    let base_iq = std::fs::read(&base_summary.iq_path).unwrap();
    let base_manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&base_summary.manifest_path).unwrap())
            .unwrap();
    assert!(base_manifest["spoof_ramp"].is_null());

    let (nav2, _) = sample_setup();
    let mut cfg_ramp = base_cfg(nav2, start, "2022-01-01T00:00:00Z", out_ramp.clone());
    cfg_ramp.duration = duration;
    cfg_ramp.sample_rate = fs;
    // Hold 0.05 s, ramp 0.10 s, 100 m east.
    cfg_ramp.spoof_ramp = Some(SpoofRamp::parse("0.05:0.1:100:0:0").unwrap());
    let ramp_summary = run(&cfg_ramp, |_, _| {}).unwrap();
    let ramp_truth = std::fs::read_to_string(&ramp_summary.truth_path).unwrap();
    let ramp_iq = std::fs::read(&ramp_summary.iq_path).unwrap();
    let ramp_manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&ramp_summary.manifest_path).unwrap())
            .unwrap();
    assert_eq!(ramp_manifest["spoof_ramp"]["hold_s"], 0.05);
    assert_eq!(ramp_manifest["spoof_ramp"]["ramp_s"], 0.1);
    assert_eq!(ramp_manifest["spoof_ramp"]["de_m"], 100.0);
    assert_eq!(ramp_manifest["spoof_ramp"]["dn_m"], 0.0);
    assert_eq!(ramp_manifest["spoof_ramp"]["du_m"], 0.0);
    assert_eq!(ramp_manifest["spoof_ramp"]["profile"], "quintic_c2");

    // truth.csv keeps its exact 24-column schema.
    let header: Vec<&str> = base_truth.lines().next().unwrap().split(',').collect();
    assert_eq!(header.len(), 24);
    let ramp_header: Vec<&str> = ramp_truth.lines().next().unwrap().split(',').collect();
    assert_eq!(ramp_header, header);
    for line in ramp_truth.lines().skip(1) {
        assert_eq!(line.split(',').count(), 24, "row shape: {line}");
    }
    let base_lines: Vec<&str> = base_truth.lines().collect();
    let ramp_lines: Vec<&str> = ramp_truth.lines().collect();
    assert_eq!(base_lines.len(), ramp_lines.len());
    let rows_per_epoch = ramp_summary
        .satellites
        .iter()
        .filter(|s| !s.is_pilot)
        .count();
    assert!(rows_per_epoch >= 1);
    assert_eq!(base_lines.len(), 1 + 3 * rows_per_epoch);
    // Epoch 0 (t=0): bit-identical to baseline (offset is exactly zero).
    for i in 0..rows_per_epoch {
        assert_eq!(
            base_lines[1 + i],
            ramp_lines[1 + i],
            "t=0 truth row changed"
        );
    }
    let fields = |line: &str| -> Vec<f64> {
        line.split(',')
            .skip(4)
            .take(6)
            .map(|v| v.parse().unwrap())
            .collect()
    };
    // epoch 1 = t=0.1 (mid-ramp, 50 m east), epoch 2 = t=0.2 (100 m east)
    for (epoch, expected_east) in [(1usize, 50.0), (2usize, 100.0)] {
        let idx = 1 + epoch * rows_per_epoch;
        let b = fields(base_lines[idx]);
        let r = fields(ramp_lines[idx]);
        // fields(0..3) = lat, lon, alt; fields(3..6) = ecef x, y, z.
        let d = [r[3] - b[3], r[4] - b[4], r[5] - b[5]];
        let enu = gnss_core::coords::ecef_to_enu(d, b[0], b[1]);
        assert!(
            (enu[0] - expected_east).abs() < 2.0,
            "epoch {epoch} east offset {enu:?}"
        );
        assert!(enu[1].abs() < 2.0, "epoch {epoch} north offset {enu:?}");
        assert!(enu[2].abs() < 2.0, "epoch {epoch} up offset {enu:?}");
    }
    // First 50 ms of IQ are bit-identical (hold); later samples differ.
    let hold_bytes = 50 * 2046 * 4;
    assert_eq!(
        base_iq[..hold_bytes],
        ramp_iq[..hold_bytes],
        "hold period IQ must be bit-identical"
    );
    assert_ne!(base_iq, ramp_iq, "spoof ramp must change post-hold IQ");
    let _ = std::fs::remove_dir_all(&out_base);
    let _ = std::fs::remove_dir_all(&out_ramp);
}
