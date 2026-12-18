"""Tests for the Scenario Timeline DSL validator/compiler and CLI."""

from __future__ import annotations

import io
import json
import sys

import pytest
import scenario_dsl


def _geometry() -> dict:
    return {
        "type": "LineString",
        "coordinates": [[121.4737, 31.2304], [121.4837, 31.2404]],
    }


def _route_scenario() -> dict:
    return {
        "schema": 1,
        "name": "tunnel_gain_demo",
        "signal": "GPS L1 C/A",
        "start": {"lat": 31.2304, "lon": 121.4737, "alt": 10.0},
        "preset": "car_city",
        "stages": [
            {"type": "hold", "duration_s": 10},
            {"type": "move", "duration_s": 60, "geometry": _geometry(), "speed_mps": 12.0},
            {"type": "outage", "duration_s": 20},
            {
                "type": "mask_sector",
                "duration_s": 30,
                "az1": 30,
                "az2": 120,
                "min_elev_deg": 15,
            },
            {
                "type": "jammer",
                "duration_s": 15,
                "kind": "cw",
                "offset_hz": 1000,
                "jsr_db": 30,
            },
            {"type": "gain_step", "duration_s": 5, "gain": 60.0},
        ],
    }


def test_compile_route_scenario() -> None:
    compiled = scenario_dsl.compile_scenario(_route_scenario())
    assert compiled["schema"] == 1
    assert compiled["name"] == "tunnel_gain_demo"
    assert compiled["duration_s"] == 140.0
    assert compiled["stage_count"] == 6

    payload = compiled["quick_start_payload"]
    assert payload["mode"] == "route"
    assert payload["signal"] == "GPS L1 C/A"
    assert (payload["lat"], payload["lon"], payload["alt"]) == (31.2304, 121.4737, 10.0)
    assert payload["duration_s"] == 140.0
    assert payload["preset"] == "car_city"
    assert payload["route_hold_s"] == 10.0
    assert payload["geometry"] == _geometry()
    assert payload["outage_windows"] == [{"start_s": 70.0, "end_s": 90.0}]
    assert payload["mask_sectors"] == ["30:120:15"]
    assert payload["jammers"] == ["cw:1000:30:120:135"]
    assert payload["segments"][0]["geometry"] == _geometry()
    assert payload["segments"][0]["speed_mps"] == 12.0
    assert "gain" not in payload
    for key in (
        "outage_windows",
        "mask_sectors",
        "jammers",
        "route_hold_s",
        "geometry",
    ):
        assert key in payload

    assert compiled["gain_schedule"] == [{"at_s": 135.0, "gain": 60.0}]
    timeline = compiled["timeline"]
    assert [stage["type"] for stage in timeline] == [
        "hold",
        "move",
        "outage",
        "mask_sector",
        "jammer",
        "gain_step",
    ]
    assert timeline[0]["start_s"] == 0.0
    assert timeline[-1]["end_s"] == 140.0
    for previous, current in zip(timeline, timeline[1:], strict=False):
        assert previous["end_s"] == current["start_s"]
        assert current["end_s"] > current["start_s"]


def test_compile_static_scenario_with_top_level_location_and_gain() -> None:
    scenario = {
        "name": "static_demo",
        "signal": "BeiDou B1I",
        "lat": 39.9042,
        "lon": 116.4074,
        "alt": 50.0,
        "gain": 45.0,
        "stages": [
            {"type": "hold", "duration_s": 30},
            {"type": "outage", "duration_s": 20},
            {"type": "gain_step", "duration_s": 10, "gain": 55},
        ],
    }
    compiled = scenario_dsl.compile_scenario(scenario)
    payload = compiled["quick_start_payload"]
    assert payload["mode"] == "static"
    assert payload["geometry"] is None
    assert payload["route_hold_s"] == 0.0
    assert payload["gain"] == 45.0
    assert payload["outage_windows"] == [{"start_s": 30.0, "end_s": 50.0}]
    assert payload["mask_sectors"] == []
    assert payload["jammers"] == []
    assert "segments" not in payload
    assert compiled["gain_schedule"] == [{"at_s": 50.0, "gain": 55.0}]
    assert compiled["duration_s"] == 60.0


