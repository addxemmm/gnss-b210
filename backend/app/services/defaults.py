"""Persistent one-click defaults.

The operator configures these once (ephemeris, sample rate, C/N0, gain...).
Every later simulation reuses them, so the console only needs a location and
a motion type.
"""

from __future__ import annotations

from datetime import UTC, datetime
from pathlib import Path

from ..paths import store
from ..storage import atomic_write_json, read_json
from . import ephemeris as eph_service

DEFAULT_DOC: dict = {
    # None -> newest uploaded ephemeris
    "ephemeris_id": None,
    "signal": "GPS L1 C/A",
    "duration_s": 90.0,
    "fs": 2_500_000.0,
    "freq": 1_575_420_000.0,
    "cn0": 45.0,
    "elev_mask": 5.0,
    "max_sat": 12,
    "gal_max_sat": 8,
    "bds_max_sat": 12,
    "route_hold_s": 120.0,
    "gain": 45.0,
    "atten_db": 0.0,
    # "now" -> current UTC; "ephemeris" -> middle of the nav file
    "start_mode": "now",
    "start": "2026-11-22T12:00:00Z",
    "loop": True,
    "tx_after_generate": True,
}

# Per-constellation RF/baseband defaults.  The console applies these when the
# operator switches system, so a B1I task does not inherit GPS gain/rate.
SIGNAL_PROFILES: dict[str, dict] = {
    "GPS L1 C/A": {
        "fs": 2_500_000.0,
        "cn0": 45.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 120.0,
        "max_sat": 12,
        "gal_max_sat": 8,
        "bds_max_sat": 10,
        "mcr_hz": 40_000_000,
        "modulation": "BPSK(1)",
        "note": "基准链路；手机实测 3D Fix",
    },
    "Galileo E1": {
        "fs": 5_000_000.0,
        "cn0": 45.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 120.0,
        "max_sat": 12,
        "gal_max_sat": 12,
        "bds_max_sat": 10,
        "mcr_hz": 40_000_000,
        "modulation": "BOC(1,1) / CBOC",
        "note": (
            "E1-B/E1-C；5.0 Msps / gal_max_sat=12（避开 UB482 2019 固件忽略 E16/E32）；"
            "UB482 静态 3.3 m PASS / 动态收敛后 P95 1.31 m；手机全 PASS"
        ),
    },
    "Galileo E5a": {
        "fs": 20_460_000.0,
        "cn0": 50.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 120.0,
        "max_sat": 12,
        "gal_max_sat": 8,
        "bds_max_sat": 10,
        "mcr_hz": 40_920_000,
        "modulation": "BPSK(10)",
        "note": "E5a-I/E5a-Q + F/NAV；MCR 40.92 MHz；GNSS-SDR 5X 验证",
    },
    "Galileo E5b": {
        "fs": 20_460_000.0,
        "cn0": 50.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 120.0,
        "max_sat": 12,
        "gal_max_sat": 8,
        "bds_max_sat": 10,
        "mcr_hz": 40_920_000,
        "modulation": "BPSK(10)",
        "note": "I/NAV 复用；MCR 40.92 MHz；GNSS-SDR 7X 验证",
    },
    "GPS L5": {
        "fs": 20_460_000.0,
        "cn0": 50.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 120.0,
        "max_sat": 12,
        "gal_max_sat": 8,
        "bds_max_sat": 10,
        "mcr_hz": 40_920_000,
        "modulation": "BPSK(10)",
        "note": "I5/Q5 + CNAV；MCR 40.92 MHz；GNSS-SDR L5 验证",
    },
    "GPS L2C": {
        "fs": 2_046_000.0,
        "cn0": 50.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 120.0,
        "max_sat": 12,
        "gal_max_sat": 8,
        "bds_max_sat": 10,
        "mcr_hz": 40_920_000,
        "modulation": "BPSK(1)",
        "note": "CM/CL 复用 + CNAV 12 s；MCR 40.92 MHz；GNSS-SDR 2S 验证",
    },
    "GPS L1C": {
        "fs": 2_500_000.0,
        "cn0": 50.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 120.0,
        "max_sat": 12,
        "gal_max_sat": 8,
        "bds_max_sat": 10,
        "mcr_hz": 40_000_000,
        "modulation": "BOC(1,1) / TMBOC(6,1,4/33)",
        "note": "L1C-D/L1C-P + CNAV-2；仅自检（GNSS-SDR 无 L1C 接收链）；≥12.3 Msps 才发 TMBOC",
    },
    "BeiDou B1I": {        "fs": 4_092_000.0,
        "cn0": 50.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 180.0,
        "max_sat": 12,
        "gal_max_sat": 8,
        "bds_max_sat": 10,
        "mcr_hz": 40_920_000,
        "modulation": "BPSK(2)",
        "note": "MCR 40.92 MHz；手机实测 10/10、3D Fix",
    },
    "BeiDou B2I": {
        "fs": 4_092_000.0,
        "cn0": 50.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 180.0,
        "max_sat": 12,
        "gal_max_sat": 8,
        "bds_max_sat": 10,
        "mcr_hz": 40_920_000,
        "modulation": "BPSK(2)",
        "note": "BDS-2 优先（PRN 6-18）；复用 B1I 2046 码 + D1/NH20；MCR 40.92 MHz",
    },
    "BeiDou B3I": {
        "fs": 20_460_000.0,
        "cn0": 50.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 180.0,
        "max_sat": 12,
        "gal_max_sat": 8,
        "bds_max_sat": 10,
        "mcr_hz": 40_920_000,
        "modulation": "BPSK(10)",
        "note": "复用 D1；MCR 40.92 MHz；GNSS-SDR 验证",
    },
    "BeiDou B1C": {
        "fs": 20_460_000.0,
        "cn0": 50.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 180.0,
        "max_sat": 12,
        "gal_max_sat": 8,
        "bds_max_sat": 10,
        "mcr_hz": 40_920_000,
        "modulation": "BOC(1,1) / QMBOC(6,1,4/33)",
        "note": "B1C-D/B1C-P + B-CNAV1；MCR 40.92 MHz；无 GNSS-SDR B1C，仅自检",
    },
    "BeiDou B2a": {
        "fs": 20_460_000.0,
        "cn0": 50.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 180.0,
        "max_sat": 12,
        "gal_max_sat": 8,
        "bds_max_sat": 10,
        "mcr_hz": 40_920_000,
        "modulation": "BPSK(10)",
        "note": "B2a-D/B2a-P + B-CNAV2；MCR 40.92 MHz；无 GNSS-SDR B2a，仅自检",
    },
    "BeiDou B2b": {
        "fs": 20_460_000.0,
        "cn0": 50.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 180.0,
        "max_sat": 12,
        "gal_max_sat": 8,
        "bds_max_sat": 10,
        "mcr_hz": 40_920_000,
        "modulation": "BPSK(10)",
        "note": "B2b_I + B-CNAV3（GF(64) LDPC(162,81)）；MCR 40.92 MHz；无 GNSS-SDR B2b，仅自检",
    },
    "GLONASS G1 C/A": {
        "fs": 10_000_000.0,
        "cn0": 50.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 120.0,
        "max_sat": 12,
        "gal_max_sat": 8,
        "bds_max_sat": 10,
        "mcr_hz": 40_000_000,
        "modulation": "BPSK(0.5)",
        "note": "FDMA k=-7..+6，1602 MHz 中心；GNAV 1-5；GNSS-SDR + 手机 3D Fix 验证",
    },
    "GLONASS G2 C/A": {
        "fs": 10_000_000.0,
        "cn0": 50.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 120.0,
        "max_sat": 12,
        "gal_max_sat": 8,
        "bds_max_sat": 10,
        "mcr_hz": 40_000_000,
        "modulation": "BPSK(0.5)",
        "note": "FDMA k=-7..+6，1246 MHz 中心；df=0.4375 MHz；复用 G1 C/A 码与 GNAV 1-5",
    },
    "QZSS L1 C/A": {
        "fs": 2_500_000.0,
        "cn0": 45.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 90.0,
        "loop": True,
        "route_hold_s": 120.0,
        "max_sat": 10,
        "gal_max_sat": 8,
        "bds_max_sat": 10,
        "mcr_hz": 40_000_000,
        "modulation": "BPSK(1)",
        "note": "RINEX J 记录；QZSS 专用 C/A 码（PRN 193-202）；与 GPS L1 同频",
    },
    "Multi L1 (GPS+GAL)": {
        "fs": 5_000_000.0,
        "cn0": 45.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 120.0,
        "loop": True,
        "route_hold_s": 120.0,
        "max_sat": 8,
        "gal_max_sat": 6,
        "bds_max_sat": 0,
        "mcr_hz": 40_000_000,
        "modulation": "BPSK(1) + CBOC",
        "note": "单 B210 1575.42 MHz 同频合路：GPS L1 C/A + Galileo E1（5 Msps / MCR 40 MHz）",
    },
    "Multi L1 (GPS+GAL+QZSS)": {
        "fs": 5_000_000.0,
        "cn0": 45.0,
        "gain": 45.0,
        "atten_db": 0.0,
        "duration_s": 120.0,
        "loop": True,
        "route_hold_s": 120.0,
        "max_sat": 8,
        "gal_max_sat": 6,
        "bds_max_sat": 0,
        "mcr_hz": 40_000_000,
        "modulation": "BPSK(1) + CBOC",
        "note": "单 B210 1575.42 MHz 同频合路：GPS L1 C/A + Galileo E1 + QZSS L1 C/A",
    },
    "Multi Wideband (BDS+GPS+GAL)": {
        "fs": 20_460_000.0,
        "cn0": 45.0,
        "gain": 89.75,
        "atten_db": 0.0,
        "duration_s": 120.0,
        "loop": True,
        "route_hold_s": 120.0,
        "max_sat": 8,
        "gal_max_sat": 6,
        "bds_max_sat": 8,
        "mcr_hz": 40_920_000,
        "modulation": "BPSK(1) + BPSK(1) + CBOC (wideband)",
        "note": (
            "单 B210 56 MHz 宽带合播：B1I 1561.098 MHz (-7.161 MHz) + GPS L1/GAL E1 "
            "1575.42 MHz (+7.161 MHz)，中心 1568.259 MHz，20.46 Msps / MCR 40.92 MHz / "
            "屏蔽箱 89.75 dB；静+动双场景 uf=0 已实测，25 Msps / MCR 50 MHz 待 M13-2 摸底"
        ),
    },
}


