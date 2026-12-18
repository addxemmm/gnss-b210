"""Tests for motion profile planning, trajectory sampling and the API."""

from __future__ import annotations

import math

import pytest
from fastapi import FastAPI
from fastapi.testclient import TestClient

from app.api.motion import router as motion_router
from app.config import settings
from app.motion_models import MotionPhase, MotionProfile, TrajectoryRequest
from app.services.motion import (
    ecef_to_geodetic,
    generate_trajectory,
    geodetic_to_ecef,
)

LAT0 = 31.2304
LON0 = 121.4737


def test_apply_climb_is_smooth_and_hits_target() -> None:
    from app.motion_models import TrajectoryPoint
    from app.services.trajectory import apply_climb

    points = [
        TrajectoryPoint(
            t=index * 0.1,
            lat=LAT0,
            lon=LON0,
            alt=50.0,
            x=0,
            y=0,
            z=0,
            speed_mps=0.0,
            heading_deg=0.0,
            accel_mps2=0.0,
            phase="hold",
        )
        for index in range(1201)
    ]
    apply_climb(points, 200.0)
    assert points[0].alt == 50.0
    assert points[-1].alt == pytest.approx(250.0, abs=1e-6)
    velocities = [(b.alt - a.alt) / 0.1 for a, b in zip(points, points[1:], strict=False)]
    accels = [
        abs(b - a) / 0.1 for a, b in zip(velocities, velocities[1:], strict=False)
    ]
    assert max(accels) < 0.5
    assert TrajectoryRequest(altitude_m=50.0, climb_m=200.0).climb_m == 200.0


def haversine_m(lat1: float, lon1: float, lat2: float, lon2: float) -> float:
    radius = 6_371_000.0
    p1 = math.radians(lat1)
    p2 = math.radians(lat2)
    dp = p2 - p1
    dl = math.radians(lon2 - lon1)
    a = math.sin(dp / 2) ** 2 + math.cos(p1) * math.cos(p2) * math.sin(dl / 2) ** 2
    return 2.0 * radius * math.asin(math.sqrt(a))


def east_line(length_m: float, points: int = 2) -> dict:
    """Build a GeoJSON LineString running east from LAT0/LON0."""

    lon_scale = 111_320.0 * math.cos(math.radians(LAT0))
    coordinates = [
        [LON0 + (length_m * index / (points - 1)) / lon_scale, LAT0]
        for index in range(points)
    ]
    return {"type": "LineString", "coordinates": coordinates}


def closed_square(size_m: float = 100.0) -> dict:
    lat_scale = 110_574.0
    lon_scale = 111_320.0 * math.cos(math.radians(LAT0))
    dlat = size_m / lat_scale
    dlon = size_m / lon_scale
    coordinates = [
        [LON0, LAT0],
        [LON0 + dlon, LAT0],
        [LON0 + dlon, LAT0 + dlat],
        [LON0, LAT0 + dlat],
        [LON0, LAT0],
    ]
    return {"type": "LineString", "coordinates": coordinates}


def test_straight_kilometre_car_city() -> None:
    req = TrajectoryRequest(
        geometry=east_line(1000.0),
        profile=MotionProfile(preset="car_city"),
        altitude_m=10.0,
        rate_hz=10.0,
    )
    resp = generate_trajectory(req)

    assert resp.points
    assert abs(resp.distance_m - 1000.0) < 2.0
    assert 85.0 < resp.duration_s < 100.0
    assert abs(len(resp.points) - (resp.duration_s * 10.0 + 1.0)) <= 1.0

    assert resp.points[0].speed_mps == 0.0
    assert resp.points[-1].speed_mps == 0.0
    max_speed = max(point.speed_mps for point in resp.points)
    assert 11.5 < max_speed <= 12.0 * 1.05

    # Speed is continuous: at 10 Hz a change is bounded by accel * dt.
    for previous, current in zip(resp.points, resp.points[1:], strict=False):
        assert abs(current.speed_mps - previous.speed_mps) <= 2.2 * 0.1 + 1e-3

    start = resp.points[0]
    assert haversine_m(start.lat, start.lon, LAT0, LON0) < 0.1
    end = resp.points[-1]
    last_lon = LON0 + 1000.0 / (111_320.0 * math.cos(math.radians(LAT0)))
    assert haversine_m(end.lat, end.lon, LAT0, last_lon) < 3.0

    assert not any("exceeds" in warning for warning in resp.warnings)


