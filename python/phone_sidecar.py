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
from pathlib import Path, PurePosixPath

PACKAGE = "io.github.addxemmm.gnsscope"
ACTIVITY = f"{PACKAGE}/.MainActivity"
ACTION_START = "io.github.addxemmm.gnsscope.action.START"
ACTION_STOP = "io.github.addxemmm.gnsscope.action.STOP"
ACTION_CLEAR_AIDING = "io.github.addxemmm.gnsscope.action.CLEAR_AIDING"
PHONE_LOGS = "/sdcard/Android/data/io.github.addxemmm.gnsscope/files/logs"

ADR_STATE_VALID = 1
ADR_STATE_RESET = 2
ADR_STATE_CYCLE_SLIP = 4
MAX_TARGET_CANDIDATES = 5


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


def _session_started(path: Path) -> str:
    """UTC string from the first session_start record, or '' when absent."""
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
                    return str(record.get("utc") or "")
    except OSError:
        return ""
    return ""


def find_session(log_dir: Path, tag: str | None = None) -> Path | None:
    files = [path for path in log_dir.rglob("*.ndjson") if path.is_file()]
    if not files:
        return None
    # adb pull resets mtimes, so the session_start header decides freshness;
    # the filename stamp (session_YYYYMMDD_HHMMSS.ndjson) breaks ties.
    def newest(paths: list[Path]) -> Path:
        return max(paths, key=lambda path: (_session_started(path), path.name))

    if tag:
        matches = [path for path in files if _session_tag(path) == tag]
        return newest(matches) if matches else None
    return newest(files)


def _number(value: object) -> float | None:
    if isinstance(value, (int, float)) and not isinstance(value, bool):
        return float(value)
    return None


def summarize_session(path: Path, min_cn0: float = 38.0) -> dict:
    states = 0
    fix_max = 0
    used_max = 0
    visible_max = 0
    cn0_values: list[float] = []
    systems: dict[str, dict[str, int]] = {}
    eph_systems: set[str] = set()
    measurement_epochs = 0
    agc_values: list[float] = []
    cycle_slips = 0
    first_utc = None
    last_utc = None
    with path.open(encoding="utf-8", errors="replace") as handle:
        for line in handle:
            try:
                record = json.loads(line)
            except json.JSONDecodeError:
                continue
            if record.get("type") == "measurement":
                measurement_epochs += 1
                agc = _number(record.get("agc_db"))
                if agc is not None:
                    agc_values.append(agc)
                for sat in record.get("sats") or []:
                    if not isinstance(sat, dict):
                        continue
                    sat_agc = _number(sat.get("agc_db"))
                    if sat_agc is not None:
                        agc_values.append(sat_agc)
                    adr = sat.get("adr_state")
                    if (
                        isinstance(adr, int)
                        and not isinstance(adr, bool)
                        and adr & ADR_STATE_VALID
                        and adr & (ADR_STATE_CYCLE_SLIP | ADR_STATE_RESET)
                    ):
                        cycle_slips += 1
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
    agc_median = statistics.median(agc_values) if agc_values else None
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
        "measurement_epochs": measurement_epochs,
        "agc_median_db": round(agc_median, 2) if agc_median is not None else None,
        "agc_min_db": round(min(agc_values), 2) if agc_values else None,
        "agc_max_db": round(max(agc_values), 2) if agc_values else None,
        "cycle_slip_count": cycle_slips,
    }


def _one_line(summary: dict) -> str:
    if not summary.get("connected"):
        return f"phone sidecar: not connected ({summary.get('status', 'no_device')})"
    systems = " ".join(
        f"{name}={vals.get('used', 0)}/{vals.get('visible', 0)}"
        for name, vals in sorted((summary.get("systems") or {}).items())
    )
    line = (
        f"phone sidecar: rf_effective={summary.get('rf_effective')} "
        f"C/N0 med={summary.get('cn0_median_dbhz')} max={summary.get('cn0_max_dbhz')} "
        f"used={summary.get('used_max')}/{summary.get('visible_max')} "
        f"eph={','.join(summary.get('eph_systems') or []) or '-'} "
        f"[{systems or 'no sats'}]"
    )
    if summary.get("measurement_epochs"):
        line += (
            f" meas={summary['measurement_epochs']}"
            f" agc={summary.get('agc_median_db')}dB"
            f" slips={summary.get('cycle_slip_count')}"
        )
    return line


