from __future__ import annotations

import json
import os
import subprocess
import threading
import uuid
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from ..config import settings
from ..storage import atomic_write_json, read_json
from . import cleanup

_lock = threading.Lock()
_procs: dict[str, subprocess.Popen[str]] = {}


def _now() -> str:
    return datetime.now(timezone.utc).isoformat()


def jobs_dir() -> Path:
    return settings.jobs


def job_dir(job_id: str) -> Path:
    return jobs_dir() / job_id


def _write(job: dict[str, Any]) -> None:
    atomic_write_json(job_dir(job["id"]) / "job.json", job)


def _append_event(job_id: str, event: dict[str, Any]) -> None:
    d = job_dir(job_id)
    d.mkdir(parents=True, exist_ok=True)
    with (d / "events.ndjson").open("a", encoding="utf-8") as f:
        f.write(json.dumps(event, ensure_ascii=False) + "\n")


def list_jobs() -> list[dict[str, Any]]:
    items: list[dict[str, Any]] = []
    if not jobs_dir().exists():
        return items
    for p in sorted(jobs_dir().glob("*/job.json")):
        doc = read_json(p)
        if doc:
            items.append(doc)
    return sorted(items, key=lambda x: x.get("created_at", ""), reverse=True)


def get_job(job_id: str) -> dict[str, Any] | None:
    return read_json(job_dir(job_id) / "job.json")


def create_job(params: dict[str, Any]) -> dict[str, Any]:
    job_id = "j_" + uuid.uuid4().hex[:10]
    d = job_dir(job_id)
    d.mkdir(parents=True, exist_ok=True)
    job = {
        "id": job_id,
        "name": params.get("name") or "demo",
        "state": "queued",
        "created_at": _now(),
        "started_at": None,
        "ended_at": None,
        "exit_code": None,
        "error": None,
        "params": params,
        "artifacts": [],
        "progress": 0.0,
    }
    _write(job)
    _append_event(job_id, {"ts": _now(), "type": "state", "state": "queued"})
    return job


def _sim_bin() -> Path:
    env = os.environ.get("GNSS_SIM_BIN")
    if env:
        return Path(env)
    return settings.root / "app" / "target" / "release" / "gnss-sim"


def _build_cmd(job: dict[str, Any]) -> list[str]:
    p = job["params"]
    out = job_dir(job["id"]) / "out"
    out.mkdir(parents=True, exist_ok=True)
    cmd = [
        str(_sim_bin()),
        "--rinex", str(p["rinex"]),
        "--start", str(p["start"]),
        "--duration", str(p.get("duration_s", 30)),
        "--fs", str(p.get("fs", 5_000_000)),
        "--freq", str(p.get("freq", 1_575_420_000)),
        "--out", str(out),
        "--cn0", str(p.get("cn0", 45)),
        "--elev-mask", str(p.get("elev_mask", 5)),
        f"--lat={p.get('lat', 31.2304)}",
        f"--lon={p.get('lon', 121.4737)}",
        f"--alt={p.get('alt', 10)}",
    ]
    if p.get("max_sat"):
        cmd += ["--max-sat", str(int(p["max_sat"]))]
    if p.get("galileo"):
        cmd += ["--galileo", "--gal-max-sat", str(int(p.get("gal_max_sat", 8)))]
    if p.get("galileo_e5a"):
        cmd += ["--galileo-e5a", "--gal-max-sat", str(int(p.get("gal_max_sat", 8)))]
    if p.get("galileo_e5b"):
        cmd += ["--galileo-e5b", "--gal-max-sat", str(int(p.get("gal_max_sat", 8)))]
    if p.get("gps_l5"):
        cmd += ["--gps-l5"]
    if p.get("gps_l2c"):
        cmd += ["--gps-l2c"]
    if p.get("gps_l1c"):
        cmd += ["--gps-l1c"]
    if p.get("glonass"):
        cmd += ["--glonass"]
    if p.get("beidou"):
        cmd += ["--beidou", "--bds-max-sat", str(int(p.get("bds_max_sat", 12)))]
    if p.get("beidou_b2a"):
        cmd += ["--beidou-b2a", "--bds-max-sat", str(int(p.get("bds_max_sat", 12)))]
    if p.get("beidou_b1c"):
        cmd += ["--beidou-b1c", "--bds-max-sat", str(int(p.get("bds_max_sat", 12)))]
    if p.get("beidou_b2b"):
        cmd += ["--beidou-b2b", "--bds-max-sat", str(int(p.get("bds_max_sat", 12)))]
    if p.get("beidou_b3i"):
        cmd += ["--beidou-b3i"]
    if p.get("no_gps"):
        cmd += ["--no-gps"]
    if p.get("retime"):
        cmd += ["--retime"]
    if p.get("atten_db"):
        cmd += ["--tx-backoff-db", str(float(p["atten_db"]))]
    if p.get("trajectory"):
        cmd += ["--trajectory", str(p["trajectory"])]
    return cmd


