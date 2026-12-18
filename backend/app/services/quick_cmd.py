"""Command builders, trajectory slices and truth publishing for quick runs."""

from __future__ import annotations

import csv
import math
import os
import shutil
from pathlib import Path
from typing import Any

from ..config import settings
from . import jobs, trajectory
from .quick_models import LIVE_CHUNK_S, STREAM_STORAGE_WARN, _add_seconds


def _sim_bin() -> Path:
    env = os.environ.get("GNSS_SIM_BIN")
    if env:
        return Path(env)
    return settings.root / "app" / "target" / "release" / "gnss-sim"


def _tx_bin() -> Path:
    env = os.environ.get("GNSS_TX_BIN")
    if env:
        return Path(env)
    return settings.root / "app" / "cpp" / "build" / "gnss-tx"


def _traj_rows(path: Path) -> list[tuple[float, float, float, float]]:
    rows: list[tuple[float, float, float, float]] = []
    with path.open(newline="", encoding="utf-8") as f:
        for row in csv.reader(f):
            if not row or row[0].strip().lower().startswith("t"):
                continue
            rows.append((float(row[0]), float(row[1]), float(row[2]), float(row[3])))
    rows.sort(key=lambda r: r[0])
    return rows


def _lerp(
    rows: list[tuple[float, float, float, float]], t: float
) -> tuple[float, float, float]:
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


def _choose_stream_dir(
    shm: Path, tmp_dir: Path, need_bytes: int, stamp: str
) -> tuple[Path, str]:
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
