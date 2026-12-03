"""Storage accounting and retention for generated simulation data.

Every simulation writes ``rf.iq`` into ``jobs/<id>/out``: 4 bytes per complex
sample, i.e. 0.9 GB for 90 s at 2.5 Msps.  Nothing removed those files before,
so a few days of testing fills the disk.  This module owns the retention
policy, the usage report and every deletion; the web UI, the CLI and the job
pipeline all call into it.

Safety rules:

* only paths below ``settings.root`` (plus ``/dev/shm/gnss_live_*``) can be
  removed;
* queued/running jobs and the stream directory of the active session are
  never touched;
* IQ payloads are dropped before whole jobs, so truth/manifest/logs survive.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import threading
import time
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

from ..paths import store
from ..storage import atomic_write_json, read_json

GiB = 1024**3
SHM = Path("/dev/shm")

DEFAULT_POLICY: dict[str, Any] = {
    # Automatic sweep after every finished job and every sweep_interval_min.
    "auto_clean": True,
    "sweep_interval_min": 30.0,
    # Emergency floor on the filesystem that holds GNSS_ROOT.
    "min_free_gb": 15.0,
    # Hard cap for the runs directory.  Older runs are removed once exceeded.
    "max_total_gb": 40.0,
    # Whole run directories older than this are removed.
    "max_age_days": 14.0,
    # Never delete the newest N runs, even when over the size cap.
    "keep_newest": 5,
    # Keep IQ only for the newest N runs...
    "keep_iq_newest": 2,
    # ... and never keep an IQ longer than this (metadata is kept).
    "purge_iq_after_hours": 48.0,
    # Keep the newest N live_* metadata directories.
    "keep_live": 5,
    # Remove orphan chunk streams left in /dev/shm.
    "clean_shm": True,
    # Delete scratch directories/files in <root>/tmp older than this.
    "tmp_max_age_hours": 24.0,
    # Optional LRU pruning of downloaded ephemerides (0 disables it).
    "prune_ephemeris_days": 0.0,
    "keep_ephemeris": 5,
}

POLICY_FIELDS = tuple(DEFAULT_POLICY)

_thread: threading.Thread | None = None
_sweep_lock = threading.Lock()


# --------------------------------------------------------------------------- #
# policy
# --------------------------------------------------------------------------- #


def policy_path() -> Path:
    return store().config / "storage.json"


def load_policy() -> dict[str, Any]:
    doc = read_json(policy_path(), {}) or {}
    merged = {**DEFAULT_POLICY}
    for key in POLICY_FIELDS:
        if key in doc:
            merged[key] = doc[key]
    return merged


def save_policy(patch: dict[str, Any]) -> dict[str, Any]:
    doc = load_policy()
    for key, value in patch.items():
        if key not in POLICY_FIELDS or value is None:
            continue
        doc[key] = value
    atomic_write_json(policy_path(), doc)
    return doc


# --------------------------------------------------------------------------- #
# helpers
# --------------------------------------------------------------------------- #


def _now() -> datetime:
    return datetime.now(UTC)


def _parse_iso(value: str | None) -> datetime | None:
    if not value:
        return None
    try:
        dt = datetime.fromisoformat(str(value).replace("Z", "+00:00"))
    except ValueError:
        return None
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=UTC)
    return dt.astimezone(UTC)


def _dir_size(path: Path) -> tuple[int, int]:
    """Return (bytes, file_count) without following symlinks."""
    total = 0
    count = 0
    if not path.exists():
        return 0, 0
    if path.is_file():
        try:
            return path.stat().st_size, 1
        except OSError:
            return 0, 0
    for dirpath, _dirnames, filenames in os.walk(path, followlinks=False):
        for name in filenames:
            try:
                st = os.lstat(os.path.join(dirpath, name))
            except OSError:
                continue
            total += st.st_size
            count += 1
    return total, count


def _disk(path: Path) -> dict[str, Any]:
    target = path if path.exists() else path.parent
    try:
        usage = shutil.disk_usage(target)
    except OSError:
        return {
            "path": str(target),
            "total_gb": 0.0,
            "used_gb": 0.0,
            "free_gb": 0.0,
            "percent": 0.0,
        }
    return {
        "path": str(target),
        "total_gb": round(usage.total / GiB, 2),
        "used_gb": round(usage.used / GiB, 2),
        "free_gb": round(usage.free / GiB, 2),
        "percent": round(usage.used / usage.total * 100, 1) if usage.total else 0.0,
    }


def _iq_bytes(path: Path) -> int:
    total = 0
    for pattern in ("*.iq", "*.iq.tmp", "*.iq8", "*.sigmf-data"):
        for p in path.rglob(pattern):
            try:
                total += p.stat().st_size
            except OSError:
                continue
    return total


def _job_entries() -> list[dict[str, Any]]:
    """Describe every directory under the layout's runs directory."""
    root = store().runs
    entries: list[dict[str, Any]] = []
    if not root.exists():
        return entries
    now = _now()
    for path in sorted(root.iterdir()):
        if not path.is_dir():
            continue
        if path.name.startswith("j_"):
            kind = "job"
            doc = read_json(path / "job.json", {}) or {}
            state = str(doc.get("state") or "unknown")
            created = _parse_iso(doc.get("created_at"))
            name = str(doc.get("name") or doc.get("id") or path.name)
            params = doc.get("params") or {}
            mode = params.get("mode") or ("quick" if params.get("quick") else "")
        elif path.name.startswith("live_"):
            kind = "live"
            doc = {}
            state = "live"
            created = None
            name = path.name
            mode = "live"
        elif path.name == "out":
            # One-off manual runs from the CLI land here.
            kind = "stray"
            doc = {}
            state = "stray"
            created = None
            name = path.name
            mode = ""
        else:
            continue

        size_bytes, files = _dir_size(path)
        iq = _iq_bytes(path)
        try:
            mtime = path.stat().st_mtime
        except OSError:
            mtime = time.time()
        if created is None:
            created = datetime.fromtimestamp(mtime, tz=UTC)
        age_hours = max(0.0, (now - created).total_seconds() / 3600.0)
        artifacts = [str(a) for a in (doc.get("artifacts") or [])]
        job_id = str(doc.get("id") or path.name)

        entries.append(
            {
                "id": job_id,
                "dir": path.name,
                "path": str(path),
                "kind": kind,
                "name": name,
                "mode": mode,
                "state": state,
                "created_at": created.isoformat().replace("+00:00", "Z"),
                "created_ts": created.timestamp(),
                "age_hours": round(age_hours, 2),
                "size_bytes": size_bytes,
                "iq_bytes": iq,
                "meta_bytes": max(0, size_bytes - iq),
                "files": files,
                "has_iq": iq > 0,
                # Jobs write truth.csv under out/, live runs keep it at the root.
                "has_truth": (path / "truth.csv").is_file()
                or (path / "out" / "truth.csv").is_file(),
                "iq_purged": bool(doc.get("iq_purged")) and iq == 0,
                "artifacts": artifacts,
                "params": {
                    "duration_s": params.get("duration_s"),
                    "fs": params.get("fs"),
                    "quick": params.get("quick"),
                }
                if kind == "job"
                else {},
            }
        )
    return entries


