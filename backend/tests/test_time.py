"""Tests for signal profiles and the time-scale preview."""

from __future__ import annotations

from app.api.time import scales
from app.services import defaults


def test_signal_profiles_have_per_system_defaults() -> None:
    profiles = defaults.SIGNAL_PROFILES
    assert set(profiles) >= {"GPS L1 C/A", "GPS L5", "Galileo E1", "BeiDou B1I"}
    assert profiles["BeiDou B1I"]["fs"] == 4_092_000.0
    assert profiles["BeiDou B1I"]["gain"] == 89.75
    assert profiles["BeiDou B1I"]["bds_max_sat"] == 10
    assert profiles["BeiDou B1I"]["route_hold_s"] == 180.0
    assert profiles["GPS L1 C/A"]["gain"] == 85.0
    assert profiles["GPS L5"]["fs"] == 20_460_000.0
    assert profiles["GPS L5"]["mcr_hz"] == 40_920_000
    assert profiles["Galileo E5a"]["fs"] == 20_460_000.0
    assert profiles["Galileo E5a"]["mcr_hz"] == 40_920_000
    assert profiles["Galileo E5a"]["modulation"] == "BPSK(10)"


def test_time_scales_keep_system_offsets() -> None:
    result = scales("2026-11-24T06:00:00Z")
    assert result["utc"] == "2026-11-24T06:00:00Z"
    assert result["leap_seconds"] == 18
    assert result["gps"]["week"] == 2446
    assert abs(result["gps"]["tow"] - 194_418.0) < 1e-6
    assert result["galileo"]["week"] == 2446 - 1024
    assert abs(result["bds"]["tow"] - 194_404.0) < 1e-6
    assert result["bds"]["week"] == 2446 - 1356
