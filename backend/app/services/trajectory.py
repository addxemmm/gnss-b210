from __future__ import annotations

import uuid
from datetime import datetime, timezone
from pathlib import Path

from ..motion_models import TrajectoryRequest
from ..paths import store
from ..storage import atomic_write_json, read_json
from .motion import generate_trajectory


def traj_dir() -> Path:
    return store().trajectories


def list_trajectories() -> list[dict]:
    items: list[dict] = []
    if not traj_dir().exists():
        return items
    for p in sorted(traj_dir().glob("*.json")):
        doc = read_json(p)
        if doc:
            items.append(doc)
    return items


def _smootherstep(x: float) -> float:
    x = min(1.0, max(0.0, x))
    return x * x * x * (x * (x * 6.0 - 15.0) + 10.0)


def apply_climb(points, climb_m: float) -> None:
    """Add a smooth 3-D altitude ramp across the sampled motion points."""
    if not climb_m or len(points) < 2:
        return
    start_t = points[0].t
    total = points[-1].t - start_t
    if total <= 0:
        return
    for point in points:
        frac = (point.t - start_t) / total
        point.alt = round(point.alt + climb_m * _smootherstep(frac), 3)


def save_trajectory(req: TrajectoryRequest, hold_s: float = 0.0) -> dict:
    resp = generate_trajectory(req)
    apply_climb(resp.points, req.climb_m)
    traj_dir().mkdir(parents=True, exist_ok=True)
    tid = "tr_" + uuid.uuid4().hex[:10]
    path = traj_dir() / f"{tid}.csv"
    hold_s = max(0.0, float(hold_s))
    with path.open("w", encoding="utf-8") as f:
        f.write("t,lat,lon,alt\n")
        if hold_s > 0 and resp.points:
            first = resp.points[0]
            steps = int(round(hold_s / 0.1))
            for k in range(steps):
                f.write(f"{k * 0.1:.6f},{first.lat:.9f},{first.lon:.9f},{first.alt:.3f}\n")
            for p in resp.points[1:]:
                f.write(
                    f"{p.t + hold_s:.6f},{p.lat:.9f},{p.lon:.9f},{p.alt:.3f}\n"
                )
        else:
            for p in resp.points:
                f.write(f"{p.t:.6f},{p.lat:.9f},{p.lon:.9f},{p.alt:.3f}\n")
    meta = {
        "id": tid,
        "path": str(path),
        "points": len(resp.points) + (int(round(hold_s / 0.1)) if hold_s > 0 else 0),
        "distance_m": resp.distance_m,
        "duration_s": resp.duration_s + hold_s,
        "hold_s": hold_s,
        "warnings": resp.warnings,
        "created_at": datetime.now(timezone.utc).isoformat(),
        "profile": req.profile.model_dump(),
    }
    atomic_write_json(traj_dir() / f"{tid}.json", meta)
    return meta


def extend_hold(path: Path, duration_s: float, step_s: float = 0.1) -> float:
    """Append a stationary hold at the last fix until ``duration_s``."""
    rows: list[tuple[float, float, float, float]] = []
    with path.open("r", encoding="utf-8") as f:
        next(f, None)
        for line in f:
            parts = line.strip().split(",")
            if len(parts) >= 4:
                rows.append(
                    (float(parts[0]), float(parts[1]), float(parts[2]), float(parts[3]))
                )
    if not rows:
        return 0.0
    last = rows[-1]
    target = max(float(duration_s), last[0])
    t = last[0] + step_s
    with path.open("a", encoding="utf-8") as f:
        while t < target - 1e-9:
            f.write(f"{t:.6f},{last[1]:.9f},{last[2]:.9f},{last[3]:.3f}\n")
            t += step_s
        if target > last[0] + 1e-9:
            f.write(f"{target:.6f},{last[1]:.9f},{last[2]:.9f},{last[3]:.3f}\n")
    return target
