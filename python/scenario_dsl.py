#!/usr/bin/env python3
"""JSON Scenario Timeline DSL validator and compiler (stdlib only).

A scenario is an ordered list of contiguous timeline stages.  Each stage has a
``type`` and a positive duration expressed either as ``duration_s`` or as
explicit ``start_s``/``end_s`` boundaries.  Supported stage types:

``hold``
    Stationary dwell.  Leading holds in route mode contribute to
    ``route_hold_s``; holds after a ``move`` become a segment ``stop_s``.
``move``
    Route leg with a GeoJSON LineString geometry and optional speed/accel.
``outage``
    Signal outage window (``outage_windows``).
``mask_sector``
    Azimuth/elevation mask ``AZ1:AZ2:MIN_ELEV_DEG`` (``mask_sectors``).
``jammer``
    Jammer spec ``cw|band:OFFSET_HZ:JSR_DB:START_S:END_S`` (``jammers``).
``gain_step``
    Timed TX gain change (``gain_schedule`` entry at the stage start).

Compilation emits a payload compatible with ``POST /api/v1/quick/start`` plus
a ``gain_schedule`` list suitable for timed ``POST /api/v1/quick/gain`` calls.
"""

from __future__ import annotations

import argparse
import json
import math
import sys
from pathlib import Path
from typing import Any

SCHEMA_VERSION = 1
MAX_DURATION_S = 600.0
MAX_ROUTE_HOLD_S = 300.0
MAX_SEGMENT_STOP_S = 3600.0
MIN_GAIN = 0.0
MAX_GAIN = 89.75
BOUNDARY_TOL = 1e-6

STAGE_TYPES = ("hold", "move", "outage", "mask_sector", "jammer", "gain_step")

_COMMON_STAGE_KEYS = {
    "type",
    "duration_s",
    "start_s",
    "end_s",
    "name",
    "description",
    "note",
    "notes",
    "label",
}
_STAGE_KEYS: dict[str, set[str]] = {
    "hold": set(),
    "move": {"geometry", "speed_mps", "preset", "accel_mps2", "decel_mps2"},
    "outage": set(),
    "mask_sector": {"spec", "az1", "az2", "min_elev_deg", "min_elev"},
    "jammer": {"kind", "offset_hz", "offset", "jsr_db", "jsr"},
    "gain_step": {"gain"},
}
_TOP_LEVEL_KEYS = {
    "schema",
    "name",
    "description",
    "notes",
    "signal",
    "start",
    "start_time",
    "origin",
    "lat",
    "lon",
    "alt",
    "duration_s",
    "gain",
    "preset",
    "mode",
    "geometry",
    "route_hold_s",
    "stages",
    # Optional quick/start passthrough fields.
    "cn0",
    "fs",
    "max_sat",
    "gal_max_sat",
    "bds_max_sat",
    "tx",
    "tx_channel",
    "loop",
    "iono_model",
    "tropo_model",
    "elev_cn0_model",
    "multipath",
    "force",
}


def _number(
    value: Any,
    field: str,
    *,
    minimum: float | None = None,
    maximum: float | None = None,
    exclusive_minimum: bool = False,
) -> float:
    if isinstance(value, bool):
        raise ValueError(f"{field} must be a number")
    if isinstance(value, (int, float)):
        number = float(value)
    elif isinstance(value, str):
        try:
            number = float(value.strip())
        except ValueError as exc:
            raise ValueError(f"{field} must be a number") from exc
    else:
        raise ValueError(f"{field} must be a number")
    if not math.isfinite(number):
        raise ValueError(f"{field} must be finite")
    if minimum is not None:
        if exclusive_minimum:
            if number <= minimum:
                raise ValueError(f"{field} must be > {_num_str(minimum)}")
        elif number < minimum:
            raise ValueError(f"{field} must be >= {_num_str(minimum)}")
    if maximum is not None and number > maximum:
        raise ValueError(f"{field} must be <= {_num_str(maximum)}")
    return number


def _num_str(value: float) -> str:
    if value == 0:
        return "0"
    return f"{value:.6f}".rstrip("0").rstrip(".")


def _round_t(value: float) -> float:
    rounded = round(value, 6)
    return 0.0 if rounded == 0 else rounded