def profile_for(signal: str) -> dict:
    profiles = load_signal_profiles()
    return profiles.get(signal, profiles["GPS L1 C/A"])


# Keys an operator may override from the GNSS configuration page.  Structural
# fields such as ``modulation`` are also editable so the note can be updated.
PROFILE_EDITABLE = {
    "fs",
    "cn0",
    "gain",
    "atten_db",
    "duration_s",
    "loop",
    "route_hold_s",
    "max_sat",
    "gal_max_sat",
    "bds_max_sat",
    "mcr_hz",
    "modulation",
    "note",
}


def signal_profiles_path() -> Path:
    return store().config / "signal_profiles.json"


def load_signal_profiles() -> dict[str, dict]:
    """Built-in profiles merged with per-operator overrides on disk."""
    merged = {name: dict(values) for name, values in SIGNAL_PROFILES.items()}
    overrides = read_json(signal_profiles_path(), {}) or {}
    if isinstance(overrides, dict):
        for signal, patch in overrides.items():
            if signal in merged and isinstance(patch, dict):
                merged[signal].update(
                    {key: value for key, value in patch.items() if key in PROFILE_EDITABLE}
                )
    return merged


def update_signal_profile(signal: str, patch: dict) -> dict:
    """Persist an operator override for one signal profile."""
    if signal not in SIGNAL_PROFILES:
        raise KeyError(signal)
    clean = {
        key: value
        for key, value in patch.items()
        if key in PROFILE_EDITABLE and value is not None
    }
    overrides = read_json(signal_profiles_path(), {}) or {}
    if not isinstance(overrides, dict):
        overrides = {}
    current = overrides.get(signal)
    if not isinstance(current, dict):
        current = {}
    current.update(clean)
    overrides[signal] = current
    atomic_write_json(signal_profiles_path(), overrides)
    return load_signal_profiles()[signal]


