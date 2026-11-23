from __future__ import annotations

from fastapi import APIRouter

from ..motion_models import TrajectoryRequest
from ..services import trajectory

router = APIRouter(prefix="/api/v1/trajectories", tags=["trajectories"])


@router.get("")
def list_all() -> dict:
    return {"items": trajectory.list_trajectories()}


@router.post("")
def save(req: TrajectoryRequest) -> dict:
    return trajectory.save_trajectory(req)