def test_explicit_start_and_end_boundaries_are_validated() -> None:
    scenario = {
        "name": "explicit",
        "lat": 31.23,
        "lon": 121.47,
        "stages": [
            {"type": "hold", "start_s": 0, "end_s": 5},
            {"type": "outage", "start_s": 5, "end_s": 15},
        ],
    }
    compiled = scenario_dsl.compile_scenario(scenario)
    assert compiled["duration_s"] == 15.0
    assert compiled["quick_start_payload"]["outage_windows"] == [
        {"start_s": 5.0, "end_s": 15.0}
    ]

    gap = {
        "name": "gap",
        "lat": 31.23,
        "lon": 121.47,
        "stages": [
            {"type": "hold", "start_s": 0, "end_s": 5},
            {"type": "outage", "start_s": 6, "end_s": 15},
        ],
    }
    with pytest.raises(ValueError, match="does not match timeline cursor"):
        scenario_dsl.compile_scenario(gap)

    mismatched = {
        "name": "mismatch",
        "lat": 31.23,
        "lon": 121.47,
        "stages": [
            {"type": "hold", "duration_s": 10, "end_s": 12},
        ],
    }
    with pytest.raises(ValueError, match="does not match start_s \\+ duration_s"):
        scenario_dsl.compile_scenario(mismatched)


def test_duration_declaration_must_match_stage_total() -> None:
    scenario = _route_scenario()
    scenario["duration_s"] = 100
    with pytest.raises(ValueError, match="does not match stage total"):
        scenario_dsl.compile_scenario(scenario)

    scenario["duration_s"] = 140
    compiled = scenario_dsl.compile_scenario(scenario)
    assert compiled["duration_s"] == 140.0


@pytest.mark.parametrize(
    ("mutate", "match"),
    [
        (lambda s: s.update(stages=[]), "stages must be a non-empty list"),
        (
            lambda s: s["stages"].append({"type": "teleport", "duration_s": 5}),
            "type must be one of",
        ),
        (
            lambda s: s["stages"].__setitem__(0, {"type": "hold", "duration_s": 0}),
            "must be > 0",
        ),
        (
            lambda s: s["stages"].__setitem__(0, {"type": "hold"}),
            "requires duration_s",
        ),
        (
            lambda s: s["stages"].__setitem__(0, {"type": "hold", "duration_s": 601}),
            "exceeds maximum duration",
        ),
        (
            lambda s: s["stages"].append({"type": "hold", "duration_s": 5, "bogus": 1}),
            "unexpected field",
        ),
        (
            lambda s: s["stages"].__setitem__(
                5, {"type": "gain_step", "duration_s": 5, "gain": 90}
            ),
            "gain must be <= 89.75",
        ),
        (
            lambda s: s.__setitem__("gain", -1),
            "gain must be >= 0",
        ),
        (
            lambda s: s["stages"].__setitem__(
                4,
                {
                    "type": "jammer",
                    "duration_s": 15,
                    "kind": "pulse",
                    "offset_hz": 0,
                    "jsr_db": 20,
                },
            ),
            "kind must be 'cw' or 'band'",
        ),
        (
            lambda s: s["stages"].__setitem__(
                3,
                {
                    "type": "mask_sector",
                    "duration_s": 30,
                    "az1": 400,
                    "az2": 120,
                    "min_elev_deg": 15,
                },
            ),
            "az1 must be <= 360",
        ),
        (
            lambda s: s["stages"].__setitem__(
                3,
                {
                    "type": "mask_sector",
                    "duration_s": 30,
                    "spec": "10:20",
                },
            ),
            "AZ1:AZ2:MIN_ELEV_DEG",
        ),
        (
            lambda s: s["stages"].__setitem__(
                3,
                {"type": "mask_sector", "duration_s": 30, "az1": 0},
            ),
            "mask_sector requires",
        ),
        (
            lambda s: s["stages"].__setitem__(
                2,
                {
                    "type": "move",
                    "duration_s": 30,
                    "geometry": {"type": "Point", "coordinates": [121.0, 31.0]},
                },
            ),
            "must be 'LineString'",
        ),
        (
            lambda s: s["stages"].__setitem__(
                2,
                {
                    "type": "move",
                    "duration_s": 30,
                    "geometry": {
                        "type": "LineString",
                        "coordinates": [[121.0, 31.0]],
                    },
                },
            ),
            "at least 2 coordinates",
        ),
        (
            lambda s: s["stages"].__setitem__(
                2,
                {
                    "type": "move",
                    "duration_s": 30,
                    "geometry": {
                        "type": "LineString",
                        "coordinates": [[121.0, 95.0], [121.1, 31.1]],
                    },
                },
            ),
            "lat must be <= 90",
        ),
        (
            lambda s: s["stages"].__setitem__(
                2,
                {"type": "move", "duration_s": 60},
            ),
            "requires geometry",
        ),
        (
            lambda s: s.update(mode="static"),
            "conflicts with compiled mode",
        ),
        (
            lambda s: s.update(signal=""),
            "signal must be a non-empty string",
        ),
        (
            lambda s: s.update(unknown_key=1),
            "unexpected top-level field",
        ),
        (
            lambda s: s.update(cn0=10),
            "cn0 must be >= 20",
        ),
        (
            lambda s: s.update(iono_model="bogus"),
            "iono_model must be",
        ),
        (
            lambda s: s.update(start={"lat": 31.0}),
            "must provide both lat and lon",
        ),
    ],
)
def test_invalid_scenarios_raise_value_error(mutate, match: str) -> None:
    scenario = _route_scenario()
    # Replace the move geometry drop test: first remove scenario geometry if any.
    mutate(scenario)
    with pytest.raises(ValueError, match=match):
        scenario_dsl.compile_scenario(scenario)