def _protected() -> set[str]:
    """Identifiers that must survive a sweep."""
    protected: set[str] = set()
    try:
        from . import quick

        active = quick.active_ids()
    except ImportError:
        active = {}
    runs_dir = store().runs
    job_id = active.get("job_id") if active else None
    if job_id:
        p = Path(str(job_id))
        if not p.is_absolute():
            p = runs_dir / p
        protected.add(str(p.resolve()))
    stream_dir = active.get("stream_dir") if active else None
    if stream_dir:
        protected.add(str(Path(str(stream_dir)).resolve()))
    for entry in _job_entries():
        if entry["state"] in {"queued", "running"}:
            protected.add(str(Path(entry["path"]).resolve()))
    return protected


def _is_within(path: Path, root: Path) -> bool:
    try:
        return path.resolve() != root.resolve() and path.resolve().is_relative_to(root.resolve())
    except OSError:
        return False


def _remove_tree(path: Path) -> int:
    """Delete a run/live directory, refusing anything outside runs/."""
    runs = store().runs
    if not _is_within(path, runs):
        raise ValueError(f"refusing to delete outside {runs}: {path}")
    size, _ = _dir_size(path)
    shutil.rmtree(path, ignore_errors=True)
    return size


def _remove_shm(path: Path) -> int:
    if path.parent.resolve() != SHM.resolve() or not path.name.startswith(
        ("gnss_live_", "live_")
    ):
        raise ValueError(f"refusing to delete {path}")
    size, _ = _dir_size(path)
    shutil.rmtree(path, ignore_errors=True)
    return size


