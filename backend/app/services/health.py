from __future__ import annotations

import hashlib
import shutil
import subprocess
from pathlib import Path
from typing import Any

from ..config import settings


def _run(cmd: list[str], timeout: int = 20) -> tuple[int, str, str]:
    try:
        proc = subprocess.run(
            cmd, capture_output=True, text=True, timeout=timeout, check=False
        )
        return proc.returncode, proc.stdout.strip(), proc.stderr.strip()
    except FileNotFoundError:
        return 127, "", "not found"
    except subprocess.TimeoutExpired:
        return 124, "", "timeout"


def md5(path: Path) -> str | None:
    if not path.exists():
        return None
    h = hashlib.md5()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def fpga_status() -> dict[str, Any]:
    path = Path("/usr/share/uhd/images/usrp_b210_fpga.bin")
    actual = md5(path)
    backup = settings.fpga / "usrp_b210_fpga.blackSDR.bin"
    return {
        "path": str(path),
        "md5": actual,
        "expected": settings.fpga_expected_md5,
        "ok": actual == settings.fpga_expected_md5,
        "backup": str(backup),
        "backup_md5": md5(backup),
    }


def device_status() -> dict[str, Any]:
    rc, out, err = _run(["uhd_find_devices"])
    serial = settings.device_serial
    found = rc == 0 and serial in out
    return {
        "uhd_find_devices_rc": rc,
        "found": found,
        "serial_expected": serial,
        "raw": out if rc == 0 else err,
    }


def usb_speed() -> str:
    rc, out, _ = _run(["lsusb", "-t"])
    if rc != 0:
        return "unknown"
    for line in out.splitlines():
        if "2500:0020" in line or "5000M" in line:
            return "5000M" if "5000M" in line else line.strip()
    return "unknown"


def uhd_version() -> str:
    rc, out, _ = _run(["uhd_find_devices"])
    for line in out.splitlines():
        if "UHD_" in line:
            return line.split("UHD_", 1)[1].strip()
    return "unknown"


def disk_free_gb(path: Path = Path("/")) -> float:
    usage = shutil.disk_usage(path)
    return round(usage.free / (1024**3), 1)


def port_in_use(port: int) -> bool:
    rc, out, _ = _run(["ss", "-ltn"])
    return rc == 0 and f":{port}" in out


def health() -> dict[str, Any]:
    fpga = fpga_status()
    dev = device_status()
    checks = {
        "fpga": fpga["ok"],
        "device": dev["found"],
        "usb3": usb_speed() == "5000M",
        "disk": disk_free_gb() > 20,
    }
    return {
        "ok": all(checks.values()),
        "checks": checks,
        "fpga": fpga,
        "device": dev,
        "uhd": uhd_version(),
        "usb": usb_speed(),
        "disk_free_gb": disk_free_gb(),
        "clock": {"gpsdo": False, "source": "internal", "note": "需外部 10 MHz/PPS 做定量测试"},
        "tx_allowed": settings.allow_tx,
        "version": "0.1.0",
    }
