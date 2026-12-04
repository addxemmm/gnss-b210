#!/usr/bin/env python3
"""Unattended shielded-box regression suite for the GNSS-B210 rig (default NO_TX).

The suite defaults to ``--dry-run``: it prints the deterministic case matrix and
writes the HTML/Markdown/dual-RX reports without a single HTTP call, serial
read, ADB command or RF transmission.  A real batch requires both ``--execute``
and ``--confirm-shielded-bench``.

Safety guards, in order:

1. ``bench_preflight`` must confirm ``fpga_md5``, ``usb3_5000m`` and ``no_tx``
   (plus every other blocking check) before the first TX.
2. Every case is issued inside ``try`` and always stopped in ``finally`` with a
   ``pgrep -a gnss-tx`` verification, even when a probe raises.
3. ``--max-consecutive-failures`` (default 2) aborts the remaining matrix with
   ``stopped_early``/``stop_reason`` instead of burning the bench on a broken
   link.
4. A stop that cannot be verified aborts the suite immediately.

All hardware, HTTP and probe entry points are injected (``SuiteRunner`` hooks),
so unit tests exercise every branch without touching COM5, ADB or the radio.
"""

from __future__ import annotations

import argparse
import html
import json
import subprocess
import sys
import time
import urllib.error
import urllib.request
import uuid
from dataclasses import dataclass
from datetime import UTC, datetime
from pathlib import Path
from typing import Any, Callable

import bench_preflight
import dual_rx_report

DEFAULT_BASE_URL = "http://127.0.0.1:8080"
DEFAULT_OUT_DIR = Path("out/bench_suite")
BENCH_LAT = 39.9042
BENCH_LON = 116.4074
BENCH_ALT = 50.0
SAMPLE_SECONDS = 30.0
REQUIRED_PREFLIGHT = ("fpga_md5", "usb3_5000m", "no_tx")
PYTHON_DIR = Path(__file__).resolve().parent

# RF parameters pinned per signal so a suite run never inherits whatever the
# web console last saved.  Values mirror backend/app/services/defaults.py.
SIGNAL_RF: dict[str, dict[str, float]] = {
    "GPS L1 C/A": {"fs": 2_500_000.0, "cn0": 45.0, "gain": 45.0},
    "BeiDou B1I": {"fs": 4_092_000.0, "cn0": 50.0, "gain": 45.0},
    "Galileo E1": {"fs": 5_000_000.0, "cn0": 45.0, "gain": 45.0},
    "GLONASS G1 C/A": {"fs": 10_000_000.0, "cn0": 50.0, "gain": 45.0},
    "Multi L1 (GPS+GAL)": {"fs": 5_000_000.0, "cn0": 45.0, "gain": 45.0},
    "Multi Wideband (BDS+GPS+GAL)": {"fs": 20_460_000.0, "cn0": 45.0, "gain": 89.75},
}


@dataclass(frozen=True)
class Case:
    """One deterministic ``POST /api/v1/quick/start`` scenario."""

    name: str
    signal: str
    payload: dict[str, Any]
    description: str = ""


def _payload(
    name: str,
    signal: str,
    duration_s: float,
    extra: dict[str, Any] | None = None,
) -> dict[str, Any]:
    rf = SIGNAL_RF[signal]
    payload: dict[str, Any] = {
        "mode": "static",
        "name": f"m17_2_{name}",
        "signal": signal,
        "lat": BENCH_LAT,
        "lon": BENCH_LON,
        "alt": BENCH_ALT,
        "duration_s": duration_s,
        "fs": rf["fs"],
        "cn0": rf["cn0"],
        "gain": rf["gain"],
        "loop": True,
        "tx": True,
    }
    payload.update(extra or {})
    return payload


def _case(
    name: str,
    signal: str,
    duration_s: float,
    extra: dict[str, Any] | None = None,
    description: str = "",
) -> Case:
    return Case(name, signal, _payload(name, signal, duration_s, extra), description)


_SMOKE = [
    _case("gps_l1ca", "GPS L1 C/A", 60.0, description="baseline L1 C/A"),
    _case(
        "multi_wideband",
        "Multi Wideband (BDS+GPS+GAL)",
        60.0,
        description="20.46 Msps wideband baseline",
    ),
]

_STANDARD = [
    _case("gps_l1ca", "GPS L1 C/A", 90.0, description="baseline L1 C/A"),
    _case("bds_b1i", "BeiDou B1I", 90.0, description="B1I constellation"),
    _case("gal_e1", "Galileo E1", 90.0, description="E1-B/E1-C"),
    _case("glo_g1", "GLONASS G1 C/A", 90.0, description="FDMA G1"),
    _case("multi_l1", "Multi L1 (GPS+GAL)", 90.0, description="shared 1575.42 MHz L1"),
    _case(
        "multi_wideband",
        "Multi Wideband (BDS+GPS+GAL)",
        90.0,
        description="20.46 Msps wideband",
    ),
]

