"""One-click simulation orchestration.

A single call generates the IQ file and (optionally) starts the B210
transmitter.  The console only has to send a location and a motion type.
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

_lock = threading.Lock()
_session: dict[str, Any] | None = None
_health_cache: tuple[float, dict] | None = None

# Live (continuous) mode: generate fixed chunks while the TX plays them.
LIVE_CHUNK_S = 300.0
LIVE_PREBUFFER = 1
LIVE_MAX_AHEAD = 3
# Live control file (M12-1): the transmitter polls `gain=<dB>` off the send path.
CONTROL_FILE_NAME = "control.txt"
# Safety cap for unattended live playback.  Normal validation sessions are
# stopped explicitly after 60-300 s; this only keeps an orphaned process from
# transmitting for hours.
LIVE_TX_CAP_S = 30 * 60.0
STREAM_STORAGE_WARN = "[WARN] /dev/shm free bytes insufficient; falling back to disk tmp/"

# RF carrier and minimum sample rate per single-system signal.  The sample
# rate has to cover the primary-code main lobe, otherwise the IQ aliases.
SIGNAL_RF: dict[str, tuple[float, float]] = {
    "GPS L1 C/A": (1_575_420_000.0, 2_500_000.0),
    "GPS L1C": (1_575_420_000.0, 2_046_000.0),
    "GPS L2C": (1_227_600_000.0, 2_046_000.0),
    "GPS L5": (1_176_450_000.0, 20_460_000.0),
    "Galileo E1": (1_575_420_000.0, 2_500_000.0),
    "Galileo E5a": (1_176_450_000.0, 20_460_000.0),
    "Galileo E5b": (1_207_140_000.0, 20_460_000.0),
    "BeiDou B1I": (1_561_098_000.0, 4_092_000.0),
    "BeiDou B1C": (1_575_420_000.0, 2_046_000.0),
    "BeiDou B2I": (1_207_140_000.0, 4_092_000.0),
    "BeiDou B2a": (1_176_450_000.0, 20_460_000.0),
    "BeiDou B2b": (1_207_140_000.0, 20_460_000.0),
    "BeiDou B3I": (1_268_520_000.0, 20_460_000.0),
    "GLONASS G1 C/A": (1_602_000_000.0, 10_000_000.0),
    "GLONASS G2 C/A": (1_246_000_000.0, 10_000_000.0),
    "QZSS L1 C/A": (1_575_420_000.0, 2_500_000.0),
    "Multi L1 (GPS+GAL)": (1_575_420_000.0, 2_500_000.0),
    "Multi L1 (GPS+GAL+QZSS)": (1_575_420_000.0, 2_500_000.0),
    "Multi Wideband (BDS+GPS+GAL)": (1_568_259_000.0, 20_460_000.0),
}


def _signal_defaults(signal: str) -> dict[str, object]:
    """Map a console signal name to the constellation flags and RF defaults."""
    carrier, min_fs = SIGNAL_RF.get(signal, SIGNAL_RF["GPS L1 C/A"])
    wideband = signal.startswith("Multi Wideband")
    return {
        "wideband": wideband,
        "galileo": wideband
        or (
            ("Galileo" in signal or "GAL" in signal)
            and "E5a" not in signal
            and "E5b" not in signal
        ),
        "beidou": wideband
        or (
            "BeiDou" in signal
            and "B2a" not in signal
            and "B2b" not in signal
            and "B2I" not in signal
            and "B1C" not in signal
        ),
        "b1c": "B1C" in signal,
        "b2a": "B2a" in signal,
        "b2b": "B2b" in signal,
        "b2i": "B2I" in signal,
        "b3i": "B3I" in signal,
        "e5a": "E5a" in signal,
        "e5b": "E5b" in signal,
        "gps_l5": signal == "GPS L5",
        "gps_l2c": signal == "GPS L2C",
        "l1c": signal == "GPS L1C",
        "glonass": "GLONASS" in signal and "G2" not in signal,
        "glonass_g2": "GLONASS" in signal and "G2" in signal,
        "qzss": "QZSS" in signal,
        "carrier": carrier,
        "min_fs": min_fs,
    }


def _now() -> str:
    return datetime.now(UTC).isoformat()


def _parse_utc(value: str) -> datetime:
    dt = datetime.fromisoformat(value.replace("Z", "+00:00"))
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=UTC)
    return dt.astimezone(UTC)


def _needs_retime(start_time: str, meta: dict) -> bool:
    """True when the requested instant is outside the uploaded nav file."""
    first = meta.get("first_epoch")
    last = meta.get("last_epoch")
    if not first or not last:
        return False
    try:
        start = _parse_utc(start_time)
        lo = _parse_utc(str(first))
        hi = _parse_utc(str(last))
    except ValueError:
        return False
    return start < lo or start > hi


def _validate_start(start_time: str, meta: dict) -> None:
    """Deprecated compatibility shim; arbitrary times are retimed instead."""
    _needs_retime(start_time, meta)


def _live_chunk_seconds(fs: float) -> float:
    """Chunk length that keeps a few IQ chunks inside /dev/shm.

    Target about 3 GB per chunk.  GPS at 2.5 Msps fits the historical 300 s;
    B1I at 4.092 Msps lands at 180 s; 20.46 Msps signals (L5/E5a/E5b/B3I) need
    30 s to stay near 3 GB.  The floor is 10 s so a future 61.44 Msps signal
    still fits instead of being forced to 60 s (4.9 GB at 20.46 Msps, ~20 GB
    with the 3-chunk read-ahead, which overflows a 16 GB tmpfs).  Every step is
    a multiple of 10 s, hence a whole number of 1 ms / 4 ms / 10 ms code
    periods, so chunk boundaries stay phase-continuous.
    """
    return float(max(10, min(300, int(3_000_000_000.0 / (4.0 * fs)) // 10 * 10)))


def _mcr_for_rate(fs: float) -> int:
    """Choose a B210 master clock rate that reproduces ``fs`` exactly."""
    return sdr.mcr_for_rate(fs)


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
        if k not in ("tx_proc", "created_ts", "lock", "stop_event", "stream_dir")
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
    tx_log: Path | None = None
    if session.get("stream_dir"):
        tx_log = Path(session["stream_dir"]) / "tx.log"
    elif session.get("job_id"):
        tx_log = jobs.job_dir(session["job_id"]) / "tx.log"
    if tx_log is not None and tx_log.exists():
        tail = _read_tx_tail(tx_log)
        sent = _parse_tx_progress(tail)
        if sent is not None:
            out["tx_sent_s"] = sent
        # Optional live telemetry: keep the contract stable, only add keys when
        # the transmitter has actually logged them.
        out.update(_parse_tx_telemetry(tail))
    if session.get("created_ts"):
        out["age_s"] = round(time.time() - session["created_ts"], 1)
    return out


_PROGRESS_RE = re.compile(r"progress:\s*([0-9.]+)\s*s\s*/")
_UNDERFLOW_RE = re.compile(r"underflows=(\d+)")
_RATE_RE = re.compile(r"([0-9]+(?:\.[0-9]+)?)\s*Msps")
_STALLS_RE = re.compile(r"(?:source_)?stalls=(\d+)")
_GAIN_LINE_RE = re.compile(r"\[control\] set_tx_gain=([0-9.]+)")


def _read_tx_tail(path: Path, limit: int = 40) -> list[str]:
    """Read only the last few lines so /quick/status stays O(1) per poll."""
    try:
        return path.read_text(encoding="utf-8", errors="replace").splitlines()[-limit:]
    except OSError:
        return []


def _parse_tx_progress(lines: list[str]) -> float | None:
    for line in reversed(lines):
        match = _PROGRESS_RE.search(line)
        if match:
            try:
                return float(match.group(1))
            except ValueError:
                return None
    return None


def _parse_tx_telemetry(lines: list[str]) -> dict[str, float | int]:
    """Extract underflows, source stalls, rate and live gain from tx.log tail."""
    out: dict[str, float | int] = {}
    for line in reversed(lines):
        if "stalls=" in line and "source_stalls" not in out:
            stalls = _STALLS_RE.search(line)
            if stalls:
                try:
                    out["source_stalls"] = int(stalls.group(1))
                except ValueError:
                    pass
        if "[control] set_tx_gain=" in line and "gain_online" not in out:
            gain = _GAIN_LINE_RE.search(line)
            if gain:
                try:
                    out["gain_online"] = round(float(gain.group(1)), 2)
                except ValueError:
                    pass
        if "underflows=" in line and "underflows" not in out:
            uf = _UNDERFLOW_RE.search(line)
            if uf:
                try:
                    out["underflows"] = int(uf.group(1))
                except ValueError:
                    pass
            rate = _RATE_RE.search(line)
            if rate:
                try:
                    out["tx_rate_msps"] = round(float(rate.group(1)), 3)
                except ValueError:
                    pass
    return out


def _shm_free_gb() -> float | None:
    """Free space on /dev/shm (None on hosts without tmpfs)."""
    try:
        return round(shutil.disk_usage("/dev/shm").free / 1024**3, 2)
    except OSError:
        return None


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


_ACTIVE_STATES = {"queued", "generating", "starting_tx", "transmitting"}


class SessionConflict(RuntimeError):
    """A session already owns the transmitter (HTTP 409 unless force=true)."""

    def __init__(self, session: dict[str, Any]):
        super().__init__("a simulation is already running")
        self.session = {
            "id": session.get("id"),
            "signal": session.get("signal"),
            "state": session.get("state"),
            "started_at": session.get("created_at") or session.get("updated_at"),
            "tx_running": bool(session.get("tx_running")),
        }


class SessionMismatch(RuntimeError):
    """The caller tried to stop a session that it does not own."""

    def __init__(self, current: str | None, requested: str):
        super().__init__("session_id does not match the active session")
        self.current = current
        self.requested = requested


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


def _align_route_duration(meta_traj: dict[str, Any], duration: float) -> float:
    """Fit a non-streaming route to gnss-sim's 0.1 s duration grid.

    The trajectory CSV is sampled at 10 Hz, so a route can end on a
    non-multiple such as ``365.096 s`` while ``--duration`` is ``365.1 s``.
    Round the requested duration up and keep a short stationary tail so the
    simulator never sees a trajectory that ends just before ``--duration``.
    """
    aligned = math.ceil(round(float(meta_traj["duration_s"]) * 10.0, 6) - 1e-9) / 10.0
    if aligned > duration + 1e-9:
        duration = aligned
    if duration + 0.2 > float(meta_traj["duration_s"]):
        extended = trajectory.extend_hold(Path(meta_traj["path"]), duration + 0.2)
        if extended > 0.0:
            meta_traj["duration_s"] = max(float(meta_traj["duration_s"]), extended)
    return duration


def _prepare_and_run(session: dict[str, Any], req: dict[str, Any]) -> None:
    doc = defaults.load()
    meta = defaults.resolve_ephemeris()
    if not meta:
        raise RuntimeError("还没有星历文件，请先在「高级 → 星历」上传")
    start_time = req.get("start") or defaults.resolve_start(meta)
    retime = _needs_retime(start_time, meta)
    if retime and not ui_settings.load().get("auto_retime", True):
        raise RuntimeError(
            "仿真时间超出当前星历有效期，且设置中关闭了自动外推；"
            "请获取最新星历，或在设置中启用「超出星历时间自动外推」"
        )
    duration = float(req.get("duration_s") or doc["duration_s"])
    signal = (req.get("signal") or doc["signal"]).strip()
    sig = _signal_defaults(signal)
    galileo = bool(sig["galileo"])
    beidou = bool(sig["beidou"])
    b1c = bool(sig["b1c"])
    b2a = bool(sig["b2a"])
    b2b = bool(sig["b2b"])
    b2i = bool(sig["b2i"])
    b3i = bool(sig["b3i"])
    e5a = bool(sig["e5a"])
    e5b = bool(sig["e5b"])
    gps_l5 = bool(sig["gps_l5"])
    gps_l2c = bool(sig["gps_l2c"])
    gps_l1c = bool(sig["l1c"])
    glonass = bool(sig["glonass"])
    glonass_g2 = bool(sig["glonass_g2"])
    qzss = bool(sig["qzss"])
    wideband = bool(sig["wideband"])
    with_gps = bool(req.get("with_gps") or signal.startswith("Multi L1") or wideband)
    if with_gps and not (qzss or galileo):
        raise RuntimeError("with_gps 只用于 1575.42 MHz 的 QZSS / Galileo+GPS 同频组合")
    raw_outages = req.get("outage_windows") or []
    outage_windows = [
        {"start_s": float(w["start_s"]), "end_s": float(w["end_s"])}
        for w in raw_outages
    ]
    carrier = float(sig["carrier"])
    min_fs = float(sig["min_fs"])
    fs = max(float(req.get("fs") or doc["fs"]), min_fs)
    chunk_s = _live_chunk_seconds(fs)
    gain = float(req.get("gain") if req.get("gain") is not None else doc["gain"])
    atten = float(req.get("atten_db") if req.get("atten_db") is not None else doc["atten_db"])
    cn0 = float(req.get("cn0") or doc["cn0"])
    session["cn0"] = cn0
    session["signal"] = signal
    session["gain"] = gain
    session["atten_db"] = atten
    session["ephemeris_id"] = meta.get("id")
    session["sim_start"] = start_time
    session["retime"] = retime
    max_sat = int(req.get("max_sat") if req.get("max_sat") is not None else doc["max_sat"])
    gal_max_sat = int(
        req.get("gal_max_sat")
        if req.get("gal_max_sat") is not None
        else doc.get("gal_max_sat", 8)
    )
    bds_max_sat = int(
        req.get("bds_max_sat")
        if req.get("bds_max_sat") is not None
        else doc.get("bds_max_sat", 10)
    )
    route_hold_s = float(
        req.get("route_hold_s")
        if req.get("route_hold_s") is not None
        else doc.get("route_hold_s", 120.0)
    )

    params: dict[str, Any] = {
        "name": req.get("name") or f"{req['mode']}-{req['lat']:.4f},{req['lon']:.4f}",
        "rinex": meta["path"],
        "start": start_time,
        "retime": retime,
        "duration_s": duration,
        "chunk_s": chunk_s,
        "fs": fs,
        "freq": carrier,
        "lat": req["lat"],
        "lon": req["lon"],
        "alt": req["alt"],
        "cn0": cn0,
        "elev_mask": float(doc["elev_mask"]),
        "max_sat": max_sat,
        "gal_max_sat": gal_max_sat,
        "bds_max_sat": bds_max_sat,
        "route_hold_s": route_hold_s,
        "galileo": galileo,
        "galileo_e5a": e5a,
        "galileo_e5b": e5b,
        "gps_l5": gps_l5,
        "gps_l2c": gps_l2c,
        "gps_l1c": gps_l1c,
        "glonass": glonass,
        "glonass_g2": glonass_g2,
        "qzss": qzss,
        "qzss_ignore_health": bool(req.get("qzss_ignore_health") or False),
        "with_gps": with_gps,
        "wideband_b1i_l1": wideband,
        "beidou": beidou,
        "beidou_b2a": b2a,
        "beidou_b1c": b1c,
        "beidou_b2b": b2b,
        "beidou_b2i": b2i,
        "beidou_b3i": b3i,
        "no_gps": (not with_gps) and signal.startswith(("Galileo", "BeiDou", "GLONASS", "QZSS")),
        "outage_windows": outage_windows,
        "iono_model": str(session.get("iono_model") or "off"),
        "tropo_model": str(session.get("tropo_model") or "off"),
        "elev_cn0_model": str(session.get("elev_cn0_model") or "off"),
        "mask_sectors": list(session.get("mask_sectors") or []),
        "multipath": session.get("multipath"),
        "jammers": list(session.get("jammers") or []),
        "atten_db": atten,
        "tx_channel": int(
            req.get("tx_channel") if req.get("tx_channel") is not None else 0
        ),
        "quick": True,
        "mode": req["mode"],
        "loop": bool(req.get("loop") if req.get("loop") is not None else doc["loop"]),
    }

    if req["mode"] == "route":
        segments = req.get("segments") or []
        if segments:
            coords: list[list[float]] = []
            for seg in segments:
                seg_coords = (seg.get("geometry") or {}).get("coordinates") or []
                for coord in seg_coords:
                    if not coords or list(coord) != coords[-1]:
                        coords.append([float(coord[0]), float(coord[1])])
            geometry = {"type": "LineString", "coordinates": coords}
            if len(coords) < 2:
                raise RuntimeError("路径模式至少要两个点")
            parsed_segments = [TrajectorySegment(**seg) for seg in segments]
        else:
            geometry = req.get("geometry")
            parsed_segments = []
            if not geometry or len(geometry.get("coordinates", [])) < 2:
                raise RuntimeError("路径模式至少要两个点")
        preset = req.get("preset") or "car_city"
        profile = MotionProfile(
            preset=preset,  # type: ignore[arg-type]
            target_speed_mps=req.get("motion_speed_mps"),
            accel_mps2=req.get("motion_accel_mps2"),
            decel_mps2=req.get("motion_decel_mps2"),
            stop_at_end_s=float(req.get("stop_at_end_s") or 0.0),
        )
        treq = TrajectoryRequest(
            geometry=geometry,
            segments=parsed_segments,
            profile=profile,
            altitude_m=float(req["alt"]),
            climb_m=float(req.get("climb_m") or 0.0),
            rate_hz=10.0,
        )
        meta_traj = trajectory.save_trajectory(
            treq, hold_s=route_hold_s
        )
        if not params["loop"]:
            # Non-streaming jobs must cover the whole route; align to the
            # 0.1 s truth grid and keep a tail hold instead of silently
            # truncating the motion.
            duration = _align_route_duration(meta_traj, duration)
            params["duration_s"] = duration
        params["trajectory"] = meta_traj["path"]
        params["trajectory_id"] = meta_traj["id"]
        params["preset"] = preset
        params["route_distance_m"] = meta_traj["distance_m"]
        params["route_duration_s"] = meta_traj["duration_s"]
        warnings = meta_traj.get("warnings") or []
        if warnings:
            params["warnings"] = warnings

    # Reclaim old data before a run instead of filling the disk and failing.
    need_s = min(duration, chunk_s) if params["loop"] else duration
    cleanup.ensure_space(cleanup.estimate_iq_bytes(need_s, fs))

    if params["loop"]:
        tx_wanted = req.get("tx")
        if tx_wanted is None:
            tx_wanted = bool(doc.get("tx_after_generate", True))
        if tx_wanted and settings.allow_tx:
            _run_live(session, params, gain)
            return

    _set_state(session, message="创建生成任务", state="queued")
    job = jobs.create_job(params)
    session["job_id"] = job["id"]
    jobs.start_job(job["id"])
    _set_state(
        session,
        state="generating",
        message="生成 IQ 信号",
        generated_started_at=_now(),
        generated_started_ts=time.time(),
    )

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

    _set_state(
        session,
        generated_ended_at=_now(),
        generated_ended_ts=time.time(),
        progress=1.0,
    )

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


def _sim_bin() -> Path:
    env = os.environ.get("GNSS_SIM_BIN")
    if env:
        return Path(env)
    return settings.root / "app" / "target" / "release" / "gnss-sim"


def _parse_iso(value: str) -> datetime:
    dt = datetime.fromisoformat(value.replace("Z", "+00:00"))
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=UTC)
    return dt.astimezone(UTC)


def _add_seconds(value: str, seconds: float) -> str:
    dt = _parse_iso(value) + timedelta(seconds=seconds)
    return dt.isoformat().replace("+00:00", "Z")


def _traj_rows(path: Path) -> list[tuple[float, float, float, float]]:
    rows: list[tuple[float, float, float, float]] = []
    with path.open(newline="", encoding="utf-8") as f:
        for row in csv.reader(f):
            if not row or row[0].strip().lower().startswith("t"):
                continue
            rows.append((float(row[0]), float(row[1]), float(row[2]), float(row[3])))
    rows.sort(key=lambda r: r[0])
    return rows


def _lerp(rows: list[tuple[float, float, float, float]], t: float) -> tuple[float, float, float]:
    if t <= rows[0][0]:
        return rows[0][1], rows[0][2], rows[0][3]
    if t >= rows[-1][0]:
        return rows[-1][1], rows[-1][2], rows[-1][3]
    lo, hi = 0, len(rows) - 1
    while hi - lo > 1:
        mid = (lo + hi) // 2
        if rows[mid][0] <= t:
            lo = mid
        else:
            hi = mid
    a, b = rows[lo], rows[hi]
    f = (t - a[0]) / (b[0] - a[0]) if b[0] > a[0] else 0.0
    return (
        a[1] + (b[1] - a[1]) * f,
        a[2] + (b[2] - a[2]) * f,
        a[3] + (b[3] - a[3]) * f,
    )


def _write_slice(
    rows: list[tuple[float, float, float, float]],
    offset: float,
    duration: float,
    path: Path,
) -> None:
    end = offset + duration
    pts: list[tuple[float, float, float, float]] = [(0.0, *_lerp(rows, offset))]
    for row in rows:
        if offset < row[0] < end:
            pts.append((row[0] - offset, row[1], row[2], row[3]))
    pts.append((duration, *_lerp(rows, end)))
    with path.open("w", encoding="utf-8") as f:
        f.write("t,lat,lon,alt\n")
        for t, lat, lon, alt in pts:
            f.write(f"{t:.6f},{lat:.9f},{lon:.9f},{alt:.3f}\n")


def _count_chunks(stream_dir: Path) -> int:
    return len(list(stream_dir.glob("chunk_*.iq")))


def _taskset_prefix(kind: str) -> list[str]:
    """Pin TX/UHD and the IQ generator to disjoint CPU sets.

    At 20.46 Msps the USB3 TX path underflows whenever the generator workers
    share cores with UHD's threads.  Bench A/B: shared cores -> 12-26
    underflows per 4 min, TX on 0-3 + generator on 4..N-1 -> 0.
    """
    taskset = shutil.which("taskset")
    if not taskset:
        return []
    cores = os.cpu_count() or 1
    if cores < 8:
        return []
    if kind == "tx":
        cpus = os.environ.get("GNSS_TX_CPUS", "0-3")
    else:
        cpus = os.environ.get("GNSS_SYNTH_CPUS", f"4-{cores - 1}")
    return [taskset, "-c", cpus]


def _with_taskset(cmd: list[str], kind: str = "tx") -> list[str]:
    return _taskset_prefix(kind) + cmd


def _chunk_pool_dir(stream_dir: Path) -> Path:
    return stream_dir / "free"


def _preallocate_chunk_pool(stream_dir: Path, chunk_bytes: int) -> None:
    """Reserve the live chunk ring up front so page allocation happens before TX.

    Creating a fresh multi-GB tmpfs file while the USRP is transmitting stalls
    the USB3 path long enough to underflow at 20.46 Msps, so FollowDir returns
    consumed chunks to `free/` and the generator rewrites them in place.
    """
    pool = _chunk_pool_dir(stream_dir)
    pool.mkdir(parents=True, exist_ok=True)
    for index in range(LIVE_MAX_AHEAD + 1):
        slot = pool / f"chunk_{index + 1:06d}.iq"
        if slot.exists():
            continue
        try:
            fd = os.open(slot, os.O_CREAT | os.O_RDWR, 0o644)
            try:
                # tmpfs ftruncate() stays sparse; posix_fallocate() really
                # allocates (and zeroes) the pages up front, before TX starts.
                os.posix_fallocate(fd, 0, chunk_bytes)
            finally:
                os.close(fd)
        except OSError:
            try:
                with slot.open("wb") as handle:
                    handle.truncate(chunk_bytes)
            except OSError:
                return


def _acquire_recycled_chunk(stream_dir: Path, build: Path) -> bool:
    """Move a consumed chunk back to `build/rf.iq`; True when its pages are reused."""
    pool = _chunk_pool_dir(stream_dir)
    try:
        candidates = sorted(pool.glob("chunk_*.iq"))
    except OSError:
        return False
    if not candidates:
        return False
    try:
        os.replace(candidates[0], build / "rf.iq")
        return True
    except OSError:
        return False


def _plan_chunk(
    rows: list[tuple[float, float, float, float]] | None,
    stream_dir: Path,
    index: int,
    params: dict[str, Any],
) -> dict[str, Any]:
    chunk_s = float(params.get("chunk_s", LIVE_CHUNK_S))
    offset = index * chunk_s
    if rows:
        if offset < rows[-1][0]:
            traj = stream_dir / f"traj_{index:06d}.csv"
            _write_slice(rows, offset, chunk_s, traj)
            lat, lon, alt = _lerp(rows, offset)
            return {"trajectory": traj, "lat": lat, "lon": lon, "alt": alt}
        lat, lon, alt = rows[-1][1], rows[-1][2], rows[-1][3]
        return {"lat": lat, "lon": lon, "alt": alt}
    return {"lat": params["lat"], "lon": params["lon"], "alt": params["alt"]}


def _last_truth_utc(path: Path) -> str | None:
    """Read the last UTC value already present in a truth CSV."""
    try:
        with path.open("rb") as handle:
            handle.seek(0, os.SEEK_END)
            size = handle.tell()
            handle.seek(max(0, size - 8192))
            tail = handle.read().decode("utf-8", errors="replace")
    except OSError:
        return None
    for line in reversed(tail.splitlines()):
        if line and not line.startswith("utc,"):
            return line.split(",", 1)[0]
    return None


def _publish_live_truth(build: Path, stream_dir: Path, index: int) -> None:
    """Keep one continuous ``truth.csv`` for the whole live stream.

    Each chunk is generated with its own absolute start time but a fresh
    ``truth.csv``.  Appending every chunk after the first preserves all
    epochs; the shared boundary epoch (``duration`` is inclusive on both
    sides) is skipped so UTC stays unique and monotonic.
    """
    src = build / "truth.csv"
    if not src.exists():
        return
    dst = stream_dir / "truth.csv"
    if index > 0 and dst.exists():
        last_utc = _last_truth_utc(dst)
        with (
            src.open("r", encoding="utf-8", newline="") as fin,
            dst.open("a", encoding="utf-8", newline="") as fout,
        ):
            next(fin, None)  # skip the repeated header
            if last_utc is not None:
                # A chunk that was cut short may not end in a newline.
                with dst.open("rb") as tail:
                    tail.seek(0, os.SEEK_END)
                    if tail.tell() > 0:
                        tail.seek(-1, os.SEEK_END)
                        if tail.read(1) != b"\n":
                            fout.write("\n")
                for line in fin:
                    if line.split(",", 1)[0] > last_utc:
                        fout.write(line)
            else:
                shutil.copyfileobj(fin, fout)
        src.unlink()
    else:
        os.replace(src, dst)


def _clip_outage_windows(
    windows: list[dict[str, float]] | None,
    chunk_start_s: float,
    chunk_dur_s: float,
) -> list[tuple[float, float]]:
    """Shift scenario-level `[start_s, end_s)` outage windows into chunk time."""
    clipped: list[tuple[float, float]] = []
    if not windows or chunk_dur_s <= 0:
        return clipped
    chunk_end_s = chunk_start_s + chunk_dur_s
    for w in windows:
        start_s = float(w["start_s"])
        end_s = float(w["end_s"])
        lo = max(chunk_start_s, start_s) - chunk_start_s
        hi = min(chunk_end_s, end_s) - chunk_start_s
        if hi > lo + 1e-9:
            clipped.append((round(lo, 6), round(hi, 6)))
    return clipped


def _live_cmd(
    params: dict[str, Any],
    plan: dict[str, Any],
    out_dir: Path,
    chunk_offset_s: float,
    reused: bool,
) -> list[str]:
    """Build one live-chunk ``gnss-sim`` argv.

    Pure so tests can assert the atmosphere flags without spawning a process.
    Keep the default (off/off) argv bit-for-bit identical to earlier releases.
    """
    chunk_s = float(params.get("chunk_s", LIVE_CHUNK_S))
    cmd = _with_taskset([
        str(_sim_bin()),
        "--rinex",
        str(params["rinex"]),
        "--start",
        _add_seconds(str(params["start"]), chunk_offset_s),
        "--duration",
        str(chunk_s),
        "--fs",
        str(params["fs"]),
        "--freq",
        str(params["freq"]),
        "--out",
        str(out_dir),
        "--cn0",
        str(params["cn0"]),
        "--elev-mask",
        str(params["elev_mask"]),
        f"--lat={plan['lat']}",
        f"--lon={plan['lon']}",
        f"--alt={plan['alt']}",
        "--max-sat",
        str(int(params["max_sat"])),
        "--tx-backoff-db",
        str(params.get("atten_db", 0.0)),
    ], "synth")
    if params.get("galileo"):
        cmd += ["--galileo", "--gal-max-sat", str(int(params.get("gal_max_sat", 8)))]
    if params.get("galileo_e5a"):
        cmd += ["--galileo-e5a", "--gal-max-sat", str(int(params.get("gal_max_sat", 8)))]
    if params.get("galileo_e5b"):
        cmd += ["--galileo-e5b", "--gal-max-sat", str(int(params.get("gal_max_sat", 8)))]
    if params.get("gps_l5"):
        cmd += ["--gps-l5"]
    if params.get("gps_l2c"):
        cmd += ["--gps-l2c"]
    if params.get("gps_l1c"):
        cmd += ["--gps-l1c"]
    if params.get("glonass"):
        cmd += ["--glonass"]
    if params.get("glonass_g2"):
        cmd += ["--glonass-g2"]
    if params.get("qzss"):
        cmd += ["--qzss"]
        if params.get("qzss_ignore_health"):
            cmd += ["--qzss-ignore-health"]
    if params.get("with_gps"):
        cmd += ["--with-gps"]
    if params.get("beidou"):
        cmd += ["--beidou", "--bds-max-sat", str(int(params.get("bds_max_sat", 12)))]
    if params.get("beidou_b2a"):
        cmd += ["--beidou-b2a", "--bds-max-sat", str(int(params.get("bds_max_sat", 12)))]
    if params.get("beidou_b1c"):
        cmd += ["--beidou-b1c", "--bds-max-sat", str(int(params.get("bds_max_sat", 12)))]
    if params.get("beidou_b2b"):
        cmd += ["--beidou-b2b", "--bds-max-sat", str(int(params.get("bds_max_sat", 12)))]
    if params.get("beidou_b2i"):
        cmd += ["--beidou-b2i", "--bds-max-sat", str(int(params.get("bds_max_sat", 12)))]
    if params.get("beidou_b3i"):
        cmd += ["--beidou-b3i"]
    if params.get("no_gps"):
        cmd += ["--no-gps"]
    if params.get("wideband_b1i_l1"):
        cmd += ["--wideband-b1i-l1"]
    if params.get("iono_model") == "klobuchar":
        cmd += ["--iono", "klobuchar"]
    if params.get("tropo_model") == "saastamoinen":
        cmd += ["--tropo", "saastamoinen"]
    cmd += jobs.impairment_flags(params)
    if params.get("retime"):
        cmd += ["--retime", "--retime-to", str(params["start"])]
    for lo, hi in _clip_outage_windows(
        params.get("outage_windows"), chunk_offset_s, chunk_s
    ):
        cmd += ["--outage", f"{lo:g}:{hi:g}"]
    if plan.get("trajectory"):
        cmd += ["--trajectory", str(plan["trajectory"])]
    if reused:
        cmd += ["--reuse-out"]
    return cmd


def _generate_live_chunk(
    params: dict[str, Any],
    plan: dict[str, Any],
    stream_dir: Path,
    index: int,
    stop: threading.Event,
) -> bool:
    build = stream_dir / "build"
    shutil.rmtree(build, ignore_errors=True)
    build.mkdir(parents=True, exist_ok=True)
    chunk_s = float(params.get("chunk_s", LIVE_CHUNK_S))
    chunk_offset_s = index * chunk_s
    reused = _acquire_recycled_chunk(stream_dir, build)
    cmd = _live_cmd(params, plan, build, chunk_offset_s, reused)
    with (stream_dir / "generate.log").open("a", encoding="utf-8") as log:
        log.write(f"=== chunk {index + 1} @ {_now()} ===\n")
        log.write("$ " + " ".join(cmd) + "\n")
        log.flush()
        proc = subprocess.Popen(
            cmd,
            cwd=str(settings.root / "app"),
            stdout=log,
            stderr=subprocess.STDOUT,
            text=True,
        )
        while proc.poll() is None:
            if stop.is_set():
                proc.terminate()
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    try:
                        proc.wait(timeout=2)
                    except subprocess.TimeoutExpired:
                        pass
                return False
            time.sleep(0.2)
        if proc.returncode != 0:
            raise RuntimeError(f"chunk {index + 1} generation failed (rc={proc.returncode})")

    iq = build / "rf.iq"
    if not iq.exists():
        raise RuntimeError(f"chunk {index + 1} produced no rf.iq")
    target = stream_dir / f"chunk_{index + 1:06d}.iq"
    os.replace(iq, target.with_suffix(".iq.tmp"))
    os.replace(target.with_suffix(".iq.tmp"), target)
    _publish_live_truth(build, stream_dir, index)
    for name in ("manifest.json", "rf.sigmf-meta"):
        src = build / name
        if src.exists():
            os.replace(src, stream_dir / name)
    shutil.rmtree(build, ignore_errors=True)
    return True


def _spawn_live_tx(
    session: dict[str, Any],
    params: dict[str, Any],
    gain: float,
    stream_dir: Path,
) -> subprocess.Popen[str]:
    tx_bin = _tx_bin()
    if not tx_bin.exists():
        reason = f"gnss-tx 未编译：{tx_bin}"
        safety.record_tx_audit(
            "quick_live",
            False,
            reason,
            {
                "signal": session.get("signal"),
                "freq": params.get("freq"),
                "fs": params.get("fs"),
                "gain": gain,
                "tx_channel": int(params.get("tx_channel", 0)),
                "serial": settings.device_serial,
            },
        )
        raise RuntimeError(reason)
    fpga_ok, fpga_reason = safety.verify_fpga_for_tx()
    if not fpga_ok:
        safety.record_tx_audit(
            "quick_live",
            False,
            fpga_reason,
            {
                "signal": session.get("signal"),
                "freq": params.get("freq"),
                "fs": params.get("fs"),
                "gain": gain,
                "tx_channel": int(params.get("tx_channel", 0)),
                "serial": settings.device_serial,
            },
        )
        raise RuntimeError(fpga_reason)
    fs = float(params["fs"])
    mcr = _mcr_for_rate(fs)
    bw = sdr.bandwidth_for_rate(fs)
    tx_channel = int(params.get("tx_channel", 0))
    cmd = _with_taskset([
        str(tx_bin),
        "--follow-dir",
        str(stream_dir),
        "--rate",
        str(fs),
        "--freq",
        str(params["freq"]),
        "--gain",
        str(gain),
        "--bandwidth",
        str(bw),
        "--duration",
        str(LIVE_TX_CAP_S),
        "--mcr",
        str(mcr),
        "--channel",
        str(tx_channel),
        "--args",
        f"serial={settings.device_serial}",
        "--start-delay",
        "2",
        "--num-send-frames",
        os.environ.get("GNSS_TX_SEND_FRAMES", "4096"),
        "--control-file",
        str(stream_dir / CONTROL_FILE_NAME),
        "--tx",
    ])
    safety.record_tx_audit(
        "quick_live",
        True,
        fpga_reason,
        {
            "signal": session.get("signal"),
            "freq": params.get("freq"),
            "fs": fs,
            "mcr": mcr,
            "gain": gain,
            "tx_channel": tx_channel,
            "serial": settings.device_serial,
            "stream_dir": str(stream_dir),
        },
    )
    env = os.environ.copy()
    env["GNSS_ALLOW_TX"] = "1"
    control_path = stream_dir / CONTROL_FILE_NAME
    try:
        control_path.write_text(f"gain={float(gain):.2f}\n", encoding="utf-8")
    except OSError:
        control_path = None
    log = (stream_dir / "tx.log").open("w", encoding="utf-8")
    log.write("$ " + " ".join(cmd) + "\n")
    log.flush()
    proc = subprocess.Popen(
        cmd,
        cwd=str(settings.root / "app"),
        stdout=log,
        stderr=subprocess.STDOUT,
        text=True,
        env=env,
    )
    log.close()
    with _lock:
        session["tx_proc"] = proc
        session["control_path"] = str(control_path) if control_path else None
        session["gain"] = float(gain)
        session["state"] = "transmitting"
        session["message"] = "持续发射（流式生成）"
        session["progress"] = 1.0
        session["tx_started_ts"] = time.time()
        session["tx_started_at"] = _now()
        session["tx_running"] = True
    return proc


def _choose_stream_dir(shm: Path, tmp_dir: Path, need_bytes: int, stamp: str) -> tuple[Path, str]:
    """Pick tmpfs when it can hold the whole live window, else disk tmp/."""
    try:
        shm_ok = shm.is_dir() and shutil.disk_usage(shm).free > need_bytes
    except OSError:
        shm_ok = False
    root = shm if shm_ok else tmp_dir
    return root / f"gnss_live_{stamp}", "shm" if shm_ok else "disk"


def _note_stream_storage(stream_dir: Path, storage: str, need_bytes: int) -> None:
    """Make a disk fallback visible in generate.log (it causes underflows)."""
    if storage == "shm":
        return
    with (stream_dir / "generate.log").open("a", encoding="utf-8") as log:
        log.write(f"{STREAM_STORAGE_WARN} (need {need_bytes} bytes)\n")


def _run_live(session: dict[str, Any], params: dict[str, Any], gain: float) -> None:
    """Generate time-continuous chunks and stream them until stopped."""
    stamp = datetime.now(UTC).strftime("%Y%m%d_%H%M%S") + "_" + os.urandom(3).hex()
    layout = store()
    meta_dir = layout.runs / f"live_{stamp}"
    meta_dir.mkdir(parents=True, exist_ok=True)
    inputs = jobs.snapshot_inputs(params, meta_dir)
    shm = Path("/dev/shm")
    chunk_s = float(params.get("chunk_s", LIVE_CHUNK_S))
    chunk_bytes = cleanup.estimate_iq_bytes(chunk_s, float(params["fs"]))
    # The loop keeps up to LIVE_MAX_AHEAD chunks queued plus the one the
    # transmitter is currently draining, so budget for all of them.
    need_bytes = (LIVE_MAX_AHEAD + 1) * chunk_bytes + 1024**3
    # Chunks live in tmp/ (or tmpfs); only the small truth/log files are kept
    # in runs/.  This keeps the run directory small and movable.
    stream_dir, stream_storage = _choose_stream_dir(shm, layout.tmp, need_bytes, stamp)
    shutil.rmtree(stream_dir, ignore_errors=True)
    stream_dir.mkdir(parents=True, exist_ok=True)
    # Reserve the chunk ring before TX: fresh multi-GB tmpfs allocations during
    # transmission stall USB3 and underflow at 20.46 Msps.
    _preallocate_chunk_pool(stream_dir, chunk_bytes)
    session["stream_dir"] = str(stream_dir)
    session["stream_storage"] = stream_storage
    _note_stream_storage(stream_dir, stream_storage, need_bytes)
    _set_state(
        session,
        state="generating",
        live=True,
        message="预生成持续信号",
        generated_started_at=_now(),
        generated_started_ts=time.time(),
        progress=0.0,
    )

    rows = None
    if params.get("trajectory"):
        rows = _traj_rows(Path(params["trajectory"]))

    stop: threading.Event = session["stop_event"]
    tx_proc: subprocess.Popen[str] | None = None
    index = 0
    error: str | None = None
    stopped_early = False

    chunk_s = float(params.get("chunk_s", LIVE_CHUNK_S))
    try:
        while not stop.is_set() and index * chunk_s < LIVE_TX_CAP_S:
            while (
                _count_chunks(stream_dir) >= LIVE_MAX_AHEAD
                and not stop.is_set()
                and (tx_proc is None or tx_proc.poll() is None)
            ):
                time.sleep(0.25)
            if tx_proc is not None and tx_proc.poll() is not None:
                break
            if stop.is_set():
                stopped_early = True
                break

            plan = _plan_chunk(rows, stream_dir, index, params)
            if not _generate_live_chunk(params, plan, stream_dir, index, stop):
                stopped_early = True
                break
            index += 1
            _set_state(
                session,
                chunks_generated=index,
                progress=min(1.0, index / float(LIVE_PREBUFFER)),
                message=f"预生成持续信号（{index} 段）"
                if tx_proc is None
                else "持续发射（流式生成）",
            )

            if tx_proc is None and index >= LIVE_PREBUFFER:
                tx_proc = _spawn_live_tx(session, params, gain, stream_dir)

            if tx_proc is not None and tx_proc.poll() is not None:
                break
    except Exception as exc:  # surfaced through /quick/status
        error = str(exc)
    finally:
        rc: int | None = None
        if tx_proc is not None:
            rc = tx_proc.poll()
            if rc is None:
                tx_proc.terminate()
                try:
                    rc = tx_proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    tx_proc.kill()
                    try:
                        rc = tx_proc.wait(timeout=2)
                    except subprocess.TimeoutExpired:
                        rc = -9
        _set_state(
            session,
            tx_running=False,
            tx_exit_code=rc,
            generated_ended_at=_now(),
            generated_ended_ts=time.time(),
            artifacts=[
                name
                for name in ("truth.csv", "manifest.json", "tx.log")
                if (stream_dir / name).exists()
            ],
        )
        if error:
            _set_state(session, state="failed", message=error)
        elif tx_proc is None:
            if stopped_early or stop.is_set():
                _set_state(session, state="stopped", message="已停止")
        elif stopped_early or stop.is_set():
            _set_state(session, state="stopped", message="已停止持续发射")
        elif rc == 0:
            _set_state(session, state="done", message="持续发射完成（达到上限）")
        else:
            _set_state(session, state="failed", message=f"发射器退出码 {rc}")

        # Keep the small truth/log files on disk, drop the chunk stream.
        for chunk in stream_dir.glob("chunk_*.iq*"):
            chunk.unlink(missing_ok=True)
        for name in ("truth.csv", "tx.log", "generate.log", "manifest.json", "rf.sigmf-meta"):
            src = stream_dir / name
            if src.exists():
                shutil.copy2(src, meta_dir / name)
        shutil.rmtree(stream_dir, ignore_errors=True)
        session["stream_dir"] = str(meta_dir)
        artifacts = [
            name
            for name in ("truth.csv", "tx.log", "generate.log", "manifest.json")
            if (meta_dir / name).exists()
        ]
        try:
            atomic_write_json(
                meta_dir / "run.json",
                {
                    "schema": 2,
                    "kind": "live",
                    "id": meta_dir.name,
                    "state": session.get("state"),
                    "created_at": session.get("created_at"),
                    "ended_at": _now(),
                    "chunks": index,
                    "stream_storage": stream_storage,
                    "params": {
                        key: value
                        for key, value in params.items()
                        if isinstance(key, str)
                    },
                    "inputs": inputs,
                    "artifacts": artifacts,
                },
            )
        except (OSError, TypeError):
            pass
        _set_state(session, artifacts=artifacts)
        _cleanup_quick_jobs()


def _launch_tx(
    session: dict[str, Any],
    job: dict[str, Any],
    params: dict[str, Any],
    duration: float,
    gain: float,
) -> None:
    stop_event: threading.Event | None = session.get("stop_event")
    if stop_event is not None and stop_event.is_set():
        _set_state(session, state="stopped", message="已停止", tx_running=False)
        return
    iq = jobs.job_dir(job["id"]) / "out" / "rf.iq"
    if not iq.exists():
        _set_state(session, state="failed", message="找不到 rf.iq")
        return
    tx_bin = _tx_bin()
    if not tx_bin.exists():
        reason = f"gnss-tx 未编译：{tx_bin}"
        safety.record_tx_audit(
            "quick",
            False,
            reason,
            {
                "job_id": job.get("id"),
                "signal": session.get("signal"),
                "freq": params.get("freq"),
                "fs": params.get("fs"),
                "duration_s": duration,
                "gain": gain,
                "tx_channel": int(params.get("tx_channel", 0)),
                "serial": settings.device_serial,
            },
        )
        _set_state(session, state="failed", message=reason)
        return
    fpga_ok, fpga_reason = safety.verify_fpga_for_tx()
    if not fpga_ok:
        safety.record_tx_audit(
            "quick",
            False,
            fpga_reason,
            {
                "job_id": job.get("id"),
                "signal": session.get("signal"),
                "freq": params.get("freq"),
                "fs": params.get("fs"),
                "duration_s": duration,
                "gain": gain,
                "tx_channel": int(params.get("tx_channel", 0)),
                "serial": settings.device_serial,
            },
        )
        _set_state(session, state="failed", message=fpga_reason)
        return
    fs = float(params["fs"])
    mcr = _mcr_for_rate(fs)
    bw = sdr.bandwidth_for_rate(fs)
    tx_channel = int(params.get("tx_channel", 0))
    cmd = _with_taskset([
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
        str(bw),
        "--duration",
        str(duration),
        "--mcr",
        str(mcr),
        "--channel",
        str(tx_channel),
        "--args",
        f"serial={settings.device_serial}",
        "--start-delay",
        "2",
        "--tx",
    ])
    if params.get("loop"):
        cmd.append("--loop")
    log_path = jobs.job_dir(job["id"]) / "tx.log"
    env = os.environ.copy()
    env["GNSS_ALLOW_TX"] = "1"

    _set_state(session, state="starting_tx", message="打开 B210，准备发射")

    def runner() -> None:
        if stop_event is not None and stop_event.is_set():
            _set_state(session, state="stopped", message="已停止", tx_running=False)
            return
        safety.record_tx_audit(
            "quick",
            True,
            fpga_reason,
            {
                "job_id": job.get("id"),
                "signal": session.get("signal"),
                "freq": params.get("freq"),
                "fs": fs,
                "mcr": mcr,
                "duration_s": duration,
                "gain": gain,
                "tx_channel": tx_channel,
                "serial": settings.device_serial,
            },
        )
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
            if stop_event is not None and stop_event.is_set():
                proc.terminate()
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    try:
                        proc.wait(timeout=2)
                    except subprocess.TimeoutExpired:
                        pass
                _set_state(session, state="stopped", message="已停止", tx_running=False)
                return
            with _lock:
                session["tx_proc"] = proc
                session["tx_running"] = True
                session["state"] = "transmitting"
                session["message"] = f"正在发射 {session.get('signal', 'GPS L1 C/A')}"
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


def clamp_gain(gain: float) -> float:
    """Clamp a requested TX gain to the B210 range [0.0, 89.75]."""
    value = float(gain)
    if value != value:  # NaN
        raise RuntimeError("gain must be a number")
    return max(0.0, min(89.75, value))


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
