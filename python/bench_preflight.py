#!/usr/bin/env python3
"""One-shot bench preflight for the GNSS-B210 rig (no RF).

Checks the server (doctor.sh, FPGA MD5, UHD device, NO_TX, /dev/shm) and the
local bench (UB482 COM5 `#VERSIONA`, stale TCP :5001 clients, Mi 10 ADB) and
prints a JSON report plus human-readable blocking items and recovery advice.

Exit code 0 only when every required check passes.
"""

from __future__ import annotations

import argparse
import json
import shutil
import socket
import subprocess
import sys
import time
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

FPGA_MD5 = "f8a3511c7a2a5d13ed07a494b49c874e"
APP_DIR = "/home/emba/workspace/gnss/app"
UB482_TCP_PORT = 5001


class Runners:
    """Thin command wrappers; tests replace this object."""

    def __init__(self, ssh: str = "gnss-b210", serial: str = "COM5", baud: int = 115200):
        self.ssh = ssh
        self.serial = serial
        self.baud = baud

    def remote(self, command: str, timeout: float = 60.0) -> tuple[int, str]:
        try:
            proc = subprocess.run(
                ["ssh", self.ssh, command],
                text=True,
                encoding="utf-8",
                errors="replace",
                capture_output=True,
                timeout=timeout,
            )
            return proc.returncode, (proc.stdout or "") + (proc.stderr or "")
        except (OSError, subprocess.TimeoutExpired) as exc:
            return 255, f"{type(exc).__name__}: {exc}"

    def serial_version(self, timeout: float = 3.0) -> str | None:
        try:
            import serial  # type: ignore[import-untyped]
        except ImportError:
            return None
        try:
            port = serial.Serial(self.serial, self.baud, timeout=0.5, write_timeout=1.0)
        except Exception:
            return None
        try:
            port.reset_input_buffer()
            port.write(b"VERSIONA\r\n")
            port.flush()
            deadline = time.monotonic() + timeout
            buf = ""
            while time.monotonic() < deadline:
                data = port.read(4096)
                if data:
                    buf += data.decode("ascii", "replace")
                    if "#VERSIONA" in buf:
                        return buf
        finally:
            port.close()
        return buf if buf else None

    def tcp_holders(self, port: int = UB482_TCP_PORT) -> list[str]:
        """Processes with an established local connection to the UB482 TCP port."""
        if shutil.which("netstat") is None:
            return []
        try:
            proc = subprocess.run(
                ["netstat", "-ano"], text=True, capture_output=True, timeout=20.0
            )
        except (OSError, subprocess.TimeoutExpired):
            return []
        holders = []
        for line in (proc.stdout or "").splitlines():
            parts = line.split()
            if len(parts) < 5 or parts[0].upper() != "TCP":
                continue
            if not parts[2].endswith(f":{port}") or parts[3].upper() != "ESTABLISHED":
                continue
            holders.append(parts[-1])
        return sorted(set(holders))

    def adb_devices(self) -> list[str]:
        if shutil.which("adb") is None:
            return []
        try:
            proc = subprocess.run(
                ["adb", "devices"], text=True, capture_output=True, timeout=20.0
            )
        except (OSError, subprocess.TimeoutExpired):
            return []
        online = []
        for line in (proc.stdout or "").splitlines()[1:]:
            parts = line.split()
            if len(parts) >= 2 and parts[1] == "device":
                online.append(parts[0])
        return online

    def port_open(self, host: str = "192.168.100.237", port: int = UB482_TCP_PORT) -> bool:
        try:
            with socket.create_connection((host, port), timeout=1.5):
                return True
        except OSError:
            return False


def _check(
    check_id: str,
    ok: bool,
    detail: str,
    advice: str | None = None,
    required: bool = True,
) -> dict[str, Any]:
    return {
        "id": check_id,
        "ok": ok,
        "required": required,
        "detail": detail,
        "advice": advice,
    }