def _validate_geometry(value: Any, field: str) -> dict[str, Any]:
    if not isinstance(value, dict):
        raise ValueError(f"{field} must be a GeoJSON LineString object")
    if value.get("type") != "LineString":
        raise ValueError(f"{field}.type must be 'LineString'")
    coordinates = value.get("coordinates")
    if not isinstance(coordinates, list) or len(coordinates) < 2:
        raise ValueError(f"{field} requires at least 2 coordinates")
    cleaned: list[list[float]] = []
    for idx, coord in enumerate(coordinates):
        if not isinstance(coord, (list, tuple)) or len(coord) < 2:
            raise ValueError(f"{field} coordinate {idx} must be [lon, lat]")
        lon = _number(coord[0], f"{field}[{idx}].lon", minimum=-180, maximum=180)
        lat = _number(coord[1], f"{field}[{idx}].lat", minimum=-90, maximum=90)
        if len(coord) > 2:
            alt = _number(coord[2], f"{field}[{idx}].alt")
            cleaned.append([lon, lat, alt])
        else:
            cleaned.append([lon, lat])
    return {"type": "LineString", "coordinates": cleaned}


def _merge_geometries(geometries: list[dict[str, Any]]) -> dict[str, Any]:
    if len(geometries) == 1:
        return {
            "type": "LineString",
            "coordinates": [list(coord) for coord in geometries[0]["coordinates"]],
        }
    merged = [list(coord) for coord in geometries[0]["coordinates"]]
    for geom in geometries[1:]:
        coords = geom["coordinates"]
        start_idx = 0
        if (
            len(coords) > 1
            and len(merged[-1]) >= 2
            and abs(float(coords[0][0]) - float(merged[-1][0])) <= 1e-9
            and abs(float(coords[0][1]) - float(merged[-1][1])) <= 1e-9
        ):
            start_idx = 1
        for coord in coords[start_idx:]:
            merged.append(list(coord))
    return {"type": "LineString", "coordinates": merged}


def _parse_mask_spec(spec: Any, field: str) -> str:
    if not isinstance(spec, str):
        raise ValueError(f"{field} must be a string AZ1:AZ2:MIN_ELEV_DEG")
    parts = spec.strip().split(":")
    if len(parts) != 3:
        raise ValueError(f"{field} must be AZ1:AZ2:MIN_ELEV_DEG")
    az1 = _number(parts[0], f"{field}.az1", minimum=0, maximum=360)
    az2 = _number(parts[1], f"{field}.az2", minimum=0, maximum=360)
    min_el = _number(parts[2], f"{field}.min_elev_deg", minimum=0, maximum=90)
    return f"{_num_str(az1)}:{_num_str(az2)}:{_num_str(min_el)}"


def _validate_multipath(value: Any, field: str = "multipath") -> str:
    if not isinstance(value, str):
        raise ValueError(f"{field} must be a string DELAY_CHIPS:ATTEN_DB:DOPP_HZ")
    parts = value.strip().split(":")
    if len(parts) != 3:
        raise ValueError(f"{field} must be DELAY_CHIPS:ATTEN_DB:DOPP_HZ")
    delay = _number(parts[0], f"{field}.delay_chips", minimum=0, exclusive_minimum=True)
    atten = _number(parts[1], f"{field}.atten_db", minimum=0)
    doppler = _number(parts[2], f"{field}.doppler_hz")
    return f"{_num_str(delay)}:{_num_str(atten)}:{_num_str(doppler)}"


def _stage_bounds(stage: dict[str, Any], idx: int, cursor: float) -> tuple[float, float, float]:
    prefix = f"stage {idx}"
    has_duration = "duration_s" in stage
    has_start = "start_s" in stage
    has_end = "end_s" in stage

    if has_duration:
        duration = _number(
            stage["duration_s"],
            f"{prefix}.duration_s",
            minimum=0,
            exclusive_minimum=True,
        )
        start = _round_t(cursor)
        end = _round_t(cursor + duration)
        if has_start:
            given_start = _number(stage["start_s"], f"{prefix}.start_s", minimum=0)
            if abs(given_start - cursor) > BOUNDARY_TOL:
                raise ValueError(
                    f"{prefix}: start_s {_num_str(given_start)} does not match "
                    f"timeline cursor {_num_str(start)}"
                )
        if has_end:
            given_end = _number(stage["end_s"], f"{prefix}.end_s", minimum=0)
            if abs(given_end - end) > BOUNDARY_TOL:
                raise ValueError(
                    f"{prefix}: end_s {_num_str(given_end)} does not match "
                    f"start_s + duration_s = {_num_str(end)}"
                )
        return start, end, _round_t(end - start)

    if has_start and has_end:
        start = _number(stage["start_s"], f"{prefix}.start_s", minimum=0)
        end = _number(stage["end_s"], f"{prefix}.end_s", minimum=0)
        if abs(start - cursor) > BOUNDARY_TOL:
            raise ValueError(
                f"{prefix}: start_s {_num_str(start)} does not match "
                f"timeline cursor {_num_str(cursor)}"
            )
        if end <= start:
            raise ValueError(f"{prefix}: end_s must be greater than start_s")
        return _round_t(start), _round_t(end), _round_t(end - start)

    raise ValueError(f"{prefix}: requires duration_s (or both start_s and end_s)")


