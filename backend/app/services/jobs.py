from __future__ import annotations

import json
import math
import os
import shutil
import subprocess
import threading
import uuid
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

from ..config import settings
from ..paths import store
from ..storage import atomic_write_json, read_json
from . import cleanup

_lock = threading.Lock()
_procs: dict[str, subprocess.Popen[str]] = {}
_stopped_ids: set[str] = set()

# Inputs copied into every run directory so the run stays reproducible after
# the shared library entry is removed or replaced.
_INPUT_ROLES = (("ephemeris", "rinex"), ("trajectory", "trajectory"))


def _now() -> str:
    return datetime.now(UTC).isoformat()


def jobs_dir() -> Path:
    return store().runs


def job_dir(job_id: str) -> Path:
    return jobs_dir() / job_id


def _write(job: dict[str, Any]) -> None:
    atomic_write_json(job_dir(job["id"]) / "job.json", job)


def _append_event(job_id: str, event: dict[str, Any]) -> None:
    d = job_dir(job_id)
    if not d.exists():
        # The job was deleted; do not resurrect its directory.
        return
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
            doc["disk_bytes"] = job_dir_size(str(doc.get("id", "")))
            items.append(doc)
    return sorted(items, key=lambda x: x.get("created_at", ""), reverse=True)


def get_job(job_id: str) -> dict[str, Any] | None:
    job = read_json(job_dir(job_id) / "job.json")
    if job:
        job["disk_bytes"] = job_dir_size(job_id)
    return job


def job_dir_size(job_id: str) -> int:
    """Total bytes stored for one job (IQ, truth, logs, metadata)."""
    if not job_id:
        return 0
    d = job_dir(job_id)
    if not d.exists():
        return 0
    total = 0
    for p in d.rglob("*"):
        if p.is_file():
            try:
                total += p.stat().st_size
            except OSError:
                pass
    return total


def update_job(job_id: str, patch: dict[str, Any]) -> dict[str, Any]:
    """Rename a job and/or update its generation parameters."""
    job = read_json(job_dir(job_id) / "job.json")
    if not job:
        raise KeyError("job not found")
    name = patch.get("name")
    if name is not None:
        cleaned = str(name).strip()
        if not cleaned:
            raise ValueError("name must not be empty")
        job["name"] = cleaned[:120]
    params = patch.get("params")
    if isinstance(params, dict):
        allowed = {
            "duration_s",
            "fs",
            "freq",
            "cn0",
            "elev_mask",
            "max_sat",
            "gal_max_sat",
            "bds_max_sat",
            "gain",
            "atten_db",
            "start",
            "rinex",
            "trajectory",
            "signal",
        }
        clean = {
            key: value
            for key, value in params.items()
            if key in allowed and value is not None
        }
        if clean:
            job.setdefault("params", {}).update(clean)
    job["updated_at"] = _now()
    _write(job)
    job["disk_bytes"] = job_dir_size(job_id)
    return job


def delete_job(job_id: str) -> dict[str, Any]:
    """Stop a running job and remove its complete directory."""
    job = read_json(job_dir(job_id) / "job.json")
    if not job:
        raise KeyError("job not found")
    freed = job_dir_size(job_id)
    stop_job(job_id)
    shutil.rmtree(job_dir(job_id), ignore_errors=True)
    return {"id": job_id, "deleted": True, "freed_bytes": freed}


def bulk_delete_jobs(
    *,
    ids: list[str] | None = None,
    states: list[str] | None = None,
    keep_latest: int | None = None,
    older_than_hours: float | None = None,
) -> dict[str, Any]:
    """Delete many jobs by explicit id or by state/age filters."""
    selected = list_jobs()
    if ids:
        wanted = set(ids)
        selected = [job for job in selected if job["id"] in wanted]
    if states:
        allowed = set(states)
        selected = [job for job in selected if job.get("state") in allowed]
    if older_than_hours is not None:
        cutoff = datetime.now(UTC).timestamp() - float(older_than_hours) * 3600.0
        kept: list[dict[str, Any]] = []
        for job in selected:
            try:
                created = datetime.fromisoformat(str(job.get("created_at"))).timestamp()
            except (TypeError, ValueError):
                created = 0.0
            if created <= cutoff:
                kept.append(job)
        selected = kept
    if keep_latest is not None and keep_latest > 0:
        selected = selected[int(keep_latest) :]
    deleted: list[str] = []
    freed = 0
    failures: list[dict[str, str]] = []
    for job in selected:
        try:
            result = delete_job(job["id"])
            deleted.append(job["id"])
            freed += int(result.get("freed_bytes", 0))
        except (KeyError, OSError) as exc:
            failures.append({"id": job["id"], "error": str(exc)})
    return {
        "deleted": len(deleted),
        "ids": deleted,
        "freed_bytes": freed,
        "failures": failures,
    }


