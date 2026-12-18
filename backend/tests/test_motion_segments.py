"""Tests for queued route legs with per-leg speed and stop."""

from __future__ import annotations

import math

import pytest

from app.motion_models import (
    MotionProfile,
    TrajectoryRequest,
    TrajectorySegment,
)
from app.services.motion import generate_trajectory

LAT0 = 31.2304
LON0 = 121.4737
LON_SCALE = 111_320.0 * math.cos(math.radians(LAT0))
JUNCTION_M = 800.0
ROUTE_M = 1_200.0
JUNCTION_LON = LON0 + JUNCTION_M / LON_SCALE


def _coords(start_m: float, end_m: float) -> list[list[float]]:
    return [
        [LON0 + start_m / LON_SCALE, LAT0],
        [LON0 + end_m / LON_SCALE, LAT0],
    ]


def _geometry(start_m: float, end_m: float) -> dict:
    return {"type": "LineString", "coordinates": _coords(start_m, end_m)}


def test_segments_apply_speed_and_stop() -> None:
    req = TrajectoryRequest(
        geometry=_geometry(0.0, ROUTE_M),
        segments=[
            TrajectorySegment(
                geometry=_geometry(0.0, JUNCTION_M),
                speed_mps=10.0,
                stop_s=15.0,
            ),
            TrajectorySegment(
                geometry=_geometry(JUNCTION_M, ROUTE_M),
                speed_mps=3.0,
            ),
        ],
        profile=MotionProfile(preset="walking"),
        altitude_m=10.0,
        rate_hz=10.0,
    )
    resp = generate_trajectory(req)
    points = resp.points
    assert points

    # Timestamps must be strictly increasing for gnss-sim / trajectory CSV.
    assert all(b.t > a.t for a, b in zip(points, points[1:], strict=False))

    on_first = [p for p in points if p.lon < JUNCTION_LON - 1e-6]
    assert on_first
    assert 9.9 <= max(p.speed_mps for p in on_first) <= 10.01

    # The vehicle stops at the shared waypoint and waits for ~15 s.
    dwell = [
        p
        for p in points
        if abs(p.lon - JUNCTION_LON) < 1e-6 and p.speed_mps < 1e-6
    ]
    assert len(dwell) >= 140
    assert dwell[-1].t - dwell[0].t >= 14.8

    on_second = [p for p in points if p.lon > JUNCTION_LON + 1e-6]
    assert on_second
    assert 2.9 <= max(p.speed_mps for p in on_second) <= 3.01

    assert resp.distance_m == pytest.approx(ROUTE_M, rel=0.02)
    assert resp.duration_s > 160.0
