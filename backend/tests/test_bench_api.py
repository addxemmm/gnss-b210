"""Bench preflight API and truth sampling guards (M12-3)."""

from __future__ import annotations

import json
import os
from pathlib import Path
from types import SimpleNamespace

import pytest
from fastapi import FastAPI, HTTPException
from fastapi.testclient import TestClient

from app.api import bench
from app.services import health, quick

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
            "checks": {"usb3": True},
            "usb": "5000M",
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
        lambda: {
            "fpga": {"ok": False, "md5": "deadbeef"},
            "device": {"found": False},
            "checks": {"usb3": False},
            "usb": "480M",
        },
    )
    monkeypatch.setattr(bench.quick, "status", lambda: {"session": None})
    monkeypatch.setattr(
        bench.subprocess,
        "run",
        lambda *a, **k: SimpleNamespace(stdout="123 /app/cpp/build/gnss-tx --follow-dir x"),
    )
    doc = bench.preflight()
    assert doc["ok"] is False
    assert set(doc["blocking"]) == {"fpga_md5", "uhd_device", "usb3_5000m", "no_tx"}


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


SAMPLE_MANIFEST = {
    "schema": "gnss-sim/manifest/v1",
    "generated_utc": "2026-12-04T12:00:00Z",
    "inputs": {"rf_frequency": 1_575_420_000, "sample_rate": 20_460_000},
    "atmosphere": {
        "iono": "klobuchar",
        "tropo": "saastamoinen",
        "iono_alpha": [1e-8, 0.0, -1e-7, 0.0],
        "iono_beta": [1e5, 0.0, -1e5, 0.0],
    },
    "satellites": [
        {
            "system": "GPS",
            "signal": "L1 C/A",
            "prn": 12,
            "az_deg": 45.0,
            "el_deg": 30.0,
            "cn0_dbhz": 45.5,
            "doppler_hz": -1200.0,
            "is_pilot": False,
        }
    ],
}


def _write_manifest(run_dir: Path, doc: dict, *, out: bool = False) -> Path:
    target = run_dir / "out" if out else run_dir
    target.mkdir(parents=True, exist_ok=True)
    path = target / "manifest.json"
    path.write_text(json.dumps(doc), encoding="utf-8")
    return path


def test_usb3_check_accepts_5000m() -> None:
    check = bench._usb3_check({"checks": {"usb3": True}, "usb": "5000M"})
    assert check == {
        "id": "usb3_5000m",
        "ok": True,
        "detail": "USB 3.0 5000M",
        "advice": None,
        "local_only": False,
    }


def test_usb3_check_blocks_on_480m() -> None:
    check = bench._usb3_check({"checks": {"usb3": False}, "usb": "480M"})
    assert check["ok"] is False
    assert check["id"] == "usb3_5000m"
    assert "480M" in check["detail"]
    assert "SuperSpeed" in check["advice"]


def test_usb3_check_falls_back_to_raw_usb_string() -> None:
    # A partial health payload without checks must still use the raw link speed.
    assert bench._usb3_check({"usb": "5000M"})["ok"] is True
    assert bench._usb3_check({"usb": " 5000 "})["ok"] is True
    assert bench._usb3_check({"usb": "unknown"})["ok"] is False


def _write_sysfs_device(
    root: Path,
    name: str,
    *,
    vendor: str,
    product: str = "0000",
    speed: str,
    version: str | None = None,
    bcd_usb: str | None = None,
    device_class: str | None = None,
) -> Path:
    dev = root / name
    dev.mkdir(parents=True, exist_ok=True)
    (dev / "idVendor").write_text(f"{vendor}\n", encoding="utf-8")
    (dev / "idProduct").write_text(f"{product}\n", encoding="utf-8")
    (dev / "speed").write_text(f"{speed}\n", encoding="utf-8")
    if version is not None:
        (dev / "version").write_text(f"{version}\n", encoding="utf-8")
    if bcd_usb is not None:
        (dev / "bcdUSB").write_text(f"{bcd_usb}\n", encoding="utf-8")
    if device_class is not None:
        (dev / "bDeviceClass").write_text(f"{device_class}\n", encoding="utf-8")
    return dev