def create_job(params: dict[str, Any]) -> dict[str, Any]:
    job_id = "j_" + uuid.uuid4().hex[:10]
    d = job_dir(job_id)
    d.mkdir(parents=True, exist_ok=True)
    job = {
        "schema": 2,
        "kind": "job",
        "id": job_id,
        "name": params.get("name") or "demo",
        "state": "queued",
        "created_at": _now(),
        "started_at": None,
        "ended_at": None,
        "exit_code": None,
        "error": None,
        "params": params,
        "inputs": [],
        "artifacts": [],
        "outputs": [],
        "progress": 0.0,
    }
    _write(job)
    _append_event(job_id, {"ts": _now(), "type": "state", "state": "queued"})
    return job


def _sha256(path: Path) -> str:
    import hashlib

    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def snapshot_inputs(params: dict[str, Any], base: Path) -> list[dict[str, Any]]:
    """Copy the ephemeris/trajectory used by a run into ``<base>/inputs``.

    Keeps a run self-contained: deleting or replacing a library entry later
    does not make the run unreproducible.  Failures are non-fatal; the run
    still uses the original path.  Stored paths are relative to *base*, so the
    whole run directory can be moved or archived.
    """
    dest = base / "inputs"
    entries: list[dict[str, Any]] = []
    for role, key in _INPUT_ROLES:
        raw = params.get(key)
        if not raw:
            continue
        src = Path(str(raw))
        if not src.is_file():
            continue
        try:
            dest.mkdir(parents=True, exist_ok=True)
            dst = dest / f"{role}{src.suffix.lower() or '.bin'}"
            stale = (
                not dst.exists()
                or dst.stat().st_size != src.stat().st_size
                or src.stat().st_mtime > dst.stat().st_mtime
            )
            if stale:
                shutil.copy2(src, dst)
            entries.append(
                {
                    "role": role,
                    "source": str(src),
                    "path": str(dst.relative_to(base)),
                    "bytes": dst.stat().st_size,
                    "sha256": _sha256(dst),
                }
            )
        except OSError:
            continue
    return entries


def _snapshot_inputs(job: dict[str, Any]) -> list[dict[str, Any]]:
    entries = snapshot_inputs(job.get("params") or {}, job_dir(job["id"]))
    job["inputs"] = entries
    return entries


def _input_path(job: dict[str, Any], role: str) -> Path | None:
    for entry in job.get("inputs") or []:
        if entry.get("role") != role:
            continue
        path = Path(str(entry.get("path") or ""))
        if not path.is_absolute():
            path = job_dir(job["id"]) / path
        if path.is_file():
            return path
    return None


# -- M15-2 physical impairments --------------------------------------------- #
#
# The console sends human-authored CLI specs.  Validate them at the API edge so
# ``gnss-sim`` never has to reject a request mid-run, and keep the default
# emission empty so legacy callers produce a bit-for-bit identical argv.

ELEV_CN0_MODELS = ("off", "hemisphere")
_JAMMER_KINDS = ("cw", "band")


def _float_field(spec: str, raw: str, name: str) -> float:
    try:
        value = float(raw)
    except (TypeError, ValueError) as exc:
        raise ValueError(f"invalid {name} in '{spec}': expected a number") from exc
    if not math.isfinite(value):
        raise ValueError(f"invalid {name} in '{spec}': expected a finite number")
    return value


def parse_mask_sector(spec: str) -> str:
    """Validate ``AZ1:AZ2:MIN_ELEV_DEG`` and return it trimmed."""
    if not isinstance(spec, str):
        raise ValueError("mask sector must be a string")  # noqa: TRY004
    parts = spec.strip().split(":")
    if len(parts) != 3:
        raise ValueError(
            f"invalid mask sector '{spec}'; expected AZ1:AZ2:MIN_ELEV_DEG"
        )
    az1 = _float_field(spec, parts[0], "azimuth")
    az2 = _float_field(spec, parts[1], "azimuth")
    min_el = _float_field(spec, parts[2], "minimum elevation")
    if not (0 <= az1 <= 360 and 0 <= az2 <= 360):
        raise ValueError(f"invalid mask sector '{spec}': azimuth must be 0..360")
    if not 0 <= min_el <= 90:
        raise ValueError(
            f"invalid mask sector '{spec}': minimum elevation must be 0..90"
        )
    return spec.strip()


