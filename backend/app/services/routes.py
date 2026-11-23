from __future__ import annotations

import math
from typing import Any

import httpx

from ..models import RoutePlanRequest, RoutePlanResponse, RouteStep

# Free, no-key routing endpoints (fair use; self-host for production).
OSRM_BASE = {
    "driving": "https://router.project-osrm.org",
    "walking": "https://routing.openstreetmap.de/routed-foot",
    "cycling": "https://routing.openstreetmap.de/routed-bike",
}

AVG_SPEED = {"driving": 13.9, "walking": 1.4, "cycling": 5.0}


def haversine_m(lat1: float, lon1: float, lat2: float, lon2: float) -> float:
    r = 6_371_000.0
    p1, p2 = math.radians(lat1), math.radians(lat2)
    dp = p2 - p1
    dl = math.radians(lon2 - lon1)
    a = math.sin(dp / 2) ** 2 + math.cos(p1) * math.cos(p2) * math.sin(dl / 2) ** 2
    return 2 * r * math.asin(math.sqrt(a))


def straight_line(req: RoutePlanRequest) -> RoutePlanResponse:
    coords = [[w.lon, w.lat] for w in req.waypoints]
    distance = sum(
        haversine_m(
            req.waypoints[i].lat,
            req.waypoints[i].lon,
            req.waypoints[i + 1].lat,
            req.waypoints[i + 1].lon,
        )
        for i in range(len(req.waypoints) - 1)
    )
    return RoutePlanResponse(
        geometry={"type": "LineString", "coordinates": coords},
        distance_m=round(distance, 1),
        duration_s=round(distance / AVG_SPEED[req.mode], 1),
        steps=[],
        provider="manual",
        mode=req.mode,
        warning="manual straight line; no road network used",
    )


def _instruction(step: dict[str, Any]) -> str:
    maneuver = (step.get("maneuver") or {}).get("type", "")
    modifier = (step.get("maneuver") or {}).get("modifier", "")
    name = step.get("name", "")
    mapping = {
        "depart": "出发",
        "arrive": "到达",
        "turn": "转弯",
        "continue": "继续",
        "merge": "汇入",
        "fork": "岔路",
        "roundabout": "环岛",
        "new name": "继续",
        "end of road": "路尽头",
    }
    verb = mapping.get(maneuver, maneuver or "继续")
    if modifier and modifier != "straight":
        verb += f"（{modifier}）"
    return f"{verb} {name}".strip()


async def plan_route(req: RoutePlanRequest) -> RoutePlanResponse:
    if req.provider == "manual":
        return straight_line(req)

    coords = ";".join(f"{w.lon:.7f},{w.lat:.7f}" for w in req.waypoints)
    url = f"{OSRM_BASE[req.mode]}/route/v1/driving/{coords}"
    params = {"overview": "full", "geometries": "geojson", "steps": "true"}

    try:
        async with httpx.AsyncClient(timeout=12.0) as client:
            r = await client.get(url, params=params, headers={"User-Agent": "gnss-b210/0.1"})
            r.raise_for_status()
            data = r.json()
        route = data["routes"][0]
        steps: list[RouteStep] = []
        for leg in route.get("legs", []):
            for step in leg.get("steps", []):
                steps.append(
                    RouteStep(
                        instruction=_instruction(step),
                        distance_m=float(step.get("distance", 0.0)),
                        duration_s=float(step.get("duration", 0.0)),
                        maneuver=(step.get("maneuver") or {}).get("type", ""),
                        name=step.get("name", ""),
                    )
                )
        return RoutePlanResponse(
            geometry=route["geometry"],
            distance_m=float(route.get("distance", 0.0)),
            duration_s=float(route.get("duration", 0.0)),
            steps=steps,
            provider="osrm",
            mode=req.mode,
        )
    except Exception as exc:  # network/service failure -> fallback
        fallback = straight_line(req)
        fallback.warning = f"OSRM unavailable ({exc}); using straight line"
        return fallback
