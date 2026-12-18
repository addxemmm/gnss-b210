"""One-click simulation orchestration.

A single call generates the IQ file and (optionally) starts the B210
transmitter.  The console only has to send a location and a motion type.

Stateful session orchestration lives here; pure helpers are split into
``quick_models``, ``quick_telemetry``, ``quick_cmd``, ``quick_streaming`` and
``quick_runner``.  Everything is re-exported under the historical names so
existing callers and tests that monkeypatch ``app.services.quick`` keep
working unchanged.
"""

from __future__ import annotations

import csv
import math
import os
import re
import shutil
import subprocess
import threading
import time
from datetime import UTC, datetime, timedelta
from pathlib import Path
from typing import Any

from ..config import settings
from ..motion_models import MotionProfile, TrajectoryRequest, TrajectorySegment
from ..paths import store
from ..storage import atomic_write_json
from . import cleanup, defaults, health, jobs, safety, sdr, trajectory, ui_settings
from .quick_cmd import (
    _align_route_duration,
    _choose_stream_dir,
    _clip_outage_windows,
    _count_chunks,
    _last_truth_utc,
    _lerp,
    _live_cmd,
    _note_stream_storage,
    _plan_chunk,
    _publish_live_truth,
    _sim_bin,
    _taskset_prefix,
    _traj_rows,
    _tx_bin,
    _with_taskset,
    _write_slice,
)
from .quick_models import (
    CONTROL_FILE_NAME,
    LIVE_CHUNK_S,
    LIVE_MAX_AHEAD,
    LIVE_PREBUFFER,
    LIVE_TX_CAP_S,
    SIGNAL_RF,
    STREAM_STORAGE_WARN,
    SessionConflict,
    SessionMismatch,
    _add_seconds,
    _live_chunk_seconds,
    _mcr_for_rate,
    _needs_retime,
    _now,
    _parse_iso,
    _parse_utc,
    _signal_defaults,
    _validate_start,
    clamp_gain,
)
from .quick_runner import launch_tx as _launch_tx_impl
from .quick_runner import prepare_and_run as _prepare_and_run_impl
from .quick_streaming import (
    _acquire_recycled_chunk,
    _chunk_pool_dir,
    _generate_live_chunk,
    _preallocate_chunk_pool,
)
from .quick_streaming import (
    run_live as _run_live_impl,
)
from .quick_streaming import (
    spawn_live_tx as _spawn_live_tx_impl,
)
from .quick_telemetry import (
    _GAIN_LINE_RE,
    _PROGRESS_RE,
    _RATE_RE,
    _STALLS_RE,
    _UNDERFLOW_RE,
    _parse_tx_progress,
    _parse_tx_telemetry,
    _public,
    _read_tx_tail,
    _shm_free_gb,
)

_lock = threading.Lock()
_session: dict[str, Any] | None = None
_health_cache: tuple[float, dict] | None = None

_ACTIVE_STATES = {"queued", "generating", "starting_tx", "transmitting"}


def _cached_health(ttl: float = 4.0) -> dict:
    global _health_cache
    now = time.time()
    if _health_cache and now - _health_cache[0] < ttl:
        return _health_cache[1]
    try:
        doc = health.health()
    except Exception as exc:  # keep the console alive even if UHD hiccups
        doc = {"ok": False, "error": str(exc), "checks": {}}
    _health_cache = (now, doc)
    return doc


def status() -> dict:
    with _lock:
        session_obj = _session
        session = _public(session_obj) if session_obj else None
    active = session_obj is not None and session_obj.get("state") in {
        "queued",
        "generating",
        "starting_tx",
        "transmitting",
    }
    if active:
        # uhd_find_devices cannot see a device that the TX process has claimed,
        # so reuse the last good probe instead of reporting "not found".
        h = _health_cache[1] if _health_cache else {}
        if session_obj and session_obj.get("state") in {"starting_tx", "transmitting"}:
            device_now = {
                **h.get("device", {}),
                "found": True,
                "serial_expected": settings.device_serial,
            }
            h = {**h, "device": device_now}
    else:
        h = _cached_health()
    device = h.get("device", {})
    return {
        "session": session,
        "device": {
            "found": device.get("found", False),
            "serial": device.get("serial_expected", settings.device_serial),
            "uhd": h.get("uhd", "unknown"),
            "usb": h.get("usb", "unknown"),
            "fpga_ok": h.get("fpga", {}).get("ok", False),
            "gpsdo": h.get("clock", {}).get("gpsdo", False),
        },
        "tx_allowed": settings.allow_tx,
        "warnings": h.get("warnings", []),
        "disk_free_gb": h.get("disk_free_gb"),
        "shm_free_gb": _shm_free_gb(),
        "defaults": defaults.resolved(),
    }


def active_session() -> dict[str, Any] | None:
    """Return the raw session dict (internal fields such as stream_dir included).

    ``status()`` publishes a sanitized copy; bench/skyplot still needs the live
    stream directory while the manifest is being written there.
    """
    with _lock:
        return _session