_IMPAIRMENTS = [
    _case(
        "atmo_off",
        "GPS L1 C/A",
        90.0,
        {"iono_model": "off", "tropo_model": "off"},
        description="atmosphere models disabled",
    ),
    _case(
        "atmo_on",
        "GPS L1 C/A",
        90.0,
        {"iono_model": "klobuchar", "tropo_model": "saastamoinen"},
        description="Klobuchar + Saastamoinen",
    ),
    _case(
        "urban_canyon",
        "GPS L1 C/A",
        90.0,
        {
            "elev_cn0_model": "hemisphere",
            "mask_sectors": ["330:30:40", "150:210:35"],
        },
        description="hemisphere C/N0 and two azimuth masks",
    ),
    _case(
        "jammer_band",
        "GPS L1 C/A",
        90.0,
        {"jammers": ["band:0:18:45:65"]},
        description="18 dB J/S band jammer from 45-65 s",
    ),
]

PROFILES: dict[str, list[Case]] = {
    "smoke": _SMOKE,
    "standard": _STANDARD,
    "impairments": _IMPAIRMENTS,
    "full": _STANDARD + _IMPAIRMENTS,
}


def utc_now() -> str:
    return datetime.now(UTC).isoformat()


# ---------------------------------------------------------------------------
# Default hardware/HTTP adapters (never used in --dry-run)
# ---------------------------------------------------------------------------


def _http_json(
    base_url: str,
    method: str,
    path: str,
    payload: dict[str, Any] | None = None,
    timeout: float = 30.0,
) -> dict[str, Any]:
    body = None if payload is None else json.dumps(payload).encode("utf-8")
    request = urllib.request.Request(
        f"{base_url.rstrip('/')}{path}",
        data=body,
        method=method,
        headers={"Content-Type": "application/json"},
    )
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            return json.loads(response.read().decode("utf-8"))
    except urllib.error.HTTPError as exc:
        detail = exc.read().decode("utf-8", "replace")
        raise RuntimeError(f"{method} {path} -> HTTP {exc.code}: {detail}") from exc


def _ssh_text(alias: str, command: str, timeout: float = 30.0) -> str:
    proc = subprocess.run(
        ["ssh", alias, command],
        text=True,
        encoding="utf-8",
        errors="replace",
        capture_output=True,
        timeout=timeout,
    )
    return (proc.stdout or "") + (proc.stderr or "")


def _run_script(script: str, argv: list[str], output: Path) -> dict[str, Any]:
    proc = subprocess.run(
        [sys.executable, str(PYTHON_DIR / script), *argv],
        text=True,
        encoding="utf-8",
        errors="replace",
        capture_output=True,
        timeout=600.0,
    )
    if proc.returncode != 0 or not output.is_file():
        tail = (proc.stderr or proc.stdout or "").strip().splitlines()[-3:]
        raise RuntimeError(f"{script} failed (rc={proc.returncode}): {' | '.join(tail)}")
    return json.loads(output.read_text(encoding="utf-8"))


def _default_ub482_probe(
    case: Case,
    case_dir: Path,
    serial: str,
    sample_s: float,
) -> dict[str, Any]:
    capture = case_dir / "ub482.nmea"
    output = case_dir / "ub482.json"
    argv = [
        "ub482",
        "--serial",
        serial,
        "--seconds",
        f"{sample_s:g}",
        "--cold-reset",
        "--bestvel",
        "--save",
        str(capture),
        "--json-out",
        str(output),
        "--expect-lat",
        f"{case.payload['lat']:g}",
        "--expect-lon",
        f"{case.payload['lon']:g}",
        "--expect-alt",
        f"{case.payload['alt']:g}",
    ]
    return _run_script("receiver_probe.py", argv, output)


def _default_phone_probe(
    case: Case,
    case_dir: Path,
    serial: str | None,
    sample_s: float,
) -> dict[str, Any]:
    output = case_dir / "phone.json"
    argv = [
        "--clear-aiding",
        "--raw-meas",
        "--seconds",
        f"{sample_s:g}",
        "--json-out",
        str(output),
    ]
    if serial:
        argv += ["--serial", serial]
    return _run_script("phone_sidecar.py", argv, output)


def _default_obs_quality(case: Case, case_dir: Path) -> dict[str, Any] | None:
    capture = case_dir / "ub482.nmea"
    if not capture.is_file():
        return None
    output = case_dir / "obs_quality.json"
    return _run_script(
        "obs_quality.py", ["--replay", str(capture), "--json-out", str(output)], output
    )