def _remove_tmp(path: Path) -> int:
    tmp = store().tmp
    if not _is_within(path, tmp):
        raise ValueError(f"refusing to delete outside {tmp}: {path}")
    size, _ = _dir_size(path)
    if path.is_dir():
        shutil.rmtree(path, ignore_errors=True)
    else:
        path.unlink(missing_ok=True)
    return size


def _purge_iq(entry: dict[str, Any], dry_run: bool) -> int:
    """Delete IQ payloads of one job, keep truth/manifest/logs."""
    job_path = Path(entry["path"])
    freed = 0
    leftovers: list[Path] = []
    for pattern in ("*.iq", "*.iq.tmp", "*.iq8", "*.sigmf-data"):
        leftovers.extend(job_path.rglob(pattern))
    for p in leftovers:
        if not _is_within(p, store().runs):
            continue
        try:
            size = p.stat().st_size
        except OSError:
            size = 0
        freed += size
        if not dry_run:
            p.unlink(missing_ok=True)
    if not dry_run and entry["kind"] == "job":
        doc = read_json(job_path / "job.json", {}) or {}
        if doc:
            doc["artifacts"] = [
                name
                for name in (doc.get("artifacts") or [])
                if not str(name).endswith((".iq", ".iq.tmp", ".iq8", ".sigmf-data"))
            ]
            doc["iq_purged"] = True
            doc["iq_purged_at"] = _now().isoformat().replace("+00:00", "Z")
            try:
                atomic_write_json(job_path / "job.json", doc)
            except OSError:
                pass
    return freed


# --------------------------------------------------------------------------- #
# report
# --------------------------------------------------------------------------- #


def _categories() -> tuple[tuple[str, str, Path], ...]:
    """Data classes shown in the report, resolved for the active layout."""
    st = store()
    if st.version == 2:
        return (
            ("jobs", "运行记录（runs）", st.runs),
            ("library_ephemeris", "星历库（library/ephemeris）", st.ephemeris),
            ("library_routes", "路线（library/routes）", st.routes),
            ("library_trajectories", "轨迹（library/trajectories）", st.trajectories),
            ("library_scenes", "场景（library/scenes）", st.scenes),
            ("library_motion", "运动模板（library/motion）", st.motion),
            ("inputs", "导入数据（inputs）", st.inputs),
            ("config", "配置（config）", st.config),
            ("tmp", "临时数据（tmp）", st.tmp),
            ("archive", "归档（archive）", st.archive),
            ("logs", "日志（logs）", st.logs),
            ("cal", "校准（cal）", st.cal),
        )
    return (
        ("jobs", "任务数据（jobs）", st.legacy_jobs),
        ("data_out", "生成产物（data/out）", st.legacy_data / "out"),
        ("data_in", "导入数据（data/in）", st.legacy_data / "in"),
        ("ephemeris", "星历（data/eph）", st.legacy_data / "eph"),
        ("trajectories", "轨迹（data/trajectories）", st.legacy_data / "trajectories"),
        ("routes", "路线（data/routes）", st.legacy_data / "routes"),
        ("logs", "日志（logs）", st.logs),
        ("cal", "校准（cal）", st.cal),
    )