def _resolve_location(doc: dict[str, Any]) -> tuple[float, float, float]:
    if "lat" in doc or "lon" in doc:
        if "lat" not in doc or "lon" not in doc:
            raise ValueError("scenario must provide both lat and lon")
        lat_raw: Any = doc["lat"]
        lon_raw: Any = doc["lon"]
        alt_raw: Any = doc.get("alt", 10.0)
    else:
        origin = doc.get("start") if isinstance(doc.get("start"), dict) else doc.get("origin")
        if not isinstance(origin, dict):
            raise ValueError(
                "scenario requires a start position: lat/lon or a start/origin object"
            )
        unknown = set(origin) - {"lat", "lon", "alt"}
        if unknown:
            raise ValueError(
                "start/origin has unexpected field(s): " + ", ".join(sorted(unknown))
            )
        if "lat" not in origin or "lon" not in origin:
            raise ValueError("start/origin must provide both lat and lon")
        lat_raw = origin["lat"]
        lon_raw = origin["lon"]
        alt_raw = origin.get("alt", doc.get("alt", 10.0))
    lat = _number(lat_raw, "lat", minimum=-90, maximum=90)
    lon = _number(lon_raw, "lon", minimum=-180, maximum=180)
    alt = _number(alt_raw, "alt", minimum=-500, maximum=20000)
    return lat, lon, alt


