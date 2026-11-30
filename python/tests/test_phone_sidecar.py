from __future__ import annotations

import json
from pathlib import Path

import phone_sidecar
import pytest


def _write_session(path: Path, tag: str, states: list[dict]) -> None:
    records = [{"type": "session_start", "tag": tag, "utc": "2026-11-30 05:00:00 UTC"}]
    records.extend(states)
    path.write_text("\n".join(json.dumps(item) for item in records) + "\n", encoding="utf-8")


def _state(cn0: float, eph: bool = True) -> dict:
    return {
        "type": "state",
        "utc": "2026-11-30 05:00:01 UTC",
        "fix": 3,
        "used": 2,
        "visible": 3,
        "systems": {"GPS": {"visible": 2, "used": 2}, "GAL": {"visible": 1, "used": 0}},
        "satellites": [
            {"sys": "GPS", "prn": 12, "cn0": cn0, "eph": eph},
            {"sys": "GAL", "prn": 5, "cn0": cn0 - 6.0, "eph": False},
            {"sys": "GAL", "prn": 6, "cn0": 0.0, "eph": False},
        ],
    }


def test_summarize_session_reports_systems_and_rf(tmp_path: Path) -> None:
    log = tmp_path / "sidecar.ndjson"
    _write_session(log, "sidecar", [_state(40.0), _state(46.0)])
    summary = phone_sidecar.summarize_session(log, min_cn0=38.0)
    assert summary["states"] == 2
    assert summary["fix_max"] == 3
    assert summary["used_max"] == 2
    assert summary["systems"]["GPS"]["visible"] == 2
    assert summary["systems"]["GAL"]["visible"] == 1
    assert summary["eph_systems"] == ["GPS"]
    assert summary["cn0_median_dbhz"] == pytest.approx(40.0)
    assert summary["cn0_max_dbhz"] == pytest.approx(46.0)
    assert summary["rf_effective"] is True

    low = phone_sidecar.summarize_session(log, min_cn0=50.0)
    assert low["rf_effective"] is False


def test_find_session_prefers_tag(tmp_path: Path) -> None:
    old = tmp_path / "a.ndjson"
    new = tmp_path / "b.ndjson"
    _write_session(old, "other", [_state(20.0)])
    _write_session(new, "wanted", [_state(44.0)])
    assert phone_sidecar.find_session(tmp_path, "wanted") == new
    assert phone_sidecar.find_session(tmp_path) in (old, new)


def test_no_device_is_not_an_error(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(phone_sidecar, "detect_serial", lambda explicit=None: None)
    report = tmp_path / "sidecar.json"
    rc = phone_sidecar.main(["--json-out", str(report)])
    assert rc == 0
    payload = json.loads(report.read_text(encoding="utf-8"))
    assert payload["connected"] is False
    assert payload["status"] == "no_device"


def test_snapshot_reports_start_failure(tmp_path: Path, monkeypatch) -> None:
    class Failed:
        returncode = 1
        stdout = ""
        stderr = "no activity"

    monkeypatch.setattr(phone_sidecar, "run_adb", lambda *a, **k: Failed())
    payload = phone_sidecar.snapshot("e03e3272", 0.0, "tag", tmp_path / "pull")
    assert payload["connected"] is True
    assert payload["status"] == "start_failed"
    assert "no activity" in payload["error"]


def test_offline_log_summary_writes_json(tmp_path: Path) -> None:
    _write_session(tmp_path / "offline.ndjson", "offline", [_state(42.0)])
    report = tmp_path / "summary.json"
    rc = phone_sidecar.main(["--log", str(tmp_path), "--json-out", str(report)])
    assert rc == 0
    payload = json.loads(report.read_text(encoding="utf-8"))
    assert payload["connected"] is True
    assert payload["rf_effective"] is True