def parse_multipath(spec: str) -> str:
    """Validate ``DELAY_CHIPS:ATTEN_DB:DOPP_HZ`` and return it trimmed."""
    if not isinstance(spec, str):
        raise ValueError("multipath must be a string")  # noqa: TRY004
    parts = spec.strip().split(":")
    if len(parts) != 3:
        raise ValueError(
            f"invalid multipath '{spec}'; expected DELAY_CHIPS:ATTEN_DB:DOPP_HZ"
        )
    delay = _float_field(spec, parts[0], "delay")
    atten = _float_field(spec, parts[1], "attenuation")
    _float_field(spec, parts[2], "doppler")
    if delay <= 0:
        raise ValueError(f"invalid multipath '{spec}': delay_chips must be > 0")
    if atten < 0:
        raise ValueError(f"invalid multipath '{spec}': atten_db must be >= 0")
    return spec.strip()


def parse_jammer(spec: str) -> str:
    """Validate ``cw|band:OFFSET_HZ:JSR_DB:START_S:END_S`` and return it trimmed."""
    if not isinstance(spec, str):
        raise ValueError("jammer must be a string")  # noqa: TRY004
    parts = spec.strip().split(":")
    if len(parts) != 5:
        raise ValueError(
            f"invalid jammer '{spec}'; expected cw|band:OFFSET_HZ:JSR_DB:START_S:END_S"
        )
    kind = parts[0].strip().lower()
    if kind not in _JAMMER_KINDS:
        raise ValueError(f"invalid jammer '{spec}': kind must be 'cw' or 'band'")
    _float_field(spec, parts[1], "offset")
    _float_field(spec, parts[2], "jsr")
    start_s = _float_field(spec, parts[3], "start_s")
    end_s = _float_field(spec, parts[4], "end_s")
    if start_s < 0:
        raise ValueError(f"invalid jammer '{spec}': start_s must be >= 0")
    if end_s <= start_s:
        raise ValueError(f"invalid jammer '{spec}': require 0 <= start_s < end_s")
    return spec.strip()


def impairment_flags(params: dict[str, Any]) -> list[str]:
    """``gnss-sim`` argv for the M15-2 impairments, empty for defaults."""
    flags: list[str] = []
    model = str(params.get("elev_cn0_model") or "off")
    if model != "off":
        flags += ["--elev-cn0-model", model]
    for spec in params.get("mask_sectors") or []:
        flags += ["--mask-sector", str(spec)]
    multipath = params.get("multipath")
    if multipath:
        flags += ["--multipath", str(multipath)]
    for spec in params.get("jammers") or []:
        flags += ["--jammer", str(spec)]
    return flags


def _sim_bin() -> Path:
    env = os.environ.get("GNSS_SIM_BIN")
    if env:
        return Path(env)
    return settings.root / "app" / "target" / "release" / "gnss-sim"


_SIGNAL_FLAGS: dict[str, dict[str, bool]] = {
    "GPS L1 C/A": {},
    "GPS L1C": {"gps_l1c": True},
    "GPS L2C": {"gps_l2c": True},
    "GPS L5": {"gps_l5": True},
    "Galileo E1": {"galileo": True, "no_gps": True},
    "Galileo E5a": {"galileo_e5a": True, "no_gps": True},
    "Galileo E5b": {"galileo_e5b": True, "no_gps": True},
    "BeiDou B1I": {"beidou": True, "no_gps": True},
    "BeiDou B2I": {"beidou_b2i": True, "no_gps": True},
    "BeiDou B3I": {"beidou": True, "beidou_b3i": True, "no_gps": True},
    "BeiDou B2a": {"beidou_b2a": True, "no_gps": True},
    "BeiDou B1C": {"beidou_b1c": True, "no_gps": True},
    "BeiDou B2b": {"beidou_b2b": True, "no_gps": True},
    "GLONASS G1 C/A": {"glonass": True, "no_gps": True},
    "GLONASS G2 C/A": {"glonass_g2": True, "no_gps": True},
    "QZSS L1 C/A": {"qzss": True, "no_gps": True},
    "Multi L1 (GPS+GAL)": {"galileo": True, "with_gps": True},
    "Multi L1 (GPS+GAL+QZSS)": {"galileo": True, "qzss": True, "with_gps": True},
    "Multi Wideband (BDS+GPS+GAL)": {
        "galileo": True,
        "beidou": True,
        "with_gps": True,
        "wideband_b1i_l1": True,
    },
}


