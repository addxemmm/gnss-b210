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
import json
import math
import re
import shutil
import subprocess
from datetime import UTC, datetime
from pathlib import Path
from typing import Any, Literal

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


def _usb3_check(health_doc: dict[str, Any]) -> dict[str, Any]:
    """Mirror health's ``checks.usb3`` so the topbar shows the real link speed.

    ``health.health()`` already reduces ``usb`` to a boolean in ``checks.usb3``;
    older payloads only carry the raw ``usb`` string.  Prefer the boolean when
    present so a cached/partial probe still reports the last known good link.
    """
    checks = health_doc.get("checks") or {}
    flag = checks.get("usb3")
    if flag is None:
        flag = health_doc.get("usb3")
    raw_link = health_doc.get("usb")
    link = raw_link.strip() if isinstance(raw_link, str) else raw_link
    if isinstance(flag, bool):
        ok = flag
    else:
        ok = isinstance(link, str) and link.upper() in {"5000M", "5000"}
    return {
        "id": "usb3_5000m",
        "ok": ok,
        "detail": "USB 3.0 5000M"
        if ok
        else f"USB not 5000M (link {link or 'unknown'}; check cable/port)",
        "advice": None
        if ok
        else "re-seat the B210 USB 3.0 cable onto a motherboard SuperSpeed (5000M) port",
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
        _usb3_check(doc),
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


_MAX_MANIFEST_SCAN = 20


def _empty_skyplot() -> dict[str, Any]:
    return {
        "available": False,
        "source": "none",
        "signal": None,
        "rf_freq_hz": None,
        "sample_rate_hz": None,
        "atmosphere": None,
        "satellites": [],
    }


def _read_manifest(path: Path) -> dict[str, Any] | None:
    """Parse a manifest, returning None for a missing/partial concurrent write."""
    try:
        doc = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError):
        return None
    return doc if isinstance(doc, dict) else None


def _resolve_manifest(kind: str, item_id: str) -> Path:
    """Resolve ``runs/<id>/manifest.json`` or ``runs/<jid>/out/manifest.json``."""
    if kind not in {"run", "job"}:
        raise HTTPException(status_code=400, detail="kind must be 'run' or 'job'")
    if not _ID_RE.match(item_id):
        raise HTTPException(status_code=400, detail="invalid id")
    layout = store()
    base = layout.runs
    if kind == "run":
        candidate = base / item_id / "manifest.json"
    else:
        job = jobs.job_dir(item_id)
        candidate = job / "manifest.json"
        if not candidate.is_file():
            candidate = job / "out" / "manifest.json"
    base_resolved = base.resolve()
    try:
        resolved = candidate.resolve()
    except OSError as exc:
        raise HTTPException(status_code=400, detail="invalid path") from exc
    if base_resolved not in resolved.parents or resolved.name != "manifest.json":
        raise HTTPException(status_code=400, detail="path escapes the storage root")
    if not resolved.is_file():
        raise HTTPException(status_code=404, detail="manifest.json not found")
    return resolved


def _session_manifest_sources(session: dict[str, Any]) -> list[tuple[Path, str]]:
    """Candidate manifests for the active session, newest state first."""
    out: list[tuple[Path, str]] = []
    manifest_path = session.get("manifest_path")
    if manifest_path:
        out.append((Path(str(manifest_path)), "live"))
    for key in ("stream_dir", "out_dir"):
        value = session.get(key)
        if value:
            out.append((Path(str(value)) / "manifest.json", "live"))
    job_id = session.get("job_id")
    if job_id:
        job = jobs.job_dir(str(job_id))
        out.append((job / "manifest.json", "job"))
        out.append((job / "out" / "manifest.json", "job"))
    return out


def _latest_manifest() -> Path | None:
    """Newest manifest among a bounded slice of recent run directories."""
    runs = store().runs
    try:
        children = [path for path in runs.iterdir() if path.is_dir()]
    except OSError:
        return None

    def _mtime(path: Path) -> float:
        try:
            return path.stat().st_mtime
        except OSError:
            return 0.0

    children.sort(key=_mtime, reverse=True)
    for run in children[:_MAX_MANIFEST_SCAN]:
        for candidate in (run / "manifest.json", run / "out" / "manifest.json"):
            if candidate.is_file():
                return candidate
    return None


def _manifest_run_id(path: Path) -> str:
    parent = path.parent
    return parent.parent.name if parent.name == "out" else parent.name


