"""Pydantic models for motion profiles and trajectory generation."""

from __future__ import annotations

from typing import Any, Literal

from pydantic import BaseModel, Field, field_validator

PresetName = Literal[
    "walking",
    "cycling",
    "ebike",
    "motorcycle",
    "car_city",
    "car_highway",
    "truck",
    "train",
    "drone",
    "boat",
    "custom",
]

PhaseType = Literal[
    "idle",
    "launch",
    "accel",
    "cruise",
    "decel",
    "brake",
    "stop",
    "turn",
]


class MotionPreset(BaseModel):
    """A ready-to-use motion preset with physical limits."""

    id: str
    name: str
    target_speed_mps: float = Field(gt=0)
    accel_mps2: float = Field(gt=0)
    decel_mps2: float = Field(gt=0)
    max_lat_accel: float = Field(gt=0)
    max_yaw_rate_dps: float = Field(gt=0)


class MotionPhase(BaseModel):
    """One phase of an explicitly configured speed profile.

    ``duration_s`` is the total phase duration.  When omitted it is derived
    from the target speed and the acceleration/deceleration rate.  For
    ``cruise``/``turn`` without a duration the phase consumes the remaining
    route at constant speed.
    """

    type: PhaseType
    duration_s: float | None = Field(default=None, ge=0)
    target_speed_mps: float | None = Field(default=None, ge=0)
    accel_mps2: float | None = Field(default=None, gt=0)
    decel_mps2: float | None = Field(default=None, gt=0)
    stop_s: float | None = Field(default=None, ge=0)


class MotionProfile(BaseModel):
    """Motion configuration; phases may be empty to use the preset's trapezoid."""

    id: str = ""
    name: str = ""
    preset: PresetName = "car_city"
    phases: list[MotionPhase] = Field(default_factory=list)
    target_speed_mps: float | None = Field(default=None, gt=0, le=100)
    accel_mps2: float | None = Field(default=None, gt=0, le=10)
    decel_mps2: float | None = Field(default=None, gt=0, le=10)
    stop_at_end_s: float = Field(default=0.0, ge=0, le=3600)


class TrajectorySegment(BaseModel):
    """One queued route leg with optional per-leg motion overrides."""

    geometry: dict[str, Any]
    speed_mps: float | None = Field(default=None, gt=0, le=100)
    accel_mps2: float | None = Field(default=None, gt=0, le=10)
    decel_mps2: float | None = Field(default=None, gt=0, le=10)
    stop_s: float = Field(default=0.0, ge=0, le=3600)


class TrajectoryRequest(BaseModel):
    """A GeoJSON LineString plus motion profile and sampling settings."""

    geometry: dict[str, Any] | None = None
    segments: list[TrajectorySegment] = Field(default_factory=list)
    profile: MotionProfile = Field(default_factory=MotionProfile)
    altitude_m: float = Field(default=10.0, ge=-500.0, le=20000.0)
    climb_m: float = Field(default=0.0, ge=-5000.0, le=5000.0)
    rate_hz: float = Field(default=10.0, gt=0, le=100)

    @field_validator("geometry")
    @classmethod
    def _validate_geometry(cls, value: dict[str, Any]) -> dict[str, Any]:
        if value.get("type") != "LineString":
            raise ValueError("geometry must be a GeoJSON LineString")
        coordinates = value.get("coordinates")
        if not isinstance(coordinates, list) or len(coordinates) < 2:
            raise ValueError("LineString requires at least 2 coordinates")
        for coord in coordinates:
            if not isinstance(coord, (list, tuple)) or len(coord) < 2:
                raise ValueError("each coordinate must be [lon, lat]")
            try:
                lon = float(coord[0])
                lat = float(coord[1])
            except (TypeError, ValueError) as exc:
                raise ValueError("coordinates must be numeric") from exc
            if not -180.0 <= lon <= 180.0:
                raise ValueError("longitude out of range")
            if not -90.0 <= lat <= 90.0:
                raise ValueError("latitude out of range")
        return value


class TrajectoryPoint(BaseModel):
    """One sampled trajectory fix (WGS84 + ECEF)."""

    t: float
    lat: float
    lon: float
    alt: float
    x: float
    y: float
    z: float
    speed_mps: float
    heading_deg: float
    accel_mps2: float
    phase: str


class TrajectoryResponse(BaseModel):
    points: list[TrajectoryPoint]
    distance_m: float
    duration_s: float
    warnings: list[str] = Field(default_factory=list)


PRESETS: dict[str, MotionPreset] = {
    "walking": MotionPreset(
        id="walking",
        name="Walking",
        target_speed_mps=1.4,
        accel_mps2=0.8,
        decel_mps2=1.0,
        max_lat_accel=2.5,
        max_yaw_rate_dps=60.0,
    ),
    "cycling": MotionPreset(
        id="cycling",
        name="Cycling",
        target_speed_mps=5.0,
        accel_mps2=1.0,
        decel_mps2=1.2,
        max_lat_accel=3.0,
        max_yaw_rate_dps=45.0,
    ),
    "ebike": MotionPreset(
        id="ebike",
        name="E-bike",
        target_speed_mps=6.5,
        accel_mps2=1.0,
        decel_mps2=1.5,
        max_lat_accel=2.2,
        max_yaw_rate_dps=35.0,
    ),
    "motorcycle": MotionPreset(
        id="motorcycle",
        name="Motorcycle",
        target_speed_mps=20.0,
        accel_mps2=2.5,
        decel_mps2=4.0,
        max_lat_accel=4.0,
        max_yaw_rate_dps=30.0,
    ),
    "car_city": MotionPreset(
        id="car_city",
        name="Car (city)",
        target_speed_mps=12.0,
        accel_mps2=1.2,
        decel_mps2=2.0,
        max_lat_accel=3.0,
        max_yaw_rate_dps=20.0,
    ),
    "car_highway": MotionPreset(
        id="car_highway",
        name="Car (highway)",
        target_speed_mps=28.0,
        accel_mps2=1.0,
        decel_mps2=1.8,
        max_lat_accel=2.5,
        max_yaw_rate_dps=15.0,
    ),
    "truck": MotionPreset(
        id="truck",
        name="Truck / bus",
        target_speed_mps=18.0,
        accel_mps2=0.7,
        decel_mps2=1.3,
        max_lat_accel=1.8,
        max_yaw_rate_dps=12.0,
    ),
    "train": MotionPreset(
        id="train",
        name="Train",
        target_speed_mps=30.0,
        accel_mps2=0.6,
        decel_mps2=0.8,
        max_lat_accel=1.0,
        max_yaw_rate_dps=4.0,
    ),
    "drone": MotionPreset(
        id="drone",
        name="Drone",
        target_speed_mps=12.0,
        accel_mps2=2.0,
        decel_mps2=2.0,
        max_lat_accel=5.0,
        max_yaw_rate_dps=60.0,
    ),
    "boat": MotionPreset(
        id="boat",
        name="Boat",
        target_speed_mps=6.0,
        accel_mps2=0.4,
        decel_mps2=0.5,
        max_lat_accel=1.5,
        max_yaw_rate_dps=10.0,
    ),
}


def preset_list() -> list[MotionPreset]:
    """Return presets in a stable presentation order."""

    return list(PRESETS.values())
