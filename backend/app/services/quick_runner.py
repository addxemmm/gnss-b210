"""Simulation preparation and non-streaming TX launch orchestration."""

from __future__ import annotations

import os
import subprocess
import threading
import time
from collections.abc import Callable
from typing import Any

from ..config import settings
from ..motion_models import MotionProfile, TrajectoryRequest, TrajectorySegment
from . import cleanup, defaults, jobs, safety, sdr, trajectory, ui_settings
from .quick_cmd import _align_route_duration, _tx_bin, _with_taskset
from .quick_models import (
    _live_chunk_seconds,
    _mcr_for_rate,
    _needs_retime,
    _now,
    _signal_defaults,
)

StateSetter = Callable[..., None]


def prepare_and_run(
    session: dict[str, Any],
    req: dict[str, Any],
    *,
    set_state: StateSetter,
    run_live: Callable[[dict[str, Any], dict[str, Any], float], None],
    launch_tx: Callable[[dict[str, Any], dict[str, Any], dict[str, Any], float, float], None],
    cleanup_jobs: Callable[[], None],
) -> None:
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
        "no_gps": (not with_gps)
        and signal.startswith(("Galileo", "BeiDou", "GLONASS", "QZSS")),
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
            run_live(session, params, gain)
            return

    set_state(session, message="创建生成任务", state="queued")
    job = jobs.create_job(params)
    session["job_id"] = job["id"]
    jobs.start_job(job["id"])
    set_state(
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
        set_state(session, progress=float(current.get("progress", 0.0)))
        if job_state in {"finished", "failed", "stopped"}:
            break
        time.sleep(0.4)

    if job_state != "finished":
        set_state(
            session,
            state="failed",
            message=f"信号生成失败（{job_state}）",
            error=(current or {}).get("error"),
        )
        return

    set_state(
        session,
        generated_ended_at=_now(),
        generated_ended_ts=time.time(),
        progress=1.0,
    )

    tx_wanted = req.get("tx")
    if tx_wanted is None:
        tx_wanted = bool(doc.get("tx_after_generate", True))
    if not tx_wanted:
        set_state(session, state="ready", progress=1.0, message="信号已生成（未发射）")
        cleanup_jobs()
        return

    if not settings.allow_tx:
        set_state(
            session,
            state="ready",
            progress=1.0,
            message="信号已生成；GNSS_ALLOW_TX=0，未发射",
        )
        cleanup_jobs()
        return

    launch_tx(session, job, params, duration, gain)


def launch_tx(
    session: dict[str, Any],
    job: dict[str, Any],
    params: dict[str, Any],
    duration: float,
    gain: float,
    *,
    set_state: StateSetter,
    cleanup_jobs: Callable[[], None],
    finalize_tx: Callable[[dict[str, Any], int], None],
) -> None:
    stop_event: threading.Event | None = session.get("stop_event")
    if stop_event is not None and stop_event.is_set():
        set_state(session, state="stopped", message="已停止", tx_running=False)
        return
    iq = jobs.job_dir(job["id"]) / "out" / "rf.iq"
    if not iq.exists():
        set_state(session, state="failed", message="找不到 rf.iq")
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
        set_state(session, state="failed", message=reason)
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
        set_state(session, state="failed", message=fpga_reason)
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

    set_state(session, state="starting_tx", message="打开 B210，准备发射")

    def runner() -> None:
        if stop_event is not None and stop_event.is_set():
            set_state(session, state="stopped", message="已停止", tx_running=False)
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
                set_state(session, state="failed", message=f"发射器启动失败：{exc}")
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
                set_state(session, state="stopped", message="已停止", tx_running=False)
                return
            set_state(
                session,
                tx_proc=proc,
                tx_running=True,
                state="transmitting",
                message=f"正在发射 {session.get('signal', 'GPS L1 C/A')}",
                tx_started_ts=time.time(),
                tx_started_at=_now(),
                tx_duration_s=duration,
            )
            rc = proc.wait()
            finalize_tx(session, rc)
            cleanup_jobs()

    threading.Thread(target=runner, daemon=True).start()