def _signal_params(params: dict[str, Any]) -> dict[str, Any]:
    """Merge the selected signal's CLI flags into a job's parameters."""
    signal = str(params.get("signal") or "")
    flags = _SIGNAL_FLAGS.get(signal)
    if not flags:
        return params
    return {**params, **flags}


def _build_cmd(job: dict[str, Any]) -> list[str]:
    p = _signal_params(job["params"])
    out = job_dir(job["id"]) / "out"
    out.mkdir(parents=True, exist_ok=True)
    rinex = _input_path(job, "ephemeris") or Path(str(p["rinex"]))
    cmd = [
        str(_sim_bin()),
        "--rinex", str(rinex),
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
    if p.get("glonass_g2"):
        cmd += ["--glonass-g2"]
    if p.get("qzss"):
        cmd += ["--qzss"]
    if p.get("qzss_ignore_health"):
        cmd += ["--qzss-ignore-health"]
    if p.get("with_gps"):
        cmd += ["--with-gps"]
    if p.get("beidou"):
        cmd += ["--beidou", "--bds-max-sat", str(int(p.get("bds_max_sat", 12)))]
    if p.get("beidou_b2i"):
        cmd += ["--beidou-b2i", "--bds-max-sat", str(int(p.get("bds_max_sat", 12)))]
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
    if p.get("wideband_b1i_l1"):
        cmd += ["--wideband-b1i-l1"]
    if p.get("iono_model") == "klobuchar":
        cmd += ["--iono", "klobuchar"]
    if p.get("tropo_model") == "saastamoinen":
        cmd += ["--tropo", "saastamoinen"]
    cmd += impairment_flags(p)
    if p.get("retime"):
        cmd += ["--retime"]
    if p.get("atten_db"):
        cmd += ["--tx-backoff-db", str(float(p["atten_db"]))]
    for w in p.get("outage_windows") or []:
        cmd += ["--outage", f"{float(w['start_s']):g}:{float(w['end_s']):g}"]
    trajectory = _input_path(job, "trajectory") or p.get("trajectory")
    if trajectory:
        cmd += ["--trajectory", str(trajectory)]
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
        stopped = job_id in _stopped_ids
        _stopped_ids.discard(job_id)
    job = get_job(job_id)
    if not job:
        # The job was deleted while it was running; nothing left to update.
        cleanup.after_job()
        return
    job["exit_code"] = rc
    job["ended_at"] = _now()
    if stopped:
        job["state"] = "stopped"
        job["error"] = None
    else:
        job["state"] = "finished" if rc == 0 else "failed"
        if rc != 0:
            job["error"] = f"gnss-sim exited {rc}"
    out = job_dir(job_id) / "out"
    files = (
        sorted((p for p in out.glob("*") if p.is_file()), key=lambda p: p.name)
        if out.exists()
        else []
    )
    job["artifacts"] = [p.name for p in files]
    job["outputs"] = [
        {"name": p.name, "bytes": p.stat().st_size} for p in files if p.is_file()
    ]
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
    rinex = _input_path(job, "ephemeris") or Path(job["params"]["rinex"])
    if not rinex.exists():
        job["state"] = "failed"
        job["error"] = f"rinex not found: {rinex}"
        job["ended_at"] = _now()
        _write(job)
        return job

    _snapshot_inputs(job)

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
    env.setdefault("GNSS_SYNTH_THREADS", "4")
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
        _stopped_ids.discard(job_id)
        _procs[job_id] = proc
    threading.Thread(target=_reader, args=(job_id, proc), daemon=True).start()
    return job


def stop_job(job_id: str) -> dict[str, Any]:
    with _lock:
        proc = _procs.get(job_id)
        if proc is not None:
            _stopped_ids.add(job_id)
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
    job = get_job(job_id) or {}
    if job:
        job["state"] = "stopped"
        job["error"] = None
        job["ended_at"] = _now()
        _write(job)
        _append_event(job_id, {"ts": _now(), "type": "state", "state": "stopped"})
    return job


def stop_all_jobs() -> list[str]:
    """Terminate all active simulation subprocesses (used during server shutdown)."""
    with _lock:
        ids = list(_procs.keys())
    for job_id in ids:
        stop_job(job_id)
    return ids


def tail_log(job_id: str, tail: int = 200) -> str:
    p = job_dir(job_id) / "run.log"
    if not p.exists():
        return ""
    lines = p.read_text(encoding="utf-8", errors="replace").splitlines()
    return "\n".join(lines[-tail:])
