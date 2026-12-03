"""Bench health (preflight) and lightweight truth.csv sampling (M12-3).

The preflight endpoint mirrors the server-side half of ``python/bench_preflight.py``
so the web console can show a single status pill.  Local-only probes (UB482 COM5,
Mi 10 ADB) are reported as ``local_only: true`` because the API runs on the
Linux host, not on the operator workstation.

Truth sampling is deliberately tiny and strictly path-guarded: the run/job id
must match a simple pattern and the resolved file must stay inside the storage
root, so the endpoint can never be used to read arbitrary files.
"""

from __future__ import annotations

import csv
import hashlib
import re
import shutil
import subprocess
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

from fastapi import APIRouter, HTTPException, Query

from ..config import settings
from ..paths import store
from ..services import health, jobs, quick

router = APIRouter(prefix="/api/v1/bench", tags=["bench"])

_ID_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9_.-]{0,63}$")
_MAX_POINTS = 300


def _fpga_check(health_doc: dict) -> dict[str, Any]:
    md5 = (health_doc.get("fpga") or {}).get("md5")
    ok = bool((health_doc.get("fpga") or {}).get("ok"))
    return {
        "id": "fpga_md5",
        "ok": ok,
        "detail": md5 or "unknown",
        "advice": None
        if ok
        else "HARD STOP: never run uhd_images_downloader; restore the BlackSDR image "
        f"({settings.fpga_expected_md5})",
        "local_only": False,
    }


def _uhd_check(health_doc: dict) -> dict[str, Any]:
    device = health_doc.get("device") or {}
    found = bool(device.get("found"))
    active = quick.status().get("session") or {}
    # uhd_find_devices cannot see a device already claimed by the TX process.
    if not found and active.get("state") in {"starting_tx", "transmitting"}:
        found = True
    return {
        "id": "uhd_device",
        "ok": found,
        "detail": f"serial {device.get('serial_expected', settings.device_serial)} "
        f"{'found' if found else 'missing'}",
        "advice": None if found else "re-seat the B210 USB3 cable, then run uhd_find_devices",
        "local_only": False,
    }


def _no_tx_check() -> dict[str, Any]:
    try:
        proc = subprocess.run(
            ["pgrep", "-a", "gnss-tx"], capture_output=True, text=True, timeout=5
        )
        running = [line for line in (proc.stdout or "").splitlines() if line.strip()]
    except (OSError, subprocess.TimeoutExpired):
        running = []
    return {
        "id": "no_tx",
        "ok": not running,
        "detail": "no gnss-tx process" if not running else running[0][:120],
        "advice": None
        if not running
        else "POST /api/v1/quick/stop, then verify `pgrep -a gnss-tx` is empty",
        "local_only": False,
    }


def _shm_check(min_gb: float = 13.0) -> dict[str, Any]:
    try:
        free_gb = shutil.disk_usage("/dev/shm").free / 1024**3
    except OSError:
        free_gb = 0.0
    return {
        "id": "shm_free",
        "ok": free_gb >= min_gb,
        "detail": f"/dev/shm free {free_gb:.2f} GB (need >= {min_gb:.1f} GB)",
        "advice": None
        if free_gb >= min_gb
        else "stop the running session; high-rate live streams fall back to disk "
        "below the threshold and underflow",
        "local_only": False,
    }


def _session_check() -> dict[str, Any]:
    session = quick.status().get("session") or {}
    state = session.get("state")
    active = state in {"queued", "generating", "starting_tx", "transmitting"}
    return {
        "id": "active_session",
        "ok": True,
        "detail": "idle" if not active else f"{session.get('id')} {state} {session.get('signal')}",
        "advice": None,
        "local_only": False,
    }


@router.get("/preflight")
def preflight() -> dict[str, Any]:
    doc = health.health()
    checks = [
        _fpga_check(doc),
        _uhd_check(doc),
        _no_tx_check(),
        _shm_check(),
        _session_check(),
        {
            "id": "ub482_com5",
            "ok": None,
            "detail": "probed on the operator workstation (python/bench_preflight.py)",
            "advice": None,
            "local_only": True,
        },
        {
            "id": "mi10_adb",
            "ok": None,
            "detail": "probed on the operator workstation (python/bench_preflight.py)",
            "advice": None,
            "local_only": True,
        },
    ]
    blocking = [c["id"] for c in checks if c["ok"] is False and not c["local_only"]]
    return {
        "schema": 1,
        "generated_utc": datetime.now(UTC).isoformat(),
        "ok": not blocking,
        "blocking": blocking,
        "checks": checks,
    }


def _resolve_truth(kind: str, run_id: str) -> Path:
    if kind not in {"run", "job"}:
        raise HTTPException(status_code=400, detail="kind must be 'run' or 'job'")
    if not _ID_RE.match(run_id):
        raise HTTPException(status_code=400, detail="invalid id")
    layout = store()
    if kind == "run":
        base = layout.runs
        candidate = base / run_id / "truth.csv"
    else:
        base = layout.runs
        job = jobs.job_dir(run_id)
        candidate = job / "truth.csv"
        # gnss-sim writes truth.csv into the job's out/ directory.
        if not candidate.is_file():
            candidate = job / "out" / "truth.csv"
    base_resolved = base.resolve()
    try:
        resolved = candidate.resolve()
    except OSError as exc:
        raise HTTPException(status_code=400, detail="invalid path") from exc
    if base_resolved not in resolved.parents or resolved.name != "truth.csv":
        raise HTTPException(status_code=400, detail="path escapes the storage root")
    if not resolved.is_file():
        raise HTTPException(status_code=404, detail="truth.csv not found")
    return resolved


def _sample_rows(path: Path, points: int) -> tuple[list[dict[str, Any]], int]:
    with path.open(newline="", encoding="utf-8", errors="replace") as handle:
        reader = csv.DictReader(handle)
        rows: list[dict[str, Any]] = []
        for row in reader:
            try:
                rows.append(
                    {
                        "utc": row.get("utc"),
                        "lat": float(row.get("lat_deg") or 0.0),
                        "lon": float(row.get("lon_deg") or 0.0),
                        "alt": float(row.get("alt_m") or 0.0),
                        "ve": float(row.get("ve_mps") or 0.0),
                        "vn": float(row.get("vn_mps") or 0.0),
                        "vu": float(row.get("vu_mps") or 0.0),
                    }
                )
            except (TypeError, ValueError):
                continue
    total = len(rows)
    if total <= points:
        return rows, total
    step = (total - 1) / float(points - 1) if points > 1 else float(total)
    picked = [rows[min(total - 1, int(round(i * step)))] for i in range(points)]
    return picked, total


@router.get("/truth/{kind}/{run_id}")
def truth_sample(
    kind: str,
    run_id: str,
    points: int = Query(default=200, ge=8, le=_MAX_POINTS),
) -> dict[str, Any]:
    path = _resolve_truth(kind, run_id)
    sampled, total = _sample_rows(path, points)
    digest = hashlib.sha256(path.read_bytes()).hexdigest()[:16]
    return {
        "kind": kind,
        "id": run_id,
        "points": sampled,
        "total_rows": total,
        "sampled": len(sampled),
        "sha256_16": digest,
    }