def run_preflight(
    runners: Runners, shm_min_gb: float = 13.0, require_phone: bool = False
) -> dict[str, Any]:
    checks: list[dict[str, Any]] = []

    rc, out = runners.remote(f"cd {APP_DIR} && bash scripts/doctor.sh 2>&1 | tail -3")
    checks.append(
        _check(
            "doctor",
            rc == 0,
            (out.strip().splitlines() or ["<no output>"])[-1],
            "run scripts/doctor.sh on the server to see the failing stage",
        )
    )

    rc, out = runners.remote(
        "md5sum /usr/share/uhd/images/usrp_b210_fpga.bin | awk '{print $1}'"
    )
    md5 = out.strip().splitlines()[-1] if out.strip() else ""
    checks.append(
        _check(
            "fpga_md5",
            rc == 0 and md5 == FPGA_MD5,
            md5 or "<no output>",
            "HARD STOP: never run uhd_images_downloader; restore the BlackSDR image "
            f"from /home/emba/workspace/gnss/fpga/usrp_b210_fpga.blackSDR.bin ({FPGA_MD5})",
        )
    )

    rc, out = runners.remote("uhd_find_devices 2>&1 | grep -c 'serial: 2548123'")
    count = out.strip().splitlines()[-1] if out.strip() else "0"
    checks.append(
        _check(
            "uhd_device",
            rc == 0 and count.isdigit() and int(count) >= 1,
            f"serial 2548123 matched {count} device(s)",
            "re-seat the B210 USB3 cable, then re-run uhd_find_devices before TX",
        )
    )

    rc, out = runners.remote("lsusb -t 2>&1 | grep -c 'Class=Vendor Specific Class.*5000M'")
    count = out.strip().splitlines()[-1] if out.strip() else "0"
    usb3_ok = rc == 0 and count.isdigit() and int(count) >= 1
    checks.append(
        _check(
            "usb3_5000m",
            usb3_ok,
            f"B210 USB 3.0 5000M ({count} interface(s))"
            if usb3_ok
            else "B210 not enumerated at USB 3.0 5000M (check lsusb -t)",
            "re-seat the B210 USB 3.0 cable onto a motherboard SuperSpeed (5000M) "
            "port; USB 2.0 480M cannot sustain 20.46/25 Msps",
        )
    )

    rc, out = runners.remote("pgrep -a gnss-tx || true")
    running = [line for line in out.splitlines() if "gnss-tx" in line]
    checks.append(
        _check(
            "no_tx",
            not running,
            "no gnss-tx process" if not running else running[0][:120],
            "POST /api/v1/quick/stop, then verify `pgrep -a gnss-tx` is empty",
        )
    )

    rc, out = runners.remote("df -Pk /dev/shm | awk 'NR==2 {printf \"%.2f\", $4/1048576}'")
    try:
        shm_gb = float(out.strip().splitlines()[-1])
    except (ValueError, IndexError):
        shm_gb = 0.0
    checks.append(
        _check(
            "shm_free",
            shm_gb >= shm_min_gb,
            f"/dev/shm free {shm_gb:.2f} GB (need >= {shm_min_gb:.1f} GB)",
            "stop the running session and let quick.stop clean /dev/shm; high-rate live "
            "streams fall back to disk below the threshold and underflow",
        )
    )

    version = runners.serial_version()
    checks.append(
        _check(
            "ub482_com5",
            bool(version and "#VERSIONA" in version),
            "VERSIONA responded" if version and "#VERSIONA" in version else "no response",
            "power-cycle the UB482 (a plain `reset` cannot recover a wedged Prolific port), "
            "then re-check COM5",
        )
    )

    holders = runners.tcp_holders()
    checks.append(
        _check(
            "ub482_tcp_clients",
            not holders,
            "no established clients on :5001" if not holders else f"PIDs {', '.join(holders)}",
            "a leftover `ub482_cli_win.py --client ...:5001` owns the single TCP client slot; "
            "close it before capturing over TCP",
            required=False,
        )
    )

    devices = runners.adb_devices()
    checks.append(
        _check(
            "mi10_adb",
            bool(devices),
            f"adb online: {', '.join(devices)}" if devices else "no adb device",
            "re-plug the Mi 10 USB cable; long batches can drop ADB even while the phone runs",
            required=require_phone,
        )
    )

    blocking = [c["id"] for c in checks if c["required"] and not c["ok"]]
    warnings = [c["id"] for c in checks if not c["required"] and not c["ok"]]
    return {
        "schema": 1,
        "generated_utc": datetime.now(UTC).isoformat(),
        "ok": not blocking,
        "blocking": blocking,
        "warnings": warnings,
        "checks": checks,
    }


def render_text(report: dict[str, Any]) -> str:
    lines = [f"bench preflight: {'OK' if report['ok'] else 'BLOCKED'}"]
    for check in report["checks"]:
        if check["ok"]:
            status = "OK  "
        elif check["required"]:
            status = "FAIL"
        else:
            status = "WARN"
        lines.append(f"  [{status}] {check['id']}: {check['detail']}")
        if not check["ok"] and check.get("advice"):
            lines.append(f"         -> {check['advice']}")
    if report["blocking"]:
        lines.append("blocking: " + ", ".join(report["blocking"]))
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--ssh", default="gnss-b210")
    parser.add_argument("--serial", default="COM5")
    parser.add_argument("--shm-min-gb", type=float, default=13.0)
    parser.add_argument(
        "--require-phone",
        action="store_true",
        help="treat an offline Mi 10 as a blocking failure",
    )
    parser.add_argument("--json-out", type=Path)
    parser.add_argument("--quiet", action="store_true")
    args = parser.parse_args(argv)

    report = run_preflight(
        Runners(ssh=args.ssh, serial=args.serial),
        shm_min_gb=args.shm_min_gb,
        require_phone=args.require_phone,
    )
    if not args.quiet:
        print(render_text(report))
    if args.json_out:
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        print(f"report: {args.json_out}")
    return 0 if report["ok"] else 2


if __name__ == "__main__":
    raise SystemExit(main())