def report() -> dict[str, Any]:
    st = store()
    entries = _job_entries()
    categories = []
    for key, label, path in _categories():
        size, files = _dir_size(path)
        categories.append(
            {
                "key": key,
                "label": label,
                "path": str(path),
                "bytes": size,
                "entries": files,
            }
        )

    job_bytes = sum(c["bytes"] for c in categories if c["key"] == "jobs")
    iq_bytes = sum(e["iq_bytes"] for e in entries)
    by_key = {c["key"]: c["bytes"] for c in categories}
    data_out = by_key.get("data_out", by_key.get("archive", 0))
    archive_bytes = by_key.get("archive", data_out)
    tmp_bytes = by_key.get("tmp", 0)
    logs = by_key.get("logs", 0)

    shm = _disk(SHM)
    orphans = []
    if SHM.is_dir():
        for p in sorted(SHM.glob("gnss_live_*")) + sorted(SHM.glob("live_*")):
            size, _ = _dir_size(p)
            orphans.append({"path": str(p), "bytes": size})

    warnings: list[str] = []
    policy = load_policy()
    root_disk = _disk(st.root)
    if root_disk["free_gb"] < float(policy["min_free_gb"]):
        warnings.append(
            f"根分区剩余 {root_disk['free_gb']} GB，低于保留阈值 "
            f"{policy['min_free_gb']} GB，建议立即清理"
        )
    if job_bytes > float(policy["max_total_gb"]) * GiB:
        warnings.append(
            f"jobs 已占用 {job_bytes / GiB:.1f} GB，超过上限 {policy['max_total_gb']} GB"
        )

    protected = _protected()
    for e in entries:
        e["protected"] = str(Path(e["path"]).resolve()) in protected

    return {
        "scanned_at": _now().isoformat().replace("+00:00", "Z"),
        "layout": st.describe(),
        "disk": root_disk,
        "shm": {**shm, "orphans": orphans},
        "categories": categories,
        "totals": {
            "jobs_bytes": job_bytes,
            "iq_bytes": iq_bytes,
            "meta_bytes": max(0, job_bytes - iq_bytes),
            "data_out_bytes": data_out,
            "archive_bytes": archive_bytes,
            "tmp_bytes": tmp_bytes,
            "logs_bytes": logs,
        },
        "jobs": entries,
        "policy": policy,
        "warnings": warnings,
    }


# --------------------------------------------------------------------------- #
# sweep
# --------------------------------------------------------------------------- #


def _action(kind: str, entry: dict[str, Any], size: int, reason: str) -> dict[str, Any]:
    return {
        "action": kind,
        "id": entry.get("id") or entry.get("dir") or "?",
        "path": entry.get("path") or "",
        "bytes": size,
        "reason": reason,
    }


def sweep(
    dry_run: bool = False,
    policy: dict[str, Any] | None = None,
    now: datetime | None = None,
) -> dict[str, Any]:
    """Apply the retention policy.  Returns the list of (planned) actions."""
    with _sweep_lock:
        return _sweep_locked(dry_run=dry_run, policy=policy, now=now)


