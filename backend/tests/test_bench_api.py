"""Bench preflight API and truth sampling guards (M12-3)."""

from __future__ import annotations

import json
from pathlib import Path
from types import SimpleNamespace

import pytest
from fastapi import HTTPException

from app.api import bench
from app.services import quick

HEADER = (
    "utc,gps_week,gps_tow,elapsed_s,lat_deg,lon_deg,alt_m,ecef_x_m,ecef_y_m,"
    "ecef_z_m,ve_mps,vn_mps,vu_mps,system,signal,prn,az_deg,el_deg,range_m,"
    "range_rate_mps,doppler_hz,cn0_dbhz,iono_m,tropo_m"
)


@pytest.fixture()
def runs_root(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    layout = SimpleNamespace(runs=tmp_path / "runs")
    layout.runs.mkdir(parents=True)
    monkeypatch.setattr(bench, "store", lambda: layout)
    return layout.runs


def _shm_ok() -> dict:
    return {
        "id": "shm_free",
        "ok": True,
        "detail": "/dev/shm free 15.00 GB",
        "advice": None,
        "local_only": False,
    }


def test_preflight_reports_server_checks(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(bench, "_shm_check", _shm_ok)
    monkeypatch.setattr(
        bench.health,
        "health",
        lambda: {
            "fpga": {"ok": True, "md5": "f8a3511c7a2a5d13ed07a494b49c874e"},
            "device": {"found": True, "serial_expected": "2548123"},
        },
    )
    monkeypatch.setattr(bench.quick, "status", lambda: {"session": None})
    monkeypatch.setattr(
        bench.subprocess,
        "run",
        lambda *a, **k: SimpleNamespace(stdout="", returncode=1),
    )
    doc = bench.preflight()
    assert doc["ok"] is True
    ids = {check["id"]: check for check in doc["checks"]}
    assert ids["fpga_md5"]["ok"] is True
    assert ids["no_tx"]["ok"] is True
    assert ids["ub482_com5"]["local_only"] is True
    assert ids["ub482_com5"]["ok"] is None
    assert ids["shm_free"]["ok"] is True
    assert doc["blocking"] == []


def test_preflight_blocks_on_fpga_and_tx(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(bench, "_shm_check", _shm_ok)
    monkeypatch.setattr(
        bench.health,
        "health",
        lambda: {"fpga": {"ok": False, "md5": "deadbeef"}, "device": {"found": False}},
    )
    monkeypatch.setattr(bench.quick, "status", lambda: {"session": None})
    monkeypatch.setattr(
        bench.subprocess,
        "run",
        lambda *a, **k: SimpleNamespace(stdout="123 /app/cpp/build/gnss-tx --follow-dir x"),
    )
    doc = bench.preflight()
    assert doc["ok"] is False
    assert set(doc["blocking"]) == {"fpga_md5", "uhd_device", "no_tx"}


def test_truth_sample_evenly_sampled(runs_root: Path) -> None:
    run = runs_root / "live_20261203_000000_abcdef"
    run.mkdir()
    rows = [
        f"2026-12-03T00:00:{i % 60:02d}.000Z,2447,100000.000,{i}.0,"
        f"39.9,116.4,50.0,0,0,0,0.0,0.0,0.0,GPS,L1 C/A,12,10,45,39000000,0,0,45,0,0"
        for i in range(1000)
    ]
    (run / "truth.csv").write_text(HEADER + "\n" + "\n".join(rows) + "\n", encoding="utf-8")

    doc = bench.truth_sample("run", run.name, points=100)
    assert doc["total_rows"] == 1000
    assert doc["sampled"] == 100
    assert doc["points"][0]["lat"] == 39.9
    assert len(doc["sha256_16"]) == 16


def test_truth_sample_reads_a_job_out_directory(
    runs_root: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(bench.jobs, "job_dir", lambda jid: runs_root / jid)
    job = runs_root / "j_20261203_000000"
    (job / "out").mkdir(parents=True)
    rows = [
        f"2026-12-03T00:00:{i % 60:02d}.000Z,2447,100000.000,{i}.0,"
        f"39.9,116.4,50.0,0,0,0,0.0,0.0,0.0,GPS,L1 C/A,12,10,45,39000000,0,0,45,0,0"
        for i in range(50)
    ]
    (job / "out" / "truth.csv").write_text(
        HEADER + "\n" + "\n".join(rows) + "\n", encoding="utf-8"
    )

    doc = bench.truth_sample("job", job.name, points=20)
    assert doc["total_rows"] == 50
    assert doc["sampled"] == 20


def test_truth_sample_rejects_traversal(runs_root: Path) -> None:
    with pytest.raises(HTTPException) as exc:
        bench.truth_sample("run", "../etc", points=50)
    assert exc.value.status_code == 400
    with pytest.raises(HTTPException) as exc2:
        bench.truth_sample("bogus", "live_x", points=50)
    assert exc2.value.status_code == 400


def test_truth_sample_hides_missing_run(runs_root: Path) -> None:
    with pytest.raises(HTTPException) as exc:
        bench.truth_sample("run", "live_missing", points=50)
    assert exc.value.status_code == 404


def test_truth_sample_point_limits() -> None:
    assert bench._MAX_POINTS == 300


def test_preflight_active_session_detail(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(
        bench.quick,
        "status",
        lambda: {"session": {"id": "s_1", "state": "transmitting", "signal": "GPS L1 C/A"}},
    )
    check = bench._session_check()
    assert check["ok"] is True
    assert "s_1" in check["detail"]


def test_quick_status_gain_field_is_exposed() -> None:
    # /quick/gain updates session["gain"]; _public must carry it through.
    session = {"id": "s_1", "state": "transmitting", "gain": 71.5, "job_id": None}
    public = quick._public(session)
    assert public["gain"] == 71.5