def test_leading_hold_cap_and_route_hold_validation() -> None:
    scenario = {
        "name": "long_hold",
        "lat": 31.23,
        "lon": 121.47,
        "stages": [
            {"type": "hold", "duration_s": 250},
            {"type": "hold", "duration_s": 60},
            {"type": "move", "duration_s": 30, "geometry": _geometry()},
        ],
    }
    with pytest.raises(ValueError, match="exceed 300"):
        scenario_dsl.compile_scenario(scenario)

    scenario["route_hold_s"] = 50
    scenario["stages"] = [
        {"type": "hold", "duration_s": 260},
        {"type": "move", "duration_s": 30, "geometry": _geometry()},
    ]
    with pytest.raises(ValueError, match="exceed 300"):
        scenario_dsl.compile_scenario(scenario)

    with pytest.raises(ValueError, match="route_hold_s must be <= 300"):
        scenario_dsl.compile_scenario({**scenario, "route_hold_s": 301})


def test_non_leading_hold_becomes_segment_stop() -> None:
    scenario = {
        "name": "stop_after_move",
        "lat": 31.23,
        "lon": 121.47,
        "stages": [
            {"type": "move", "duration_s": 60, "geometry": _geometry()},
            {"type": "hold", "duration_s": 15},
            {"type": "outage", "duration_s": 10},
        ],
    }
    compiled = scenario_dsl.compile_scenario(scenario)
    payload = compiled["quick_start_payload"]
    assert payload["route_hold_s"] == 0.0
    assert payload["segments"][0]["stop_s"] == 15.0
    assert payload["outage_windows"] == [{"start_s": 75.0, "end_s": 85.0}]


def test_multiple_moves_merge_geometry_and_emit_segments() -> None:
    scenario = {
        "name": "two_legs",
        "lat": 31.23,
        "lon": 121.47,
        "stages": [
            {
                "type": "move",
                "duration_s": 30,
                "geometry": {
                    "type": "LineString",
                    "coordinates": [[121.0, 31.0], [121.1, 31.1]],
                },
            },
            {
                "type": "move",
                "duration_s": 30,
                "geometry": {
                    "type": "LineString",
                    "coordinates": [[121.1, 31.1], [121.2, 31.2]],
                },
            },
        ],
    }
    compiled = scenario_dsl.compile_scenario(scenario)
    payload = compiled["quick_start_payload"]
    assert payload["geometry"]["coordinates"] == [
        [121.0, 31.0],
        [121.1, 31.1],
        [121.2, 31.2],
    ]
    assert len(payload["segments"]) == 2


