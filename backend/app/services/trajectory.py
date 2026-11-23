from __future__ import annotations

import uuid
from datetime import datetime, timezone
from pathlib import Path

from ..config import settings
from ..motion_models import TrajectoryRequest
from ..storage import atomic_write_json, read_json
from .motion import generate_trajectory


def traj_dir() -> Path:
    return settings.data / "trajectories"


def list_trajectories() -> list[dict]:
    items: list[dict] = []
    if not traj_dir().exists():
        return items
    for p in sorted(traj_dir().glob("*.json")):
        doc = read_json(p)
        if doc:
            items.append(doc)
    return items


def save_trajectory(req: TrajectoryRequest) -> dict:
    resp = generate_trajectory(req)
    traj_dir().mkdir(parents=True, exist_ok=True)
    tid = "tr_" + uuid.uuid4().hex[:10]
    path = traj_dir() / f"{tid}.csv"
    with path.open("w", encoding="utf-8") as f:
        f.write("t,lat,lon,alt\n")
        for p in resp.points:
            f.write(f"{p.t:.6f},{p.lat:.9f},{p.lon:.9f},{p.alt:.3f}\n")
    meta = {
        "id": tid,
        "path": str(path),
        "points": len(resp.points),
        "distance_m": resp.distance_m,
        "duration_s": resp.duration_s,
        "warnings": resp.warnings,
        "created_at": datetime.now(timezone.utc).isoformat(),
        "profile": req.profile.model_dump(),
    }
    atomic_write_json(traj_dir() / f"{tid}.json", meta)
    return meta
