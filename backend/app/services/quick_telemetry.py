"""Status projection and transmitter log telemetry for quick sessions."""

from __future__ import annotations

import re
import shutil
import time
from pathlib import Path
from typing import Any

from . import jobs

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
