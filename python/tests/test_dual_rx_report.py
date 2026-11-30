from __future__ import annotations

import json
from pathlib import Path

import dual_rx_report


def test_compare_reports_merges_phone_and_ub482(tmp_path: Path) -> None:
    phone_json = {
        "passed": True,
        "ttff_s": 42.5,
        "fix": {"max": "3D", "used_max": 12, "visible_max": 16, "cn0_max": 44.2},
        "systems": {"GPS": {"used": 7, "visible": 9}, "GAL": {"used": 5, "visible": 7}},
        "truth": {"matched": 20, "last_horizontal_m": 2.1, "last_3d_m": 3.4},
    }
    ub482_json = {
        "passed": True,
        "elapsed_s": 18.0,
        "nmea": {
            "fix_type": "3D",
            "used": 14,
            "visible": 18,
            "cn0_max": 48.5,
            "cn0_avg": 45.1,
            "gsv": {"GPS": [1, 2, 3], "GAL": [11, 12]},
        },
        "error": {"east_m": 0.6, "north_m": 0.8, "up_m": 1.2, "error_3d_m": 1.56},
    }
    phone_path = tmp_path / "phone.json"
    ub_path = tmp_path / "ub482.json"
    out_json = tmp_path / "summary.json"
    out_md = tmp_path / "summary.md"
    phone_path.write_text(json.dumps(phone_json), encoding="utf-8")
    ub_path.write_text(json.dumps(ub482_json), encoding="utf-8")

    rc = dual_rx_report.main(
        [
            "--phone",
            str(phone_path),
            "--ub482",
            str(ub_path),
            "--out-json",
            str(out_json),
            "--out-md",
            str(out_md),
        ]
    )
    assert rc == 0
    saved = json.loads(out_json.read_text(encoding="utf-8"))
    assert saved["passed"] is True
    assert saved["delta"]["error_3d_diff_m"] == 1.84
    assert saved["delta"]["cn0_max_diff_dbhz"] == -4.3
    md = out_md.read_text(encoding="utf-8")
    assert "Xiaomi Mi 10 (GNSScope)" in md
    assert "Unicore UB482" in md
    assert "PASS" in md


def test_compare_reports_computes_enu_when_truth_lla_supplied(tmp_path: Path) -> None:
    phone_json = {
        "passed": True,
        "fix": {"used_max": 8, "visible_max": 10, "cn0_max": 41.0},
        "last_fix": {"lat": 31.2304, "lon": 121.4737, "alt_m": 10.0},
        "systems": {"GPS": {"used": 8, "visible": 10}},
    }
    ub482_json = {
        "passed": False,
        "elapsed_s": 30.0,
        "nmea": {"lat": 31.2305, "lon": 121.4737, "alt": 10.0, "used": 4, "visible": 6},
    }
    report = dual_rx_report.compare_reports(
        phone_json, ub482_json, truth_lla=(31.2304, 121.4737, 10.0)
    )
    assert report["passed"] is False
    assert report["phone"]["error_3d_m"] == 0.0
    assert report["ub482"]["error_3d_m"] > 10.0


def test_phone_sidecar_snapshot_is_accepted() -> None:
    sidecar = {
        "connected": True,
        "status": "ok",
        "rf_effective": True,
        "used_max": 0,
        "visible_max": 16,
        "cn0_max_dbhz": 45.6,
        "systems": {"GPS": {"visible": 12, "used": 0}, "GAL": {"visible": 4, "used": 0}},
    }
    row = dual_rx_report.summarize_phone(sidecar)
    assert row["passed"] is True
    assert row["used_svs"] == 0
    assert row["visible_svs"] == 16
    assert row["cn0_max_dbhz"] == 45.6
    assert row["systems"]["GAL"]["visible"] == 4


def test_ub482_dynamic_truth_is_preferred(tmp_path: Path) -> None:
    ub482_json = {
        "passed": True,
        "elapsed_s": 450.0,
        "nmea": {"used": 9, "visible": 11, "cn0_max": 43.0},
        "error": {"east_m": 0.5, "north_m": 0.5, "error_3d_m": 0.71},
        "truth": {
            "matched": 380,
            "displacement_m": 1243.0,
            "p50_horizontal_m": 2.5,
            "p95_horizontal_m": 3.4,
            "p95_3d_m": 14.98,
            "speed_rmse_mps": 0.89,
            "outage_gap_epochs": 0,
            "reacq_s": None,
            "passed": True,
        },
    }
    path = tmp_path / "ub482.json"
    out_md = tmp_path / "summary.md"
    path.write_text(json.dumps(ub482_json), encoding="utf-8")

    rc = dual_rx_report.main(["--ub482", str(path), "--out-md", str(out_md)])
    assert rc == 0
    summary = dual_rx_report.compare_reports(None, ub482_json)
    row = summary["ub482"]
    assert row["horizontal_error_m"] == 3.4
    assert row["error_3d_m"] == 14.98
    assert row["dynamic"]["matched_epochs"] == 380
    assert row["dynamic"]["speed_rmse_mps"] == 0.89
    md = out_md.read_text(encoding="utf-8")
    assert "Dynamic Route" in md
    assert "| Unicore UB482 | 380 |" in md