def build_default_hooks(
    base_url: str = DEFAULT_BASE_URL,
    ssh: str = "gnss-b210",
    serial: str = "COM5",
    phone_serial: str | None = None,
    sample_s: float = SAMPLE_SECONDS,
) -> dict[str, Callable[..., Any]]:
    """Real adapters; only used when ``--execute --confirm-shielded-bench``."""

    def preflight() -> dict[str, Any]:
        return bench_preflight.run_preflight(bench_preflight.Runners(ssh=ssh, serial=serial))

    def start(payload: dict[str, Any]) -> dict[str, Any]:
        doc = _http_json(base_url, "POST", "/api/v1/quick/start", payload)
        if "detail" in doc or "id" not in doc:
            raise RuntimeError(f"quick start rejected: {doc}")
        return doc

    def stop() -> dict[str, Any]:
        return _http_json(base_url, "POST", "/api/v1/quick/stop")

    def status() -> dict[str, Any]:
        return _http_json(base_url, "GET", "/api/v1/quick/status")

    def verify_no_tx(timeout: float = 30.0) -> bool:
        deadline = time.monotonic() + timeout
        while time.monotonic() <= deadline:
            if not _ssh_text(ssh, "pgrep -a gnss-tx || true").strip():
                return True
            time.sleep(1.0)
        return False

    def ub482(case: Case, case_dir: Path) -> dict[str, Any]:
        return _default_ub482_probe(case, case_dir, serial, sample_s)

    def phone(case: Case, case_dir: Path) -> dict[str, Any]:
        return _default_phone_probe(case, case_dir, phone_serial, sample_s)

    def obs_quality(case: Case, case_dir: Path) -> dict[str, Any] | None:
        return _default_obs_quality(case, case_dir)

    return {
        "preflight_fn": preflight,
        "start_tx_fn": start,
        "stop_tx_fn": stop,
        "status_fn": status,
        "verify_no_tx_fn": verify_no_tx,
        "probe_ub482_fn": ub482,
        "probe_phone_fn": phone,
        "obs_quality_fn": obs_quality,
    }


# ---------------------------------------------------------------------------
# Evaluation helpers
# ---------------------------------------------------------------------------


def _as_int(value: Any) -> int | None:
    if value is None or isinstance(value, bool):
        return None
    try:
        return int(value)
    except (TypeError, ValueError):
        return None


def _metric(doc: dict[str, Any] | None, key: str) -> int:
    if not doc:
        return 0
    for source in (doc.get("session") or {}, doc):
        value = _as_int(source.get(key))
        if value is not None:
            return value
    return 0


def _mean(values: list[float]) -> float | None:
    return round(sum(values) / len(values), 2) if values else None


def _max(values: list[float]) -> float | None:
    return round(max(values), 2) if values else None


def _normalize_ub482(data: dict[str, Any] | None) -> dict[str, Any] | None:
    if not data:
        return None
    row = dual_rx_report.summarize_ub482(data)
    row["passed"] = bool(data.get("passed", row.get("passed")))
    return row


def _normalize_phone(data: dict[str, Any] | None) -> dict[str, Any] | None:
    if not data:
        return None
    row = dual_rx_report.summarize_phone(data)
    row["passed"] = bool(data.get("passed", row.get("passed")))
    return row


def _receiver_summary(rows: list[dict[str, Any]], kind: str) -> dict[str, Any]:
    cn0_key = "cn0_max_dbhz"
    used_key = "used_svs" if kind == "phone" else None
    error_key = "error_3d_m"
    return {
        "probed": len(rows),
        "passed": sum(1 for row in rows if row.get("passed")),
        "cn0_max_dbhz": _mean(
            [float(row[cn0_key]) for row in rows if row.get(cn0_key) is not None]
        ),
        "error_3d_max_m": _max(
            [float(row[error_key]) for row in rows if row.get(error_key) is not None]
        ),
        "used_svs_max": _max(
            [float(row["used_svs"]) for row in rows if row.get("used_svs") is not None]
        )
        if kind == "phone"
        else None,
    }


def _preflight_blockers(report: dict[str, Any] | None) -> list[str]:
    report = report or {}
    checks = {str(c.get("id")): c for c in report.get("checks") or [] if isinstance(c, dict)}
    blockers = {str(item) for item in report.get("blocking") or []}
    if report.get("ok") is False and not blockers:
        blockers.add("preflight_not_ok")
    if report.get("ok") is False:
        for check_id, check in checks.items():
            if check.get("required", True) and not check.get("ok"):
                blockers.add(check_id)
    for check_id in REQUIRED_PREFLIGHT:
        check = checks.get(check_id)
        if check is None:
            blockers.add(f"missing:{check_id}")
        elif not check.get("ok"):
            blockers.add(check_id)
    return sorted(blockers)


# ---------------------------------------------------------------------------
# Suite runner
# ---------------------------------------------------------------------------