def _set_state(session: dict[str, Any], **fields: Any) -> None:
    with _lock:
        session.update(fields)
        session["updated_at"] = _now()


def _cleanup_quick_jobs(keep: int = 6) -> None:
    """Apply the retention policy; see ``services.cleanup``.

    Retention used to be hard-coded here (newest 6 quick jobs).  It now lives
    in ``data/config/storage.json`` so the operator can tune it from the
    console, and so the CLI/background sweep share exactly the same rules.
    """
    cleanup.after_job()


def active_ids() -> dict[str, str]:
    """Identifiers that the cleanup service must not touch."""
    with _lock:
        session = _session
        if not session or session.get("state") in {"ready", "done", "failed", "stopped"}:
            return {}
        return {
            "job_id": str(session.get("job_id") or ""),
            "stream_dir": str(session.get("stream_dir") or ""),
        }


def _guard_active_session(req: dict[str, Any]) -> dict[str, Any] | None:
    """Refuse a second session unless the caller explicitly forces a takeover.

    Wave 8 showed two agents silently fighting over the single B210; a 409 with
    the running session's identity is much safer than a queue.
    """
    with _lock:
        if _session and _session.get("state") in _ACTIVE_STATES:
            if not req.get("force"):
                raise SessionConflict(_session)
            return _session
    return None


def start(req: dict[str, Any]) -> dict:
    global _session
    takeover = _guard_active_session(req)
    if takeover is not None:
        # force=true: stop the current session before taking the bench over.
        stop(takeover.get("id"))
    with _lock:
        session: dict[str, Any] = {
            "id": "s_" + datetime.now(UTC).strftime("%H%M%S"),
            "state": "queued",
            "mode": req["mode"],
            "preset": req.get("preset"),
            "lat": req["lat"],
            "lon": req["lon"],
            "alt": req["alt"],
            "created_at": _now(),
            "created_ts": time.time(),
            "updated_at": _now(),
            "job_id": None,
            "tx_proc": None,
            "tx_running": False,
            "stop_event": threading.Event(),
            "live": False,
            "chunks_generated": 0,
            "iono_model": str(req.get("iono_model") or "off"),
            "tropo_model": str(req.get("tropo_model") or "off"),
            "elev_cn0_model": str(req.get("elev_cn0_model") or "off"),
            "mask_sectors": list(req.get("mask_sectors") or []),
            "multipath": req.get("multipath"),
            "jammers": list(req.get("jammers") or []),
            "message": "准备任务",
            "progress": 0.0,
            "log_tail": "",
        }
        _session = session

    def runner() -> None:
        try:
            _prepare_and_run(session, req)
        except Exception as exc:  # surfaced through /quick/status
            _set_state(session, state="failed", message=str(exc))

    threading.Thread(target=runner, daemon=True).start()
    return _public(session)


def _prepare_and_run(session: dict[str, Any], req: dict[str, Any]) -> None:
    _prepare_and_run_impl(
        session,
        req,
        set_state=_set_state,
        run_live=_run_live,
        launch_tx=_launch_tx,
        cleanup_jobs=_cleanup_quick_jobs,
    )


def _run_live(session: dict[str, Any], params: dict[str, Any], gain: float) -> None:
    _run_live_impl(
        session,
        params,
        gain,
        set_state=_set_state,
        cleanup_jobs=_cleanup_quick_jobs,
    )


def _spawn_live_tx(
    session: dict[str, Any],
    params: dict[str, Any],
    gain: float,
    stream_dir: Path,
) -> subprocess.Popen[str]:
    return _spawn_live_tx_impl(
        session,
        params,
        gain,
        stream_dir,
        set_state=_set_state,
    )


def _finalize_tx(session: dict[str, Any], rc: int) -> None:
    with _lock:
        session["tx_running"] = False
        session["tx_exit_code"] = rc
        if session.get("state") == "transmitting":
            session["state"] = "done" if rc == 0 else "failed"
            session["message"] = "发射完成" if rc == 0 else f"发射器退出码 {rc}"
        session["updated_at"] = _now()


def _launch_tx(
    session: dict[str, Any],
    job: dict[str, Any],
    params: dict[str, Any],
    duration: float,
    gain: float,
) -> None:
    _launch_tx_impl(
        session,
        job,
        params,
        duration,
        gain,
        set_state=_set_state,
        cleanup_jobs=_cleanup_quick_jobs,
        finalize_tx=_finalize_tx,
    )


