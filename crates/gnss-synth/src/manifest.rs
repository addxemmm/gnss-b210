//! SigMF metadata and `manifest.json` side-product helpers.

use std::path::Path;

use anyhow::Result;
use gnss_core::atmo::{AtmoConfig, IonoModel, TropoModel};
use serde_json::json;

use crate::config::{SatelliteSummary, SimConfig};
use crate::impairments::SvImpairment;
use crate::output;
use crate::synth::SynthStats;

/// `(constellation, signal)` labels written to SIGMF/metadata.
///
/// Wideband must be decided before the single-system branches: `cfg.beidou`
/// is also true for the composite and would otherwise mislabel it as B1I.
pub(crate) fn metadata_labels(cfg: &SimConfig, has_gps: bool) -> (&'static str, &'static str) {
    if cfg.wideband_b1i_l1 {
        ("BDS+GPS+Galileo", "B1I+L1 C/A+E1")
    } else if cfg.beidou_b2b {
        ("BeiDou", "B2b")
    } else if cfg.beidou_b2i {
        ("BeiDou", "B2I")
    } else if cfg.beidou_b2a {
        ("BeiDou", "B2a")
    } else if cfg.beidou_b1c {
        ("BeiDou", "B1C")
    } else if cfg.beidou_b3i {
        ("BeiDou", "B3I")
    } else if cfg.beidou {
        ("BeiDou", "B1I")
    } else if cfg.gps_l5 {
        ("GPS", "L5")
    } else if cfg.gps_l2c {
        ("GPS", "L2C")
    } else if cfg.gps_l1c {
        ("GPS", "L1C")
    } else if cfg.glonass_g2 {
        ("GLONASS", "G2 C/A")
    } else if cfg.glonass {
        ("GLONASS", "G1 C/A")
    } else if cfg.galileo && cfg.qzss && has_gps {
        ("GPS+Galileo+QZSS", "L1 C/A+E1")
    } else if cfg.galileo && cfg.qzss {
        ("Galileo+QZSS", "E1+L1 C/A")
    } else if cfg.galileo && has_gps {
        ("GPS+Galileo", "L1 C/A+E1")
    } else if cfg.qzss && cfg.with_gps {
        ("GPS+QZSS", "L1 C/A")
    } else if cfg.qzss {
        ("QZSS", "L1 C/A")
    } else if cfg.galileo_e5a {
        ("Galileo", "E5a")
    } else if cfg.galileo_e5b {
        ("Galileo", "E5b")
    } else if cfg.galileo {
        ("Galileo", "E1")
    } else {
        ("GPS", "L1 C/A")
    }
}

/// Ionospheric coefficients advertised in the manifest: the active broadcast
/// set, or zeros when the model is disabled.
fn params_for_manifest(cfg: &SimConfig) -> gnss_core::rinex::IonoParams {
    if cfg.iono_model == IonoModel::Klobuchar {
        AtmoConfig {
            iono: cfg.iono_model,
            tropo: cfg.tropo_model,
            iono_params: cfg.nav.iono,
        }
        .effective_iono_params()
    } else {
        gnss_core::rinex::IonoParams::default()
    }
}

/// Write the SigMF metadata document for a completed capture.
pub(crate) fn write_sigmf(
    path: &Path,
    cfg: &SimConfig,
    utc_start: &str,
    constellation: &str,
    signal: &str,
) -> Result<()> {
    let sigmf = output::sigmf_value(&output::SigMfParams {
        sample_rate: cfg.sample_rate,
        rf_freq: cfg.rf_freq,
        week: cfg.start.week,
        tow_at_sample0: cfg.start.tow,
        leap_seconds: cfg.leap_seconds,
        utc_start,
        duration_s: cfg.duration,
        datatype: "ci16_le",
        data_file: "rf.iq",
        constellation,
        signal,
    });
    output::write_json(path, &sigmf)
}

/// Inputs needed to build and write `manifest.json`.
pub(crate) struct ManifestInputs<'a> {
    pub cfg: &'a SimConfig,
    pub iq_path: &'a Path,
    pub truth_path: &'a Path,
    pub sigmf_path: &'a Path,
    pub truth_rows: usize,
    pub total_samples: u64,
    pub samples_per_ms: u64,
    pub n_ms: u64,
    pub satellites: &'a [SatelliteSummary],
    pub sv_impairments: &'a [SvImpairment],
    pub stats: &'a SynthStats,
    pub generated_unix: i64,
}