class SuiteRunner:
    """Executes one profile against injected TX/probe hooks."""

    def __init__(
        self,
        *,
        preflight_fn: Callable[[], dict[str, Any]],
        start_tx_fn: Callable[[dict[str, Any]], dict[str, Any]],
        stop_tx_fn: Callable[[], dict[str, Any]],
        verify_no_tx_fn: Callable[[], bool],
        probe_ub482_fn: Callable[[Case, Path], dict[str, Any] | None] | None = None,
        probe_phone_fn: Callable[[Case, Path], dict[str, Any] | None] | None = None,
        obs_quality_fn: Callable[[Case, Path], dict[str, Any] | None] | None = None,
        status_fn: Callable[[], dict[str, Any]] | None = None,
        sleep_fn: Callable[[float], None] = time.sleep,
        settle_s: float = 0.0,
        max_consecutive_failures: int = 2,
        dual_rx_json: Path | None = None,
    ):
        if max_consecutive_failures < 1:
            raise ValueError("max_consecutive_failures must be >= 1")
        self.preflight_fn = preflight_fn
        self.start_tx_fn = start_tx_fn
        self.stop_tx_fn = stop_tx_fn
        self.verify_no_tx_fn = verify_no_tx_fn
        self.probe_ub482_fn = probe_ub482_fn
        self.probe_phone_fn = probe_phone_fn
        self.obs_quality_fn = obs_quality_fn
        self.status_fn = status_fn
        self.sleep_fn = sleep_fn
        self.settle_s = settle_s
        self.max_consecutive_failures = max_consecutive_failures
        self.dual_rx_json = Path(dual_rx_json) if dual_rx_json is not None else None

    # -- one case --------------------------------------------------------
    def run_case(self, case: Case, case_dir: Path) -> dict[str, Any]:
        case_dir.mkdir(parents=True, exist_ok=True)
        started_utc = utc_now()
        begin = time.monotonic()
        record: dict[str, Any] = {
            "name": case.name,
            "signal": case.signal,
            "description": case.description,
            "payload": dict(case.payload),
            "status": "failed",
            "passed": False,
            "started_utc": started_utc,
            "elapsed_s": 0.0,
            "session": None,
            "metrics": {"underflows": None, "source_stalls": None},
            "ub482": None,
            "phone": None,
            "obs_quality": None,
            "failures": [],
            "reason": None,
            "stop": {"ok": None, "no_tx": None, "error": None},
        }
        failures: list[str] = record["failures"]
        start_doc: dict[str, Any] | None = None
        start_attempted = False
        try:
            start_attempted = True
            start_doc = self.start_tx_fn(dict(case.payload))
            record["session"] = {
                key: start_doc.get(key) for key in ("id", "state", "signal", "message")
            }
            if start_doc.get("state") in {"failed", "stopped"}:
                failures.append(f"start_state:{start_doc.get('state')}")
            if self.settle_s:
                self.sleep_fn(self.settle_s)

            telemetry: dict[str, Any] = dict(start_doc)
            if self.status_fn is not None:
                try:
                    telemetry.update(self.status_fn() or {})
                except Exception as exc:  # telemetry must not hide the TX stop
                    failures.append(f"status_error:{exc}")
            record["metrics"] = {
                "underflows": _metric(telemetry, "underflows"),
                "source_stalls": _metric(telemetry, "source_stalls"),
            }
            if record["metrics"]["underflows"]:
                failures.append(f"underflows:{record['metrics']['underflows']}")
            if record["metrics"]["source_stalls"]:
                failures.append(f"source_stalls:{record['metrics']['source_stalls']}")

            for key, probe in (
                ("ub482", self.probe_ub482_fn),
                ("phone", self.probe_phone_fn),
                ("obs_quality", self.obs_quality_fn),
            ):
                if probe is None:
                    continue
                try:
                    result = probe(case, case_dir)
                except Exception as exc:
                    failures.append(f"{key}_error:{exc}")
                    continue
                if key == "ub482":
                    record["ub482"] = _normalize_ub482(result)
                elif key == "phone":
                    record["phone"] = _normalize_phone(result)
                else:
                    record["obs_quality"] = result
                if isinstance(result, dict) and result.get("passed") is False:
                    failures.append(f"{key}_failed")
        except Exception as exc:
            record["reason"] = f"start_error: {exc}"
            failures.append(f"start_error:{exc}")
        finally:
            if start_attempted:
                try:
                    stop_doc = self.stop_tx_fn() or {}
                    record["stop"]["ok"] = stop_doc.get("stopped", True) is not False
                except Exception as exc:
                    record["stop"]["ok"] = False
                    record["stop"]["error"] = str(exc)
                try:
                    record["stop"]["no_tx"] = bool(self.verify_no_tx_fn())
                except Exception as exc:
                    record["stop"]["no_tx"] = False
                    record["stop"]["error"] = record["stop"]["error"] or str(exc)
                # ``pgrep`` is authoritative: a stop that reports "no session"
                # is benign when nothing is transmitting, but an unverified stop
                # is a hard suite abort.
                if record["stop"]["no_tx"] is False:
                    failures.append("no_tx_unverified")
                    if not record["stop"]["ok"]:
                        failures.append("stop_tx_failed")

        record["elapsed_s"] = round(time.monotonic() - begin, 2)
        record["passed"] = not failures
        record["status"] = "passed" if record["passed"] else "failed"
        if record["reason"] is None and failures:
            record["reason"] = "; ".join(failures)
        return record

    # -- whole profile ---------------------------------------------------
    def run(
        self,
        profile: str,
        out_dir: Path,
        *,
        dry_run: bool = False,
        cases: list[Case] | None = None,
    ) -> dict[str, Any]:
        selected = list(cases if cases is not None else PROFILES.get(profile, []))
        if not selected:
            raise ValueError(f"unknown or empty profile: {profile}")
        out_dir = Path(out_dir)
        out_dir.mkdir(parents=True, exist_ok=True)
        run_id = (
            f"bench_{profile}_{datetime.now(UTC).strftime('%Y%m%dT%H%M%SZ')}_"
            f"{uuid.uuid4().hex[:6]}"
        )
        doc: dict[str, Any] = {
            "schema": 1,
            "run_id": run_id,
            "generated_utc": utc_now(),
            "profile": profile,
            "dry_run": dry_run,
            "ok": True,
            "aborted": False,
            "stopped_early": False,
            "stop_reason": None,
            "preflight": None,
            "cases": [],
            "summary": {},
            "artifacts": {},
        }

        if dry_run:
            for case in selected:
                doc["cases"].append(
                    {
                        "name": case.name,
                        "signal": case.signal,
                        "description": case.description,
                        "payload": dict(case.payload),
                        "status": "planned",
                        "passed": False,
                    }
                )
            return self._finalize(doc, out_dir)

        try:
            preflight = self.preflight_fn()
        except Exception as exc:  # never let a probe failure reach the TX path
            preflight = {"ok": False, "blocking": [f"preflight_error:{exc}"], "checks": []}
        doc["preflight"] = preflight
        blockers = _preflight_blockers(preflight)
        if blockers:
            doc["aborted"] = True
            doc["stopped_early"] = True
            doc["stop_reason"] = "preflight_blocked"
            doc["preflight_blockers"] = blockers
            for case in selected:
                doc["cases"].append(
                    {
                        "name": case.name,
                        "signal": case.signal,
                        "description": case.description,
                        "payload": dict(case.payload),
                        "status": "skipped",
                        "passed": False,
                        "reason": "preflight_blocked",
                    }
                )
            return self._finalize(doc, out_dir)

        consecutive = 0
        abort_reason: str | None = None
        for case in selected:
            if abort_reason is not None:
                doc["cases"].append(
                    {
                        "name": case.name,
                        "signal": case.signal,
                        "description": case.description,
                        "payload": dict(case.payload),
                        "status": "skipped",
                        "passed": False,
                        "reason": abort_reason,
                    }
                )
                continue
            record = self.run_case(case, out_dir / "cases" / case.name)
            doc["cases"].append(record)
            if record["passed"]:
                consecutive = 0
                continue
            consecutive += 1
            if record["stop"].get("no_tx") is False:
                abort_reason = "stop_tx_failed"
            elif consecutive >= self.max_consecutive_failures:
                abort_reason = "consecutive_failures_limit"

        if abort_reason is not None:
            doc["aborted"] = True
            doc["stopped_early"] = True
            doc["stop_reason"] = abort_reason
        return self._finalize(doc, out_dir)

    # -- artifacts -------------------------------------------------------
    def _finalize(self, doc: dict[str, Any], out_dir: Path) -> dict[str, Any]:
        doc["summary"] = summarize(doc)
        doc["ok"] = doc["dry_run"] or (
            not doc["aborted"]
            and not doc["stopped_early"]
            and all(case["status"] == "passed" for case in doc["cases"])
        )
        results_path = out_dir / "bench_suite_results.json"
        html_path = out_dir / "bench_suite_report.html"
        md_path = out_dir / "bench_suite_report.md"
        dual_path = self.dual_rx_json or (out_dir / "dual_rx_latest.json")
        doc["artifacts"] = {
            "results_json": str(results_path),
            "html": str(html_path),
            "markdown": str(md_path),
            "dual_rx_json": str(dual_path),
        }
        # The dual payload is derived only from fields the endpoint publishes.
        dual = build_dual_rx(doc)
        dual_path.parent.mkdir(parents=True, exist_ok=True)
        _write_text(dual_path, json.dumps(dual, ensure_ascii=False, indent=2) + "\n")
        _write_text(
            md_path,
            render_markdown(doc),
        )
        _write_text(
            html_path,
            render_html(doc),
        )
        _write_text(results_path, json.dumps(doc, ensure_ascii=False, indent=2) + "\n")
        return doc


