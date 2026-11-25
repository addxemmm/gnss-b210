//! Output writers: truth CSV, SigMF metadata and manifest JSON.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{json, Value};

use crate::plan::TruthRow;

/// Write the long-format truth CSV (one row per receiver epoch and satellite).
pub fn write_truth_csv(path: &Path, rows: &[TruthRow]) -> Result<()> {
    let file = File::create(path)
        .with_context(|| format!("cannot create truth file {}", path.display()))?;
    let mut w = BufWriter::new(file);
    writeln!(
        w,
        "utc,gps_week,gps_tow,elapsed_s,lat_deg,lon_deg,alt_m,ecef_x_m,ecef_y_m,ecef_z_m,\
ve_mps,vn_mps,vu_mps,system,signal,prn,az_deg,el_deg,range_m,range_rate_mps,doppler_hz,cn0_dbhz,iono_m,tropo_m"
    )?;
    for r in rows {
        writeln!(
            w,
            "{},{},{:.6},{:.3},{:.9},{:.9},{:.3},{:.3},{:.3},{:.3},{:.4},{:.4},{:.4},{},{},{},\
{:.3},{:.3},{:.3},{:.4},{:.2},{:.2},{:.1},{:.1}",
            r.utc,
            r.week,
            r.tow,
            r.elapsed_s,
            r.lat,
            r.lon,
            r.alt,
            r.ecef[0],
            r.ecef[1],
            r.ecef[2],
            r.vel_enu[0],
            r.vel_enu[1],
            r.vel_enu[2],
            r.system,
            r.signal,
            r.prn,
            r.az_deg,
            r.el_deg,
            r.range_m,
            r.range_rate_mps,
            r.doppler_hz,
            r.cn0_dbhz,
            r.iono_m,
            r.tropo_m
        )?;
    }
    w.flush()?;
    Ok(())
}

/// Parameters for the SigMF metadata document.
pub struct SigMfParams<'a> {
    pub sample_rate: f64,
    pub rf_freq: f64,
    pub week: i32,
    pub tow_at_sample0: f64,
    pub leap_seconds: i32,
    pub utc_start: &'a str,
    pub duration_s: f64,
    pub datatype: &'a str,
    pub data_file: &'a str,
    pub constellation: &'a str,
    pub signal: &'a str,
}

/// Build the SigMF metadata object for the generated capture.
pub fn sigmf_value(p: &SigMfParams<'_>) -> Value {
    let SigMfParams {
        sample_rate,
        rf_freq,
        week,
        tow_at_sample0,
        leap_seconds,
        utc_start,
        duration_s,
        datatype,
        data_file,
        constellation,
        signal,
    } = *p;
    json!({
        "global": {
            "core:datatype": datatype,
            "core:sample_rate": sample_rate,
            "core:version": "1.0.0",
            "core:frequency": rf_freq,
            "core:description": format!(
                "{constellation} {signal} baseband simulation, {duration_s:.3} s, {:.3} Msps",
                sample_rate / 1e6
            ),
            "core:hw": "gnss-sim (offline synthesis)",
            "core:author": "gnss-sim",
            "gnss:constellation": constellation,
            "gnss:signal": signal,
            "gnss:week": week,
            "gnss:tow_at_sample0": tow_at_sample0,
            "gnss:leap_seconds": leap_seconds,
            "gnss:data_file": data_file
        },
        "captures": [{
            "core:sample_start": 0,
            "core:datetime": utc_start,
            "gnss:week": week,
            "gnss:tow_at_sample0": tow_at_sample0
        }],
        "annotations": []
    })
}

/// Write a JSON value with a trailing newline.
pub fn write_json(path: &Path, value: &Value) -> Result<()> {
    let file = File::create(path).with_context(|| format!("cannot create {}", path.display()))?;
    let mut w = BufWriter::new(file);
    serde_json::to_writer_pretty(&mut w, value)
        .with_context(|| format!("cannot serialise {}", path.display()))?;
    writeln!(w)?;
    w.flush()?;
    Ok(())
}

pub fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// Format a Unix timestamp as UTC without pulling in a date-time crate.
pub fn unix_to_utc(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let sod = seconds.rem_euclid(86_400);
    let (y, m, d) = gnss_core::time::civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60
    )
}
