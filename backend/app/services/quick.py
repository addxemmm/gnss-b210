"""One-click simulation orchestration.

A single call generates the IQ file and (optionally) starts the B210
transmitter.  The console only has to send a location and a motion type.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import threading
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from ..config import settings
from ..motion_models import MotionProfile, TrajectoryRequest
from . import defaults, health, jobs, trajectory

_lock = threading.Lock()
_session: dict[str, Any] | None = None
_health_cache: tuple[float, dict] | None = None


def _now() -> str:
    return datetime.now(timezone.utc).isoformat()


def _tx_bin() -> Path:
    env = os.environ.get("GNSS_TX_BIN")
    if env:
        return Path(env)
    return settings.root / "app" / "cpp" / "build" / "gnss-tx"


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


def _public(session: dict[str, Any]) -> dict[str, Any]:
    out = {
        k: v
        for k, v in session.items()
        if k not in ("tx_proc", "created_ts", "lock")
    }
    job = jobs.get_job(session["job_id"]) if session.get("job_id") else None
    if job:
        out["job_state"] = job.get("state")
        out["progress"] = job.get("progress", 0.0)
        out["artifacts"] = job.get("artifacts", [])
        out["job_error"] = job.get("error")
    proc = session.get("tx_proc")
    if proc is not None:
        rc = proc.poll()
        out["tx_running"] = rc is None
        out["tx_exit_code"] = rc
    if session.get("created_ts"):
        out["age_s"] = round(time.time() - session["created_ts"], 1)
    return out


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
        "defaults": defaults.resolved(),
    }


def _set_state(session: dict[str, Any], **fields: Any) -> None:
    with _lock:
        session.update(fields)
        session["updated_at"] = _now()


def _cleanup_quick_jobs(keep: int = 6) -> None:
    """Keep only the newest quick jobs; each 90 s IQ is ~1.8 GB."""
    try:
        items = [j for j in jobs.list_jobs() if j.get("params", {}).get("quick")]
    except Exception:
        return
    for job in items[keep:]:
        shutil.rmtree(jobs.job_dir(job["id"]), ignore_errors=True)


def start(req: dict[str, Any]) -> dict:
    global _session
    with _lock:
        if _session and _session.get("state") in {
            "queued",
            "generating",
            "starting_tx",
            "transmitting",
        }:
            raise RuntimeError("a simulation is already running")
        session: dict[str, Any] = {
            "id": "s_" + datetime.now(timezone.utc).strftime("%H%M%S"),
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
    doc = defaults.load()
    meta = defaults.resolve_ephemeris()
    if not meta:
        raise RuntimeError("还没有星历文件，请先在「高级 → 星历」上传")
    start_time = req.get("start") or defaults.resolve_start(meta)
    duration = float(req.get("duration_s") or doc["duration_s"])
    fs = float(req.get("fs") or doc["fs"])
    gain = float(req.get("gain") if req.get("gain") is not None else doc["gain"])
    cn0 = float(req.get("cn0") or doc["cn0"])

    params: dict[str, Any] = {
        "name": req.get("name") or f"{req['mode']}-{req['lat']:.4f},{req['lon']:.4f}",
        "rinex": meta["path"],
        "start": start_time,
        "duration_s": duration,
        "fs": fs,
        "freq": 1_575_420_000.0,
        "lat": req["lat"],
        "lon": req["lon"],
        "alt": req["alt"],
        "cn0": cn0,
        "elev_mask": float(doc["elev_mask"]),
        "max_sat": int(doc["max_sat"]),
        "quick": True,
        "mode": req["mode"],
        "loop": bool(req.get("loop") if req.get("loop") is not None else doc["loop"]),
    }

    if req["mode"] == "route":
        geometry = req.get("geometry")
        if not geometry or len(geometry.get("coordinates", [])) < 2:
            raise RuntimeError("路径模式至少要两个点")
        preset = req.get("preset") or "car_city"
        profile = MotionProfile(preset=preset)  # type: ignore[arg-type]
        treq = TrajectoryRequest(
            geometry=geometry,
            profile=profile,
            altitude_m=float(req["alt"]),
            rate_hz=10.0,
        )
        meta_traj = trajectory.save_trajectory(treq)
        params["trajectory"] = meta_traj["path"]
        params["trajectory_id"] = meta_traj["id"]
        params["preset"] = preset
        params["route_distance_m"] = meta_traj["distance_m"]
        params["route_duration_s"] = meta_traj["duration_s"]
        warnings = meta_traj.get("warnings") or []
        if warnings:
            params["warnings"] = warnings

    _set_state(session, message="创建生成任务", state="queued")
    job = jobs.create_job(params)
    session["job_id"] = job["id"]
    jobs.start_job(job["id"])
    _set_state(session, state="generating", message="生成 IQ 信号")

    job_state = "running"
    while True:
        current = jobs.get_job(job["id"])
        if not current:
            break
        job_state = current.get("state", "running")
        _set_state(session, progress=float(current.get("progress", 0.0)))
        if job_state in {"finished", "failed", "stopped"}:
            break
        time.sleep(0.4)

    if job_state != "finished":
        _set_state(
            session,
            state="failed",
            message=f"信号生成失败（{job_state}）",
            error=(current or {}).get("error"),
        )
        return

    tx_wanted = req.get("tx")
    if tx_wanted is None:
        tx_wanted = bool(doc.get("tx_after_generate", True))
    if not tx_wanted:
        _set_state(session, state="ready", progress=1.0, message="信号已生成（未发射）")
        _cleanup_quick_jobs()
        return

    if not settings.allow_tx:
        _set_state(
            session,
            state="ready",
            progress=1.0,
            message="信号已生成；GNSS_ALLOW_TX=0，未发射",
        )
        _cleanup_quick_jobs()
        return

    _launch_tx(session, job, params, duration, gain)


def _launch_tx(
    session: dict[str, Any],
    job: dict[str, Any],
    params: dict[str, Any],
    duration: float,
    gain: float,
) -> None:
    iq = jobs.job_dir(job["id"]) / "out" / "rf.iq"
    if not iq.exists():
        _set_state(session, state="failed", message="找不到 rf.iq")
        return
    tx_bin = _tx_bin()
    if not tx_bin.exists():
        _set_state(session, state="failed", message=f"gnss-tx 未编译：{tx_bin}")
        return
    fs = float(params["fs"])
    mcr = min(61_440_000, int(fs * 8))
    cmd = [
        str(tx_bin),
        "--file",
        str(iq),
        "--rate",
        str(fs),
        "--freq",
        str(params["freq"]),
        "--gain",
        str(gain),
        "--bandwidth",
        str(min(56_000_000, max(200_000, int(fs)))),
        "--duration",
        str(duration),
        "--mcr",
        str(mcr),
        "--start-delay",
        "2",
        "--tx",
    ]
    if params.get("loop"):
        cmd.append("--loop")
    log_path = jobs.job_dir(job["id"]) / "tx.log"
    env = os.environ.copy()
    env["GNSS_ALLOW_TX"] = "1"

    _set_state(session, state="starting_tx", message="打开 B210，准备发射")

    def runner() -> None:
        with log_path.open("w", encoding="utf-8") as log:
            log.write("$ " + " ".join(cmd) + "\n")
            log.flush()
            try:
                proc = subprocess.Popen(
                    cmd,
                    cwd=str(settings.root / "app"),
                    stdout=log,
                    stderr=subprocess.STDOUT,
                    text=True,
                    env=env,
                )
            except Exception as exc:  # pragma: no cover - device errors
                log.write(f"error: {exc}\n")
                _set_state(session, state="failed", message=f"发射器启动失败：{exc}")
                return
            with _lock:
                session["tx_proc"] = proc
                session["state"] = "transmitting"
                session["message"] = "正在发射 GPS L1 C/A"
                session["tx_started_ts"] = time.time()
                session["tx_started_at"] = _now()
                session["tx_duration_s"] = duration
            rc = proc.wait()
            with _lock:
                session["tx_running"] = False
                session["tx_exit_code"] = rc
                if session.get("state") == "transmitting":
                    session["state"] = "done" if rc == 0 else "failed"
                    session["message"] = (
                        "发射完成" if rc == 0 else f"发射器退出码 {rc}"
                    )
                session["updated_at"] = _now()
            _cleanup_quick_jobs()

    threading.Thread(target=runner, daemon=True).start()


def stop() -> dict:
    with _lock:
        session = _session
        if not session:
            return {"stopped": False, "reason": "no session"}
        proc = session.get("tx_proc")
        job_id = session.get("job_id")
    if proc and proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
    if job_id:
        jobs.stop_job(job_id)
    _set_state(session, state="stopped", message="已停止", tx_running=False)
    return {"stopped": True, "session": _public(session)}


def tail_tx_log(lines: int = 60) -> str:
    with _lock:
        session = _session
        job_id = session.get("job_id") if session else None
    if not job_id:
        return ""
    path = jobs.job_dir(job_id) / "tx.log"
    if not path.exists():
        return ""
    text = path.read_text(encoding="utf-8", errors="replace").splitlines()
    return "\n".join(text[-lines:])
