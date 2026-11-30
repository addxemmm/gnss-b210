"""Unit tests for the dynamic trajectory helper (no hardware)."""

from __future__ import annotations

import math

import dynamic_trajectory as dyn
import pytest


def _distance_m(a: tuple[float, float], b: tuple[float, float]) -> float:
    lat1, lon1 = map(math.radians, a)
    lat2, lon2 = map(math.radians, b)
    dlat = lat2 - lat1
    dlon = lon2 - lon1
    h = math.sin(dlat / 2) ** 2 + math.cos(lat1) * math.cos(lat2) * math.sin(dlon / 2) ** 2
    return 2 * dyn.EARTH_R * math.asin(math.sqrt(h))


def test_rows_are_10hz_and_strictly_increasing() -> None:
    rows = dyn.build(39.9042, 116.4074, 50.0, 240.0, 15.0, 120.0)
    assert len(rows) == 2401
    assert rows[0][0] == 0.0
    assert rows[-1][0] == 240.0
    assert all(b[0] > a[0] for a, b in zip(rows, rows[1:]))


def test_static_prefix_then_motion_exceeds_one_km() -> None:
    rows = dyn.build(39.9042, 116.4074, 50.0, 240.0, 15.0, 120.0)
    static = [r for r in rows if r[0] <= 120.0]
    assert max(r[1] for r in static) == min(r[1] for r in static)
    assert max(r[2] for r in static) == min(r[2] for r in static)
    moved = _distance_m((rows[0][1], rows[0][2]), (rows[-1][1], rows[-1][2]))
    assert moved >= 1000.0


def test_turn_changes_heading() -> None:
    rows = dyn.build(39.9042, 116.4074, 50.0, 240.0, 15.0, 120.0)
    east_end = next(r for r in rows if r[0] >= 200.0)
    north_end = rows[-1]
    assert east_end[2] > rows[0][2]  # eastward displacement
    assert north_end[1] > rows[0][1]  # northward displacement after turn


def test_acceleration_and_turn_are_physically_smooth() -> None:
    rows = dyn.build(39.9042, 116.4074, 50.0, 240.0, 15.0, 120.0)
    m_per_deg_lat = dyn.EARTH_R * math.pi / 180.0
    m_per_deg_lon = m_per_deg_lat * math.cos(math.radians(39.9042))
    vels = []
    for a, b in zip(rows, rows[1:]):
        dt = b[0] - a[0]
        vn = ((b[1] - a[1]) * m_per_deg_lat) / dt
        ve = ((b[2] - a[2]) * m_per_deg_lon) / dt
        vels.append((ve, vn))
    accels = [
        math.hypot(vb[0] - va[0], vb[1] - va[1]) / 0.1
        for va, vb in zip(vels, vels[1:])
    ]
    assert max(accels) <= 3.0
    assert math.hypot(*vels[-1]) == 0.0


def test_climb_is_smooth_and_reaches_target_altitude() -> None:
    base = dyn.build(39.9042, 116.4074, 50.0, 240.0, 15.0, 120.0)
    rows = dyn.build(39.9042, 116.4074, 50.0, 240.0, 15.0, 120.0, climb_m=200.0)
    assert rows[0][3] == 50.0
    assert rows[-1][3] == pytest.approx(250.0, abs=1e-6)
    alts = [row[3] for row in rows]
    assert all(b >= a - 1e-9 for a, b in zip(alts, alts[1:]))
    # Horizontal track must be unchanged by the vertical profile.
    assert all(abs(a[1] - b[1]) < 1e-12 and abs(a[2] - b[2]) < 1e-12 for a, b in zip(rows, base))
    vz = [(b[3] - a[3]) / 0.1 for a, b in zip(rows, rows[1:])]
    az = [abs(b - a) / 0.1 for a, b in zip(vz, vz[1:])]
    assert max(az) < 0.5
    assert abs(vz[0]) < 1e-9 and abs(vz[-1]) < 1e-4


def test_high_speed_profiles_keep_acceleration_bounded() -> None:
    for speed in (30.0, 50.0):
        rows = dyn.build(39.9042, 116.4074, 50.0, 240.0, speed, 120.0)
        m_per_deg_lat = dyn.EARTH_R * math.pi / 180.0
        m_per_deg_lon = m_per_deg_lat * math.cos(math.radians(39.9042))
        vels = []
        for a, b in zip(rows, rows[1:]):
            vn = ((b[1] - a[1]) * m_per_deg_lat) / 0.1
            ve = ((b[2] - a[2]) * m_per_deg_lon) / 0.1
            vels.append((ve, vn))
        accels = [
            math.hypot(vb[0] - va[0], vb[1] - va[1]) / 0.1
            for va, vb in zip(vels, vels[1:])
        ]
        assert max(accels) <= speed * 0.2