def _write_text(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")


# ---------------------------------------------------------------------------
# Summary + rendering
# ---------------------------------------------------------------------------


def summarize(doc: dict[str, Any]) -> dict[str, Any]:
    cases = doc.get("cases") or []
    executed = [c for c in cases if c.get("status") in {"passed", "failed"}]
    ub_rows = [c["ub482"] for c in executed if c.get("ub482")]
    phone_rows = [c["phone"] for c in executed if c.get("phone")]
    return {
        "total": len(cases),
        "executed": len(executed),
        "passed": sum(1 for c in executed if c.get("passed")),
        "failed": sum(1 for c in executed if not c.get("passed")),
        "skipped": sum(1 for c in cases if c.get("status") == "skipped"),
        "planned": sum(1 for c in cases if c.get("status") == "planned"),
        "ub482": _receiver_summary(ub_rows, "ub482"),
        "phone": _receiver_summary(phone_rows, "phone"),
        "underflows": sum(int((c.get("metrics") or {}).get("underflows") or 0) for c in executed),
        "source_stalls": sum(
            int((c.get("metrics") or {}).get("source_stalls") or 0) for c in executed
        ),
    }


def build_dual_rx(doc: dict[str, Any]) -> dict[str, Any]:
    cases = doc.get("cases") or []
    executed = [c for c in cases if c.get("status") in {"passed", "failed"}]
    summary = doc.get("summary") or summarize(doc)
    dual_cases = [
        {
            "name": case["name"],
            "signal": case.get("signal"),
            "status": case.get("status"),
            "passed": bool(case.get("passed")),
            "underflows": (case.get("metrics") or {}).get("underflows"),
            "source_stalls": (case.get("metrics") or {}).get("source_stalls"),
            "ub482": case.get("ub482"),
            "phone": case.get("phone"),
            "obs_quality": case.get("obs_quality"),
        }
        for case in cases
    ]
    return {
        "schema": 1,
        "available": bool(not doc.get("dry_run") and executed),
        "generated_utc": doc.get("generated_utc") or utc_now(),
        "run_id": doc.get("run_id"),
        "profile": doc.get("profile"),
        "dry_run": bool(doc.get("dry_run")),
        "cases": dual_cases,
        "summary": {
            "ub482": summary["ub482"],
            "phone": summary["phone"],
            "underflows": summary["underflows"],
            "source_stalls": summary["source_stalls"],
        },
        "tracks": {
            "truth": [
                {
                    "case": case["name"],
                    "lat": (case.get("payload") or {}).get("lat"),
                    "lon": (case.get("payload") or {}).get("lon"),
                    "alt_m": (case.get("payload") or {}).get("alt"),
                }
                for case in cases
            ],
            "ub482": [
                {
                    "case": case["name"],
                    "cn0_max_dbhz": (case.get("ub482") or {}).get("cn0_max_dbhz"),
                    "error_3d_m": (case.get("ub482") or {}).get("error_3d_m"),
                    "used_svs": (case.get("ub482") or {}).get("used_svs"),
                }
                for case in executed
            ],
            "phone": [
                {
                    "case": case["name"],
                    "cn0_max_dbhz": (case.get("phone") or {}).get("cn0_max_dbhz"),
                    "error_3d_m": (case.get("phone") or {}).get("error_3d_m"),
                    "used_svs": (case.get("phone") or {}).get("used_svs"),
                }
                for case in executed
            ],
        },
    }


def _fmt(value: Any, suffix: str = "") -> str:
    if value is None:
        return "-"
    return f"{value}{suffix}"


def _status_label(doc: dict[str, Any]) -> str:
    if doc.get("dry_run"):
        return "DRY-RUN"
    if doc.get("aborted"):
        return f"ABORTED ({doc.get('stop_reason')})"
    return "PASS" if doc.get("ok") else "FAIL"


def render_markdown(doc: dict[str, Any]) -> str:
    summary = doc.get("summary") or summarize(doc)
    ub = summary["ub482"]
    phone = summary["phone"]
    lines = [
        "# GNSS-B210 Shielded-Box Bench Suite",
        "",
        f"Run: `{doc.get('run_id')}`  ",
        f"Profile: **{doc.get('profile')}**  ",
        f"Generated: {doc.get('generated_utc')}  ",
        f"Status: **{_status_label(doc)}**",
        "",
        "## Summary",
        "",
        "| Metric | Value |",
        "|---|---:|",
        f"| Cases (total / executed / passed / failed / skipped) | "
        f"{summary['total']} / {summary['executed']} / {summary['passed']} / "
        f"{summary['failed']} / {summary['skipped']} |",
        f"| UB482 probes passed | {ub['passed']}/{ub['probed']} |",
        f"| Mi 10 probes passed | {phone['passed']}/{phone['probed']} |",
        f"| TX underflows | {summary['underflows']} |",
        f"| Source stalls | {summary['source_stalls']} |",
    ]
    if doc.get("preflight"):
        blockers = doc.get("preflight_blockers") or []
        lines += [
            "",
            "## Preflight",
            "",
            f"Blocking: {', '.join(blockers) if blockers else 'none'}",
        ]
        for check in doc["preflight"].get("checks") or []:
            if not isinstance(check, dict):
                continue
            state = "OK" if check.get("ok") else ("FAIL" if check.get("required", True) else "WARN")
            lines.append(f"- `{check.get('id')}` [{state}] {check.get('detail', '')}")
    lines += [
        "",
        "## Cases",
        "",
        "| Case | Signal | Status | UB482 | Mi 10 | Underflows | Stalls | Reason |",
        "|---|---|---|---:|---:|---:|---:|---|",
    ]
    for case in doc.get("cases") or []:
        ub482 = (case.get("ub482") or {}).get("passed")
        phone_row = (case.get("phone") or {}).get("passed")
        metrics = case.get("metrics") or {}
        lines.append(
            "| {name} | {signal} | {status} | {ub482} | {phone} | {uf} | {st} | {reason} |".format(
                name=case.get("name"),
                signal=case.get("signal"),
                status=case.get("status"),
                ub482="-" if ub482 is None else ("PASS" if ub482 else "FAIL"),
                phone="-" if phone_row is None else ("PASS" if phone_row else "FAIL"),
                uf=_fmt(metrics.get("underflows")),
                st=_fmt(metrics.get("source_stalls")),
                reason=(case.get("reason") or "-").replace("|", "\\|"),
            )
        )
    lines.append("")
    return "\n".join(lines)


def render_html(doc: dict[str, Any]) -> str:
    summary = doc.get("summary") or summarize(doc)
    ub = summary["ub482"]
    phone = summary["phone"]

    def esc(value: Any) -> str:
        return html.escape("-" if value is None else str(value))

    case_rows = []
    for case in doc.get("cases") or []:
        ub482 = (case.get("ub482") or {}).get("passed")
        phone_row = (case.get("phone") or {}).get("passed")
        metrics = case.get("metrics") or {}
        css = {"passed": "ok", "failed": "bad", "skipped": "warn", "planned": "muted"}.get(
            case.get("status"), "muted"
        )
        case_rows.append(
            "<tr>"
            f"<td>{esc(case.get('name'))}</td>"
            f"<td>{esc(case.get('signal'))}</td>"
            f'<td class="{css}">{esc(case.get("status"))}</td>'
            f"<td>{'-' if ub482 is None else ('PASS' if ub482 else 'FAIL')}</td>"
            f"<td>{'-' if phone_row is None else ('PASS' if phone_row else 'FAIL')}</td>"
            f"<td>{esc(metrics.get('underflows'))}</td>"
            f"<td>{esc(metrics.get('source_stalls'))}</td>"
            f"<td>{esc(case.get('reason'))}</td>"
            "</tr>"
        )
    preflight_html = ""
    if doc.get("preflight"):
        blockers = doc.get("preflight_blockers") or []
        items = "".join(
            f"<li><code>{esc(c.get('id'))}</code> "
            f"[{'OK' if c.get('ok') else ('FAIL' if c.get('required', True) else 'WARN')}] "
            f"{esc(c.get('detail'))}</li>"
            for c in doc["preflight"].get("checks") or []
            if isinstance(c, dict)
        )
        preflight_html = (
            "<h2>Preflight</h2>"
            f"<p>Blocking: <strong>{esc(', '.join(blockers) or 'none')}</strong></p>"
            f"<ul>{items}</ul>"
        )
    return f"""<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>GNSS-B210 bench suite {esc(doc.get('run_id'))}</title>
<style>
body {{ font-family: system-ui, -apple-system, Segoe UI, sans-serif; margin: 2rem; color: #1d232b; }}
table {{ border-collapse: collapse; width: 100%; margin: 1rem 0; }}
th, td {{ border-bottom: 1px solid #d7dde3; padding: .4rem .5rem; text-align: left; }}
th {{ background: #f3f6f8; }}
.ok {{ color: #1a7f37; font-weight: 600; }}
.bad {{ color: #b42318; font-weight: 600; }}
.warn {{ color: #9a6700; font-weight: 600; }}
.muted {{ color: #667085; }}
.cards {{ display: flex; flex-wrap: wrap; gap: 1rem; }}
.card {{ border: 1px solid #d7dde3; border-radius: 8px; padding: .8rem 1rem; min-width: 12rem; }}
.card b {{ display: block; font-size: 1.4rem; }}
</style>
<h1>GNSS-B210 Shielded-Box Bench Suite</h1>
<p>Run <code>{esc(doc.get('run_id'))}</code> &middot; profile <strong>{esc(doc.get('profile'))}</strong>
&middot; {esc(doc.get('generated_utc'))} &middot; status <strong>{esc(_status_label(doc))}</strong></p>
<div class="cards">
<div class="card">Cases<b>{summary['passed']}/{summary['executed']}</b>passed</div>
<div class="card">UB482<b>{ub['passed']}/{ub['probed']}</b>probes passed</div>
<div class="card">Mi 10<b>{phone['passed']}/{phone['probed']}</b>probes passed</div>
<div class="card">Underflows<b>{summary['underflows']}</b>TX</div>
<div class="card">Source stalls<b>{summary['source_stalls']}</b>TX</div>
</div>
{preflight_html}
<h2>Cases</h2>
<table>
<thead><tr><th>Case</th><th>Signal</th><th>Status</th><th>UB482</th><th>Mi 10</th>
<th>Underflows</th><th>Stalls</th><th>Reason</th></tr></thead>
<tbody>
{''.join(case_rows)}
</tbody>
</table>
</html>
"""


def exit_code(doc: dict[str, Any]) -> int:
    if doc.get("dry_run"):
        return 0
    if doc.get("stop_reason") == "preflight_blocked":
        return 3
    return 0 if doc.get("ok") else 1


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Unattended shielded-box GNSS-B210 regression suite (NO_TX dry-run by default)"
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="print the case matrix and write empty reports (default when --execute is absent)",
    )
    parser.add_argument(
        "--execute",
        action="store_true",
        help="run the real batch; requires --confirm-shielded-bench",
    )
    parser.add_argument(
        "--confirm-shielded-bench",
        action="store_true",
        help="acknowledge the rig is in the shielded box with the attenuation chain attached",
    )
    parser.add_argument(
        "--profile", choices=sorted(PROFILES), default="smoke", help="case matrix (default: smoke)"
    )
    parser.add_argument("--base-url", default=DEFAULT_BASE_URL, help="backend base URL")
    parser.add_argument("--out-dir", type=Path, default=DEFAULT_OUT_DIR)
    parser.add_argument(
        "--max-consecutive-failures",
        type=int,
        default=2,
        help="stop the suite after N consecutive failed cases (default: 2)",
    )
    parser.add_argument(
        "--dual-rx-json",
        type=Path,
        help="dual_rx_latest.json path (default: <out-dir>/dual_rx_latest.json)",
    )
    parser.add_argument("--ssh", default="gnss-b210", help="server SSH alias for NO_TX checks")
    parser.add_argument("--serial", default="COM5", help="UB482 serial port")
    parser.add_argument("--phone-serial", default=None, help="Mi 10 adb serial (default: auto)")
    parser.add_argument(
        "--sample-seconds",
        type=float,
        default=SAMPLE_SECONDS,
        help="UB482 / Mi 10 sample window per case (default: 30 s)",
    )
    return parser