def test_sysfs_usb_speed_reads_b210_without_kernel_driver(tmp_path: Path) -> None:
    root = tmp_path / "usb"
    dev = _write_sysfs_device(
        root,
        "2-2",
        vendor="2500",
        product="0020",
        speed="5000",
        version=" 3.00",
        device_class="00",
    )
    # Driver-less interfaces show up as child directories with no driver link.
    (root / "2-2:1.0").mkdir()
    (root / "2-2:1.1").mkdir()
    _write_sysfs_device(
        root,
        "usb2",
        vendor="1d6b",
        product="0003",
        speed="20000",
        version=" 3.20",
        device_class="09",
    )

    assert health.sysfs_usb_speed(root) == "5000M"
    assert health.sysfs_usb_speed(root, require_b210=False) == "5000M"

    # The same sysfs layout dropping to USB 2.0 must report 480M.
    (dev / "speed").write_text("480\n", encoding="utf-8")
    assert health.sysfs_usb_speed(root) == "480M"


def test_sysfs_usb_speed_generic_bcdusb_fallback(tmp_path: Path) -> None:
    root = tmp_path / "usb"
    _write_sysfs_device(
        root,
        "1-2",
        vendor="1234",
        product="5678",
        speed="5000",
        bcd_usb=" 3.20",
        device_class="00",
    )
    _write_sysfs_device(
        root,
        "usb2",
        vendor="1d6b",
        product="0003",
        speed="20000",
        version=" 3.20",
        device_class="09",
    )
    assert health.sysfs_usb_speed(root) is None
    assert health.sysfs_usb_speed(root, require_b210=False) == "5000M"


