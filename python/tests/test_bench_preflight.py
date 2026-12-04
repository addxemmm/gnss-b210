"""Offline tests for the bench preflight (no SSH, no serial, no RF)."""

from __future__ import annotations

import json
import sys
from pathlib import Path

import bench_preflight


class FakeRunners:
    def __init__(self, **overrides):
        self.responses = {
            "doctor": (0, "doctor: OK"),
            "fpga": (0, bench_preflight.FPGA_MD5),
            "uhd": (0, "1"),
            "lsusb": (0, "5"),
            "no_tx": (0, ""),
            "shm": (0, "15.90"),
        }
        self.version = "#VERSIONA,9"
        self.holders: list[str] = []
        self.devices = ["e03e3272"]
        self.responses.update(overrides)

    def remote(self, command: str, timeout: float = 60.0):
        if "doctor.sh" in command:
            return self.responses["doctor"]
        if "md5sum" in command:
            return self.responses["fpga"]
        if "uhd_find_devices" in command:
            return self.responses["uhd"]
        if "lsusb -t" in command:
            return self.responses["lsusb"]
        if "gnss-tx" in command:
            return self.responses["no_tx"]
        if "/dev/shm" in command:
            return self.responses["shm"]
        raise AssertionError(f"unexpected remote command: {command}")

    def serial_version(self, timeout: float = 3.0):
        return self.version

    def tcp_holders(self, port: int = bench_preflight.UB482_TCP_PORT):
        return self.holders

    def adb_devices(self):
        return self.devices

    def port_open(self, host: str = "192.168.100.237", port: int = 5001) -> bool:
        return False


def test_all_green_report(tmp_path: Path):
    report = bench_preflight.run_preflight(FakeRunners())
    assert report["ok"] is True
    assert report["blocking"] == []
    ids = {check["id"]: check for check in report["checks"]}
    assert set(ids) == {
        "doctor",
        "fpga_md5",
        "uhd_device",
        "usb3_5000m",
        "no_tx",
        "shm_free",
        "ub482_com5",
        "ub482_tcp_clients",
        "mi10_adb",
    }
    assert ids["fpga_md5"]["ok"] is True


def test_usb2_downgrade_is_blocking():
    report = bench_preflight.run_preflight(FakeRunners(lsusb=(1, "0")))
    assert report["ok"] is False
    assert "usb3_5000m" in report["blocking"]
    check = next(c for c in report["checks"] if c["id"] == "usb3_5000m")
    assert check["ok"] is False
    assert "5000M" in check["advice"]


def test_fpga_mismatch_is_blocking():
    report = bench_preflight.run_preflight(FakeRunners(fpga=(0, "deadbeef")))
    assert report["ok"] is False
    assert "fpga_md5" in report["blocking"]
    check = next(c for c in report["checks"] if c["id"] == "fpga_md5")
    assert "uhd_images_downloader" in check["advice"]


def test_wedged_com5_points_to_power_cycle():
    runners = FakeRunners()
    runners.version = None
    report = bench_preflight.run_preflight(runners)
    check = next(c for c in report["checks"] if c["id"] == "ub482_com5")
    assert check["ok"] is False
    assert "power-cycle" in check["advice"]
    assert "ub482_com5" in report["blocking"]


def test_running_tx_blocks_until_stopped():
    runners = FakeRunners(no_tx=(0, "12345 /app/cpp/build/gnss-tx --follow-dir /dev/shm/x"))
    report = bench_preflight.run_preflight(runners)
    assert "no_tx" in report["blocking"]
    check = next(c for c in report["checks"] if c["id"] == "no_tx")
    assert "quick/stop" in check["advice"]


def test_low_shm_is_blocking():
    report = bench_preflight.run_preflight(FakeRunners(shm=(0, "2.50")))
    assert "shm_free" in report["blocking"]


def test_tcp_holder_and_phone_are_advisory_by_default():
    runners = FakeRunners()
    runners.holders = ["39896"]
    runners.devices = []
    report = bench_preflight.run_preflight(runners)
    assert report["ok"] is True
    assert set(report["warnings"]) == {"ub482_tcp_clients", "mi10_adb"}

    strict = bench_preflight.run_preflight(runners, require_phone=True)
    assert strict["ok"] is False
    assert "mi10_adb" in strict["blocking"]


def test_render_text_mentions_advice():
    runners = FakeRunners(fpga=(0, "nope"))
    text = bench_preflight.render_text(bench_preflight.run_preflight(runners))
    assert "BLOCKED" in text
    assert "blocking: fpga_md5" in text
    assert "->" in text


def test_main_writes_report(monkeypatch, tmp_path: Path):
    monkeypatch.setattr(
        bench_preflight, "Runners", lambda ssh, serial: FakeRunners()
    )
    out = tmp_path / "ok.json"
    rc = bench_preflight.main(["--json-out", str(out), "--quiet"])
    assert rc == 0
    doc = json.loads(out.read_text(encoding="utf-8"))
    assert doc["ok"] is True
    assert doc["schema"] == 1
