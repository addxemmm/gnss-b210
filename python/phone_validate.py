#!/usr/bin/env python3
"""Drive a GNSScope session on an Android phone over adb and score the result.

This is the one-command bridge between a transmitter run and a phone:

    python phone_validate.py --apk ../gnsscope/app/build/outputs/apk/release/app-release.apk \
        --tag gps_l1_20261127 --seconds 120 \
        --truth /path/to/runs/.../truth.csv --json-out phone_report.json

It installs/updates the APK, grants permissions, starts a tagged capture,
optionally turns the screen off to prove background logging, stops cleanly,
pulls the NDJSON/logcat, and calls ``receiver_probe.py phone`` for the
PASS/FAIL verdict.

The module is import-safe: unit tests can exercise command construction and
session selection without a device attached.
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path

import receiver_probe

PACKAGE = "io.github.addxemmm.gnsscope"
ACTIVITY = f"{PACKAGE}/.MainActivity"
ACTION_START = "io.github.addxemmm.gnsscope.action.START"
ACTION_STOP = "io.github.addxemmm.gnsscope.action.STOP"
PHONE_LOGS = receiver_probe.PHONE_LOGS
PERMISSIONS = (
    "android.permission.ACCESS_FINE_LOCATION",
    "android.permission.ACCESS_COARSE_LOCATION",
    "android.permission.POST_NOTIFICATIONS",
)


@dataclass
class Device:
    serial: str
    model: str
    android: str

    def as_dict(self) -> dict:
        return {"serial": self.serial, "model": self.model, "android": self.android}


class AdbError(RuntimeError):
    pass


def adb_path() -> str:
    found = shutil.which("adb")
    if found is None:
        raise SystemExit("adb not found in PATH")
    return found


def run_adb(
    serial: str | None,
    *args: str,
    check: bool = True,
    timeout: float = 60.0,
) -> subprocess.CompletedProcess:
    cmd = [adb_path()]
    if serial:
        cmd += ["-s", serial]
    cmd += list(args)
    proc = subprocess.run(
        cmd,
        check=False,
        capture_output=True,
        encoding="utf-8",
        errors="replace",
        timeout=timeout,
    )
    if check and proc.returncode != 0:
        detail = (proc.stderr or proc.stdout or "").strip()
        raise AdbError(f"adb {' '.join(args)} failed: {detail}")
    return proc


def detect_device(serial: str | None) -> Device:
    if serial is None:
        proc = run_adb(None, "devices")
        devices = [
            line.split()[0]
            for line in proc.stdout.splitlines()[1:]
            if line.strip().endswith("device")
        ]
        if not devices:
            raise SystemExit("no adb device in 'device' state")
        if len(devices) > 1:
            raise SystemExit(f"multiple devices ({', '.join(devices)}); pass --serial")
        serial = devices[0]
    model = run_adb(serial, "shell", "getprop", "ro.product.model").stdout.strip()
    android = run_adb(
        serial, "shell", "getprop", "ro.build.version.release"
    ).stdout.strip()
    return Device(serial=serial, model=model or "unknown", android=android or "?")


def install_apk(serial: str, apk: Path) -> None:
    if not apk.is_file():
        raise SystemExit(f"APK not found: {apk}")
    proc = run_adb(serial, "install", "-r", "-g", str(apk), check=False, timeout=180.0)
    output = f"{proc.stdout}\n{proc.stderr}".strip()
    if proc.returncode != 0:
        if "INSTALL_FAILED_USER_RESTRICTED" in output:
            raise SystemExit(
                "MIUI rejected the install.  Allow USB installs, or run:\n"
                "  adb shell settings put global install_non_market_apps 1\n"
                "  adb shell settings put global adb_install_need_confirm 0\n"
                f"Raw adb output: {output}"
            )
        if "INSTALL_FAILED_UPDATE_INCOMPATIBLE" in output:
            raise SystemExit(
                "The installed app uses a different signing key.  Install the matching\n"
                "release APK (assembleRelease) or uninstall the debug build first."
            )
        raise SystemExit(f"adb install failed: {output}")
    print(f"installed: {apk.name}")


def grant_permissions(serial: str) -> None:
    for permission in PERMISSIONS:
        run_adb(serial, "shell", "pm", "grant", PACKAGE, permission, check=False)


def start_args(tag: str, keep_screen_on: bool = False) -> list[str]:
    args = [
        "shell",
        "am",
        "start",
        "-W",
        "-n",
        ACTIVITY,
        "-a",
        ACTION_START,
        "--es",
        "tag",
        tag,
    ]
    if keep_screen_on:
        args += ["--ez", "keep_screen_on", "true"]
    return args


def stop_args() -> list[str]:
    return ["shell", "am", "start", "-W", "-n", ACTIVITY, "-a", ACTION_STOP]


def start_session(serial: str, tag: str, keep_screen_on: bool) -> None:
    run_adb(serial, "shell", "am", "force-stop", PACKAGE, check=False)
    run_adb(serial, "logcat", "-c", check=False)
    proc = run_adb(serial, *start_args(tag, keep_screen_on), check=False)
    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout).strip()
        raise SystemExit(f"could not start GNSScope: {detail}")


def stop_session(serial: str) -> None:
    run_adb(serial, *stop_args(), check=False, timeout=30.0)
    time.sleep(1.5)


def wait_capture(serial: str, seconds: float, screen_off: bool) -> None:
    if screen_off:
        time.sleep(3.0)
        print("screen off: proving the foreground capture keeps running")
        run_adb(serial, "shell", "input", "keyevent", "223", check=False)
        remaining = max(0.0, seconds - 3.0)
    else:
        remaining = seconds
    end = time.monotonic() + remaining
    next_report = time.monotonic() + 15.0
    while time.monotonic() < end:
        time.sleep(min(1.0, max(0.0, end - time.monotonic())))
        if time.monotonic() >= next_report:
            next_report += 15.0
            elapsed = min(seconds, max(0.0, seconds - (end - time.monotonic())))
            print(f"  capturing… {int(elapsed)}/{int(seconds)} s")
    if screen_off:
        run_adb(serial, "shell", "input", "keyevent", "224", check=False)
        run_adb(serial, "shell", "wm", "dismiss-keyguard", check=False)
        time.sleep(1.0)


def dump_logcat(serial: str, target: Path) -> None:
    proc = run_adb(
        serial,
        "logcat",
        "-d",
        "-v",
        "threadtime",
        "-s",
        "GNSSCOPE:I",
        "GNSSCOPE_NMEA:I",
        check=False,
    )
    target.write_text(proc.stdout, encoding="utf-8", errors="replace")
    print(f"logcat: {target}")


def pull_logs(serial: str, target: Path) -> Path:
    target.mkdir(parents=True, exist_ok=True)
    proc = run_adb(serial, "pull", PHONE_LOGS, str(target), check=False, timeout=120.0)
    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout).strip()
        raise SystemExit(f"adb pull failed: {detail}")
    logs = target / "logs"
    return logs if logs.is_dir() else target


def session_tag(path: Path) -> str:
    try:
        with path.open(encoding="utf-8", errors="replace") as handle:
            first = handle.readline()
        record = json.loads(first)
        return (
            str(record.get("tag") or "")
            if record.get("type") == "session_start"
            else ""
        )
    except (OSError, json.JSONDecodeError):
        return ""


def find_session(logs: Path, tag: str | None) -> Path:
    files = sorted(logs.glob("*.ndjson"), key=lambda item: item.stat().st_mtime)
    if not files:
        raise SystemExit(f"no *.ndjson sessions under {logs}")
    if tag:
        matches = [path for path in files if session_tag(path) == tag]
        if matches:
            return matches[-1]
        print(f"warning: no session tagged {tag!r}; using the newest session")
    return files[-1]


def build_probe_args(
    session: Path,
    tag: str | None,
    options: argparse.Namespace,
    report_path: Path,
) -> list[str]:
    args = ["phone", "--log", str(session)]
    if tag:
        args += ["--tag", tag]
    for requirement in options.require or []:
        args += ["--require", requirement]
    for system in options.require_eph or []:
        args += ["--require-eph", system]
    if options.truth:
        args += ["--truth", str(options.truth)]
        args += ["--truth-tolerance-m", str(options.truth_tolerance_m)]
        args += ["--truth-speed-tolerance-mps", str(options.truth_speed_tolerance_mps)]
    if options.expect_lat is not None:
        args += ["--expect-lat", str(options.expect_lat)]
    if options.expect_lon is not None:
        args += ["--expect-lon", str(options.expect_lon)]
    args += ["--expect-alt", str(options.expect_alt)]
    args += ["--tolerance-m", str(options.tolerance_m)]
    if options.min_cn0 is not None:
        args += ["--min-cn0", str(options.min_cn0)]
    args += ["--min-used", str(options.min_used)]
    if options.band_only:
        args += ["--band-only"]
    args += ["--json-out", str(report_path)]
    return args


def default_tag() -> str:
    return datetime.now(UTC).strftime("phone_%Y%m%d_%H%M%S")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--serial", help="adb serial (default: the only device)")
    parser.add_argument(
        "--apk", type=Path, help="install/update this APK before the run"
    )
    parser.add_argument(
        "--no-install", action="store_true", help="never install, even with --apk"
    )
    parser.add_argument(
        "--seconds", type=float, default=60.0, help="capture duration (default 60)"
    )
    parser.add_argument(
        "--tag", default=default_tag(), help="session tag used for correlation"
    )
    parser.add_argument("--keep-screen-on", action="store_true")
    parser.add_argument(
        "--screen-off",
        action="store_true",
        help="turn the screen off during the run to test background capture",
    )
    parser.add_argument("--out-dir", type=Path, help="keep pulled logs/report here")
    parser.add_argument(
        "--truth", type=Path, help="truth.csv for position/speed comparison"
    )
    parser.add_argument("--truth-tolerance-m", type=float, default=50.0)
    parser.add_argument("--truth-speed-tolerance-mps", type=float, default=2.0)
    parser.add_argument("--expect-lat", type=float)
    parser.add_argument("--expect-lon", type=float)
    parser.add_argument("--expect-alt", type=float, default=0.0)
    parser.add_argument("--tolerance-m", type=float, default=30.0)
    parser.add_argument("--min-used", type=int, default=4)
    parser.add_argument("--min-cn0", type=float)
    parser.add_argument(
        "--band-only",
        action="store_true",
        help="only require a signal band/C-N0 (no position fix needed)",
    )
    parser.add_argument(
        "--require",
        action="append",
        metavar="SYS:FREQ",
        help="require a constellation/frequency, e.g. GPS:1176.45",
    )
    parser.add_argument(
        "--require-eph",
        action="append",
        metavar="SYS",
        help="require decoded ephemeris for a constellation, e.g. QZS",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    options = build_parser().parse_args(argv)
    device = detect_device(options.serial)
    print(f"device: {device.model} (Android {device.android}) serial={device.serial}")

    mode = run_adb(
        device.serial,
        "shell",
        "settings",
        "get",
        "secure",
        "location_mode",
        check=False,
    ).stdout.strip()
    if mode == "0":
        print("WARNING: Android location is OFF (settings secure location_mode=0)")
    else:
        print(f"location_mode={mode}")

    if options.apk and not options.no_install:
        install_apk(device.serial, options.apk)
    grant_permissions(device.serial)

    out_dir = options.out_dir or Path(tempfile.mkdtemp(prefix="gnss_phone_"))
    out_dir.mkdir(parents=True, exist_ok=True)
    logcat_path = out_dir / f"logcat_{options.tag}.txt"
    report_path = out_dir / f"report_{options.tag}.json"

    print(f"start: tag={options.tag} seconds={options.seconds:.0f}")
    start_session(device.serial, options.tag, options.keep_screen_on)
    wait_capture(device.serial, options.seconds, options.screen_off)
    stop_session(device.serial)
    dump_logcat(device.serial, logcat_path)
    logs = pull_logs(device.serial, out_dir / "pull")
    session = find_session(logs, options.tag)
    print(f"session: {session.name}")

    probe_args = build_probe_args(session, options.tag, options, report_path)
    rc = receiver_probe.main(probe_args)

    report = {}
    if report_path.is_file():
        report = json.loads(report_path.read_text(encoding="utf-8"))
    report["device"] = device.as_dict()
    report["run"] = {
        "tag": options.tag,
        "seconds": options.seconds,
        "screen_off": options.screen_off,
        "session": session.name,
        "logcat": str(logcat_path),
        "out_dir": str(out_dir),
        "exit_code": rc,
    }
    report_path.write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(f"report: {report_path}")
    return rc


if __name__ == "__main__":
    sys.exit(main())