def test_lsusb_tree_parses_driverless_and_bound_b210(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(health, "USB_SYSFS", tmp_path / "missing-sysfs")
    lsusb_bus = "Bus 002 Device 002: ID 2500:0020 Ettus Research LLC USRP B210\n"
    tree_driverless = (
        "/:  Bus 002.Port 001: Dev 001, Class=root_hub, Driver=xhci_hcd/10p, 20000M/x2\n"
        "    |__ Port 002: Dev 002, If 0, Class=Vendor Specific Class, "
        "Driver=[none], 5000M\n"
        "    |__ Port 002: Dev 002, If 1, Class=Vendor Specific Class, "
        "Driver=[none], 5000M\n"
    )
    tree_bound = tree_driverless.replace("Driver=[none]", "Driver=usbfs")
    calls: list[list[str]] = []

    def fake_run(cmd: list[str], timeout: int = 20) -> tuple[int, str, str]:
        calls.append(cmd)
        if cmd == ["lsusb"]:
            return 0, lsusb_bus, ""
        if cmd == ["lsusb", "-t"]:
            return 0, tree_bound, ""
        return 1, "", "unexpected"

    monkeypatch.setattr(health, "_run", fake_run)
    assert health.usb_speed() == "5000M"

    monkeypatch.setattr(health, "_run", lambda cmd, timeout=20: (0, tree_driverless, ""))
    assert health.usb_speed() == "5000M"
    assert calls[0] == ["lsusb"]


def test_lsusb_tree_uses_b210_address_over_other_usb3_devices(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(health, "USB_SYSFS", tmp_path / "missing-sysfs")
    lsusb_bus = (
        "Bus 001 Device 002: ID 0bda:887b Realtek Semiconductor Corp. Bluetooth Radio\n"
        "Bus 002 Device 002: ID 2500:0020 Ettus Research LLC USRP B210\n"
    )
    tree = (
        "/:  Bus 001.Port 001: Dev 001, Class=root_hub, Driver=xhci_hcd/16p, 480M\n"
        "    |__ Port 002: Dev 002, If 0, Class=Vendor Specific Class, "
        "Driver=[none], 5000M\n"
        "/:  Bus 002.Port 001: Dev 001, Class=root_hub, Driver=xhci_hcd/10p, 20000M/x2\n"
        "    |__ Port 002: Dev 002, If 0, Class=Vendor Specific Class, "
        "Driver=[none], 480M\n"
    )

    def fake_run(cmd: list[str], timeout: int = 20) -> tuple[int, str, str]:
        if cmd == ["lsusb"]:
            return 0, lsusb_bus, ""
        return 0, tree, ""

    monkeypatch.setattr(health, "_run", fake_run)
    assert health.usb_speed() == "480M"


def test_usb_speed_uses_sysfs_before_lsusb(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    root = tmp_path / "usb"
    _write_sysfs_device(
        root,
        "2-2",
        vendor="2500",
        product="0020",
        speed="5000",
        version=" 3.00",
    )
    monkeypatch.setattr(health, "USB_SYSFS", root)

    def boom(cmd: list[str], timeout: int = 20) -> tuple[int, str, str]:
        raise AssertionError(f"lsusb should not run: {cmd}")

    monkeypatch.setattr(health, "_run", boom)
    assert health.usb_speed() == "5000M"


def test_skyplot_idle_returns_empty_document(
    runs_root: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(bench.quick, "active_session", lambda: None)
    assert bench.skyplot() == {
        "available": False,
        "source": "none",
        "signal": None,
        "rf_freq_hz": None,
        "sample_rate_hz": None,
        "atmosphere": None,
        "satellites": [],
    }


def test_skyplot_reads_active_live_session(
    runs_root: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    run = runs_root / "live_20261204_120000_abcdef"
    _write_manifest(run, SAMPLE_MANIFEST)
    monkeypatch.setattr(
        bench.quick,
        "active_session",
        lambda: {
            "id": "s_120000",
            "state": "transmitting",
            "signal": "GPS L1 C/A",
            "stream_dir": str(run),
        },
    )
    doc = bench.skyplot()
    assert doc["available"] is True
    assert doc["source"] == "live"
    assert doc["id"] == "s_120000"
    assert doc["rf_freq_hz"] == 1_575_420_000
    assert doc["sample_rate_hz"] == 20_460_000
    assert doc["atmosphere"]["iono"] == "klobuchar"
    assert doc["satellites"] == [
        {
            "system": "GPS",
            "signal": "L1 C/A",
            "prn": 12,
            "az": 45.0,
            "el": 30.0,
            "cn0": 45.5,
            "doppler": -1200.0,
            "is_pilot": False,
        }
    ]


def test_skyplot_reads_explicit_run(runs_root: Path) -> None:
    run = runs_root / "live_20261204_130000_abcdef"
    _write_manifest(run, SAMPLE_MANIFEST)
    doc = bench.skyplot(kind="run", item_id=run.name)
    assert doc["available"] is True
    assert doc["source"] == "run"
    assert doc["signal"] == "L1 C/A"
    assert doc["satellites"][0]["az"] == 45.0


def test_skyplot_reads_explicit_job_out_directory(
    runs_root: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(bench.jobs, "job_dir", lambda jid: runs_root / jid)
    job = runs_root / "j_abcdef1234"
    _write_manifest(job, SAMPLE_MANIFEST, out=True)
    doc = bench.skyplot(kind="job", item_id=job.name)
    assert doc["source"] == "job"
    assert doc["id"] == job.name
    assert doc["satellites"][0]["doppler"] == -1200.0


def test_skyplot_rejects_traversal(runs_root: Path) -> None:
    with pytest.raises(HTTPException) as exc:
        bench.skyplot(kind="run", item_id="../etc")
    assert exc.value.status_code == 400
    with pytest.raises(HTTPException) as exc2:
        bench.skyplot(kind="run")
    assert exc2.value.status_code == 400


def test_skyplot_hides_missing_manifest(runs_root: Path) -> None:
    with pytest.raises(HTTPException) as exc:
        bench.skyplot(kind="run", item_id="live_missing")
    assert exc.value.status_code == 404


def test_skyplot_malformed_manifest_is_not_a_500(runs_root: Path) -> None:
    run = runs_root / "live_partial"
    run.mkdir()
    (run / "manifest.json").write_text('{"satellites": [', encoding="utf-8")
    doc = bench.skyplot(kind="run", item_id=run.name)
    assert doc["available"] is False
    assert doc["satellites"] == []


def test_skyplot_falls_back_to_newest_run(
    runs_root: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(bench.quick, "active_session", lambda: None)
    old = runs_root / "live_old"
    new = runs_root / "live_new"
    _write_manifest(old, SAMPLE_MANIFEST)
    _write_manifest(new, SAMPLE_MANIFEST)
    os.utime(old, (100.0, 100.0))
    os.utime(new, (200.0, 200.0))
    doc = bench.skyplot()
    assert doc["available"] is True
    assert doc["source"] == "latest"
    assert doc["id"] == "live_new"


def test_skyplot_route_binds_id_alias(
    runs_root: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    run = runs_root / "live_route"
    _write_manifest(run, SAMPLE_MANIFEST)
    monkeypatch.setattr(bench.quick, "active_session", lambda: None)
    app = FastAPI()
    app.include_router(bench.router)
    client = TestClient(app)

    ok = client.get(f"/api/v1/bench/skyplot?kind=run&id={run.name}")
    assert ok.status_code == 200
    assert ok.json()["satellites"][0]["prn"] == 12

    traversal = client.get("/api/v1/bench/skyplot?kind=run&id=..%2Fetc")
    assert traversal.status_code == 400


# -- M17-1 dual-receiver comparison ----------------------------------------- #

DUAL_RX = {
    "generated_utc": "2026-12-04T12:00:00Z",
    "run_id": "dual_20261204_120000",
    "summary": {
        "ub482": {"passed": True, "error_3d_m": 1.56},
        "phone": {"passed": True, "error_3d_m": 3.4},
        "underflows": 2,
        "source_stalls": 1,
    },
    "tracks": {
        "truth": [
            {"lat": 31.2 + i * 1e-6, "lon": 121.4, "alt": 10.0} for i in range(1000)
        ],
        "ub482": [{"lat": 31.2, "lon": 121.4 + i * 1e-6} for i in range(600)],
        "phone": [{"lat": 31.2, "lon": 121.4, "alt": 99.0} for i in range(400)],
    },
}


def test_dual_rx_missing_returns_empty_state(runs_root: Path) -> None:
    assert bench.dual_rx() == {
        "available": False,
        "generated_utc": None,
        "run_id": None,
        "summary": None,
        "tracks": None,
    }


def test_dual_rx_reads_latest_artifact(runs_root: Path) -> None:
    (runs_root / "dual_rx_latest.json").write_text(
        json.dumps(DUAL_RX), encoding="utf-8"
    )
    doc = bench.dual_rx()
    assert doc["available"] is True
    assert doc["generated_utc"] == "2026-12-04T12:00:00Z"
    assert doc["run_id"] == "dual_20261204_120000"
    assert doc["summary"]["ub482"]["passed"] is True
    assert doc["summary"]["underflows"] == 2
    assert doc["summary"]["source_stalls"] == 1
    assert len(doc["tracks"]["truth"]) == 300
    assert len(doc["tracks"]["ub482"]) == 300
    assert len(doc["tracks"]["phone"]) == 300
    # Evenly downsampled endpoints are retained.
    assert doc["tracks"]["truth"][0] == {
        "lat": 31.2,
        "lon": 121.4,
        "alt": 10.0,
    }
    assert doc["tracks"]["truth"][-1]["lat"] == pytest.approx(31.2 + 999e-6)
    # Non-truth tracks stay lat/lon only.
    assert set(doc["tracks"]["ub482"][0]) == {"lat", "lon"}


def test_dual_rx_caps_small_tracks_untouched(runs_root: Path) -> None:
    doc = {
        "run_id": "dual_small",
        "tracks": {
            "truth": [{"lat": 0.0, "lon": 0.0, "alt": 0.0}],
            "ub482": [{"lat": 0.0, "lon": 0.0}],
            "phone": [{"lat": 0.0, "lon": 0.0}],
        },
    }
    (runs_root / "dual_rx_latest.json").write_text(json.dumps(doc), encoding="utf-8")
    result = bench.dual_rx()
    assert len(result["tracks"]["truth"]) == 1
    assert result["summary"] == {
        "ub482": None,
        "phone": None,
        "underflows": 0,
        "source_stalls": 0,
    }


def test_dual_rx_falls_back_to_newest_matching_artifact(
    runs_root: Path,
) -> None:
    old = runs_root / "dual_rx_old.json"
    new = runs_root / "dual_rx_new.json"
    old.write_text(json.dumps({"run_id": "old"}), encoding="utf-8")
    new.write_text(json.dumps({"run_id": "new"}), encoding="utf-8")
    os.utime(old, (100.0, 100.0))
    os.utime(new, (200.0, 200.0))
    assert bench.dual_rx()["run_id"] == "new"


def test_dual_rx_skips_malformed_artifact(runs_root: Path) -> None:
    (runs_root / "dual_rx_latest.json").write_text("{not json", encoding="utf-8")
    assert bench.dual_rx()["available"] is False
    (runs_root / "dual_rx_latest.json").write_text("[1, 2]", encoding="utf-8")
    assert bench.dual_rx()["available"] is False


def test_dual_rx_rejects_symlink_escape(runs_root: Path, tmp_path: Path) -> None:
    outside = tmp_path / "outside.json"
    outside.write_text(json.dumps({"run_id": "escape"}), encoding="utf-8")
    link = runs_root / "dual_rx_latest.json"
    try:
        link.symlink_to(outside)
    except (OSError, NotImplementedError):
        pytest.skip("symlinks unavailable")
    assert bench.dual_rx()["available"] is False


def test_dual_rx_route_returns_200(runs_root: Path) -> None:
    app = FastAPI()
    app.include_router(bench.router)
    client = TestClient(app)
    response = client.get("/api/v1/bench/dual-rx")
    assert response.status_code == 200
    assert response.json()["available"] is False