def _sweep_locked(
    dry_run: bool,
    policy: dict[str, Any] | None,
    now: datetime | None,
) -> dict[str, Any]:
    pol = {**DEFAULT_POLICY, **(policy or load_policy())}
    now = now or _now()
    protected = _protected()
    entries = _job_entries()
    jobs = sorted([e for e in entries if e["kind"] == "job"], key=lambda e: e["created_ts"])
    lives = sorted([e for e in entries if e["kind"] == "live"], key=lambda e: e["created_ts"])
    strays = [e for e in entries if e["kind"] == "stray"]

    actions: list[dict[str, Any]] = []
    state: dict[str, dict[str, Any]] = {
        e["id"]: {"entry": e, "size": e["size_bytes"], "iq": e["iq_bytes"], "deleted": False}
        for e in jobs
    }
    ranks = {e["id"]: rank for rank, e in enumerate(reversed(jobs))}

    def is_protected(entry: dict[str, Any]) -> bool:
        return str(Path(entry["path"]).resolve()) in protected

    def drop_iq(entry: dict[str, Any], reason: str) -> int:
        st = state[entry["id"]]
        if st["iq"] <= 0:
            return 0
        freed = _purge_iq(entry, dry_run)
        actions.append(_action("purge_iq", entry, freed, reason))
        st["size"] = max(0, st["size"] - freed)
        st["iq"] = 0
        return freed

    def drop_job(entry: dict[str, Any], reason: str) -> None:
        st = state[entry["id"]]
        if st["deleted"]:
            return
        freed = 0 if dry_run else _remove_tree(Path(entry["path"]))
        actions.append(_action("delete_job", entry, st["size"] if dry_run else freed, reason))
        st["deleted"] = True

    # 1) IQ payloads: too old, or superseded by newer jobs.
    for e in jobs:
        if is_protected(e) or e["kind"] != "job":
            continue
        if not e["has_iq"] or state[e["id"]]["deleted"]:
            continue
        too_old = e["age_hours"] > float(pol["purge_iq_after_hours"])
        beyond = ranks[e["id"]] >= int(pol["keep_iq_newest"])
        if too_old or beyond:
            reason = (
                f"IQ 超过 {pol['purge_iq_after_hours']} h"
                if too_old and not beyond
                else f"仅保留最新 {pol['keep_iq_newest']} 个 IQ"
            )
            drop_iq(e, reason)

    # 2) Whole jobs: too old.
    for e in jobs:
        if is_protected(e) or state[e["id"]]["deleted"]:
            continue
        if e["age_hours"] > float(pol["max_age_days"]) * 24:
            drop_job(e, f"超过 {pol['max_age_days']} 天")

    # 3) Whole jobs: size cap, oldest first, never below keep_newest.
    cap = int(float(pol["max_total_gb"]) * GiB)
    total = sum(st["size"] for st in state.values() if not st["deleted"])
    if cap > 0 and total > cap:
        survivors = sorted(
            (e for e in jobs if not state[e["id"]]["deleted"]),
            key=lambda e: e["created_ts"],
        )
        for e in survivors:
            if total <= cap:
                break
            if is_protected(e):
                continue
            keep = int(pol["keep_newest"])
            newer = [
                x
                for x in survivors
                if x["created_ts"] > e["created_ts"] and not state[x["id"]]["deleted"]
            ]
            if len(newer) < keep and state[e["id"]]["iq"] == 0:
                # Only metadata left; deleting it would barely help.
                continue
            freed = state[e["id"]]["size"]
            drop_job(e, f"jobs 超过 {pol['max_total_gb']} GB 上限")
            total -= freed

    # 4) Old live_* metadata directories.
    keep_live = max(1, int(pol["keep_live"]))
    for e in lives[:-keep_live] if len(lives) > keep_live else []:
        if is_protected(e):
            continue
        fresh = e["age_hours"] < 2.0
        if fresh:
            continue
        acted = 0 if dry_run else _remove_tree(Path(e["path"]))
        actions.append(
            _action(
                "delete_live",
                e,
                e["size_bytes"] if dry_run else acted,
                f"仅保留最新 {keep_live} 个",
            )
        )

    # 5) Orphan streams in /dev/shm.
    if pol["clean_shm"] and SHM.is_dir():
        for p in sorted(SHM.glob("gnss_live_*")) + sorted(SHM.glob("live_*")):
            if str(p.resolve()) in protected:
                continue
            size, _ = _dir_size(p)
            actions.append(
                {
                    "action": "delete_shm",
                    "id": p.name,
                    "path": str(p),
                    "bytes": size,
                    "reason": "残留的 /dev/shm 分片",
                }
            )
            if not dry_run:
                _remove_shm(p)

    layout = store()

    # 5b) Scratch data in <root>/tmp (build dirs, live chunks, experiments).
    tmp_hours = float(pol.get("tmp_max_age_hours") or 0)
    if tmp_hours > 0 and layout.tmp.is_dir():
        cutoff_ts = now.timestamp() - tmp_hours * 3600
        for p in sorted(layout.tmp.iterdir()):
            try:
                if str(p.resolve()) in protected or p.stat().st_mtime > cutoff_ts:
                    continue
            except OSError:
                continue
            size, _ = _dir_size(p)
            actions.append(
                {
                    "action": "delete_tmp",
                    "id": p.name,
                    "path": str(p),
                    "bytes": size,
                    "reason": f"临时数据超过 {tmp_hours:g} h",
                }
            )
            if not dry_run:
                _remove_tmp(p)

    # 5c) Optional LRU pruning of downloaded ephemerides.  Runs keep their own
    # copy under inputs/, so removing a library entry never breaks a run.
    eph_days = float(pol.get("prune_ephemeris_days") or 0)
    if eph_days > 0 and layout.ephemeris.is_dir():
        cutoff_ts = now.timestamp() - eph_days * 86400
        eph_dirs = sorted(
            (p for p in layout.ephemeris.iterdir() if p.is_dir()),
            key=lambda p: p.stat().st_mtime,
        )
        keep_eph = max(0, int(pol.get("keep_ephemeris") or 0))
        eligible = eph_dirs[: max(0, len(eph_dirs) - keep_eph)] if keep_eph else eph_dirs
        try:
            current_eph = str(
                (read_json(layout.config / "defaults.json", {}) or {}).get(
                    "ephemeris_id"
                )
                or ""
            )
        except (OSError, ValueError):
            current_eph = ""
        for p in eligible:
            if p.name == current_eph:
                continue
            try:
                if p.stat().st_mtime > cutoff_ts:
                    continue
            except OSError:
                continue
            size, _ = _dir_size(p)
            actions.append(
                {
                    "action": "delete_ephemeris",
                    "id": p.name,
                    "path": str(p),
                    "bytes": size,
                    "reason": f"星历超过 {eph_days:g} 天未使用",
                }
            )
            if not dry_run:
                shutil.rmtree(p, ignore_errors=True)

    # 6) Stray partial downloads inside job dirs.
    cutoff = time.time() - 3600
    for e in entries:
        base = Path(e["path"])
        for pattern in ("*.tmp",):
            for p in base.rglob(pattern):
                try:
                    st = p.stat()
                except OSError:
                    continue
                if st.st_mtime > cutoff:
                    continue
                actions.append(
                    {
                        "action": "delete_tmp",
                        "id": p.name,
                        "path": str(p),
                        "bytes": st.st_size,
                        "reason": "1 h 前的临时文件",
                    }
                )
                if not dry_run:
                    p.unlink(missing_ok=True)

    # 7) Emergency: keep the filesystem above min_free_gb.
    reserve = int(float(pol["min_free_gb"]) * GiB)
    disk = _disk(layout.root)
    planned = sum(a["bytes"] for a in actions)
    free_after = disk["free_gb"] * GiB + (planned if dry_run else 0)
    if free_after < reserve:
        for e in jobs:
            if state[e["id"]]["deleted"] or is_protected(e):
                continue
            if state[e["id"]]["iq"] <= 0:
                continue
            free_after += drop_iq(e, "磁盘空间不足，紧急回收")
            if free_after >= reserve:
                break
    if free_after < reserve:
        for e in jobs:
            if state[e["id"]]["deleted"] or is_protected(e):
                continue
            alive = [s for s in state.values() if not s["deleted"]]
            if len(alive) <= 1:
                break
            freed = state[e["id"]]["size"]
            drop_job(e, "磁盘空间不足，紧急回收")
            free_after += freed
            if free_after >= reserve:
                break

    for e in strays:
        if e["age_hours"] > float(pol["max_age_days"]) * 24:
            freed = 0 if dry_run else _remove_tree(Path(e["path"]))
            actions.append(
                _action("delete_stray", e, e["size_bytes"] if dry_run else freed, "遗留目录")
            )

    freed_bytes = sum(a["bytes"] for a in actions)
    final_free = disk["free_gb"] + (freed_bytes / GiB if dry_run else 0)
    if not dry_run:
        final_free = _disk(layout.root)["free_gb"]

    return {
        "dry_run": dry_run,
        "freed_bytes": freed_bytes,
        "actions": actions,
        "disk": _disk(layout.root),
        "free_gb_after": round(final_free, 2),
        "policy": pol,
    }