def reset_signal_profile(signal: str) -> dict:
    """Drop the operator override and return the built-in profile."""
    if signal not in SIGNAL_PROFILES:
        raise KeyError(signal)
    overrides = read_json(signal_profiles_path(), {}) or {}
    if isinstance(overrides, dict) and signal in overrides:
        overrides.pop(signal, None)
        atomic_write_json(signal_profiles_path(), overrides)
    return load_signal_profiles()[signal]


# RF carrier per console signal, used to keep the advanced GNSS page in sync.
_SIGNAL_CARRIER: dict[str, float] = {
    "GPS L1 C/A": 1_575_420_000.0,
    "GPS L1C": 1_575_420_000.0,
    "GPS L2C": 1_227_600_000.0,
    "GPS L5": 1_176_450_000.0,
    "Galileo E1": 1_575_420_000.0,
    "Galileo E5a": 1_176_450_000.0,
    "Galileo E5b": 1_207_140_000.0,
    "BeiDou B1I": 1_561_098_000.0,
    "BeiDou B1C": 1_575_420_000.0,
    "BeiDou B2I": 1_207_140_000.0,
    "BeiDou B2a": 1_176_450_000.0,
    "BeiDou B2b": 1_207_140_000.0,
    "BeiDou B3I": 1_268_520_000.0,
    "GLONASS G1 C/A": 1_602_000_000.0,
    "GLONASS G2 C/A": 1_246_000_000.0,
    "QZSS L1 C/A": 1_575_420_000.0,
    "Multi L1 (GPS+GAL)": 1_575_420_000.0,
    "Multi L1 (GPS+GAL+QZSS)": 1_575_420_000.0,
    "Multi Wideband (BDS+GPS+GAL)": 1_568_259_000.0,
}


