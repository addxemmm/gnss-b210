from __future__ import annotations

import hashlib
import re
import shutil
import subprocess
from pathlib import Path
from typing import Any

from ..config import settings

USB_SYSFS = Path("/sys/bus/usb/devices")
B210_VENDOR = "2500"
B210_PRODUCT = "0020"

_BUS_LINE_RE = re.compile(r"^/:\s+Bus\s+(\d+)\.Port\s+\d+:\s+Dev\s+(\d+),")
_PORT_LINE_RE = re.compile(r"^\s*\|__\s+Port\s+\d+:\s+Dev\s+(\d+),")
_SPEED_TOKEN_RE = re.compile(r"([0-9]+(?:\.[0-9]+)?M(?:/x\d+)?)\s*$", re.IGNORECASE)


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


def _read_attr(path: Path) -> str | None:
    try:
        return path.read_text(encoding="utf-8").strip()
    except OSError:
        return None


def _bcd_usb(path: Path) -> tuple[int, int] | None:
    raw = _read_attr(path / "version") or _read_attr(path / "bcdUSB")
    if not raw:
        return None
    major, _, minor = raw.partition(".")
    try:
        return int(major), int((minor or "0").ljust(2, "0")[:2])
    except ValueError:
        return None


def _normalize_speed(raw: str | None) -> str:
    if not raw:
        return "unknown"
    token = raw.strip().split("/", 1)[0].strip()
    if not token or token.lower() == "unknown":
        return "unknown"
    if token[-1:] in {"M", "m"}:
        return token[:-1] + "M"
    return f"{token}M"


def _usb_sysfs_devices(sysfs_root: Path) -> list[dict[str, Any]]:
    devices: list[dict[str, Any]] = []
    try:
        entries = sorted(sysfs_root.iterdir())
    except OSError:
        return devices
    for entry in entries:
        if ":" in entry.name:
            continue
        vendor = _read_attr(entry / "idVendor")
        if vendor is None:
            continue
        product = _read_attr(entry / "idProduct") or ""
        device_class = _read_attr(entry / "bDeviceClass") or ""
        speed = _read_attr(entry / "speed")
        devices.append(
            {
                "name": entry.name,
                "vendor": vendor.lower(),
                "product": product.lower(),
                "device_class": device_class.lower(),
                "version": _bcd_usb(entry),
                "speed": speed,
                "is_hub": entry.name.startswith("usb") or device_class == "09",
            }
        )
    return devices


def sysfs_usb_speed(
    sysfs_root: Path | None = None, *, require_b210: bool = True
) -> str | None:
    """Read the B210 link speed from sysfs (valid while interfaces are driver-less)."""
    root = USB_SYSFS if sysfs_root is None else sysfs_root
    devices = _usb_sysfs_devices(root)
    b210 = [dev for dev in devices if dev["vendor"] == B210_VENDOR]
    if b210:
        preferred = [dev for dev in b210 if dev["product"] == B210_PRODUCT] or b210
        speed = preferred[0]["speed"]
        return _normalize_speed(str(speed)) if speed else None
    if require_b210:
        return None
    for dev in devices:
        if dev["is_hub"]:
            continue
        version = dev["version"]
        if version is None or version < (3, 0):
            continue
        if _normalize_speed(str(dev["speed"] or "")) == "5000M":
            return "5000M"
    return None


def _lsusb_b210_address(out: str) -> tuple[int, int] | None:
    candidates: list[tuple[int, int, int]] = []
    for line in out.splitlines():
        match = re.match(
            r"^Bus\s+(\d+)\s+Device\s+(\d+):\s+ID\s+([0-9a-fA-F]{4}):([0-9a-fA-F]{4})\b",
            line,
        )
        if not match:
            continue
        vendor = match.group(3).lower()
        product = match.group(4).lower()
        if vendor != B210_VENDOR:
            continue
        priority = 0 if product == B210_PRODUCT else 1
        candidates.append((priority, int(match.group(1)), int(match.group(2))))
    if not candidates:
        return None
    candidates.sort()
    _, bus, dev = candidates[0]
    return bus, dev


def _line_speed(line: str) -> str | None:
    match = _SPEED_TOKEN_RE.search(line)
    if not match:
        return None
    return _normalize_speed(match.group(1))


def _parse_lsusb_tree(
    out: str, address: tuple[int, int] | None = None
) -> str | None:
    """Parse ``lsusb -t`` without assuming any kernel driver is bound."""
    bus: int | None = None
    preferred_speed: str | None = None
    generic_speed: str | None = None
    for line in out.splitlines():
        root = _BUS_LINE_RE.match(line)
        if root:
            bus = int(root.group(1))
            dev = int(root.group(2))
            if address is not None and (bus, dev) == address:
                speed = _line_speed(line)
                if speed:
                    return speed
            continue
        port = _PORT_LINE_RE.match(line)
        if not port:
            continue
        dev = int(port.group(1))
        speed = _line_speed(line)
        if address is not None and bus == address[0] and dev == address[1] and speed:
            return speed
        lowered = line.lower()
        if "2500:0020" in lowered and speed:
            return speed
        if "class=vendor specific class" in lowered and speed:
            if speed == "5000M":
                preferred_speed = preferred_speed or speed
            else:
                generic_speed = generic_speed or speed
    return preferred_speed or generic_speed


def usb_speed() -> str:
    speed = sysfs_usb_speed()
    if speed:
        return speed
    rc_bus, out_bus, _ = _run(["lsusb"])
    address = _lsusb_b210_address(out_bus) if rc_bus == 0 else None
    rc_tree, out_tree, _ = _run(["lsusb", "-t"])
    if rc_tree == 0:
        speed = _parse_lsusb_tree(out_tree, address)
        if speed:
            return speed
    generic = sysfs_usb_speed(require_b210=False)
    return generic or "unknown"


def uhd_version() -> str:
    rc, out, _ = _run(["dpkg-query", "-W", "-f=${Version}", "uhd-host"])
    if rc == 0 and out.strip():
        return out.strip()
    rc, out, err = _run(["uhd_find_devices"])
    for line in (out + "\n" + err).splitlines():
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
    # Probe the USB link before uhd_find_devices: enumerating an uninitialized
    # B210 can reset it while lsusb is running and produce a transient unknown.
    usb = usb_speed()
    dev = device_status()
    disk = disk_free_gb()
    warnings: list[str] = []
    if not fpga["ok"]:
        warnings.append("FPGA MD5 mismatch; TX is blocked")
    if not dev["found"]:
        warnings.append(f"device serial {settings.device_serial} not found")
    if usb != "5000M":
        warnings.append(f"USB speed is {usb}, expected 5000M")
    if disk <= 20:
        warnings.append(f"disk free {disk} GB, expected >20 GB")
    warnings.append(
        "no GPSDO (optional): short functional tests OK; "
        "timing/velocity/long runs need external 10 MHz + PPS"
    )
    checks = {
        "fpga": fpga["ok"],
        "device": dev["found"],
        "usb3": usb == "5000M",
        "disk": disk > 20,
    }
    return {
        "ok": all(checks.values()),
        "warnings": warnings,
        "checks": checks,
        "fpga": fpga,
        "device": dev,
        "uhd": uhd_version(),
        "usb": usb,
        "disk_free_gb": disk,
        "clock": {"gpsdo": False, "source": "internal", "note": "需外部 10 MHz/PPS 做定量测试"},
        "tx_allowed": settings.allow_tx,
        "version": "0.1.0",
    }