def _skyplot_doc(
    manifest: dict[str, Any],
    source: str,
    item_id: str | None,
    signal: str | None = None,
) -> dict[str, Any]:
    """Project ``gnss-sim/manifest/v1`` onto the UI's skyplot contract."""
    inputs = manifest.get("inputs")
    inputs = inputs if isinstance(inputs, dict) else {}
    satellites: list[dict[str, Any]] = []
    for sat in manifest.get("satellites") or []:
        if not isinstance(sat, dict):
            continue
        satellites.append(
            {
                "system": sat.get("system"),
                "signal": sat.get("signal"),
                "prn": sat.get("prn"),
                "az": sat.get("az_deg"),
                "el": sat.get("el_deg"),
                "cn0": sat.get("cn0_dbhz"),
                "doppler": sat.get("doppler_hz"),
                "is_pilot": sat.get("is_pilot"),
            }
        )
    if signal is None:
        names = sorted({str(s["signal"]) for s in satellites if s.get("signal")})
        signal = ", ".join(names) if names else None
    atmosphere = manifest.get("atmosphere")
    return {
        "available": True,
        "source": source,
        "id": item_id,
        "generated_utc": manifest.get("generated_utc"),
        "signal": signal,
        "rf_freq_hz": inputs.get("rf_frequency"),
        "sample_rate_hz": inputs.get("sample_rate"),
        "atmosphere": atmosphere if isinstance(atmosphere, dict) else None,
        "satellites": satellites,
    }


@router.get("/skyplot")
def skyplot(
    kind: Literal["run", "job"] | None = None,
    item_id: str | None = Query(default=None, alias="id"),
) -> dict[str, Any]:
    """Satellite az/el/C/N0/Doppler for the active or most recent simulation."""
    if not isinstance(item_id, str):
        # Direct calls (tests, internal use) receive FastAPI's Query sentinel.
        item_id = None
    if kind is not None or item_id is not None:
        if kind is None or item_id is None:
            raise HTTPException(
                status_code=400, detail="kind and id must be provided together"
            )
        manifest = _read_manifest(_resolve_manifest(kind, item_id))
        if manifest is None:
            return _empty_skyplot()
        return _skyplot_doc(manifest, kind, item_id)

    session = quick.active_session() or {}
    if isinstance(session, dict):
        for path, source in _session_manifest_sources(session):
            if not path.is_file():
                continue
            manifest = _read_manifest(path)
            if manifest is not None:
                return _skyplot_doc(
                    manifest,
                    source,
                    session.get("id"),
                    signal=session.get("signal"),
                )

    latest = _latest_manifest()
    if latest is not None:
        manifest = _read_manifest(latest)
        if manifest is not None:
            return _skyplot_doc(manifest, "latest", _manifest_run_id(latest))
    return _empty_skyplot()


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


# -- M17-1 dual-receiver comparison ----------------------------------------- #

_DUAL_RX_RE = re.compile(r"^dual[_-]?rx.*\.json$", re.IGNORECASE)
_MAX_DUAL_RX_SCAN = 100
_EMPTY_DUAL_RX: dict[str, Any] = {
    "available": False,
    "generated_utc": None,
    "run_id": None,
    "summary": None,
    "tracks": None,
}


def _empty_dual_rx() -> dict[str, Any]:
    return {**_EMPTY_DUAL_RX}


def _dual_rx_roots() -> list[Path]:
    """Configured roots that may hold a dual-RX artifact, in priority order."""
    layout = store()
    roots: list[Path] = []
    runs = getattr(layout, "runs", None)
    if runs is not None:
        roots.append(Path(runs))
    root = getattr(layout, "root", None)
    if root is not None:
        base = Path(root)
        roots.extend([base / "reports", base / "out"])
    return roots


def _dual_rx_mtime(path: Path) -> float:
    try:
        return path.stat().st_mtime
    except OSError:
        return 0.0


def _dual_rx_files(root: Path) -> list[Path]:
    """Matching JSON files under *root*, direct and one run-dir level deep."""
    out: list[Path] = []
    try:
        entries = sorted(root.iterdir(), key=_dual_rx_mtime, reverse=True)[
            :_MAX_DUAL_RX_SCAN
        ]
    except OSError:
        return out
    for entry in entries:
        try:
            if entry.is_file():
                if _DUAL_RX_RE.match(entry.name):
                    out.append(entry)
                continue
            if not entry.is_dir():
                continue
            children = sorted(entry.iterdir(), key=_dual_rx_mtime, reverse=True)[
                :_MAX_DUAL_RX_SCAN
            ]
        except OSError:
            continue
        for child in children:
            if child.is_file() and _DUAL_RX_RE.match(child.name):
                out.append(child)
            elif child.is_dir() and child.name in {"out", "reports"}:
                try:
                    out.extend(
                        grand
                        for grand in child.iterdir()
                        if grand.is_file() and _DUAL_RX_RE.match(grand.name)
                    )
                except OSError:
                    continue
    return out


