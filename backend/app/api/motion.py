"""Motion preset, trajectory preview and saved profile endpoints."""

from __future__ import annotations

import re
import uuid
from datetime import UTC, datetime
from pathlib import Path

from fastapi import APIRouter, HTTPException
from fastapi import Path as ApiPath

from ..config import settings
from ..motion_models import (
    MotionProfile,
    TrajectoryRequest,
    TrajectoryResponse,
    preset_list,
)
from ..services.motion import generate_trajectory
from ..storage import atomic_write_json, list_json, read_json

router = APIRouter(prefix="/api/v1/motion", tags=["motion"])

PROFILE_ID_RE = re.compile(r"^[A-Za-z0-9_-]{1,64}$")


def motion_dir() -> Path:
    return settings.data / "motion"


@router.get("/presets")
def list_presets() -> dict:
    return {"presets": [preset.model_dump() for preset in preset_list()]}


@router.post("/preview", response_model=TrajectoryResponse)
def preview(req: TrajectoryRequest) -> TrajectoryResponse:
    return generate_trajectory(req)


@router.get("/profiles")
def list_profiles() -> dict:
    return {"profiles": list_json(motion_dir())}


@router.post("/profiles")
def save_profile(profile: MotionProfile) -> dict:
    profile_id = profile.id.strip() or "mp_" + uuid.uuid4().hex[:10]
    if not PROFILE_ID_RE.match(profile_id):
        raise HTTPException(status_code=400, detail="invalid profile id")
    doc = profile.model_dump()
    doc["id"] = profile_id
    doc["created_at"] = datetime.now(UTC).isoformat()
    atomic_write_json(motion_dir() / f"{profile_id}.json", doc)
    return doc


@router.get("/profiles/{profile_id}")
def get_profile(
    profile_id: str = ApiPath(pattern=r"^[A-Za-z0-9_-]{1,64}$"),
) -> dict:
    doc = read_json(motion_dir() / f"{profile_id}.json")
    if doc is None:
        raise HTTPException(status_code=404, detail="profile not found")
    return doc