# --------------------------------------------------------------------------- #
# single-job operations (used by the API)
# --------------------------------------------------------------------------- #


def get_entry(job_id: str) -> dict[str, Any] | None:
    for entry in _job_entries():
        if entry["id"] == job_id or entry["dir"] == job_id:
            return entry
    return None


def _assert_removable(entry: dict[str, Any]) -> None:
    if entry["state"] in {"queued", "running"}:
        raise PermissionError(f"任务 {entry['dir']} 正在运行，不能删除")
    if str(Path(entry["path"]).resolve()) in _protected():
        raise PermissionError(f"任务 {entry['dir']} 属于当前会话，不能删除")


def delete_job(job_id: str) -> dict[str, Any]:
    entry = get_entry(job_id)
    if entry is None:
        raise KeyError(job_id)
    _assert_removable(entry)
    freed = _remove_tree(Path(entry["path"]))
    return {"id": job_id, "dir": entry["dir"], "removed": True, "freed_bytes": freed}


def purge_job_iq(job_id: str) -> dict[str, Any]:
    entry = get_entry(job_id)
    if entry is None:
        raise KeyError(job_id)
    if entry["state"] in {"queued", "running"}:
        raise PermissionError(f"任务 {entry['dir']} 正在运行，不能清理 IQ")
    freed = _purge_iq(entry, dry_run=False)
    return {"id": job_id, "dir": entry["dir"], "freed_bytes": freed, "entry": get_entry(job_id)}


