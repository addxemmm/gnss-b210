"""Live chunk streaming: preallocation, generation and TX spawning."""

from __future__ import annotations

import os
import shutil
import subprocess
import threading
import time
from collections.abc import Callable
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

from ..config import settings
from ..paths import store
from ..storage import atomic_write_json
from . import cleanup, jobs, safety, sdr
from .quick_cmd import (
    _choose_stream_dir,
    _count_chunks,
    _live_cmd,
    _note_stream_storage,
    _plan_chunk,
    _publish_live_truth,
    _traj_rows,
    _tx_bin,
    _with_taskset,
)
from .quick_models import (
    CONTROL_FILE_NAME,
    LIVE_CHUNK_S,
    LIVE_MAX_AHEAD,
    LIVE_PREBUFFER,
    LIVE_TX_CAP_S,
    _mcr_for_rate,
    _now,
)

StateSetter = Callable[..., None]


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


def spawn_live_tx(
    session: dict[str, Any],
    params: dict[str, Any],
    gain: float,
    stream_dir: Path,
    *,
    set_state: StateSetter,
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
    set_state(
        session,
        tx_proc=proc,
        control_path=str(control_path) if control_path else None,
        gain=float(gain),
        state="transmitting",
        message="持续发射（流式生成）",
        progress=1.0,
        tx_started_ts=time.time(),
        tx_started_at=_now(),
        tx_running=True,
    )
    return proc


def run_live(
    session: dict[str, Any],
    params: dict[str, Any],
    gain: float,
    *,
    set_state: StateSetter,
    cleanup_jobs: Callable[[], None],
) -> None:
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
    set_state(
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
            set_state(
                session,
                chunks_generated=index,
                progress=min(1.0, index / float(LIVE_PREBUFFER)),
                message=f"预生成持续信号（{index} 段）"
                if tx_proc is None
                else "持续发射（流式生成）",
            )

            if tx_proc is None and index >= LIVE_PREBUFFER:
                tx_proc = spawn_live_tx(
                    session, params, gain, stream_dir, set_state=set_state
                )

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
        set_state(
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
            set_state(session, state="failed", message=error)
        elif tx_proc is None:
            if stopped_early or stop.is_set():
                set_state(session, state="stopped", message="已停止")
        elif stopped_early or stop.is_set():
            set_state(session, state="stopped", message="已停止持续发射")
        elif rc == 0:
            set_state(session, state="done", message="持续发射完成（达到上限）")
        else:
            set_state(session, state="failed", message=f"发射器退出码 {rc}")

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
        set_state(session, artifacts=artifacts)
        cleanup_jobs()