def _validate_passthrough(doc: dict[str, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    if "cn0" in doc:
        out["cn0"] = _number(doc["cn0"], "cn0", minimum=20, maximum=60)
    if "fs" in doc:
        out["fs"] = _number(doc["fs"], "fs", minimum=2_000_000, maximum=61_440_000)
    for key, minimum in (("max_sat", 1), ("gal_max_sat", 0), ("bds_max_sat", 0)):
        if key in doc:
            value = _number(doc[key], key, minimum=minimum, maximum=32)
            if value != int(value):
                raise ValueError(f"{key} must be an integer")
            out[key] = int(value)
    for key in ("tx", "loop", "force"):
        if key in doc:
            if not isinstance(doc[key], bool):
                raise ValueError(f"{key} must be a boolean")
            out[key] = doc[key]
    if "tx_channel" in doc:
        value = _number(doc["tx_channel"], "tx_channel", minimum=0, maximum=1)
        if value != int(value):
            raise ValueError("tx_channel must be 0 or 1")
        out["tx_channel"] = int(value)
    if "iono_model" in doc:
        if doc["iono_model"] not in ("off", "klobuchar"):
            raise ValueError("iono_model must be 'off' or 'klobuchar'")
        out["iono_model"] = doc["iono_model"]
    if "tropo_model" in doc:
        if doc["tropo_model"] not in ("off", "saastamoinen"):
            raise ValueError("tropo_model must be 'off' or 'saastamoinen'")
        out["tropo_model"] = doc["tropo_model"]
    if "elev_cn0_model" in doc:
        if doc["elev_cn0_model"] not in ("off", "hemisphere"):
            raise ValueError("elev_cn0_model must be 'off' or 'hemisphere'")
        out["elev_cn0_model"] = doc["elev_cn0_model"]
    if "multipath" in doc:
        out["multipath"] = _validate_multipath(doc["multipath"])
    return out


def _build(doc: Any) -> tuple[dict[str, Any], dict[str, Any]]:
    if not isinstance(doc, dict):
        raise ValueError("scenario must be a JSON object")
    unknown_top = set(doc) - _TOP_LEVEL_KEYS
    if unknown_top:
        raise ValueError(
            "scenario has unexpected top-level field(s): "
            + ", ".join(sorted(unknown_top))
        )
    if "schema" in doc:
        schema = doc["schema"]
        if isinstance(schema, bool) or schema != SCHEMA_VERSION:
            raise ValueError(f"unsupported schema {schema!r}; expected {SCHEMA_VERSION}")

    name = doc.get("name", "scenario")
    if not isinstance(name, str) or not name.strip():
        raise ValueError("name must be a non-empty string")
    name = name.strip()

    signal = doc.get("signal", "GPS L1 C/A")
    if not isinstance(signal, str) or not signal.strip():
        raise ValueError("signal must be a non-empty string")
    signal = signal.strip()

    preset = doc.get("preset", "car_city")
    if not isinstance(preset, str) or not preset.strip():
        raise ValueError("preset must be a non-empty string")
    preset = preset.strip()

    lat, lon, alt = _resolve_location(doc)
    scenario_geometry: dict[str, Any] | None = None
    if doc.get("geometry") is not None:
        scenario_geometry = _validate_geometry(doc["geometry"], "geometry")
    elif "geometry" in doc:
        raise ValueError("geometry must not be null")

    base_hold = 0.0
    if "route_hold_s" in doc:
        base_hold = _number(
            doc["route_hold_s"],
            "route_hold_s",
            minimum=0,
            maximum=MAX_ROUTE_HOLD_S,
        )

    stages = doc.get("stages")
    if not isinstance(stages, list) or not stages:
        raise ValueError("stages must be a non-empty list")

    # First pass for geometry/move presence so hold semantics know the mode.
    has_move = any(isinstance(s, dict) and s.get("type") == "move" for s in stages)
    mode_is_route = has_move or scenario_geometry is not None

    cursor = 0.0
    timeline: list[dict[str, Any]] = []
    outage_windows: list[dict[str, float]] = []
    mask_sectors: list[str] = []
    jammers: list[str] = []
    gain_schedule: list[dict[str, float]] = []
    move_segments: list[dict[str, Any]] = []
    move_geometries: list[dict[str, Any]] = []
    moves_seen = False
    route_hold_s = base_hold
    stage_preset: str | None = None

    for idx, stage in enumerate(stages):
        if not isinstance(stage, dict):
            raise ValueError(f"stage {idx} must be an object")
        prefix = f"stage {idx}"
        stage_type = stage.get("type")
        if not isinstance(stage_type, str) or stage_type not in STAGE_TYPES:
            raise ValueError(
                f"{prefix}: type must be one of: " + ", ".join(STAGE_TYPES)
            )
        allowed = _COMMON_STAGE_KEYS | _STAGE_KEYS[stage_type]
        unexpected = set(stage) - allowed
        if unexpected:
            raise ValueError(
                f"{prefix} ({stage_type}) has unexpected field(s): "
                + ", ".join(sorted(unexpected))
            )
        start, end, duration = _stage_bounds(stage, idx, cursor)
        if end > MAX_DURATION_S + BOUNDARY_TOL:
            raise ValueError(
                f"{prefix}: timeline end {_num_str(end)} s exceeds maximum "
                f"duration {_num_str(MAX_DURATION_S)} s"
            )

        entry: dict[str, Any] = {
            "index": idx,
            "type": stage_type,
            "start_s": start,
            "end_s": end,
            "duration_s": duration,
        }

        if stage_type == "hold":
            if mode_is_route:
                if not moves_seen:
                    route_hold_s += duration
                    if route_hold_s > MAX_ROUTE_HOLD_S + BOUNDARY_TOL:
                        raise ValueError(
                            f"{prefix}: leading holds + route_hold_s "
                            f"({_num_str(route_hold_s)} s) exceed "
                            f"{_num_str(MAX_ROUTE_HOLD_S)} s"
                        )
                else:
                    if not move_segments:
                        raise ValueError(f"{prefix}: hold after move has no segment")
                    segment = move_segments[-1]
                    stop = float(segment.get("stop_s", 0.0)) + duration
                    if stop > MAX_SEGMENT_STOP_S + BOUNDARY_TOL:
                        raise ValueError(
                            f"{prefix}: segment stop_s ({_num_str(stop)} s) exceeds "
                            f"{_num_str(MAX_SEGMENT_STOP_S)} s"
                        )
                    segment["stop_s"] = _round_t(stop)
        elif stage_type == "move":
            moves_seen = True
            geom_raw = stage.get("geometry")
            if geom_raw is None:
                if scenario_geometry is None:
                    raise ValueError(
                        f"{prefix}: move stage requires geometry "
                        "(stage-level or scenario-level)"
                    )
                geom = {
                    "type": "LineString",
                    "coordinates": [list(c) for c in scenario_geometry["coordinates"]],
                }
            else:
                geom = _validate_geometry(geom_raw, f"{prefix}.geometry")
            move_geometries.append(geom)
            segment: dict[str, Any] = {"geometry": geom}
            if "speed_mps" in stage:
                segment["speed_mps"] = _number(
                    stage["speed_mps"],
                    f"{prefix}.speed_mps",
                    minimum=0,
                    maximum=100,
                    exclusive_minimum=True,
                )
            for key in ("accel_mps2", "decel_mps2"):
                if key in stage:
                    segment[key] = _number(
                        stage[key],
                        f"{prefix}.{key}",
                        minimum=0,
                        maximum=10,
                        exclusive_minimum=True,
                    )
            if "preset" in stage:
                value = stage["preset"]
                if not isinstance(value, str) or not value.strip():
                    raise ValueError(f"{prefix}.preset must be a non-empty string")
                value = value.strip()
                if stage_preset is not None and stage_preset != value:
                    raise ValueError(
                        f"{prefix}: conflicting per-stage presets "
                        f"('{stage_preset}' vs '{value}')"
                    )
                stage_preset = value
            move_segments.append(segment)
            entry["geometry"] = geom
            if "speed_mps" in segment:
                entry["speed_mps"] = segment["speed_mps"]
        elif stage_type == "outage":
            outage_windows.append({"start_s": start, "end_s": end})
        elif stage_type == "mask_sector":
            if "spec" in stage:
                spec = _parse_mask_spec(stage["spec"], f"{prefix}.spec")
            else:
                if "az1" not in stage or "az2" not in stage:
                    raise ValueError(
                        f"{prefix}: mask_sector requires spec or az1/az2/min_elev_deg"
                    )
                if "min_elev_deg" in stage:
                    min_el_raw = stage["min_elev_deg"]
                elif "min_elev" in stage:
                    min_el_raw = stage["min_elev"]
                else:
                    raise ValueError(
                        f"{prefix}: mask_sector requires spec or az1/az2/min_elev_deg"
                    )
                az1 = _number(stage["az1"], f"{prefix}.az1", minimum=0, maximum=360)
                az2 = _number(stage["az2"], f"{prefix}.az2", minimum=0, maximum=360)
                min_el = _number(
                    min_el_raw,
                    f"{prefix}.min_elev_deg",
                    minimum=0,
                    maximum=90,
                )
                spec = f"{_num_str(az1)}:{_num_str(az2)}:{_num_str(min_el)}"
            mask_sectors.append(spec)
            entry["spec"] = spec
        elif stage_type == "jammer":
            kind_raw = stage.get("kind", "cw")
            if not isinstance(kind_raw, str):
                raise ValueError(f"{prefix}.kind must be 'cw' or 'band'")
            kind = kind_raw.strip().lower()
            if kind not in ("cw", "band"):
                raise ValueError(f"{prefix}.kind must be 'cw' or 'band'")
            offset_raw = stage.get("offset_hz", stage.get("offset", 0.0))
            jsr_raw = stage.get("jsr_db", stage.get("jsr", 30.0))
            offset = _number(offset_raw, f"{prefix}.offset_hz")
            jsr = _number(jsr_raw, f"{prefix}.jsr_db")
            spec = (
                f"{kind}:{_num_str(offset)}:{_num_str(jsr)}:"
                f"{_num_str(start)}:{_num_str(end)}"
            )
            jammers.append(spec)
            entry["spec"] = spec
        elif stage_type == "gain_step":
            if "gain" not in stage:
                raise ValueError(f"{prefix}: gain_step requires gain")
            gain = _number(
                stage["gain"],
                f"{prefix}.gain",
                minimum=MIN_GAIN,
                maximum=MAX_GAIN,
            )
            gain_schedule.append({"at_s": start, "gain": gain})
            entry["gain"] = gain

        timeline.append(entry)
        cursor = end

    total_duration = _round_t(cursor)
    if total_duration <= 0:
        raise ValueError("scenario duration must be > 0")
    if total_duration > MAX_DURATION_S + BOUNDARY_TOL:
        raise ValueError(
            f"scenario duration {_num_str(total_duration)} s exceeds maximum "
            f"{_num_str(MAX_DURATION_S)} s"
        )
    if "duration_s" in doc:
        declared = _number(
            doc["duration_s"],
            "duration_s",
            minimum=0,
            maximum=MAX_DURATION_S,
            exclusive_minimum=True,
        )
        if abs(declared - total_duration) > BOUNDARY_TOL:
            raise ValueError(
                f"duration_s {_num_str(declared)} does not match stage total "
                f"{_num_str(total_duration)}"
            )

    mode = "route" if mode_is_route else "static"
    if "mode" in doc:
        if doc["mode"] not in ("static", "route"):
            raise ValueError("mode must be 'static' or 'route'")
        if doc["mode"] != mode:
            raise ValueError(
                f"mode '{doc['mode']}' conflicts with compiled mode '{mode}'"
            )

    if "gain" in doc:
        initial_gain = _number(
            doc["gain"], "gain", minimum=MIN_GAIN, maximum=MAX_GAIN
        )
    else:
        initial_gain = None

    if stage_preset is not None and "preset" not in doc:
        preset = stage_preset

    merged_geometry: dict[str, Any] | None = None
    if move_geometries:
        merged_geometry = _merge_geometries(move_geometries)
    elif scenario_geometry is not None:
        merged_geometry = scenario_geometry

    payload: dict[str, Any] = {
        "mode": mode,
        "signal": signal,
        "lat": lat,
        "lon": lon,
        "alt": alt,
        "duration_s": total_duration,
        "preset": preset,
        "route_hold_s": _round_t(route_hold_s if mode == "route" else base_hold),
        "geometry": merged_geometry,
        "outage_windows": outage_windows,
        "mask_sectors": mask_sectors,
        "jammers": jammers,
    }
    if initial_gain is not None:
        payload["gain"] = initial_gain
    if "name" in doc:
        payload["name"] = name
    if "start_time" in doc:
        payload["start"] = doc["start_time"]
    elif isinstance(doc.get("start"), str):
        payload["start"] = doc["start"]

    if move_segments and (
        len(move_segments) > 1 or set(move_segments[0]) != {"geometry"}
    ):
        payload["segments"] = move_segments

    payload.update(_validate_passthrough(doc))

    normalized = {
        "schema": SCHEMA_VERSION,
        "name": name,
        "signal": signal,
        "lat": lat,
        "lon": lon,
        "alt": alt,
        "duration_s": total_duration,
        "mode": mode,
        "preset": preset,
        "route_hold_s": payload["route_hold_s"],
        "gain": initial_gain,
        "stages": timeline,
        "gain_schedule": gain_schedule,
    }
    compiled = {
        "schema": SCHEMA_VERSION,
        "name": name,
        "duration_s": total_duration,
        "stage_count": len(timeline),
        "quick_start_payload": payload,
        "gain_schedule": gain_schedule,
        "timeline": timeline,
    }
    return normalized, compiled


def validate_scenario(doc: Any) -> dict[str, Any]:
    """Validate *doc* and return its normalized timeline summary."""
    normalized, _compiled = _build(doc)
    return normalized


def compile_scenario(doc: Any) -> dict[str, Any]:
    """Validate *doc* and compile it into a quick/start payload + gain schedule."""
    _normalized, compiled = _build(doc)
    return compiled


def _read_scenario(path_arg: str) -> Any:
    if path_arg == "-":
        raw = sys.stdin.read()
    else:
        raw = Path(path_arg).read_text(encoding="utf-8")
    return json.loads(raw)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Validate or compile a GNSS Scenario Timeline DSL JSON file."
    )
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--validate", metavar="FILE", help="validate scenario JSON")
    group.add_argument(
        "--compile",
        metavar="FILE",
        help="compile scenario JSON into quick/start payload + gain schedule",
    )
    args = parser.parse_args(argv)
    target = args.validate or args.compile
    try:
        doc = _read_scenario(target)
    except (OSError, json.JSONDecodeError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    if args.validate:
        try:
            summary = validate_scenario(doc)
        except ValueError as exc:
            print(f"error: {exc}", file=sys.stderr)
            return 1
        out = {
            "valid": True,
            "name": summary["name"],
            "mode": summary["mode"],
            "stages": len(summary["stages"]),
            "duration_s": summary["duration_s"],
        }
        print(json.dumps(out, indent=2, ensure_ascii=False))
        return 0
    try:
        compiled = compile_scenario(doc)
    except ValueError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    print(json.dumps(compiled, indent=2, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
