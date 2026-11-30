from __future__ import annotations

from typing import Literal

from pydantic import BaseModel, Field, model_validator


class OutageWindow(BaseModel):
    start_s: float = Field(ge=0.0)
    end_s: float = Field(gt=0.0)

    @model_validator(mode="after")
    def _check_order(self) -> OutageWindow:
        if self.end_s <= self.start_s:
            raise ValueError("end_s must be greater than start_s")
        return self


class Waypoint(BaseModel):
    lat: float = Field(ge=-90, le=90)
    lon: float = Field(ge=-180, le=180)
    alt: float | None = None


class RoutePlanRequest(BaseModel):
    mode: Literal["driving", "walking", "cycling"] = "driving"
    provider: Literal["osrm", "manual"] = "osrm"
    waypoints: list[Waypoint] = Field(min_length=2)


class RouteStep(BaseModel):
    instruction: str = ""
    distance_m: float = 0.0
    duration_s: float = 0.0
    maneuver: str = ""
    name: str = ""


class RoutePlanResponse(BaseModel):
    geometry: dict
    distance_m: float
    duration_s: float
    steps: list[RouteStep] = []
    provider: str
    mode: str
    crs: str = "WGS84"
    warning: str | None = None


class RouteSaveRequest(BaseModel):
    name: str = "route"
    mode: str = "driving"
    provider: str = "osrm"
    geometry: dict
    distance_m: float = 0.0
    duration_s: float = 0.0
    steps: list[RouteStep] = []
    waypoints: list[Waypoint] = []
    segments: list[dict] = Field(default_factory=list)