# --------------------------------------------------------------------------- #
# integration points
# --------------------------------------------------------------------------- #


def estimate_iq_bytes(duration_s: float, fs: float) -> int:
    """IQ is interleaved int16 I/Q -> 4 bytes per sample, plus small metadata."""
    return int(float(duration_s) * float(fs) * 4 * 1.05) + 32 * 1024 * 1024


def ensure_space(need_bytes: int, policy: dict[str, Any] | None = None) -> dict[str, Any]:
    """Free room for a new run, raising when even a full sweep is not enough."""
    pol = {**DEFAULT_POLICY, **(policy or load_policy())}
    reserve = int(float(pol["min_free_gb"]) * GiB)
    root = store().root
    free = shutil.disk_usage(root).free
    if free >= need_bytes + reserve:
        return {"ok": True, "free_gb": round(free / GiB, 2), "cleanup": None}
    cleaned = sweep(dry_run=False, policy=pol)
    free = shutil.disk_usage(root).free
    if free < need_bytes:
        raise RuntimeError(
            "磁盘空间不足：本次生成需要 "
            f"{need_bytes / GiB:.1f} GB，清理后仅剩 {free / GiB:.1f} GB。"
            "请在「存储 / 清理」页降低保留量或手动删除旧任务。"
        )
    return {
        "ok": True,
        "free_gb": round(free / GiB, 2),
        "cleanup": cleaned,
    }


def after_job() -> None:
    """Cheap hook called when a generation/TX finishes."""
    try:
        pol = load_policy()
    except (OSError, ValueError):
        return
    if not pol.get("auto_clean"):
        return
    try:
        sweep(policy=pol)
    except (OSError, ValueError, RuntimeError):
        # Cleanup must never break the simulation pipeline.
        pass


