"""UI preferences that are not tied to one simulation task."""

from __future__ import annotations

from pathlib import Path

from ..config import settings
from ..storage import atomic_write_json, read_json

DEFAULT_UI = {
    # China Standard Time.  All ISO timestamps stay UTC; this is display/input.
    "timezone_offset_min": 480,
    "time_format": "24h",
    # If a custom time is outside the uploaded nav file, synthesize shifted
    # ephemerides instead of refusing the task.
    "auto_retime": True,
    # Apply per-constellation RF profiles when the operator switches system.
    "auto_signal_profile": True,
}

EDITABLE = set(DEFAULT_UI)


def path() -> Path:
    return settings.data / "config" / "ui.json"


def load() -> dict:
    doc = read_json(path()) or {}
    out = dict(DEFAULT_UI)
    for key, value in doc.items():
        if key in EDITABLE and value is not None:
            out[key] = value
    return out


def save(patch: dict) -> dict:
    doc = load()
    for key, value in patch.items():
        if key not in EDITABLE or value is None:
            continue
        doc[key] = value
    atomic_write_json(path(), doc)
    return doc


def timezone_offset_min() -> int:
    try:
        return max(-720, min(840, int(load()["timezone_offset_min"])))
    except (TypeError, ValueError):
        return 480
