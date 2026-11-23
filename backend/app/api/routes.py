from __future__ import annotations

import uuid
from datetime import datetime, timezone

from fastapi import APIRouter

from ..models import RoutePlanRequest, RoutePlanResponse, RouteSaveRequest
from ..services.routes import plan_route
from ..storage import atomic_write_json, list_json, read_json, routes_dir

router = APIRouter(prefix="/api/v1/routes", tags=["routes"])


@router.post("/plan", response_model=RoutePlanResponse)
async def plan(req: RoutePlanRequest) -> RoutePlanResponse:
    return await plan_route(req)


@router.post("")
def save_route(req: RouteSaveRequest) -> dict:
    route_id = "r_" + uuid.uuid4().hex[:10]
    doc = {
        "id": route_id,
        "created_at": datetime.now(timezone.utc).isoformat(),
        **req.model_dump(),
    }
    atomic_write_json(routes_dir() / f"{route_id}.json", doc)
    return doc


@router.get("")
def list_routes() -> dict:
    return {"routes": list_json(routes_dir())}


@router.get("/{route_id}")
def get_route(route_id: str) -> dict:
    doc = read_json(routes_dir() / f"{route_id}.json")
    if doc is None:
        return {"error": "not found", "id": route_id}
    return doc