def _remote_sessions(serial: str, timeout: float = 20.0) -> list[str] | None:
    """List device-side session NDJSON paths, newest first (None when ls fails)."""
    listing = run_adb(
        serial, "shell", "ls", "-t", f"{PHONE_LOGS}/*.ndjson", timeout=timeout
    )
    if listing.returncode != 0:
        return None
    names: list[str] = []
    seen: set[str] = set()
    lines = [line.strip() for line in (listing.stdout or "").splitlines() if line.strip()]
    for line in lines:
        name = PurePosixPath(line).name
        if not name.endswith(".ndjson") or name in seen:
            continue
        seen.add(name)
        names.append(f"{PHONE_LOGS}/{name}")
    if lines and not names:
        # Some Android ls builds print an error on stdout with rc=0.
        return None
    return names


def _pull_remote_session(
    serial: str, remote_path: str, workdir: Path
) -> Path | None:
    name = PurePosixPath(remote_path).name
    if not name.endswith(".ndjson"):
        return None
    local = workdir / name
    local.unlink(missing_ok=True)
    pulled = run_adb(serial, "pull", remote_path, str(local), timeout=90.0)
    if pulled.returncode != 0 or not local.is_file():
        local.unlink(missing_ok=True)
        return None
    return local


def _pull_all_sessions(serial: str, tag: str, workdir: Path) -> Path | None:
    """Fallback used only when targeted listing or targeted pulls fail."""
    pulled = run_adb(serial, "pull", PHONE_LOGS, str(workdir), timeout=180.0)
    if pulled.returncode != 0:
        return None
    return find_session(workdir, tag)


def _pull_session(
    serial: str,
    tag: str,
    workdir: Path,
    before: list[str] | None = None,
) -> Path | None:
    """Pull only the new session NDJSON matching *tag* (full pull on failure)."""
    after = _remote_sessions(serial)
    if after is None:
        return _pull_all_sessions(serial, tag, workdir)
    candidates: list[str] = []
    if before is not None:
        candidates.extend(path for path in after if path not in before)
        candidates.extend(path for path in after if path in before)
    else:
        candidates.extend(after)
    ordered: list[str] = []
    seen: set[str] = set()
    for path in candidates:
        if path not in seen:
            seen.add(path)
            ordered.append(path)
    pulled_any = False
    for remote_path in ordered[:MAX_TARGET_CANDIDATES]:
        local = _pull_remote_session(serial, remote_path, workdir)
        if local is None:
            continue
        pulled_any = True
        if _session_tag(local) == tag:
            return local
        local.unlink(missing_ok=True)
    if ordered and not pulled_any:
        return _pull_all_sessions(serial, tag, workdir)
    return None


def _device_has_fix(serial: str, min_used: int = 4) -> bool:
    """Best-effort peek at the newest device-side session for a usable fix."""
    listing = run_adb(serial, "shell", "ls", "-t", PHONE_LOGS, timeout=20.0)
    if listing.returncode != 0:
        return False
    names = [
        name.strip()
        for name in (listing.stdout or "").splitlines()
        if name.strip().endswith(".ndjson")
    ]
    if not names:
        return False
    tail = run_adb(serial, "shell", "tail", "-n", "30", f"{PHONE_LOGS}/{names[0]}", timeout=20.0)
    if tail.returncode != 0:
        return False
    for line in (tail.stdout or "").splitlines():
        try:
            record = json.loads(line)
        except json.JSONDecodeError:
            continue
        if record.get("type") == "state" and int(record.get("used") or 0) >= min_used:
            return True
    return False