def start_background() -> None:
    """Start the periodic sweep thread (idempotent)."""
    global _thread
    if _thread is not None and _thread.is_alive():
        return

    def loop() -> None:
        time.sleep(10)
        while True:
            try:
                pol = load_policy()
            except (OSError, ValueError):
                pol = DEFAULT_POLICY
            if pol.get("auto_clean"):
                try:
                    sweep(policy=pol)
                except (OSError, ValueError, RuntimeError):
                    pass
            interval = max(1.0, float(pol.get("sweep_interval_min", 30.0))) * 60.0
            time.sleep(interval)

    _thread = threading.Thread(target=loop, name="gnss-cleanup", daemon=True)
    _thread.start()


# --------------------------------------------------------------------------- #
# CLI
# --------------------------------------------------------------------------- #


def _human(num: float) -> str:
    value = float(num)
    for unit in ("B", "KiB", "MiB", "GiB", "TiB"):
        if abs(value) < 1024 or unit == "TiB":
            return f"{value:.1f} {unit}"
        value /= 1024
    return f"{value:.1f} TiB"


def _print_report() -> None:
    doc = report()
    disk = doc["disk"]
    print(
        f"磁盘 {disk['path']}: {disk['used_gb']}/{disk['total_gb']} GB "
        f"已用 {disk['percent']}%，剩余 {disk['free_gb']} GB"
    )
    print(
        f"jobs 总计: {_human(doc['totals']['jobs_bytes'])} (IQ {_human(doc['totals']['iq_bytes'])})"
    )
    for cat in doc["categories"]:
        print(f"  {cat['label']:<26} {_human(cat['bytes']):>10}  ({cat['entries']} 文件)")
    if doc["jobs"]:
        print("任务:")
        for e in doc["jobs"]:
            flag = "IQ" if e["has_iq"] else "  "
            prot = " *" if e["protected"] else ""
            print(
                f"  {e['dir']:<24} {e['state']:<9} {flag} "
                f"{_human(e['size_bytes']):>10}  {e['age_hours']:.0f}h{prot}"
            )
    for warning in doc["warnings"]:
        print(f"警告: {warning}")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="GNSS 数据占用与清理")
    parser.add_argument("--apply", action="store_true", help="真正执行删除（默认只预览）")
    parser.add_argument("--json", action="store_true", help="输出 JSON")
    parser.add_argument("--report", action="store_true", help="只打印占用报告")
    parser.add_argument(
        "--set",
        action="append",
        default=[],
        metavar="KEY=VALUE",
        help="临时覆盖策略，例如 --set keep_iq_newest=1",
    )
    args = parser.parse_args(argv)

    overrides: dict[str, Any] = {}
    for item in args.set:
        key, _, raw = item.partition("=")
        if key not in POLICY_FIELDS:
            print(f"未知策略项: {key}")
            return 2
        try:
            overrides[key] = json.loads(raw)
        except json.JSONDecodeError:
            print(f"无法解析: {item}")
            return 2
    policy = {**load_policy(), **overrides}

    if args.report:
        doc = report()
        if args.json:
            print(json.dumps(doc, ensure_ascii=False, indent=2))
        else:
            _print_report()
        return 0

    result = sweep(dry_run=not args.apply, policy=policy)
    if args.json:
        print(json.dumps(result, ensure_ascii=False, indent=2))
        return 0
    mode = "执行" if args.apply else "预览（加 --apply 才会删除）"
    print(
        f"清理{mode}: 可释放/已释放 {_human(result['freed_bytes'])}，"
        f"清理后剩余 {result['free_gb_after']} GB"
    )
    for a in result["actions"]:
        print(f"  {a['action']:<12} {a['id']:<24} {_human(a['bytes']):>10}  {a['reason']}")
    if not result["actions"]:
        print("  无需清理")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