EDITABLE = set(DEFAULT_DOC)

# RF link modes exposed by /api/v1/quick/status.  The code default (45 dB) is a
# safe near-field baseline; the shielded bench with >=40 dB attenuation needs
# 85 dB (B1I 900 s: 89.75 dB) in the current physical chain.
LINK_MODES = {
    "near_field": {
        "gain_db": 45.0,
        "atten_db": 45.0,
        "note": "无衰减/近场安全基线，防止接收机前端饱和",
    },
    "shield_box": {
        "gain_db": 85.0,
        "b1i_long_run_gain_db": 89.75,
        "atten_db": 0.0,
        "note": "屏蔽箱 + >=40 dB 传导衰减 + DC Block 实测稳定档",
    },
}


def defaults_path() -> Path:
    return store().config / "defaults.json"


def load() -> dict:
    doc = read_json(defaults_path(), {}) or {}
    merged = {**DEFAULT_DOC, **{k: v for k, v in doc.items() if k in EDITABLE}}
    merged["freq"] = _SIGNAL_CARRIER.get(
        str(merged.get("signal", "")), 1_575_420_000.0
    )
    return merged


def save(patch: dict) -> dict:
    doc = load()
    for key, value in patch.items():
        if key not in EDITABLE:
            continue
        if value is None and key != "ephemeris_id":
            continue
        doc[key] = value
    atomic_write_json(defaults_path(), doc)
    return doc


def resolve_ephemeris() -> dict | None:
    """Return the configured ephemeris, or the newest upload."""
    items = eph_service.list_ephemeris()
    if not items:
        return None
    wanted = load().get("ephemeris_id")
    for item in items:
        if item.get("id") == wanted:
            return _ensure_span(item)
    newest = max(items, key=lambda x: x.get("uploaded_at", ""))
    return _ensure_span(newest)


def _ensure_span(meta: dict) -> dict:
    """Older uploads have no first/last epoch; derive and persist them."""
    if meta.get("first_epoch") and meta.get("last_epoch"):
        return meta
    path = Path(meta.get("path", ""))
    if not path.exists():
        return meta
    first, last = eph_service.file_time_range(path)
    if first and last:
        meta = {**meta, "first_epoch": first, "last_epoch": last}
        try:
            atomic_write_json(path.parent / "meta.json", meta)
        except OSError:
            pass
    return meta


def _parse_iso(value: str | None) -> datetime | None:
    if not value:
        return None
    try:
        dt = datetime.fromisoformat(value.replace("Z", "+00:00"))
    except ValueError:
        return None
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=UTC)
    return dt.astimezone(UTC)


def resolve_start(meta: dict | None) -> str:
    """Pick a signal start time.

    ``now`` keeps the simulated clock aligned with the receiver's current time,
    which makes phone hot-start acquisition much more likely.  ``ephemeris``
    uses the middle of the uploaded navigation file (good for repeatable demos).
    """
    doc = load()
    mode = doc.get("start_mode")
    if mode == "custom" and doc.get("start"):
        return str(doc["start"])
    if mode == "now":
        now = datetime.now(UTC).replace(microsecond=0)
        now = now.replace(second=(now.second // 10) * 10)
        return now.isoformat().replace("+00:00", "Z")
    if meta:
        first = _parse_iso(meta.get("first_epoch"))
        last = _parse_iso(meta.get("last_epoch"))
        if first and last and last > first:
            mid = first + (last - first) / 2
            mid = mid.replace(microsecond=0)
            mid = mid.replace(second=(mid.second // 10) * 10)
            return mid.isoformat().replace("+00:00", "Z")
        if first:
            return first.isoformat().replace("+00:00", "Z")
    now = datetime.now(UTC).replace(microsecond=0)
    return now.isoformat().replace("+00:00", "Z")


def resolved() -> dict:
    doc = load()
    meta = resolve_ephemeris()
    return {
        "defaults": doc,
        "ephemeris": meta,
        "start": resolve_start(meta),
        "signal_profiles": load_signal_profiles(),
        "link_modes": LINK_MODES,
        "available_ephemeris": [_ensure_span(item) for item in eph_service.list_ephemeris()],
    }