def snapshot(
    serial: str,
    seconds: float,
    tag: str,
    workdir: Path,
    min_cn0: float = 38.0,
    clear_aiding: bool = False,
    raw_meas: bool = False,
    full_fix_timeout: float | None = None,
) -> dict:
    run_adb(serial, "shell", "am", "force-stop", PACKAGE, timeout=20.0)
    run_adb(serial, "logcat", "-c", timeout=20.0)
    if clear_aiding:
        cleared = run_adb(
            serial,
            "shell",
            "am",
            "start",
            "-W",
            "-n",
            ACTIVITY,
            "-a",
            ACTION_CLEAR_AIDING,
            timeout=30.0,
        )
        if cleared.returncode != 0:
            return {
                "connected": True,
                "status": "clear_aiding_failed",
                "serial": serial,
                "tag": tag,
                "clear_aiding": True,
                "error": (cleared.stderr or cleared.stdout).strip()[:300],
            }
    start_args = [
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
    if raw_meas:
        start_args += ["--ez", "raw_meas", "true"]
    started = run_adb(serial, *start_args, timeout=40.0)
    if started.returncode != 0:
        return {
            "connected": True,
            "status": "start_failed",
            "serial": serial,
            "tag": tag,
            "clear_aiding": clear_aiding,
            "raw_meas": raw_meas,
            "error": (started.stderr or started.stdout).strip()[:300],
        }
    started_at = time.monotonic()
    before = _remote_sessions(serial)
    min_end = started_at + max(0.0, seconds)
    end = min_end
    fix_acquired = False
    fix_wait_s: float | None = None
    if full_fix_timeout is not None and full_fix_timeout > 0:
        end = started_at + max(seconds, full_fix_timeout)
        poll_end = started_at + full_fix_timeout
        while time.monotonic() < poll_end:
            if _device_has_fix(serial):
                fix_acquired = True
                fix_wait_s = round(time.monotonic() - started_at, 1)
                end = max(min_end, time.monotonic() + 2.0)
                break
            time.sleep(min(5.0, max(0.0, poll_end - time.monotonic())))
    time.sleep(max(0.0, end - time.monotonic()))
    run_adb(serial, "shell", "am", "start", "-W", "-n", ACTIVITY, "-a", ACTION_STOP, timeout=30.0)
    time.sleep(1.5)
    shutil.rmtree(workdir, ignore_errors=True)
    workdir.mkdir(parents=True, exist_ok=True)
    session = _pull_session(serial, tag, workdir, before)
    if session is None:
        return {
            "connected": True,
            "status": "no_session",
            "serial": serial,
            "tag": tag,
            "clear_aiding": clear_aiding,
            "raw_meas": raw_meas,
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
            "clear_aiding": clear_aiding,
            "raw_meas": raw_meas,
            "full_fix_timeout": full_fix_timeout,
            "fix_acquired": fix_acquired,
            "fix_wait_s": fix_wait_s,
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
    parser.add_argument("--tag", help="session tag passed to ACTION_START")
    parser.add_argument(
        "--clear-aiding",
        action="store_true",
        help="send ACTION_CLEAR_AIDING (gps delete_aiding_data) before starting",
    )
    parser.add_argument(
        "--raw-meas",
        action="store_true",
        help="pass --ez raw_meas true so GnssMeasurement NDJSON is recorded",
    )
    parser.add_argument(
        "--full-fix-timeout",
        type=float,
        default=None,
        help="keep capturing until a 3D fix appears, at most this many seconds",
    )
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
            if args.tag:
                tag = args.tag if count == 1 else f"{args.tag}_{index}"
            else:
                tag = f"sidecar_{stamp}_{index:02d}"
            payload = snapshot(
                serial,
                args.seconds,
                tag,
                root / tag,
                min_cn0=args.min_cn0,
                clear_aiding=args.clear_aiding,
                raw_meas=args.raw_meas,
                full_fix_timeout=args.full_fix_timeout,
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
