#!/usr/bin/env python3
"""Lightweight Mi 10 / GNSScope sidecar RF monitor (no reboot, no truth.csv).

Starts a short tagged GNSScope capture, pulls the NDJSON session and prints a
single-line RF summary plus optional JSON.  A disconnected phone is reported
as ``connected: false`` instead of failing the bench.
"""

from __future__ import annotations

import argparse
import json
import shutil
import statistics
import subprocess
import tempfile
import time
from datetime import UTC, datetime
from pathlib import Path

PACKAGE = "io.github.addxemmm.gnsscope"
ACTIVITY = f"{PACKAGE}/.MainActivity"
ACTION_START = "io.github.addxemmm.gnsscope.action.START"
ACTION_STOP = "io.github.addxemmm.gnsscope.action.STOP"
PHONE_LOGS = "/sdcard/Android/data/io.github.addxemmm.gnsscope/files/logs"


def run_adb(serial: str, *args: str, timeout: float = 90.0) -> subprocess.CompletedProcess:
    return subprocess.run(
        ["adb", "-s", serial, *args],
        text=True,
        capture_output=True,
        timeout=timeout,
        check=False,
    )


def adb_devices() -> list[str]:
    try:
        proc = subprocess.run(
            ["adb", "devices"], text=True, capture_output=True, timeout=20.0, check=False
        )
    except (OSError, subprocess.TimeoutExpired):
        return []
    serials = []
    for line in (proc.stdout or "").splitlines()[1:]:
        parts = line.split()
        if len(parts) >= 2 and parts[1] == "device":
            serials.append(parts[0])
    return serials


def detect_serial(explicit: str | None = None) -> str | None:
    if explicit:
        return explicit if explicit in adb_devices() else None
    devices = adb_devices()
    return devices[0] if devices else None


def _session_tag(path: Path) -> str | None:
    try:
        with path.open(encoding="utf-8", errors="replace") as handle:
            for _ in range(5):
                line = handle.readline()
                if not line:
                    break
                try:
                    record = json.loads(line)
                except json.JSONDecodeError:
                    continue
                if record.get("type") == "session_start":
                    return str(record.get("tag") or "")
    except OSError:
        return None
    return None


def find_session(log_dir: Path, tag: str | None = None) -> Path | None:
    files = sorted(
        (path for path in log_dir.rglob("*.ndjson") if path.is_file()),
        key=lambda path: path.stat().st_mtime,
        reverse=True,
    )
    if tag:
        for path in files:
            if _session_tag(path) == tag:
                return path
    return files[0] if files else None


def summarize_session(path: Path, min_cn0: float = 38.0) -> dict:
    states = 0
    fix_max = 0
    used_max = 0
    visible_max = 0
    cn0_values: list[float] = []
    systems: dict[str, dict[str, int]] = {}
    eph_systems: set[str] = set()
    first_utc = None
    last_utc = None
    with path.open(encoding="utf-8", errors="replace") as handle:
        for line in handle:
            try:
                record = json.loads(line)
            except json.JSONDecodeError:
                continue
            if record.get("type") != "state":
                continue
            states += 1
            first_utc = first_utc or record.get("utc")
            last_utc = record.get("utc") or last_utc
            fix = record.get("fix")
            if isinstance(fix, int):
                fix_max = max(fix_max, fix)
            used = record.get("used")
            if isinstance(used, int):
                used_max = max(used_max, used)
            visible = record.get("visible")
            if isinstance(visible, int):
                visible_max = max(visible_max, visible)
            for name, values in (record.get("systems") or {}).items():
                slot = systems.setdefault(str(name), {"visible": 0, "used": 0})
                if isinstance(values, dict):
                    slot["visible"] = max(slot["visible"], int(values.get("visible") or 0))
                    slot["used"] = max(slot["used"], int(values.get("used") or 0))
            for sat in record.get("satellites") or []:
                cn0 = sat.get("cn0")
                if isinstance(cn0, (int, float)) and 0.0 < float(cn0) <= 99.0:
                    cn0_values.append(float(cn0))
                if sat.get("eph") and sat.get("sys"):
                    eph_systems.add(str(sat.get("sys")))
    cn0_median = statistics.median(cn0_values) if cn0_values else None
    cn0_max = max(cn0_values) if cn0_values else None
    return {
        "states": states,
        "first_utc": first_utc,
        "last_utc": last_utc,
        "fix_max": fix_max,
        "used_max": used_max,
        "visible_max": visible_max,
        "systems": systems,
        "eph_systems": sorted(eph_systems),
        "cn0_median_dbhz": round(cn0_median, 2) if cn0_median is not None else None,
        "cn0_max_dbhz": round(cn0_max, 2) if cn0_max is not None else None,
        "rf_effective": bool(cn0_max is not None and cn0_max >= min_cn0),
    }