/// Build and write the `gnss-sim/manifest/v1` document.
pub(crate) fn write_manifest(path: &Path, inputs: &ManifestInputs<'_>) -> Result<()> {
    let cfg = inputs.cfg;
    let stats = inputs.stats;
    let sat_summaries = inputs.satellites;
    let sv_impairments = inputs.sv_impairments;
    let (lat, lon, alt) = cfg.rx.start_lla();
    let manifest_iono = params_for_manifest(cfg);
    let impairment_json = json!({
        "elev_cn0_model": cfg.impairments.elev_cn0_model.as_str(),
        "mask_sectors": cfg.impairments.mask_sectors.iter().map(|s| json!({
            "az1_deg": s.az1_deg,
            "az2_deg": s.az2_deg,
            "min_elev_deg": s.min_elev_deg,
            "wrap_around": s.az1_deg > s.az2_deg
        })).collect::<Vec<_>>(),
        "horizon_profile": cfg.impairments.horizon_profile.as_ref().map(|p| json!({
            "source": p.source(),
            "points": p.points().iter().map(|&(az_deg, min_elev_deg)| json!({
                "az_deg": az_deg,
                "min_elev_deg": min_elev_deg
            })).collect::<Vec<_>>()
        })),
        "multipath": cfg.impairments.multipath.as_ref().map(|m| json!({
            "delay_chips": m.delay_chips,
            "atten_db": m.atten_db,
            "dopp_hz": m.dopp_hz,
            "echo_gain_linear": m.gain_linear(),
            "selector": m.selector.spec_string(),
            "selector_kind": m.selector.kind(),
            "target_svs": m.selector.sv_labels(),
            "max_elev_deg": m.selector.max_elev_deg()
        })),
        "jammers": cfg.impairments.jammers.iter().map(|j| json!({
            "kind": j.kind.as_str(),
            "offset_hz": j.offset_hz,
            "jsr_db": j.jsr_db,
            "start_s": j.start_s,
            "end_s": j.end_s
        })).collect::<Vec<_>>(),
        "satellites": sv_impairments.iter().map(|s| json!({
            "system": s.system,
            "signal": s.signal,
            "prn": s.prn,
            "total_ms": s.total_ms,
            "masked_ms": s.masked_ms,
            "multipath_ms": s.multipath_ms,
            "visible_fraction": if s.total_ms > 0 {
                (s.total_ms - s.masked_ms) as f64 / s.total_ms as f64
            } else { 0.0 },
            "min_elev_deg": s.min_elev_deg,
            "max_elev_deg": s.max_elev_deg,
            "mean_gain_db": s.mean_gain_db
        })).collect::<Vec<_>>()
    });
    let manifest = json!({
        "schema": "gnss-sim/manifest/v1",
        "generator": {
            "name": "gnss-sim",
            "version": env!("CARGO_PKG_VERSION"),
            "clean_room": true
        },
        "generated_utc": output::unix_to_utc(inputs.generated_unix),
        "inputs": {
            "rinex": cfg.rinex_path,
            "start_utc": cfg.start_utc,
            "start_gps": {"week": cfg.start.week, "tow": cfg.start.tow},
            "duration_s": cfg.duration,
            "sample_rate": cfg.sample_rate,
            "rf_frequency": cfg.rf_freq,
            "receiver": {
                "mode": cfg.rx.description(),
                "start_lat": lat,
                "start_lon": lon,
                "start_alt": alt,
                "trajectory_end_s": cfg.rx.last_time()
            },
            "cn0_dbhz": cfg.cn0_dbhz,
            "elevation_mask_deg": cfg.elevation_mask_deg,
            "max_satellites": cfg.max_satellites,
            "galileo": cfg.galileo,
            "galileo_e5a": cfg.galileo_e5a,
            "galileo_e5b": cfg.galileo_e5b,
            "gps_l5": cfg.gps_l5,
            "gps_l2c": cfg.gps_l2c,
            "gps_l1c": cfg.gps_l1c,
            "glonass": cfg.glonass,
            "glonass_g2": cfg.glonass_g2,
            "qzss": cfg.qzss,
            "with_gps": cfg.with_gps,
            "galileo_max_satellites": cfg.galileo_max_satellites,
            "beidou": cfg.beidou,
            "beidou_b3i": cfg.beidou_b3i,
            "beidou_b2i": cfg.beidou_b2i,
            "beidou_b2a": cfg.beidou_b2a,
            "beidou_b1c": cfg.beidou_b1c,
            "beidou_b2b": cfg.beidou_b2b,
            "beidou_max_satellites": cfg.beidou_max_satellites,
            "no_gps": cfg.no_gps,
            "gal_simple_clock": cfg.gal_simple_clock,
            "noise_seed": cfg.seed,
            "agc_target_rms_lsb": cfg.agc_target_rms,
            "digital_atten_db": cfg.digital_atten_db,
            "outage_windows": cfg.outage_windows.iter().map(|w| json!({
                "start_s": w.start_s,
                "end_s": w.end_s,
            })).collect::<Vec<_>>()
        },
        "timing": {
            "leap_seconds": cfg.leap_seconds,
            "samples": inputs.total_samples,
            "samples_per_ms": inputs.samples_per_ms,
            "milliseconds": inputs.n_ms,
            "truth_interval_s": 0.1
        },
        "atmosphere": {
            "iono": cfg.iono_model.as_str(),
            "tropo": cfg.tropo_model.as_str(),
            "iono_alpha": manifest_iono.alpha,
            "iono_beta": manifest_iono.beta
        },
        "satellites": sat_summaries.iter().map(|s| json!({
            "system": s.system,
            "signal": s.signal,
            "prn": s.prn,
            "az_deg": s.az,
            "el_deg": s.el,
            "range_m": s.range,
            "range_rate_mps": s.range_rate,
            "doppler_hz": s.doppler,
            "cn0_dbhz": s.cn0,
            "toe_gps": {"week": s.toe.week, "tow": s.toe.tow},
            "iode": s.iode,
            "is_pilot": s.is_pilot,
            "freq_channel": s.freq_channel
        })).collect::<Vec<_>>(),
        "outputs": {
            "rf_iq": {
                "file": "rf.iq",
                "datatype": "ci16_le",
                "bytes": output::file_size(inputs.iq_path),
                "samples": stats.samples
            },
            "truth_csv": {
                "file": "truth.csv",
                "rows": inputs.truth_rows,
                "bytes": output::file_size(inputs.truth_path)
            },
            "sigmf_meta": {
                "file": "rf.sigmf-meta",
                "bytes": output::file_size(inputs.sigmf_path)
            }
        },
        "agc": {
            "scale": stats.scale,
            "noise_rms_lsb": stats.noise_rms_lsb,
            "signal_rms_lsb": stats.signal_rms_lsb,
            "max_abs": stats.max_abs,
            "clipped_samples": stats.clipped_samples,
            "clipped_fraction": if stats.samples > 0 {
                stats.clipped_samples as f64 / stats.samples as f64
            } else { 0.0 }
        },
        "spoof_ramp": cfg.spoof_ramp.map(|r| json!({
            "hold_s": r.hold_s,
            "ramp_s": r.ramp_s,
            "de_m": r.de_m,
            "dn_m": r.dn_m,
            "du_m": r.du_m,
            "profile": "quintic_c2",
            "formula": "s(u) = 6u^5 - 15u^4 + 10u^3, u = (t - hold_s)/ramp_s"
        })),
        "impairments": impairment_json,
        "models": {
            "ephemeris": "broadcast (IS-GPS-200 Table 20-IV; GLONASS PZ-90 state vector with RK4)",
            "satellite_clock": "af0/af1/af2 + relativistic + TGD (GPS); -tau_n + gamma*dt (GLONASS)",
            "sagnac": true,
            "ionosphere": match cfg.iono_model {
                IonoModel::Off => "none (0 m)",
                IonoModel::Klobuchar => "Klobuchar (IS-GPS-200, broadcast alpha/beta scaled by carrier)",
            },
            "troposphere": match cfg.tropo_model {
                TropoModel::Off => "none (0 m)",
                TropoModel::Saastamoinen => "Saastamoinen (standard atmosphere, 70% RH)",
            },
            "multipath": match &cfg.impairments.multipath {
                Some(mp) => format!(
                    "two-ray specular (delay {:.3} chips, {:.1} dB attenuation, {:.2} Hz echo Doppler, selector {})",
                    mp.delay_chips, mp.atten_db, mp.dopp_hz, mp.selector.spec_string()
                ),
                None => "none".to_string(),
            },
            "horizon_profile": match &cfg.impairments.horizon_profile {
                Some(profile) => format!(
                    "piecewise-linear 360-deg skyline ({} vertices, wraps north)",
                    profile.points().len()
                ),
                None => "none".to_string(),
            },
            "data_message": "GPS LNAV subframes 1-3; GPS CNAV MT10/11/30/33 (L5, L2C); GPS CNAV-2 subframes 2-3 (L1C); Galileo I/NAV words 1-6 (E1/E5b); Galileo F/NAV pages 1-6 (E5a); BeiDou D1 subframes 1-3 (B1I/B2I/B3I); BeiDou B-CNAV1 subframes 2-3 with BCH/LDPC/CRC (B1C); BeiDou B-CNAV2 MT10/11/30-34/40 (B2a); BeiDou B-CNAV3 MT10/30/40 (B2b); GLONASS GNAV strings 1-5 (G1/G2, almanac 6-15 zero-filled)"
        }
    });
    output::write_json(path, &manifest)
}