def _reader(job_id: str, proc: subprocess.Popen[str]) -> None:
    log = job_dir(job_id) / "run.log"
    last_progress = -1.0
    with log.open("a", encoding="utf-8") as f:
        assert proc.stdout is not None
        for line in proc.stdout:
            f.write(line)
            f.flush()
            _append_event(job_id, {"ts": _now(), "type": "log", "line": line.rstrip()})
            if "%" in line:
                try:
                    pct = float(line.split("%", 1)[0].split("[")[-1].strip())
                    if pct > last_progress:
                        last_progress = pct
                        current = get_job(job_id)
                        if current:
                            current["progress"] = round(pct / 100.0, 3)
                            _write(current)
                except ValueError:
                    pass
    rc = proc.wait()
    with _lock:
        _procs.pop(job_id, None)
    job = get_job(job_id) or {}
    job["exit_code"] = rc
    job["ended_at"] = _now()
    job["state"] = "finished" if rc == 0 else "failed"
    if rc != 0:
        job["error"] = f"gnss-sim exited {rc}"
    out = job_dir(job_id) / "out"
    job["artifacts"] = sorted(p.name for p in out.glob("*") if p.is_file()) if out.exists() else []
    _write(job)
    _append_event(job_id, {"ts": _now(), "type": "state", "state": job["state"]})
    cleanup.after_job()


def start_job(job_id: str) -> dict[str, Any]:
    job = get_job(job_id)
    if not job:
        raise KeyError("job not found")
    if job["state"] == "running":
        return job
    sim = _sim_bin()
    if not sim.exists():
        job["state"] = "failed"
        job["error"] = f"gnss-sim not found: {sim}"
        job["ended_at"] = _now()
        _write(job)
        return job
    rinex = Path(job["params"]["rinex"])
    if not rinex.exists():
        job["state"] = "failed"
        job["error"] = f"rinex not found: {rinex}"
        job["ended_at"] = _now()
        _write(job)
        return job

    # Reclaim old jobs when needed so the IQ does not fill the filesystem.
    try:
        cleanup.ensure_space(
            cleanup.estimate_iq_bytes(
                float(job["params"].get("duration_s", 30)),
                float(job["params"].get("fs", 5_000_000)),
            )
        )
    except RuntimeError as exc:
        job["state"] = "failed"
        job["error"] = str(exc)
        job["ended_at"] = _now()
        _write(job)
        _append_event(job_id, {"ts": _now(), "type": "state", "state": "failed"})
        return job

    cmd = _build_cmd(job)
    job["state"] = "running"
    job["started_at"] = _now()
    job["error"] = None
    job["command"] = cmd
    _write(job)
    _append_event(job_id, {"ts": _now(), "type": "state", "state": "running"})

    env = os.environ.copy()
    env.setdefault("GNSS_ROOT", str(settings.root))
    proc = subprocess.Popen(
        cmd,
        cwd=str(settings.root / "app"),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        bufsize=1,
        env=env,
    )
    with _lock:
        _procs[job_id] = proc
    threading.Thread(target=_reader, args=(job_id, proc), daemon=True).start()
    return job


def stop_job(job_id: str) -> dict[str, Any]:
    with _lock:
        proc = _procs.get(job_id)
    if proc and proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
    job = get_job(job_id) or {}
    if job:
        job["state"] = "stopped"
        job["ended_at"] = _now()
        _write(job)
        _append_event(job_id, {"ts": _now(), "type": "state", "state": "stopped"})
    return job


def tail_log(job_id: str, tail: int = 200) -> str:
    p = job_dir(job_id) / "run.log"
    if not p.exists():
        return ""
    lines = p.read_text(encoding="utf-8", errors="replace").splitlines()
    return "\n".join(lines[-tail:])