def _guard_dual_rx_file(candidate: Path, roots: list[Path]) -> Path | None:
    """Resolve *candidate*, rejecting escapes and missing/malformed names."""
    if not _DUAL_RX_RE.match(candidate.name):
        return None
    try:
        resolved = candidate.resolve()
    except OSError:
        return None
    if not resolved.is_file():
        return None
    for root in roots:
        try:
            root_resolved = root.resolve()
        except OSError:
            continue
        if root_resolved in resolved.parents:
            return resolved
    return None


def _dual_rx_candidates() -> list[Path]:
    roots = _dual_rx_roots()
    candidates: list[Path] = []
    seen: set[str] = set()
    for root in roots:
        latest = _guard_dual_rx_file(root / "dual_rx_latest.json", roots)
        if latest is not None and str(latest) not in seen:
            seen.add(str(latest))
            candidates.append(latest)
    scanned: list[Path] = []
    for root in roots:
        for path in _dual_rx_files(root):
            guarded = _guard_dual_rx_file(path, roots)
            if guarded is not None and str(guarded) not in seen:
                seen.add(str(guarded))
                scanned.append(guarded)

    def _mtime(path: Path) -> float:
        try:
            return path.stat().st_mtime
        except OSError:
            return 0.0

    scanned.sort(key=_mtime, reverse=True)
    candidates.extend(scanned)
    return candidates


def _downsample(rows: list[Any], limit: int) -> list[Any]:
    total = len(rows)
    if total <= limit:
        return rows
    if limit <= 1:
        return rows[:1]
    step = (total - 1) / float(limit - 1)
    return [rows[min(total - 1, round(i * step))] for i in range(limit)]


def _dual_rx_track(rows: Any, *, with_alt: bool) -> list[dict[str, float]]:
    if not isinstance(rows, list):
        return []
    points: list[dict[str, float]] = []
    for row in rows:
        if not isinstance(row, dict):
            continue
        try:
            lat = float(row["lat"])
            lon = float(row["lon"])
        except (KeyError, TypeError, ValueError):
            continue
        if not (math.isfinite(lat) and math.isfinite(lon)):
            continue
        if not (-90.0 <= lat <= 90.0 and -180.0 <= lon <= 180.0):
            continue
        point = {"lat": lat, "lon": lon}
        if with_alt:
            try:
                alt = float(row.get("alt") or 0.0)
            except (TypeError, ValueError):
                alt = 0.0
            point["alt"] = alt if math.isfinite(alt) else 0.0
        points.append(point)
    return _downsample(points, _MAX_POINTS)


def _dual_rx_summary(raw: dict[str, Any]) -> dict[str, Any]:
    summary = raw.get("summary") if isinstance(raw.get("summary"), dict) else {}
    out = dict(summary)
    for key in ("ub482", "phone"):
        value = out.get(key)
        if not isinstance(value, dict):
            fallback = raw.get(key)
            out[key] = fallback if isinstance(fallback, dict) else None
    for key in ("underflows", "source_stalls"):
        value = out.get(key, raw.get(key, 0))
        out[key] = int(value) if isinstance(value, (int, float)) else 0
    return out


def _dual_rx_doc(raw: dict[str, Any], path: Path) -> dict[str, Any]:
    tracks_raw = raw.get("tracks") if isinstance(raw.get("tracks"), dict) else {}
    run_id = raw.get("run_id") or raw.get("id") or path.stem
    generated = raw.get("generated_utc") or raw.get("generated")
    return {
        "available": True,
        "generated_utc": generated if isinstance(generated, str) else None,
        "run_id": str(run_id),
        "summary": _dual_rx_summary(raw),
        "tracks": {
            "truth": _dual_rx_track(tracks_raw.get("truth"), with_alt=True),
            "ub482": _dual_rx_track(tracks_raw.get("ub482"), with_alt=False),
            "phone": _dual_rx_track(tracks_raw.get("phone"), with_alt=False),
        },
    }


@router.get("/dual-rx")
def dual_rx() -> dict[str, Any]:
    """Latest dual-receiver (UB482 + Mi 10) comparison, empty when absent."""
    for path in _dual_rx_candidates():
        raw = _read_manifest(path)
        if raw is not None:
            return _dual_rx_doc(raw, path)
    return _empty_dual_rx()