def _print_matrix(doc: dict[str, Any]) -> None:
    summary = doc["summary"]
    print(
        f"[dry-run] profile={doc['profile']} cases={summary['total']} "
        f"run_id={doc['run_id']}"
    )
    for case in doc["cases"]:
        payload = case.get("payload") or {}
        overrides = {
            key: payload[key]
            for key in (
                "iono_model",
                "tropo_model",
                "elev_cn0_model",
                "mask_sectors",
                "jammers",
            )
            if key in payload
        }
        suffix = f" {json.dumps(overrides, ensure_ascii=False)}" if overrides else ""
        print(f"  - {case['name']}: {case['signal']}{suffix}")


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    if args.execute and args.dry_run:
        print("error: --dry-run and --execute are mutually exclusive", file=sys.stderr)
        return 2
    dry_run = not args.execute
    if args.execute and not args.confirm_shielded_bench:
        print(
            "refusing --execute: the B210 TX path radiates. Re-run with "
            "--execute --confirm-shielded-bench only after confirming the shielded box, "
            "the >=40 dB attenuation chain and the DC block.",
            file=sys.stderr,
        )
        return 2
    if args.max_consecutive_failures < 1:
        print("error: --max-consecutive-failures must be >= 1", file=sys.stderr)
        return 2

    if dry_run:
        runner = SuiteRunner(
            preflight_fn=lambda: {},
            start_tx_fn=lambda payload: {},
            stop_tx_fn=lambda: {},
            verify_no_tx_fn=lambda: True,
            max_consecutive_failures=args.max_consecutive_failures,
            dual_rx_json=args.dual_rx_json,
        )
    else:
        hooks = build_default_hooks(
            base_url=args.base_url,
            ssh=args.ssh,
            serial=args.serial,
            phone_serial=args.phone_serial,
            sample_s=args.sample_seconds,
        )
        runner = SuiteRunner(
            **hooks,
            max_consecutive_failures=args.max_consecutive_failures,
            dual_rx_json=args.dual_rx_json,
        )

    doc = runner.run(args.profile, args.out_dir, dry_run=dry_run)

    if dry_run:
        _print_matrix(doc)
    else:
        summary = doc["summary"]
        print(
            f"[{_status_label(doc)}] profile={doc['profile']} "
            f"cases={summary['executed']}/{summary['total']} passed={summary['passed']} "
            f"failed={summary['failed']} underflows={summary['underflows']} "
            f"stalls={summary['source_stalls']}"
        )
        if doc.get("stop_reason"):
            print(f"stop_reason={doc['stop_reason']}")
        for case in doc["cases"]:
            if case.get("status") == "failed":
                print(f"  FAIL {case['name']}: {case.get('reason')}")
    print(f"report: {doc['artifacts']['html']}")
    return exit_code(doc)


if __name__ == "__main__":
    raise SystemExit(main())