def stop(session_id: str | None = None) -> dict:
    with _lock:
        session = _session
        if not session:
            return {"stopped": False, "reason": "no session"}
        current_id = session.get("id")
        if session_id and current_id and session_id != current_id:
            raise SessionMismatch(str(current_id), session_id)
        proc = session.get("tx_proc")
        job_id = session.get("job_id")
        stop_event = session.get("stop_event")
    if stop_event is not None:
        stop_event.set()
    if proc and proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
            try:
                proc.wait(timeout=2)
            except subprocess.TimeoutExpired:
                pass
    if job_id:
        jobs.stop_job(job_id)
    control = session.get("control_path")
    if control:
        try:
            Path(control).unlink(missing_ok=True)
        except OSError:
            pass
        with _lock:
            session["control_path"] = None
    _set_state(session, state="stopped", message="已停止", tx_running=False)
    return {"stopped": True, "session": _public(session)}


def set_gain(gain: float, session_id: str | None = None) -> dict:
    """Change TX gain without restarting the stream (M12-1).

    The control file is written atomically; gnss-tx polls it on a helper thread
    and applies the value between send() calls.
    """
    with _lock:
        session = _session
        if not session:
            raise RuntimeError("no active session")
        current_id = session.get("id")
        if session_id and current_id and session_id != current_id:
            raise SessionMismatch(str(current_id), session_id)
        if session.get("state") not in {"starting_tx", "transmitting"}:
            raise RuntimeError("no transmitting session")
        control = session.get("control_path")
        if not control:
            raise RuntimeError("session has no live control file")
        clamped = clamp_gain(gain)
        session["gain"] = clamped
        used_id = str(current_id)
    target = Path(control)
    tmp = target.with_name(target.name + ".tmp")
    try:
        tmp.write_text(f"gain={clamped:.2f}\n", encoding="utf-8")
        os.replace(tmp, target)
    except OSError as exc:
        raise RuntimeError(f"cannot write control file: {exc}") from exc
    detail = {"gain": clamped, "session_id": used_id, "at": _now()}
    safety.record_tx_audit("quick_gain", True, "online gain change", detail)
    return {"ok": True, "session_id": used_id, "gain": clamped}


def tail_tx_log(lines: int = 60) -> str:
    with _lock:
        session = _session
        job_id = session.get("job_id") if session else None
        stream_dir = session.get("stream_dir") if session else None
    path: Path | None = None
    if job_id:
        candidate = jobs.job_dir(job_id) / "tx.log"
        if candidate.exists():
            path = candidate
    if path is None and stream_dir:
        candidate = Path(stream_dir) / "tx.log"
        if candidate.exists():
            path = candidate
    if path is None:
        return ""
    text = path.read_text(encoding="utf-8", errors="replace").splitlines()
    return "\n".join(text[-lines:])


__all__ = [
    "CONTROL_FILE_NAME",
    "LIVE_CHUNK_S",
    "LIVE_MAX_AHEAD",
    "LIVE_PREBUFFER",
    "LIVE_TX_CAP_S",
    "SIGNAL_RF",
    "STREAM_STORAGE_WARN",
    "SessionConflict",
    "SessionMismatch",
    "_ACTIVE_STATES",
    "_GAIN_LINE_RE",
    "_PROGRESS_RE",
    "_RATE_RE",
    "_STALLS_RE",
    "_UNDERFLOW_RE",
    "_acquire_recycled_chunk",
    "_add_seconds",
    "_align_route_duration",
    "_cached_health",
    "_choose_stream_dir",
    "_chunk_pool_dir",
    "_cleanup_quick_jobs",
    "_clip_outage_windows",
    "_count_chunks",
    "_generate_live_chunk",
    "_guard_active_session",
    "_health_cache",
    "_last_truth_utc",
    "_launch_tx",
    "_lerp",
    "_live_chunk_seconds",
    "_live_cmd",
    "_lock",
    "_mcr_for_rate",
    "_needs_retime",
    "_note_stream_storage",
    "_now",
    "_parse_iso",
    "_parse_tx_progress",
    "_parse_tx_telemetry",
    "_parse_utc",
    "_plan_chunk",
    "_preallocate_chunk_pool",
    "_prepare_and_run",
    "_public",
    "_publish_live_truth",
    "_read_tx_tail",
    "_run_live",
    "_session",
    "_set_state",
    "_shm_free_gb",
    "_signal_defaults",
    "_sim_bin",
    "_spawn_live_tx",
    "_taskset_prefix",
    "_traj_rows",
    "_tx_bin",
    "_validate_start",
    "_with_taskset",
    "_write_slice",
    "active_ids",
    "active_session",
    "atomic_write_json",
    "clamp_gain",
    "cleanup",
    "csv",
    "datetime",
    "defaults",
    "health",
    "jobs",
    "math",
    "os",
    "re",
    "safety",
    "sdr",
    "set_gain",
    "settings",
    "shutil",
    "start",
    "status",
    "stop",
    "store",
    "subprocess",
    "tail_tx_log",
    "threading",
    "time",
    "timedelta",
    "trajectory",
    "ui_settings",
    "UTC",
    "Path",
    "Any",
    "MotionProfile",
    "TrajectoryRequest",
    "TrajectorySegment",
]