def _one_line(summary: dict) -> str:
    if not summary.get("connected"):
        return f"phone sidecar: not connected ({summary.get('status', 'no_device')})"
    systems = " ".join(
        f"{name}={vals.get('used', 0)}/{vals.get('visible', 0)}"
        for name, vals in sorted((summary.get("systems") or {}).items())
    )
    return (
        f"phone sidecar: rf_effective={summary.get('rf_effective')} "
        f"C/N0 med={summary.get('cn0_median_dbhz')} max={summary.get('cn0_max_dbhz')} "
        f"used={summary.get('used_max')}/{summary.get('visible_max')} "
        f"eph={','.join(summary.get('eph_systems') or []) or '-'} "
        f"[{systems or 'no sats'}]"
    )


def snapshot(
    serial: str,
    seconds: float,
    tag: str,
    workdir: Path,
    min_cn0: float = 38.0,
) -> dict:
    run_adb(serial, "shell", "am", "force-stop", PACKAGE, timeout=20.0)
    run_adb(serial, "logcat", "-c", timeout=20.0)
    started = run_adb(
        serial,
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
        timeout=40.0,
    )
    if started.returncode != 0:
        return {
            "connected": True,
            "status": "start_failed",
            "serial": serial,
            "tag": tag,
            "error": (started.stderr or started.stdout).strip()[:300],
        }
    time.sleep(max(0.0, seconds))
    run_adb(serial, "shell", "am", "start", "-W", "-n", ACTIVITY, "-a", ACTION_STOP, timeout=30.0)
    time.sleep(1.5)
    shutil.rmtree(workdir, ignore_errors=True)
    workdir.mkdir(parents=True, exist_ok=True)
    run_adb(serial, "pull", PHONE_LOGS, str(workdir), timeout=180.0)
    session = find_session(workdir, tag)
    if session is None:
        return {
            "connected": True,
            "status": "no_session",
            "serial": serial,
            "tag": tag,
        }
    summary = summarize_session(session, min_cn0=min_cn0)
    summary.update(
        {
            "connected": True,
            "status": "ok",
            "serial": serial,
            "tag": tag,
            "session": session.name,
            "seconds": seconds,
            "collected_at": datetime.now(UTC).isoformat(),
        }
    )
    return summary


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Mi 10 GNSScope sidecar RF monitor")
    parser.add_argument("--serial", help="adb serial (default: first online device)")
    parser.add_argument("--seconds", type=float, default=15.0)
    parser.add_argument(
        "--watch", action="store_true", help="repeat snapshots until interrupted"
    )
    parser.add_argument("--interval", type=float, default=30.0)
    parser.add_argument("--count", type=int, default=1, help="number of snapshots")
    parser.add_argument("--min-cn0", type=float, default=38.0)
    parser.add_argument("--json-out", type=Path)
    parser.add_argument("--out-dir", type=Path, help="keep pulled NDJSON here")
    parser.add_argument("--log", type=Path, help="summarize an existing pulled log dir")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.log is not None:
        session = find_session(args.log)
        if session is None:
            payload = {"connected": False, "status": "no_session"}
            print(_one_line(payload))
            return 0
        payload = summarize_session(session, args.min_cn0)
        payload.update({"connected": True, "status": "ok", "session": session.name})
        print(_one_line(payload))
        if args.json_out:
            args.json_out.parent.mkdir(parents=True, exist_ok=True)
            args.json_out.write_text(
                json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
            )
        return 0

    serial = detect_serial(args.serial)
    if serial is None:
        payload = {
            "connected": False,
            "status": "no_device",
            "collected_at": datetime.now(UTC).isoformat(),
        }
        print(_one_line(payload))
        if args.json_out:
            args.json_out.parent.mkdir(parents=True, exist_ok=True)
            args.json_out.write_text(
                json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
            )
        return 0

    count = -1 if args.watch else max(1, args.count)
    index = 0
    last_payload: dict = {}
    root = args.out_dir or Path(tempfile.mkdtemp(prefix="phone_sidecar_"))
    try:
        while count < 0 or index < count:
            stamp = datetime.now(UTC).strftime("%Y%m%d_%H%M%S")
            tag = f"sidecar_{stamp}_{index:02d}"
            payload = snapshot(
                serial,
                args.seconds,
                tag,
                root / tag,
                min_cn0=args.min_cn0,
            )
            last_payload = payload
            print(_one_line(payload))
            if args.json_out:
                args.json_out.parent.mkdir(parents=True, exist_ok=True)
                args.json_out.write_text(
                    json.dumps(payload, ensure_ascii=False, indent=2) + "\n",
                    encoding="utf-8",
                )
            index += 1
            if count < 0 or index < count:
                time.sleep(max(0.0, args.interval))
    except KeyboardInterrupt:
        pass
    return 0 if last_payload.get("connected") else 0


if __name__ == "__main__":
    raise SystemExit(main())