def test_stop_phase_mid_route() -> None:
    profile = MotionProfile(
        preset="car_city",
        target_speed_mps=10.0,
        accel_mps2=1.5,
        decel_mps2=2.0,
        phases=[
            MotionPhase(type="accel", duration_s=8.0, target_speed_mps=10.0),
            MotionPhase(type="cruise", duration_s=5.0),
            MotionPhase(type="stop", stop_s=4.0),
            MotionPhase(type="accel", duration_s=8.0, target_speed_mps=10.0),
            MotionPhase(type="cruise"),
        ],
    )
    resp = generate_trajectory(
        TrajectoryRequest(geometry=east_line(1000.0), profile=profile)
    )

    assert resp.points
    times = [point.t for point in resp.points]
    assert all(later > earlier for earlier, later in zip(times, times[1:], strict=False))

    mid_stop = [
        point
        for point in resp.points
        if 10.0 < point.t < resp.duration_s - 10.0 and point.speed_mps == 0.0
    ]
    assert len(mid_stop) >= 20
    # Stationary samples must not move.
    assert all(
        haversine_m(point.lat, point.lon, mid_stop[0].lat, mid_stop[0].lon) < 1e-6
        for point in mid_stop
    )
    assert any(point.phase == "stop" for point in mid_stop)
    # Motion resumes after the stop.
    assert max(point.speed_mps for point in resp.points) >= 9.9


def test_short_route_returns_single_point_with_warning() -> None:
    resp = generate_trajectory(
        TrajectoryRequest(
            geometry={
                "type": "LineString",
                "coordinates": [
                    [LON0, LAT0],
                    [LON0 + 0.00001, LAT0],
                ],
            },
            profile=MotionProfile(preset="walking"),
        )
    )
    assert len(resp.points) == 1
    assert resp.duration_s == 0.0
    assert resp.warnings
    assert "single" in resp.warnings[0]


def test_closed_route_warns_and_does_not_loop() -> None:
    resp = generate_trajectory(
        TrajectoryRequest(
            geometry=closed_square(),
            profile=MotionProfile(preset="walking"),
        )
    )
    assert any("closed route" in warning for warning in resp.warnings)
    assert abs(resp.distance_m - 400.0) < 5.0
    # One lap only: the trajectory returns to the start and stops.
    assert haversine_m(
        resp.points[-1].lat,
        resp.points[-1].lon,
        resp.points[0].lat,
        resp.points[0].lon,
    ) < 1.0


def test_ecef_geodetic_roundtrip() -> None:
    samples = [
        (0.0, 0.0, 0.0),
        (LAT0, LON0, 10.0),
        (51.5074, -0.1278, 120.0),
        (89.9, 45.0, -30.0),
        (-45.0, 170.0, 1000.0),
        (-89.99, -179.99, 5000.0),
    ]
    for lat, lon, alt in samples:
        x, y, z = geodetic_to_ecef(lat, lon, alt)
        lat2, lon2, alt2 = ecef_to_geodetic(x, y, z)
        x2, y2, z2 = geodetic_to_ecef(lat2, lon2, alt2)
        error = math.sqrt((x - x2) ** 2 + (y - y2) ** 2 + (z - z2) ** 2)
        assert error < 1e-3, (lat, lon, alt, error)


@pytest.fixture()
def client(tmp_path, monkeypatch: pytest.MonkeyPatch) -> TestClient:
    monkeypatch.setattr(settings, "root", tmp_path)
    app = FastAPI()
    app.include_router(motion_router)
    return TestClient(app)


def test_api_presets_and_preview(client: TestClient) -> None:
    presets = client.get("/api/v1/motion/presets")
    assert presets.status_code == 200
    ids = {preset["id"] for preset in presets.json()["presets"]}
    assert {"walking", "cycling", "motorcycle", "car_city", "car_highway"} <= ids

    preview = client.post(
        "/api/v1/motion/preview",
        json={
            "geometry": east_line(500.0),
            "profile": {"preset": "car_city"},
            "rate_hz": 1.0,
        },
    )
    assert preview.status_code == 200
    body = preview.json()
    assert body["points"]
    assert body["distance_m"] > 490.0
    assert body["points"][0]["t"] == 0.0


def test_api_profile_storage(client: TestClient) -> None:
    created = client.post(
        "/api/v1/motion/profiles",
        json={"preset": "walking", "name": "walk", "stop_at_end_s": 2.0},
    )
    assert created.status_code == 200
    doc = created.json()
    assert doc["id"].startswith("mp_")
    assert doc["preset"] == "walking"

    listed = client.get("/api/v1/motion/profiles")
    assert listed.status_code == 200
    assert [item["id"] for item in listed.json()["profiles"]] == [doc["id"]]

    fetched = client.get(f"/api/v1/motion/profiles/{doc['id']}")
    assert fetched.status_code == 200
    assert fetched.json()["name"] == "walk"

    missing = client.get("/api/v1/motion/profiles/mp_does_not_exist")
    assert missing.status_code == 404