def test_mask_spec_jammer_band_passthrough_and_start_time() -> None:
    scenario = {
        "name": "passthrough",
        "signal": "Galileo E1",
        "start": "2026-12-18T00:00:00Z",
        "origin": {"lat": 48.8566, "lon": 2.3522, "alt": 35.0},
        "cn0": 42,
        "fs": 2_500_000,
        "max_sat": 12,
        "gal_max_sat": 8,
        "bds_max_sat": 0,
        "tx": False,
        "tx_channel": 1,
        "loop": True,
        "iono_model": "klobuchar",
        "tropo_model": "saastamoinen",
        "elev_cn0_model": "hemisphere",
        "multipath": "0.5:6:10",
        "stages": [
            {"type": "mask_sector", "duration_s": 10, "spec": "0:90:10"},
            {
                "type": "jammer",
                "duration_s": 20,
                "kind": "band",
                "offset_hz": 0,
                "jsr_db": 25,
            },
        ],
    }
    compiled = scenario_dsl.compile_scenario(scenario)
    payload = compiled["quick_start_payload"]
    assert payload["start"] == "2026-12-18T00:00:00Z"
    assert (payload["lat"], payload["lon"], payload["alt"]) == (48.8566, 2.3522, 35.0)
    assert payload["cn0"] == 42.0
    assert payload["fs"] == 2_500_000.0
    assert payload["max_sat"] == 12
    assert payload["gal_max_sat"] == 8
    assert payload["bds_max_sat"] == 0
    assert payload["tx"] is False
    assert payload["tx_channel"] == 1
    assert payload["loop"] is True
    assert payload["iono_model"] == "klobuchar"
    assert payload["tropo_model"] == "saastamoinen"
    assert payload["elev_cn0_model"] == "hemisphere"
    assert payload["multipath"] == "0.5:6:10"
    assert payload["mask_sectors"] == ["0:90:10"]
    assert payload["jammers"] == ["band:0:25:10:30"]


def test_validate_scenario_returns_normalized_summary() -> None:
    summary = scenario_dsl.validate_scenario(_route_scenario())
    assert summary["name"] == "tunnel_gain_demo"
    assert summary["mode"] == "route"
    assert summary["duration_s"] == 140.0
    assert len(summary["stages"]) == 6
    assert summary["gain_schedule"] == [{"at_s": 135.0, "gain": 60.0}]
    assert summary["gain"] is None


def test_cli_validate_compile_and_errors(tmp_path, capsys) -> None:
    valid = tmp_path / "scenario.json"
    valid.write_text(json.dumps(_route_scenario()), encoding="utf-8")

    assert scenario_dsl.main(["--validate", str(valid)]) == 0
    out = json.loads(capsys.readouterr().out)
    assert out == {
        "valid": True,
        "name": "tunnel_gain_demo",
        "mode": "route",
        "stages": 6,
        "duration_s": 140.0,
    }

    assert scenario_dsl.main(["--compile", str(valid)]) == 0
    compiled = json.loads(capsys.readouterr().out)
    assert compiled["quick_start_payload"]["outage_windows"] == [
        {"start_s": 70.0, "end_s": 90.0}
    ]
    assert compiled["gain_schedule"] == [{"at_s": 135.0, "gain": 60.0}]

    invalid = tmp_path / "invalid.json"
    bad = _route_scenario()
    bad["stages"][0]["duration_s"] = 0
    invalid.write_text(json.dumps(bad), encoding="utf-8")
    assert scenario_dsl.main(["--validate", str(invalid)]) == 1
    assert "error:" in capsys.readouterr().err

    broken = tmp_path / "broken.json"
    broken.write_text("{not json", encoding="utf-8")
    assert scenario_dsl.main(["--compile", str(broken)]) == 1
    assert "error:" in capsys.readouterr().err


def test_cli_reads_stdin(monkeypatch, capsys) -> None:
    monkeypatch.setattr(sys, "stdin", io.StringIO(json.dumps(_route_scenario())))
    assert scenario_dsl.main(["--compile", "-"]) == 0
    compiled = json.loads(capsys.readouterr().out)
    assert compiled["duration_s"] == 140.0
