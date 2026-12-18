#!/usr/bin/env python3
"""M16-2 UB482 ``#OBSVMA`` / ``#BESTVELA`` observation-quality evaluator (NO_TX).

Replays an already captured UB482 ASCII log (the ``.nmea`` files kept under
``out/omp``) and reports:

* per-constellation C/N0, code-phase / carrier-phase standard deviation and
  lock-time statistics;
* tracking continuity per satellite signal and cycle slips (lock-time resets
  plus carrier-phase jumps that Doppler cannot explain);
* epoch-to-epoch code-carrier consistency (``psr`` versus ``adr``);
* ``#BESTVELA`` ENU velocity residuals against a ``truth.csv`` trajectory
  (central finite difference of the truth ECEF track);
* clock-removed pseudorange / Doppler residuals against geometric range and
  range rate taken from truth satellite rows (``range_m`` / ``range_rate_mps``)
  or derived from a RINEX navigation file.

The tool never opens a serial port, never sends a receiver command and never
touches the transmitter.  ``--replay`` is the only input mode.

Field decoding follows the Unicore N4 protocol book (Table 7-51 ASCII header,
Table 7-53 OBSVM structure, Table 7-56 channel tracking status) and the 32-bit
CRC appendix (reflected CRC-32, polynomial ``0xEDB88320``, initial value 0,
no final XOR, computed over the bytes between ``#`` and ``*``).
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import re
import sys
from bisect import bisect_left
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Iterable

C_MPS = 299_792_458.0
GPS_WEEK_S = 604_800.0
DAY_S = 86_400.0

# Unicore message ID 12 (OBSVM) ASCII header: the payload carries one 11-field
# record per observation (Table 7-53).
OBS_FIELDS = 11

SYSTEM_NAMES = {
    0: "GPS",
    1: "GLO",
    2: "SBAS",
    3: "GAL",
    4: "BDS",
    5: "QZS",
    6: "IRNSS",
    7: "UNKNOWN",
}

# Table 7-56: GPS / GLO / GAL / BDS / QZS / SBAS signal-type identifiers.
SIGNAL_NAMES: dict[str, dict[int, str]] = {
    "GPS": {
        0: "L1 C/A", 3: "L1C pilot", 11: "L1C data", 6: "L5 data",
        9: "L2P", 14: "L5 pilot", 17: "L2C",
    },
    "GLO": {0: "G1 C/A", 5: "G2 C/A", 6: "G3I", 7: "G3Q"},
    "GAL": {
        1: "E1B", 2: "E1C", 12: "E5a pilot", 17: "E5b pilot",
        18: "E6B", 22: "E6C",
    },
    "BDS": {
        0: "B1I", 4: "B1Q", 5: "B2Q", 6: "B3Q", 8: "B1C pilot",
        12: "B2a pilot", 17: "B2I", 21: "B3I", 23: "B1C data", 28: "B2a data",
    },
    "QZS": {
        0: "L1 C/A", 1: "L1C/B", 3: "L1C pilot", 4: "L1S", 6: "L5 data",
        11: "L1C data", 14: "L5 pilot", 17: "L2C", 21: "L6D", 27: "L6E",
    },
    "SBAS": {0: "L1 C/A", 6: "L5"},
}

# Nominal carrier frequencies (Hz) for the signals above; GLONASS L1/L2 depend
# on the channel number carried in the OBSVMA "system frequency" field.
CARRIER_HZ: dict[tuple[str, str], float] = {
    ("GPS", "L1 C/A"): 1575.42e6,
    ("GPS", "L1C pilot"): 1575.42e6,
    ("GPS", "L1C data"): 1575.42e6,
    ("GPS", "L2P"): 1227.60e6,
    ("GPS", "L2C"): 1227.60e6,
    ("GPS", "L5 data"): 1176.45e6,
    ("GPS", "L5 pilot"): 1176.45e6,
    ("GAL", "E1B"): 1575.42e6,
    ("GAL", "E1C"): 1575.42e6,
    ("GAL", "E5a pilot"): 1176.45e6,
    ("GAL", "E5b pilot"): 1207.14e6,
    ("GAL", "E6B"): 1278.75e6,
    ("GAL", "E6C"): 1278.75e6,
    ("BDS", "B1I"): 1561.098e6,
    ("BDS", "B1Q"): 1561.098e6,
    ("BDS", "B2I"): 1207.14e6,
    ("BDS", "B2Q"): 1207.14e6,
    ("BDS", "B2a pilot"): 1176.45e6,
    ("BDS", "B2a data"): 1176.45e6,
    ("BDS", "B3I"): 1268.52e6,
    ("BDS", "B3Q"): 1268.52e6,
    ("BDS", "B1C pilot"): 1575.42e6,
    ("BDS", "B1C data"): 1575.42e6,
    ("QZS", "L1 C/A"): 1575.42e6,
    ("QZS", "L1C/B"): 1575.42e6,
    ("QZS", "L1C pilot"): 1575.42e6,
    ("QZS", "L1C data"): 1575.42e6,
    ("QZS", "L1S"): 1575.42e6,
    ("QZS", "L2C"): 1227.60e6,
    ("QZS", "L5 data"): 1176.45e6,
    ("QZS", "L5 pilot"): 1176.45e6,
    ("QZS", "L6D"): 1278.75e6,
    ("QZS", "L6E"): 1278.75e6,
    ("SBAS", "L1 C/A"): 1575.42e6,
    ("SBAS", "L5"): 1176.45e6,
}

# M16-2 acceptance targets from the Wave 14-17 roadmap.
PSR_RMS_TARGET_M = 1.0
DOPPLER_RMS_TARGET_MPS = 0.1
VEL_H_RMS_TARGET_MPS = 0.5
VEL_U_RMS_TARGET_MPS = 1.0

TRUTH_SYSTEM_ALIASES = {
    "GPS": "GPS",
    "GAL": "GAL",
    "GALILEO": "GAL",
    "BDS": "BDS",
    "BEIDOU": "BDS",
    "GLO": "GLO",
    "GLONASS": "GLO",
    "QZS": "QZS",
    "QZSS": "QZS",
    "SBAS": "SBAS",
}


# ---------------------------------------------------------------------------
# Small helpers
# ---------------------------------------------------------------------------


def _float(value: Any, default: float | None = None) -> float | None:
    if value is None:
        return default
    text = str(value).strip()
    if not text:
        return default
    try:
        return float(text.replace("D", "E"))
    except ValueError:
        return default


def _median(values: Iterable[float]) -> float | None:
    data = sorted(value for value in values if value is not None)
    if not data:
        return None
    mid = len(data) // 2
    if len(data) % 2:
        return data[mid]
    return 0.5 * (data[mid - 1] + data[mid])


def _rms(values: Iterable[float]) -> float | None:
    data = [value for value in values if value is not None]
    if not data:
        return None
    return math.sqrt(sum(value * value for value in data) / len(data))


def _pct(values: Iterable[float], fraction: float) -> float | None:
    data = sorted(value for value in values if value is not None)
    if not data:
        return None
    index = min(len(data) - 1, max(0, int(round(fraction * (len(data) - 1)))))
    return data[index]


def _round(value: float | None, digits: int = 3) -> float | None:
    return None if value is None else round(value, digits)


def _fmt(value: float | None, digits: int = 3, unit: str = "") -> str:
    if value is None:
        return "-"
    return f"{value:.{digits}f}{unit}"


def _crc32_unicore(data: bytes) -> int:
    """Reflected CRC-32, poly 0xEDB88320, init 0, no final XOR."""
    crc = 0
    for byte in data:
        crc ^= byte
        for _ in range(8):
            crc = (crc >> 1) ^ 0xEDB88320 if crc & 1 else crc >> 1
    return crc & 0xFFFFFFFF


def _split_unicore(line: str) -> tuple[str, list[str], list[str], bool | None] | None:
    """Split ``#TAG,header;payload*crc``; ``crc_ok`` is None without a CRC."""
    if not line.startswith("#") or ";" not in line:
        return None
    body = line[1:]
    if "*" in body:
        body, _, tail = body.rpartition("*")
        try:
            expected = int(tail.strip()[:8], 16)
        except ValueError:
            expected = None
    else:
        expected = None
    crc_ok = None
    if expected is not None:
        crc_ok = _crc32_unicore(body.encode("ascii", "replace")) == expected
    header, _, payload = body.partition(";")
    header_fields = header.split(",")
    tag = header_fields[0].strip().upper()
    return tag, header_fields, payload.split(","), crc_ok


def _header_time(header_fields: list[str]) -> tuple[int | None, float | None, str]:
    """Extract (GPS week, seconds of week, time status) from a Unicore header.

    Two ASCII layouts exist:
    * Unicore fixed layout (OBSVMA/VERSIONA): ``tag,idle,time_ref,status,week,ms,...``
    * NovAtel-style layout (BESTPOSA/BESTVELA): ``tag,port,seq,idle,status,week,seconds,...``
    """
    status = ""
    for value in header_fields:
        upper = value.strip().upper()
        if upper in ("FINE", "UNKNOWN"):
            status = upper
            break

    def decode(week_index: int, tow_index: int, milliseconds: bool) -> tuple[int | None, float | None]:
        if len(header_fields) <= max(week_index, tow_index):
            return None, None
        try:
            week = int(header_fields[week_index].strip())
        except ValueError:
            return None, None
        tow = _float(header_fields[tow_index])
        if tow is None:
            return None, None
        if milliseconds:
            tow /= 1000.0
        if not 0.0 <= tow < GPS_WEEK_S:
            return None, None
        return week, tow

    # A port token ("COM1", "COM2", ...) selects the NovAtel-style header.
    if len(header_fields) > 2 and header_fields[1].strip().upper().startswith("COM"):
        week, tow = decode(5, 6, milliseconds=False)
    else:
        week, tow = decode(4, 5, milliseconds=True)
    if week is None or tow is None:
        # Fallback for firmware variations: first 1000..4000 integer is the week.
        for index, value in enumerate(header_fields):
            try:
                candidate = int(value.strip())
            except ValueError:
                continue
            if 1000 <= candidate <= 4000:
                week = candidate
                for follow in header_fields[index + 1 :]:
                    seconds = _float(follow)
                    if seconds is not None:
                        if seconds > GPS_WEEK_S:
                            seconds /= 1000.0
                        if 0.0 <= seconds < GPS_WEEK_S:
                            tow = seconds
                            break
                break
    return week, tow, status


def _gps_abs(week: int | None, tow: float | None) -> float | None:
    if week is None or tow is None or week <= 0:
        return None
    return week * GPS_WEEK_S + tow


# ---------------------------------------------------------------------------
# OBSVMA
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class Observation:
    system: str
    signal: str
    prn: int
    psr: float | None
    adr: float | None
    dopp: float | None
    cn0: float | None
    psr_std: float | None
    adr_std: float | None
    locktime: float | None
    status: int
    phase_valid: bool
    psr_valid: bool
    channel: int
    wavelength: float | None

    @property
    def key(self) -> tuple[str, str, int]:
        return (self.system, self.signal, self.prn)


@dataclass
class ObsEpoch:
    week: int | None
    tow: float | None
    time_status: str
    time_ref: str
    observations: list[Observation] = field(default_factory=list)
    message_count: int = 1

    @property
    def week_sow(self) -> tuple[int, float] | None:
        """Receiver time as (GPS week, seconds of week), BDT converted to GPS."""
        if self.week is None or self.tow is None or self.week <= 0:
            return None
        week = self.week
        sow = self.tow
        if self.time_ref.upper().startswith("BDT"):
            sow += 14.0
            if sow >= GPS_WEEK_S:
                sow -= GPS_WEEK_S
                week += 1
        if not 0.0 <= sow < GPS_WEEK_S:
            return None
        return week, sow

    @property
    def gps_abs(self) -> float | None:
        week_sow = self.week_sow
        return None if week_sow is None else _gps_abs(*week_sow)

    @property
    def has_time(self) -> bool:
        return self.week_sow is not None and self.time_status == "FINE"


@dataclass
class ObsvmaLog:
    epochs: list[ObsEpoch]
    messages: int = 0
    bad_crc: int = 0
    bad_lines: int = 0

    @property
    def observation_count(self) -> int:
        return sum(len(epoch.observations) for epoch in self.epochs)

    @property
    def fine_epochs(self) -> int:
        return sum(1 for epoch in self.epochs if epoch.has_time)


def _scaled(token: str, scale: float) -> float | None:
    """Decode a ``value * scale`` integer field; decimals are taken as-is."""
    value = _float(token)
    if value is None:
        return None
    return value if "." in token else value / scale


def _decode_observation(record: list[str], sys_freq: str) -> Observation | None:
    if len(record) < OBS_FIELDS:
        return None
    try:
        status = int(record[10], 16)
    except ValueError:
        return None
    system_index = (status >> 16) & 0x7
    # Table 7-56 (N4) / Table 7-26 (UM168): system = bits 16-18, signal type =
    # bits 21-25.  Bit 26 is the L2C flag: when set, code 9 is L2C, not L2P.
    signal_index = (status >> 21) & 0x1F
    l2c_flag = bool(status & 0x04000000)
    system = SYSTEM_NAMES.get(system_index, "UNKNOWN")
    signal_map = SIGNAL_NAMES.get(system, {})
    if l2c_flag and signal_index == 9:
        signal = signal_map.get(17, "L2C")
    else:
        signal = signal_map.get(signal_index, f"SIG{signal_index}")
    try:
        prn = int(float(record[1]))
    except ValueError:
        return None

    frequency: float | None = CARRIER_HZ.get((system, signal))
    if system == "GLO":
        channel = _float(sys_freq, 0.0) or 0.0
        offset = (channel - 7.0) * 0.5625e6
        if signal.startswith("G1"):
            frequency = 1602.0e6 + offset
        elif signal.startswith("G2"):
            frequency = 1246.0e6 + offset
    wavelength = C_MPS / frequency if frequency else None

    psr = _float(record[2])
    if psr is not None and psr <= 0.0:
        psr = None
    adr = _float(record[3])
    return Observation(
        system=system,
        signal=signal,
        prn=prn,
        psr=psr,
        adr=adr,
        dopp=_float(record[6]),
        cn0=_scaled(record[7], 100.0),
        psr_std=_scaled(record[4], 100.0),
        adr_std=_scaled(record[5], 10_000.0),
        locktime=_float(record[9]),
        status=status,
        phase_valid=bool(status & 0x0400),
        psr_valid=bool(status & 0x1000),
        # SV channel number is the 6-bit field in bits 4-9 (Table 7-56).
        channel=(status >> 4) & 0x3F,
        wavelength=wavelength,
    )


def _suppress_derived_l2p(observations: list[Observation]) -> list[Observation]:
    """Drop UB482 receiver-synthesised L2P duplicates from an L1-only capture.

    M16-3A/3B (and the earlier wideband captures) transmit only L1 C/A + B1I +
    E1.  The UB482 nevertheless emits secondary GPS records whose
    ``ch_tr_status`` upper word is ``0x0130`` (signal type 9 = L2P) only when
    the same PRN has an L1 C/A observation in the same epoch.  Their carrier
    phase / Doppler are exactly scaled by ``f_L2 / f_L1 = 60/77`` and their
    pseudorange tracks the L1 C/A track, so they are receiver-internal
    cross-frequency artefacts, not a second RF signal.  Keep the primary L1
    C/A record and drop the paired L2P record.
    """
    l1_prns = {
        observation.prn
        for observation in observations
        if observation.system == "GPS" and observation.signal == "L1 C/A"
    }
    if not l1_prns:
        return observations
    return [
        observation
        for observation in observations
        if not (
            observation.system == "GPS"
            and observation.signal == "L2P"
            and observation.prn in l1_prns
        )
    ]


def parse_obsvma(
    text: str, verify_crc: bool = True, drop_derived_l2p: bool = True
) -> ObsvmaLog:
    """Parse ``#OBSVMA`` ASCII messages, merging messages of the same epoch."""
    log = ObsvmaLog(epochs=[])
    by_key: dict[float, ObsEpoch] = {}
    for raw in text.replace("\r", "\n").split("\n"):
        line = raw.strip()
        if not line.startswith("#OBSVMA"):
            continue
        log.messages += 1
        split = _split_unicore(line)
        if split is None:
            log.bad_lines += 1
            continue
        _tag, header, payload, crc_ok = split
        if verify_crc and crc_ok is False:
            log.bad_crc += 1
            continue
        if not payload:
            log.bad_lines += 1
            continue
        try:
            count = int(float(payload[0]))
        except ValueError:
            log.bad_lines += 1
            continue
        week, tow, status = _header_time(header)
        time_ref = header[2].strip().upper() if len(header) > 2 else ""
        observations: list[Observation] = []
        for index in range(count):
            start = 1 + index * OBS_FIELDS
            record = payload[start : start + OBS_FIELDS]
            if len(record) < OBS_FIELDS:
                log.bad_lines += 1
                break
            observation = _decode_observation(record, record[0])
            if observation is not None:
                observations.append(observation)
        if not observations and count > 0:
            continue

        absolute = _gps_abs(week, tow)
        if absolute is not None and status == "FINE":
            epoch = by_key.get(absolute)
            if epoch is None:
                epoch = ObsEpoch(week=week, tow=tow, time_status=status, time_ref=time_ref)
                by_key[absolute] = epoch
                log.epochs.append(epoch)
            else:
                epoch.message_count += 1
            epoch.observations.extend(observations)
        else:
            log.epochs.append(
                ObsEpoch(
                    week=week,
                    tow=tow,
                    time_status=status or "UNKNOWN",
                    time_ref=time_ref,
                    observations=observations,
                )
            )
    for epoch in log.epochs:
        observations = epoch.observations
        if drop_derived_l2p:
            observations = _suppress_derived_l2p(observations)
        if len(observations) > 1:
            seen: set[tuple[str, str, int]] = set()
            unique: list[Observation] = []
            for observation in observations:
                if observation.key in seen:
                    continue
                seen.add(observation.key)
                unique.append(observation)
            observations = unique
        epoch.observations = observations
    return log


# ---------------------------------------------------------------------------
# BESTVELA
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class BestVel:
    week: int | None
    tow: float | None
    sol_status: str
    vel_type: str
    latency_s: float | None
    age_s: float | None
    horizontal_speed_mps: float | None
    track_deg: float | None
    vertical_speed_mps: float | None

    @property
    def gps_abs(self) -> float | None:
        return _gps_abs(self.week, self.tow)

    @property
    def enu(self) -> tuple[float, float, float] | None:
        speed = self.horizontal_speed_mps
        track = self.track_deg
        if speed is None or track is None:
            return None
        radians = math.radians(track)
        return (
            speed * math.sin(radians),
            speed * math.cos(radians),
            self.vertical_speed_mps or 0.0,
        )


def parse_bestvela(text: str) -> list[BestVel]:
    """Parse ``#BESTVELA`` payloads (NovAtel BESTVEL field order).

    ``sol_status, vel_type, latency, age, horizontal speed, track over ground,
    vertical speed, reserved x3`` with a NovAtel-style ASCII header.
    """
    velocities: list[BestVel] = []
    for raw in text.replace("\r", "\n").split("\n"):
        line = raw.strip()
        if not line.startswith("#BESTVELA"):
            continue
        split = _split_unicore(line)
        if split is None:
            continue
        _tag, header, payload, _crc = split
        week, tow, _status = _header_time(header)
        if len(payload) < 7:
            continue
        velocities.append(
            BestVel(
                week=week,
                tow=tow,
                sol_status=payload[0].strip().upper(),
                vel_type=payload[1].strip().upper(),
                latency_s=_float(payload[2]),
                age_s=_float(payload[3]),
                horizontal_speed_mps=_float(payload[4]),
                track_deg=_float(payload[5]),
                vertical_speed_mps=_float(payload[6]),
            )
        )
    return velocities


# ---------------------------------------------------------------------------
# truth.csv
# ---------------------------------------------------------------------------


@dataclass
class TruthEpoch:
    key: float
    week: int | None
    tow: float | None
    utc: str | None
    lat: float | None
    lon: float | None
    alt: float | None
    ecef: tuple[float, float, float] | None
    vel_enu: tuple[float, float, float] | None = None
    vel_ecef: tuple[float, float, float] | None = None


@dataclass
class TruthData:
    epochs: list[TruthEpoch] = field(default_factory=list)
    keys: list[float] = field(default_factory=list)
    satellites: dict[tuple[float, str, int], tuple[float, float]] = field(
        default_factory=dict
    )

    def nearest(self, key: float, tolerance: float = 1.0) -> TruthEpoch | None:
        if not self.keys:
            return None
        index = bisect_left(self.keys, key)
        candidates = []
        if index < len(self.keys):
            candidates.append(self.epochs[index])
        if index > 0:
            candidates.append(self.epochs[index - 1])
        if not candidates:
            return None
        best = min(candidates, key=lambda epoch: abs(epoch.key - key))
        if abs(best.key - key) > tolerance:
            return None
        return best

    def ecef_at(self, key: float) -> tuple[float, float, float] | None:
        """Linear interpolation of the truth ECEF track (10 Hz)."""
        if not self.keys:
            return None
        index = bisect_left(self.keys, key)
        if index <= 0:
            return self.epochs[0].ecef
        if index >= len(self.keys):
            return self.epochs[-1].ecef
        before, after = self.epochs[index - 1], self.epochs[index]
        if before.ecef is None or after.ecef is None:
            return before.ecef or after.ecef
        span = after.key - before.key
        if span <= 0:
            return before.ecef
        ratio = (key - before.key) / span
        return tuple(
            before.ecef[i] + ratio * (after.ecef[i] - before.ecef[i]) for i in range(3)
        )


def _llh_to_ecef(lat_deg: float, lon_deg: float, alt_m: float) -> tuple[float, float, float]:
    a = 6_378_137.0
    f = 1.0 / 298.257223563
    e2 = f * (2.0 - f)
    lat = math.radians(lat_deg)
    lon = math.radians(lon_deg)
    sin_lat = math.sin(lat)
    cos_lat = math.cos(lat)
    n = a / math.sqrt(1.0 - e2 * sin_lat * sin_lat)
    return (
        (n + alt_m) * cos_lat * math.cos(lon),
        (n + alt_m) * cos_lat * math.sin(lon),
        (n * (1.0 - e2) + alt_m) * sin_lat,
    )


def _ecef_delta_to_enu(
    delta: tuple[float, float, float], lat_deg: float, lon_deg: float
) -> tuple[float, float, float]:
    lat = math.radians(lat_deg)
    lon = math.radians(lon_deg)
    sin_lat, cos_lat = math.sin(lat), math.cos(lat)
    sin_lon, cos_lon = math.sin(lon), math.cos(lon)
    dx, dy, dz = delta
    east = -sin_lon * dx + cos_lon * dy
    north = -sin_lat * cos_lon * dx - sin_lat * sin_lon * dy + cos_lat * dz
    up = cos_lat * cos_lon * dx + cos_lat * sin_lon * dy + sin_lat * dz
    return east, north, up


def _enu_to_ecef_vector(
    enu: tuple[float, float, float], lat_deg: float, lon_deg: float
) -> tuple[float, float, float]:
    lat = math.radians(lat_deg)
    lon = math.radians(lon_deg)
    sin_lat, cos_lat = math.sin(lat), math.cos(lat)
    sin_lon, cos_lon = math.sin(lon), math.cos(lon)
    east, north, up = enu
    return (
        -sin_lon * east - sin_lat * cos_lon * north + cos_lat * cos_lon * up,
        cos_lon * east - sin_lat * sin_lon * north + cos_lat * sin_lon * up,
        cos_lat * north + sin_lat * up,
    )


def _truth_row_key(row: dict[str, str]) -> float | None:
    week = _float(row.get("gps_week"))
    tow = _float(row.get("gps_tow"))
    if week is not None and tow is not None and week > 0:
        return week * GPS_WEEK_S + tow
    elapsed = _float(row.get("elapsed_s"))
    return elapsed


def load_truth(path: Path) -> TruthData:
    """Load ``truth.csv`` receiver epochs, satellite geometry and FD velocity."""
    truth = TruthData()
    epoch_map: dict[float, TruthEpoch] = {}
    with path.open("r", encoding="utf-8", newline="") as handle:
        reader = csv.DictReader(handle)
        for row in reader:
            key = _truth_row_key(row)
            if key is None:
                continue
            week = _float(row.get("gps_week"))
            tow = _float(row.get("gps_tow"))
            ecef = tuple(
                _float(row.get(name), 0.0) or 0.0
                for name in ("ecef_x_m", "ecef_y_m", "ecef_z_m")
            )
            lat = _float(row.get("lat_deg"))
            lon = _float(row.get("lon_deg"))
            alt = _float(row.get("alt_m"))
            epoch = epoch_map.get(key)
            if epoch is None:
                if ecef == (0.0, 0.0, 0.0) and lat is not None and lon is not None:
                    ecef = _llh_to_ecef(lat, lon, alt or 0.0)
                if ecef == (0.0, 0.0, 0.0):
                    ecef = None
                epoch = TruthEpoch(
                    key=key,
                    week=int(week) if week is not None else None,
                    tow=tow,
                    utc=row.get("utc") or None,
                    lat=lat,
                    lon=lon,
                    alt=alt,
                    ecef=ecef,
                )
                epoch_map[key] = epoch
            system = TRUTH_SYSTEM_ALIASES.get((row.get("system") or "").upper())
            prn = _float(row.get("prn"))
            range_m = _float(row.get("range_m"))
            range_rate = _float(row.get("range_rate_mps"))
            if system and prn is not None and range_m is not None and range_rate is not None:
                truth.satellites.setdefault((key, system, int(prn)), (range_m, range_rate))

    truth.epochs = sorted(epoch_map.values(), key=lambda epoch: epoch.key)
    truth.keys = [epoch.key for epoch in truth.epochs]

    positioned = [epoch for epoch in truth.epochs if epoch.ecef is not None]
    for index in range(len(positioned)):
        epoch = positioned[index]
        if len(positioned) < 3 or index == 0 or index == len(positioned) - 1:
            continue
        before, after = positioned[index - 1], positioned[index + 1]
        span = after.key - before.key
        if span <= 0 or span > 2.0:
            continue
        delta = tuple(after.ecef[i] - before.ecef[i] for i in range(3))  # type: ignore[union-attr]
        velocity = tuple(component / span for component in delta)
        lat = epoch.lat
        lon = epoch.lon
        if lat is None or lon is None:
            continue
        epoch.vel_enu = _ecef_delta_to_enu(velocity, lat, lon)  # type: ignore[arg-type]
        epoch.vel_ecef = _enu_to_ecef_vector(epoch.vel_enu, lat, lon)
    return truth


def load_sat_states(path: Path) -> dict[tuple[float, str, int], tuple[float, float]]:
    """Load external satellite states (``gps_week,gps_tow,system,prn,range_m,range_rate_mps``)."""
    states: dict[tuple[float, str, int], tuple[float, float]] = {}
    with path.open("r", encoding="utf-8", newline="") as handle:
        for row in csv.DictReader(handle):
            key = _truth_row_key(row)
            system = TRUTH_SYSTEM_ALIASES.get((row.get("system") or "").upper())
            prn = _float(row.get("prn"))
            range_m = _float(row.get("range_m"))
            range_rate = _float(row.get("range_rate_mps"))
            if key is None or not system or prn is None:
                continue
            if range_m is None or range_rate is None:
                continue
            states[(key, system, int(prn))] = (range_m, range_rate)
    return states


# ---------------------------------------------------------------------------
# RINEX 3 / 2 broadcast navigation
# ---------------------------------------------------------------------------


@dataclass
class Ephemeris:
    system: str
    prn: int
    week: int
    toe_sow: float
    af0: float
    af1: float
    af2: float
    crs: float
    delta_n: float
    m0: float
    cuc: float
    eccentricity: float
    cus: float
    sqrt_a: float
    cic: float
    omega0: float
    cis: float
    i0: float
    crc: float
    omega: float
    omega_dot: float
    idot: float
    tgd: float = 0.0


RINEX_SYSTEM_LETTERS = {"G": "GPS", "C": "BDS", "E": "GAL", "J": "QZS"}
RINEX_MU = {"GPS": 3.986005e14, "GAL": 3.986004418e14, "BDS": 3.986004418e14, "QZS": 3.986005e14}
RINEX_OMEGA_E = {
    "GPS": 7.2921151467e-5,
    "GAL": 7.2921151467e-5,
    "BDS": 7.292115e-5,
    "QZS": 7.2921151467e-5,
}


def _wrap_tk(tk: float) -> float:
    if tk > GPS_WEEK_S / 2.0:
        tk -= GPS_WEEK_S
    elif tk < -GPS_WEEK_S / 2.0:
        tk += GPS_WEEK_S
    return tk


_RINEX_FLOAT_RE = re.compile(r"[-+]?\d*\.\d+(?:[EeDd][-+]?\d+)?")
_RINEX_EPOCH_RE = re.compile(
    r"^\s*([A-Z]\d{2}|\d{1,2})\s+(\d{2,4})\s+(\d{1,2})\s+(\d{1,2})\s+"
    r"(\d{1,2})\s+(\d{1,2})\s+(\d{1,2}(?:\.\d+)?)"
)


def _rinex_floats(line: str) -> list[float]:
    """Extract D/E-format floats; concatenated fixed-width fields have no spaces."""
    return [float(token.replace("D", "E").replace("d", "e")) for token in _RINEX_FLOAT_RE.findall(line)]


def _rinex_version(lines: list[str]) -> float:
    """Read the RINEX version from the first header line (defaults to 2)."""
    if not lines:
        return 2.0
    match = re.match(r"^\s*(\d+(?:\.\d+)?)", lines[0])
    return float(match.group(1)) if match else 2.0


def _rinex_slots(line: str, rinex3: bool) -> list[float]:
    """Return the four fixed-column navigation fields of one body line.

    RINEX 3 writes 19-character fields ending at columns 23/42/61/80 while
    blank trailing fields are emitted as spaces (BNC omits them when parsed by
    floats alone).  RINEX 2/test records use four concatenated 19-character
    fields starting at column 0.
    """
    if rinex3:
        values: list[float] = []
        for slot in range(4):
            chunk = line[4 + 19 * slot : 23 + 19 * slot]
            parsed = _rinex_floats(chunk)
            values.append(parsed[0] if parsed else 0.0)
        return values
    parsed = _rinex_floats(line)
    return (parsed + [0.0, 0.0, 0.0, 0.0])[:4]


def load_rinex_nav(path: Path) -> tuple[dict[tuple[str, int], list[Ephemeris]], dict[str, int]]:
    """Parse a RINEX 2/3 navigation file (GPS/BDS/GAL/QZSS broadcast orbits)."""
    lines = path.read_text(encoding="utf-8", errors="replace").splitlines()
    rinex3 = _rinex_version(lines) >= 3.0
    statistics = {
        "records": 0,
        "supported": 0,
        "glonass_skipped": 0,
        "unsupported_skipped": 0,
        "malformed": 0,
    }
    ephemerides: dict[tuple[str, int], list[Ephemeris]] = {}
    index = 0
    while index < len(lines):
        if "END OF HEADER" in lines[index]:
            index += 1
            break
        index += 1

    def skip_record(start: int) -> int:
        """Advance to the next epoch line (RINEX 2/3 records have 4-8 lines)."""
        cursor = start + 1
        while cursor < len(lines) and _RINEX_EPOCH_RE.match(lines[cursor]) is None:
            cursor += 1
        return cursor

    while index < len(lines):
        line = lines[index]
        if not line.strip():
            index += 1
            continue
        match = _RINEX_EPOCH_RE.match(line)
        if match is None:
            statistics["malformed"] += 1
            index += 1
            continue
        first = match.group(1)
        if first[0].isalpha():
            system = RINEX_SYSTEM_LETTERS.get(first[0].upper())
            prn = int(first[1:])
        else:
            system = "GPS"
            prn = int(first)
        statistics["records"] += 1
        if first.upper().startswith("R"):
            statistics["glonass_skipped"] += 1
            index = skip_record(index)
            continue
        if system is None:
            statistics["unsupported_skipped"] += 1
            index = skip_record(index)
            continue
        year = int(match.group(2))
        month, day, hour, minute = (int(match.group(i)) for i in range(3, 7))
        second = float(match.group(7))
        af = _rinex_floats(line[match.end() :])
        if len(af) < 3 or index + 7 >= len(lines):
            statistics["malformed"] += 1
            index += 1
            continue
        if any(_RINEX_EPOCH_RE.match(lines[index + offset]) for offset in range(1, 8)):
            statistics["malformed"] += 1
            index += 1
            continue
        af0, af1, af2 = af[:3]
        if year < 100:
            year += 2000 if year < 80 else 1900
        base = _gps_seconds_from_calendar(year, month, day, hour, minute, second)
        orbit: list[float] = []
        for offset in range(1, 8):
            orbit.extend(_rinex_slots(lines[index + offset], rinex3))
        index += 8
        if len(orbit) < 28:
            statistics["malformed"] += 1
            continue
        # BDS ephemerides use BDT = GPST - 14 s and a separate BDT week number
        # (GPS week = BDT week + 1356).
        offset_s = -14.0 if system == "BDS" else 0.0
        toe_sow = orbit[8]
        if orbit[18] > 0:
            week_guess = int(round(orbit[18])) + (1356 if system == "BDS" else 0)
        else:
            week_guess = int((base + offset_s) // GPS_WEEK_S)
        ephemerides.setdefault((system, prn), []).append(
            Ephemeris(
                system=system,
                prn=prn,
                week=week_guess,
                toe_sow=toe_sow,
                af0=af0,
                af1=af1,
                af2=af2,
                crs=orbit[1],
                delta_n=orbit[2],
                m0=orbit[3],
                cuc=orbit[4],
                eccentricity=orbit[5],
                cus=orbit[6],
                sqrt_a=orbit[7],
                cic=orbit[9],
                omega0=orbit[10],
                cis=orbit[11],
                i0=orbit[12],
                crc=orbit[13],
                omega=orbit[14],
                omega_dot=orbit[15],
                idot=orbit[16],
                tgd=orbit[22],
            )
        )
        statistics["supported"] += 1
    return ephemerides, statistics


def _gps_seconds_from_calendar(
    year: int, month: int, day: int, hour: int, minute: int, second: float
) -> float:
    """GPS seconds (week*604800+sow) for a calendar epoch (UTC ~ GPS, no leap)."""
    days = _days_from_civil(year, month, day)
    # GPS epoch 1980-01-06 (Sunday).
    gps_epoch_days = _days_from_civil(1980, 1, 6)
    return (days - gps_epoch_days) * DAY_S + hour * 3600.0 + minute * 60.0 + second


def _days_from_civil(year: int, month: int, day: int) -> int:
    year -= month <= 2
    era = (year if year >= 0 else year - 399) // 400
    yoe = year - era * 400
    doy = (153 * (month + (-3 if month > 2 else 9)) + 2) // 5 + day - 1
    doe = yoe * 365 + yoe // 4 - yoe // 100 + doy
    return era * 146097 + doe - 719468


def _ephemeris_tk(eph: Ephemeris, week: int, sow: float) -> float:
    """Time from ephemeris reference epoch, computed without large cancellation."""
    tk = (sow - eph.toe_sow) + (week - eph.week) * GPS_WEEK_S
    if eph.system == "BDS":
        tk -= 14.0  # observation time is GPS; BDS ephemerides use BDT
    return _wrap_tk(tk)


def _select_ephemeris(
    candidates: list[Ephemeris], week: int, sow: float
) -> Ephemeris | None:
    if not candidates:
        return None
    # The bench ephemeris library keeps only one day of records; the simulator
    # evaluates the closest week-wrapped record, so select by minimum |tk|.
    return min(candidates, key=lambda eph: abs(_ephemeris_tk(eph, week, sow)))


def _satellite_position(eph: Ephemeris, week: int, sow: float) -> tuple[float, float, float]:
    mu = RINEX_MU[eph.system]
    omega_e = RINEX_OMEGA_E[eph.system]
    tk = _ephemeris_tk(eph, week, sow)
    a = eph.sqrt_a * eph.sqrt_a
    n0 = math.sqrt(mu / (a * a * a))
    n = n0 + eph.delta_n
    mean = eph.m0 + n * tk
    eccentric_anomaly = mean
    for _ in range(8):
        eccentric_anomaly = mean + eph.eccentricity * math.sin(eccentric_anomaly)
    sin_e = math.sin(eccentric_anomaly)
    cos_e = math.cos(eccentric_anomaly)
    true_anomaly = math.atan2(
        math.sqrt(1.0 - eph.eccentricity * eph.eccentricity) * sin_e, cos_e - eph.eccentricity
    )
    phi = true_anomaly + eph.omega
    sin2phi, cos2phi = math.sin(2.0 * phi), math.cos(2.0 * phi)
    du = eph.cus * sin2phi + eph.cuc * cos2phi
    dr = eph.crs * sin2phi + eph.crc * cos2phi
    di = eph.cis * sin2phi + eph.cic * cos2phi
    u = phi + du
    radius = a * (1.0 - eph.eccentricity * cos_e) + dr
    inclination = eph.i0 + di + eph.idot * tk
    x_orbit = radius * math.cos(u)
    y_orbit = radius * math.sin(u)
    omega = eph.omega0 + (eph.omega_dot - omega_e) * tk - omega_e * eph.toe_sow
    cos_omega, sin_omega = math.cos(omega), math.sin(omega)
    cos_i, sin_i = math.cos(inclination), math.sin(inclination)
    return (
        x_orbit * cos_omega - y_orbit * cos_i * sin_omega,
        x_orbit * sin_omega + y_orbit * cos_i * cos_omega,
        y_orbit * sin_i,
    )


def _satellite_clock(eph: Ephemeris, week: int, sow: float) -> float:
    """Broadcast satellite clock offset (s): af0+af1*tk+af2*tk^2+rel-TGD."""
    tk = _ephemeris_tk(eph, week, sow)
    mu = RINEX_MU[eph.system]
    a = eph.sqrt_a * eph.sqrt_a
    n = math.sqrt(mu / (a * a * a)) + eph.delta_n
    mean = eph.m0 + n * tk
    eccentric_anomaly = mean
    for _ in range(8):
        eccentric_anomaly = mean + eph.eccentricity * math.sin(eccentric_anomaly)
    relativistic = (
        (-2.0 * math.sqrt(mu) / (C_MPS * C_MPS))
        * eph.eccentricity
        * eph.sqrt_a
        * math.sin(eccentric_anomaly)
    )
    return eph.af0 + eph.af1 * tk + eph.af2 * tk * tk + relativistic - eph.tgd


def _satellite_velocity(eph: Ephemeris, week: int, sow: float) -> tuple[float, float, float]:
    h = 1.0e-3
    before = _satellite_position(eph, week, sow - h)
    after = _satellite_position(eph, week, sow + h)
    return tuple((after[i] - before[i]) / (2.0 * h) for i in range(3))  # type: ignore[return-value]


def _rotate_z_neg(
    vector: tuple[float, float, float], theta: float
) -> tuple[float, float, float]:
    cos_t, sin_t = math.cos(theta), math.sin(theta)
    return (
        vector[0] * cos_t + vector[1] * sin_t,
        -vector[0] * sin_t + vector[1] * cos_t,
        vector[2],
    )


def _geometry_from_rinex(
    eph: Ephemeris,
    receiver_ecef: tuple[float, float, float],
    receiver_velocity: tuple[float, float, float] | None,
    week: int,
    sow: float,
) -> tuple[float, float]:
    """Geometric range + range rate including the Sagnac rotation.

    The receive time is carried as (week, seconds of week) so the millisecond
    finite difference used for the satellite velocity keeps full precision.
    """
    omega_e = RINEX_OMEGA_E[eph.system]
    tau = 0.075
    sat_rotated = (0.0, 0.0, 0.0)
    range_m = 0.0
    for _ in range(12):
        satellite = _satellite_position(eph, week, sow - tau)
        sat_rotated = _rotate_z_neg(satellite, omega_e * tau)
        range_m = math.dist(sat_rotated, receiver_ecef)
        new_tau = range_m / C_MPS
        if abs(new_tau - tau) < 1e-12:
            break
        tau = new_tau

    # d rho / dt = u . (d(sat_rot)/dt - v_rx).  With t_tx = t - tau:
    #   d(sat_rot)/dt = R(theta) [v_s (1 - tau_dot) - theta_dot * J s]
    #   theta_dot = omega_e * tau_dot, tau_dot = rho_dot / c
    # which gives a small implicit correction solved in closed form below.
    satellite = _satellite_position(eph, week, sow - tau)
    sat_velocity = _satellite_velocity(eph, week, sow - tau)
    sat_velocity_rotated = _rotate_z_neg(sat_velocity, omega_e * tau)
    unit = tuple(
        (sat_rotated[i] - receiver_ecef[i]) / range_m for i in range(3)
    )
    rx_velocity = receiver_velocity or (0.0, 0.0, 0.0)
    base = sum(unit[i] * (sat_velocity_rotated[i] - rx_velocity[i]) for i in range(3))
    cross = (-satellite[1], satellite[0], 0.0)
    cross_rotated = _rotate_z_neg(cross, omega_e * tau)
    radial_velocity = sum(unit[i] * sat_velocity_rotated[i] for i in range(3))
    rotation_term = sum(unit[i] * cross_rotated[i] for i in range(3))
    denominator = 1.0 + radial_velocity / C_MPS + omega_e * rotation_term / C_MPS
    range_rate = base / denominator if denominator else base
    return range_m, range_rate


# ---------------------------------------------------------------------------
# Quality metrics
# ---------------------------------------------------------------------------


def _epoch_dt(epochs: list[ObsEpoch], index: int) -> float | None:
    if index <= 0:
        return None
    current = epochs[index].gps_abs
    previous = epochs[index - 1].gps_abs
    if current is None or previous is None:
        return None
    dt = current - previous
    return dt if 0.0 < dt < 60.0 else None


def compute_quality(epochs: list[ObsEpoch]) -> dict[str, Any]:
    per_system: dict[str, dict[str, Any]] = {}
    cn0_by_system: dict[str, list[float]] = {}
    psr_std_by_system: dict[str, list[float]] = {}
    adr_std_by_system: dict[str, list[float]] = {}
    lock_by_system: dict[str, list[float]] = {}
    prns_by_system: dict[str, set[int]] = {}
    signals: dict[str, int] = {}

    tracking: dict[tuple[str, str, int], dict[str, Any]] = {}
    lock_resets = 0
    adr_slips = 0
    code_carrier: list[float] = []
    code_carrier_by_system: dict[str, list[float]] = {}
    slip_cycles = 0.5
    code_carrier_outlier_m = 10.0

    previous: dict[tuple[str, str, int], tuple[Observation, float | None]] = {}

    for index, epoch in enumerate(epochs):
        dt = _epoch_dt(epochs, index)
        for observation in epoch.observations:
            system = observation.system
            per_system.setdefault(
                system,
                {"observations": 0, "epochs": 0, "signals": set(), "prns": set()},
            )["observations"] += 1
            per_system[system]["signals"].add(observation.signal)
            per_system[system]["prns"].add(observation.prn)
            signals[f"{system} {observation.signal}"] = (
                signals.get(f"{system} {observation.signal}", 0) + 1
            )
            if observation.cn0 is not None:
                cn0_by_system.setdefault(system, []).append(observation.cn0)
            if observation.psr_std is not None:
                psr_std_by_system.setdefault(system, []).append(observation.psr_std)
            if observation.adr_std is not None:
                adr_std_by_system.setdefault(system, []).append(observation.adr_std)
            if observation.locktime is not None:
                lock_by_system.setdefault(system, []).append(observation.locktime)

            entry = tracking.setdefault(
                observation.key,
                {
                    "system": system,
                    "signal": observation.signal,
                    "prn": observation.prn,
                    "epochs": 0,
                    "max_locktime_s": 0.0,
                    "slips": 0,
                    "adr_jumps": 0,
                    "gaps": 0,
                    "last_index": None,
                },
            )
            entry["epochs"] += 1
            if observation.locktime is not None:
                entry["max_locktime_s"] = max(entry["max_locktime_s"], observation.locktime)
            last_index = entry["last_index"]
            if last_index is not None and index - last_index > 1:
                entry["gaps"] += 1

            prior = previous.get(observation.key)
            if prior is not None:
                before_obs, before_dt = prior
                step = dt if dt is not None else before_dt
                slip = False
                if (
                    observation.locktime is not None
                    and before_obs.locktime is not None
                    and observation.locktime + 0.5 < before_obs.locktime
                ):
                    lock_resets += 1
                    slip = True
                    entry["slips"] += 1
                if (
                    step is not None
                    and step <= 2.0
                    and observation.adr is not None
                    and before_obs.adr is not None
                    and observation.dopp is not None
                    and before_obs.dopp is not None
                ):
                    predicted = 0.5 * (observation.dopp + before_obs.dopp) * step
                    jump = (observation.adr - before_obs.adr) - predicted
                    # The OBSVMA carrier field carries epoch code noise in the
                    # simulator replay, so the jump gate scales with psr_std.
                    noise_cycles = 0.0
                    if observation.wavelength:
                        noise_cycles = (
                            3.0
                            * ((observation.psr_std or 0.0) + (before_obs.psr_std or 0.0))
                            / observation.wavelength
                        )
                    if abs(jump) > max(slip_cycles, noise_cycles):
                        adr_slips += 1
                        entry["adr_jumps"] += 1
                        slip = True
                if (
                    not slip
                    and step is not None
                    and observation.psr is not None
                    and before_obs.psr is not None
                    and observation.adr is not None
                    and before_obs.adr is not None
                    and observation.wavelength is not None
                ):
                    delta_code = observation.psr - before_obs.psr
                    delta_carrier = -(observation.adr - before_obs.adr) * observation.wavelength
                    residual = delta_code - delta_carrier
                    if abs(residual) <= code_carrier_outlier_m:
                        code_carrier.append(residual)
                        code_carrier_by_system.setdefault(system, []).append(residual)
            previous[observation.key] = (observation, dt)
            entry["last_index"] = index

    for epoch in epochs:
        if not epoch.has_time:
            continue
        observed = {observation.system for observation in epoch.observations}
        for system in observed:
            per_system[system]["epochs"] += 1

    summary_systems: dict[str, Any] = {}
    for system, entry in sorted(per_system.items()):
        summary_systems[system] = {
            "observations": entry["observations"],
            "epochs": entry["epochs"],
            "satellites": len(entry["prns"]),
            "signals": sorted(entry["signals"]),
            "cn0_mean_dbhz": _round(_mean(cn0_by_system.get(system, []))),
            "cn0_max_dbhz": _round(max(cn0_by_system[system])) if cn0_by_system.get(system) else None,
            "psr_std_median_m": _round(_median(psr_std_by_system.get(system, []))),
            "adr_std_median_cycles": _round(_median(adr_std_by_system.get(system, []))),
            "locktime_max_s": _round(max(lock_by_system[system])) if lock_by_system.get(system) else None,
            "code_carrier_rms_m": _round(_rms(code_carrier_by_system.get(system, []))),
        }

    return {
        "systems": summary_systems,
        "signals": dict(sorted(signals.items())),
        "tracking": {
            "satellite_signals": len(tracking),
            "locktime_resets": lock_resets,
            "adr_jumps": adr_slips,
            "cycle_slips": lock_resets,
            "reacquisition_gaps": sum(entry["gaps"] for entry in tracking.values()),
            "max_locktime_s": _round(
                max((entry["max_locktime_s"] for entry in tracking.values()), default=0.0)
            ),
            "per_sv": [
                {
                    "system": entry["system"],
                    "signal": entry["signal"],
                    "prn": entry["prn"],
                    "epochs": entry["epochs"],
                    "max_locktime_s": _round(entry["max_locktime_s"], 2),
                    "cycle_slips": entry["slips"],
                    "adr_jumps": entry["adr_jumps"],
                    "gaps": entry["gaps"],
                }
                for entry in sorted(
                    tracking.values(), key=lambda item: (item["system"], item["signal"], item["prn"])
                )
            ],
        },
        "code_carrier_rms_m": _round(_rms(code_carrier)),
        "code_carrier_samples": len(code_carrier),
    }


def _mean(values: Iterable[float]) -> float | None:
    data = [value for value in values if value is not None]
    if not data:
        return None
    return sum(data) / len(data)


# ---------------------------------------------------------------------------
# Velocity residuals
# ---------------------------------------------------------------------------


def compute_velocity_residuals(
    velocities: list[BestVel], truth: TruthData, tolerance_s: float = 1.0
) -> dict[str, Any]:
    residuals: list[tuple[float, float, float]] = []
    skipped = 0
    for velocity in velocities:
        enu = velocity.enu
        absolute = velocity.gps_abs
        if enu is None or absolute is None:
            skipped += 1
            continue
        epoch = truth.nearest(absolute, tolerance=tolerance_s)
        if epoch is None or epoch.vel_enu is None:
            skipped += 1
            continue
        residuals.append(
            (
                enu[0] - epoch.vel_enu[0],
                enu[1] - epoch.vel_enu[1],
                enu[2] - epoch.vel_enu[2],
            )
        )
    if not residuals:
        return {
            "count": 0,
            "skipped": skipped,
            "v_h_rms_mps": None,
            "v_u_rms_mps": None,
            "v_3d_rms_mps": None,
            "pass": False,
        }
    horizontal = [math.hypot(east, north) for east, north, _up in residuals]
    vertical = [up for _east, _north, up in residuals]
    three_d = [
        math.sqrt(east * east + north * north + up * up)
        for east, north, up in residuals
    ]
    return {
        "count": len(residuals),
        "skipped": skipped,
        "v_h_rms_mps": _round(_rms(horizontal)),
        "v_h_p95_mps": _round(_pct(horizontal, 0.95)),
        "v_u_rms_mps": _round(_rms(vertical)),
        "v_3d_rms_mps": _round(_rms(three_d)),
        "bias_e_mps": _round(_mean(east for east, _n, _u in residuals)),
        "bias_n_mps": _round(_mean(north for _e, north, _u in residuals)),
        "bias_u_mps": _round(_mean(up for _e, _n, up in residuals)),
        "pass": bool(
            _rms(horizontal) is not None
            and _rms(horizontal) <= VEL_H_RMS_TARGET_MPS
            and _rms(vertical) is not None
            and _rms(vertical) <= VEL_U_RMS_TARGET_MPS
        ),
    }


# ---------------------------------------------------------------------------
# Clock-removed pseudorange / Doppler residuals
# ---------------------------------------------------------------------------


def _geometry_for_epoch(
    epoch: ObsEpoch,
    observation: Observation,
    *,
    truth: TruthData | None,
    ephemerides: dict[tuple[str, int], list[Ephemeris]],
    sat_states: dict[tuple[float, str, int], tuple[float, float]],
) -> tuple[float, float, float] | None:
    """Return (range_m, range_rate_mps, satellite_clock_s) for one observation."""
    absolute = epoch.gps_abs
    if absolute is None:
        return None

    if sat_states:
        key = absolute
        nearest = truth.nearest(absolute, tolerance=0.5) if truth is not None else None
        if nearest is not None:
            state = sat_states.get((nearest.key, observation.system, observation.prn))
            if state is not None:
                return state[0], state[1], 0.0
        state = sat_states.get((key, observation.system, observation.prn))
        if state is not None:
            return state[0], state[1], 0.0
        return None

    candidates = ephemerides.get((observation.system, observation.prn))
    if not candidates or truth is None:
        return None
    week_sow = epoch.week_sow
    if week_sow is None:
        return None
    week, sow = week_sow
    ephemeris = _select_ephemeris(candidates, week, sow)
    if ephemeris is None:
        return None
    receiver = truth.ecef_at(absolute)
    if receiver is None:
        return None
    nearest = truth.nearest(absolute, tolerance=0.5)
    receiver_velocity = nearest.vel_ecef if nearest is not None else None
    try:
        range_m, range_rate = _geometry_from_rinex(
            ephemeris, receiver, receiver_velocity, week, sow
        )
    except (ValueError, ZeroDivisionError):
        return None
    return range_m, range_rate, _satellite_clock(ephemeris, week, sow)


def compute_residuals(
    epochs: list[ObsEpoch],
    *,
    truth: TruthData | None,
    ephemerides: dict[tuple[str, int], list[Ephemeris]],
    sat_states: dict[tuple[float, str, int], tuple[float, float]],
    geometry_source: str,
) -> dict[str, Any]:
    pseudo_by_epoch: dict[tuple[float, str], list[tuple[Observation, float]]] = {}
    doppler_by_epoch: dict[tuple[float, str], list[tuple[Observation, float]]] = {}
    satellite_clock_removed = bool(ephemerides) and not sat_states
    skipped_epochs = 0
    matched = 0
    used_epochs: set[float] = set()

    for epoch in epochs:
        absolute = epoch.gps_abs
        if absolute is None or not epoch.has_time:
            skipped_epochs += 1
            continue
        for observation in epoch.observations:
            geometry = _geometry_for_epoch(
                epoch,
                observation,
                truth=truth,
                ephemerides=ephemerides,
                sat_states=sat_states,
            )
            if geometry is None:
                continue
            range_m, range_rate, clock_bias = geometry
            used = False
            if observation.psr is not None and observation.psr_valid:
                pair = observation.psr - range_m + C_MPS * clock_bias
                pseudo_by_epoch.setdefault((absolute, observation.system), []).append(
                    (observation, pair)
                )
                used = True
            if (
                observation.dopp is not None
                and observation.wavelength is not None
                and range_rate is not None
            ):
                pseudo_rate = -observation.dopp * observation.wavelength
                pair = pseudo_rate - range_rate
                doppler_by_epoch.setdefault((absolute, observation.system), []).append(
                    (observation, pair)
                )
                used = True
            if used:
                matched += 1
                used_epochs.add(absolute)
        if absolute not in used_epochs:
            skipped_epochs += 1

    # Step 1: receiver clock + inter-system bias (ISB), one clock per
    # (epoch, constellation).  Removing it per constellation absorbs the
    # BDS-GPST / GAL-GPST receiver inter-system offset instead of smearing it
    # into per-satellite biases.
    initial_clocks: dict[tuple[float, str], float] = {}
    clock_only_residuals: list[float] = []
    for key, samples in pseudo_by_epoch.items():
        bias = _mean(pair for _obs, pair in samples)
        if bias is None:
            bias = 0.0
        initial_clocks[key] = bias
        clock_only_residuals.extend(pair - bias for _obs, pair in samples)

    # Step 2: jointly separate the per-epoch/per-constellation clock from the
    # slowly varying per-satellite hardware + orbit/clock residual bias with
    # alternating least-squares means (a median rank switch would inject
    # tens of kilometres whenever the tracked satellite set changes).
    clocks = dict(initial_clocks)
    sv_bias: dict[tuple[str, int], float] = {}
    for _ in range(32):
        by_sv: dict[tuple[str, int], list[float]] = {}
        for (absolute, system), samples in pseudo_by_epoch.items():
            clock = clocks[(absolute, system)]
            for observation, pair in samples:
                by_sv.setdefault((observation.system, observation.prn), []).append(
                    pair - clock
                )
        updated_bias = {
            key: (_mean(values) or 0.0) for key, values in by_sv.items()
        }
        center = _mean(updated_bias.values()) or 0.0
        updated_bias = {key: value - center for key, value in updated_bias.items()}
        updated_clocks: dict[tuple[float, str], float] = {}
        for key, samples in pseudo_by_epoch.items():
            values = [
                pair - updated_bias.get((observation.system, observation.prn), 0.0)
                for observation, pair in samples
            ]
            updated_clocks[key] = _mean(values) or 0.0
        delta = max(
            (
                abs(updated_bias.get(key, 0.0) - sv_bias.get(key, 0.0))
                for key in set(updated_bias) | set(sv_bias)
            ),
            default=0.0,
        )
        sv_bias = updated_bias
        clocks = updated_clocks
        if delta < 1e-5:
            break

    pseudo_final: list[float] = []
    pseudo_by_system: dict[str, list[float]] = {}
    clocks_by_system: dict[str, list[float]] = {}
    for (absolute, system), samples in pseudo_by_epoch.items():
        clock = clocks[(absolute, system)]
        clocks_by_system.setdefault(system, []).append(clock)
        for observation, pair in samples:
            residual = pair - clock - sv_bias.get((observation.system, observation.prn), 0.0)
            pseudo_final.append(residual)
            pseudo_by_system.setdefault(observation.system, []).append(residual)

    doppler_residuals: list[float] = []
    doppler_by_system: dict[str, list[float]] = {}
    drift_bias: list[float] = []
    for (_absolute, system), samples in doppler_by_epoch.items():
        bias = _median(pair for _obs, pair in samples)
        if bias is None:
            continue
        drift_bias.append(bias)
        for observation, pair in samples:
            residual = pair - bias
            doppler_residuals.append(residual)
            doppler_by_system.setdefault(system, []).append(residual)

    systems_report: dict[str, Any] = {}
    for system in sorted(set(pseudo_by_system) | set(doppler_by_system)):
        systems_report[system] = {
            "psr_samples": len(pseudo_by_system.get(system, [])),
            "psr_rms_m": _round(_rms(pseudo_by_system.get(system, []))),
            "doppler_samples": len(doppler_by_system.get(system, [])),
            "doppler_rms_mps": _round(_rms(doppler_by_system.get(system, []))),
            "clock_bias_mean_m": _round(_mean(clocks_by_system.get(system, []))),
            "clock_bias_std_m": _round(_std(clocks_by_system.get(system, []))),
        }

    pseudo_rms = _rms(pseudo_final)
    doppler_rms = _rms(doppler_residuals)
    return {
        "geometry_source": geometry_source,
        "satellite_clock_removed": bool(satellite_clock_removed and matched > 0),
        "epochs_used": len(used_epochs),
        "epochs_skipped": skipped_epochs,
        "matched_observations": matched,
        "psr_samples": len(pseudo_final),
        "psr_rms_m": _round(pseudo_rms),
        "psr_rms_clock_only_m": _round(_rms(clock_only_residuals)),
        "psr_clock_bias_mean_m": _round(
            _mean(value for values in clocks_by_system.values() for value in values)
        ),
        "psr_clock_bias_std_m": _round(_std(clocks.values())),
        "psr_pass": bool(pseudo_rms is not None and pseudo_rms <= PSR_RMS_TARGET_M),
        "doppler_samples": len(doppler_residuals),
        "doppler_rms_mps": _round(doppler_rms),
        "doppler_drift_mean_mps": _round(_mean(drift_bias)),
        "doppler_pass": bool(
            doppler_rms is not None and doppler_rms <= DOPPLER_RMS_TARGET_MPS
        ),
        "systems": systems_report,
    }


def _std(values: Iterable[float]) -> float | None:
    data = [value for value in values if value is not None]
    if len(data) < 2:
        return None
    mean = sum(data) / len(data)
    return math.sqrt(sum((value - mean) ** 2 for value in data) / (len(data) - 1))


# ---------------------------------------------------------------------------
# Report
# ---------------------------------------------------------------------------


def build_report(
    log: ObsvmaLog,
    *,
    source: str,
    velocities: list[BestVel],
    truth: TruthData | None,
    sat_states: dict[tuple[float, str, int], tuple[float, float]],
    ephemerides: dict[tuple[str, int], list[Ephemeris]],
    rinex_stats: dict[str, int] | None,
) -> dict[str, Any]:
    epochs = log.epochs
    timed = [epoch for epoch in epochs if epoch.has_time]
    span_s = None
    if len(timed) >= 2:
        span_s = timed[-1].gps_abs - timed[0].gps_abs  # type: ignore[operator]

    quality = compute_quality(epochs)
    warnings: list[str] = []
    if log.bad_crc:
        warnings.append(f"{log.bad_crc} OBSVMA message(s) failed the 32-bit CRC")
    if log.bad_lines:
        warnings.append(f"{log.bad_lines} malformed OBSVMA message(s) skipped")
    if len(timed) < len(epochs):
        warnings.append(
            f"{len(epochs) - len(timed)} OBSVMA epoch(s) have UNKNOWN time and are excluded from time-aligned metrics"
        )
    if not velocities:
        warnings.append("no #BESTVELA messages in the replay; velocity residuals unavailable")

    velocity_report = None
    if truth is not None and velocities:
        velocity_report = compute_velocity_residuals(velocities, truth)
    elif velocities and truth is None:
        warnings.append("--truth not given; velocity residuals skipped")

    residuals = None
    if sat_states or ephemerides:
        if truth is None and ephemerides:
            warnings.append("--rinex needs --truth for the receiver position; residuals skipped")
        else:
            source_name = "rinex" if ephemerides and not sat_states else "satellite-states"
            residuals = compute_residuals(
                epochs,
                truth=truth,
                ephemerides=ephemerides,
                sat_states=sat_states,
                geometry_source=source_name,
            )
            if residuals["psr_samples"] == 0 and residuals["doppler_samples"] == 0:
                warnings.append("no OBSVMA epoch could be aligned with the geometry source")
    else:
        warnings.append(
            "no satellite states (--truth satellite rows, --sat-states or --rinex); residuals skipped"
        )

    signals = {
        system: sorted(signal_names)
        for system, signal_names in sorted(_signals_by_system(epochs).items())
    }
    return {
        "source": source,
        "time": {
            "epochs": len(epochs),
            "fine_epochs": len(timed),
            "unknown_time_epochs": len(epochs) - len(timed),
            "span_s": _round(span_s, 1),
            "first_week": timed[0].week if timed else None,
            "first_tow_s": _round(timed[0].tow, 1) if timed else None,
        },
        "obs": {
            "messages": log.messages,
            "observations": log.observation_count,
            "bad_crc": log.bad_crc,
            "bad_lines": log.bad_lines,
            "signals": signals,
        },
        "quality": quality,
        "velocity": velocity_report,
        "residuals": residuals,
        "rinex": rinex_stats,
        "warnings": warnings,
    }


def _signals_by_system(epochs: list[ObsEpoch]) -> dict[str, set[str]]:
    result: dict[str, set[str]] = {}
    for epoch in epochs:
        for observation in epoch.observations:
            result.setdefault(observation.system, set()).add(observation.signal)
    return result


def format_report(report: dict[str, Any]) -> str:
    lines: list[str] = []
    time_info = report["time"]
    obs = report["obs"]
    lines.append(
        f"replay {report['source']}: {time_info['epochs']} epoch(s), "
        f"{time_info['fine_epochs']} with FINE GPS time, "
        f"span {_fmt(time_info['span_s'], 1, ' s')}, "
        f"{obs['observations']} observation(s)"
    )
    if obs["bad_crc"] or obs["bad_lines"]:
        lines.append(
            f"  integrity: bad_crc={obs['bad_crc']} bad_lines={obs['bad_lines']}"
        )

    lines.append("")
    header = (
        f"{'system':6} {'obs':>6} {'sv':>4} {'signals':>22} "
        f"{'C/N0 mean':>10} {'max':>6} {'psr_std':>8} {'adr_std':>8} {'lock max':>9}"
    )
    lines.append(header)
    lines.append("-" * len(header))
    for system, entry in report["quality"]["systems"].items():
        signals = ",".join(entry["signals"])[:22]
        lines.append(
            f"{system:6} {entry['observations']:>6} {entry['satellites']:>4} {signals:>22} "
            f"{_fmt(entry['cn0_mean_dbhz'], 1):>10} {_fmt(entry['cn0_max_dbhz'], 1):>6} "
            f"{_fmt(entry['psr_std_median_m'], 2):>8} {_fmt(entry['adr_std_median_cycles'], 3):>8} "
            f"{_fmt(entry['locktime_max_s'], 1):>9}"
        )

    tracking = report["quality"]["tracking"]
    lines.append("")
    lines.append(
        f"tracking: {tracking['satellite_signals']} satellite-signal(s), "
        f"cycle slips={tracking['cycle_slips']} "
        f"(locktime resets={tracking['locktime_resets']}), "
        f"adr jumps={tracking['adr_jumps']}, "
        f"gaps={tracking['reacquisition_gaps']}, "
        f"max locktime={_fmt(tracking['max_locktime_s'], 1, ' s')}"
    )
    lines.append(
        f"code-carrier: RMS={_fmt(report['quality']['code_carrier_rms_m'], 3, ' m')} "
        f"over {report['quality']['code_carrier_samples']} consecutive pair(s)"
    )

    velocity = report["velocity"]
    lines.append("")
    if velocity:
        lines.append(
            f"BESTVELA vs truth: n={velocity['count']} "
            f"v_h RMS={_fmt(velocity['v_h_rms_mps'], 3, ' m/s')} "
            f"(P95 {_fmt(velocity['v_h_p95_mps'], 3, ' m/s')}) "
            f"v_u RMS={_fmt(velocity['v_u_rms_mps'], 3, ' m/s')} "
            f"v_3d RMS={_fmt(velocity['v_3d_rms_mps'], 3, ' m/s')} "
            f"[{'PASS' if velocity['pass'] else 'FAIL'}]"
        )
        lines.append(
            f"  bias: E {_fmt(velocity['bias_e_mps'], 3)} N {_fmt(velocity['bias_n_mps'], 3)} "
            f"U {_fmt(velocity['bias_u_mps'], 3)} m/s"
        )
    else:
        lines.append("BESTVELA vs truth: unavailable")

    residuals = report["residuals"]
    if residuals:
        lines.append(
            f"pseudorange residual ({residuals['geometry_source']}, clock removed): "
            f"RMS={_fmt(residuals['psr_rms_m'], 3, ' m')} "
            f"(clock-only {_fmt(residuals['psr_rms_clock_only_m'], 3, ' m')}, "
            f"n={residuals['psr_samples']}) "
            f"[{'PASS' if residuals['psr_pass'] else 'FAIL'} vs {PSR_RMS_TARGET_M:.1f} m]"
        )
        lines.append(
            f"Doppler residual ({residuals['geometry_source']}, drift removed): "
            f"RMS={_fmt(residuals['doppler_rms_mps'], 4, ' m/s')} "
            f"(n={residuals['doppler_samples']}) "
            f"[{'PASS' if residuals['doppler_pass'] else 'FAIL'} vs {DOPPLER_RMS_TARGET_MPS:.2f} m/s]"
        )
        lines.append(
            f"  epochs used={residuals['epochs_used']} skipped={residuals['epochs_skipped']} "
            f"matched obs={residuals['matched_observations']}"
        )
    else:
        lines.append("pseudorange/Doppler residuals: unavailable")

    if report["warnings"]:
        lines.append("")
        lines.extend(f"warning: {warning}" for warning in report["warnings"])
    return "\n".join(lines)


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Evaluate UB482 #OBSVMA / #BESTVELA quality from a captured log (NO_TX)"
    )
    parser.add_argument("--replay", required=True, help="captured UB482 ASCII .nmea log")
    parser.add_argument("--truth", help="simulator truth.csv for velocity/residual scoring")
    parser.add_argument(
        "--sat-states",
        help="CSV with gps_week,gps_tow,system,prn,range_m,range_rate_mps (overrides truth geometry)",
    )
    parser.add_argument("--rinex", help="RINEX 2/3 navigation file for broadcast geometry")
    parser.add_argument("--json-out", help="write the machine-readable report here")
    parser.add_argument(
        "--no-crc",
        action="store_true",
        help="keep messages whose 32-bit CRC does not match",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    path = Path(args.replay)
    if not path.is_file():
        print(f"error: replay file not found: {path}", file=sys.stderr)
        return 2
    text = path.read_text(encoding="utf-8", errors="replace")
    log = parse_obsvma(text, verify_crc=not args.no_crc)
    if not log.epochs:
        print(f"error: no parsable #OBSVMA epoch in {path}", file=sys.stderr)
        return 2
    velocities = parse_bestvela(text)

    truth = None
    sat_states: dict[tuple[float, str, int], tuple[float, float]] = {}
    if args.truth:
        truth_path = Path(args.truth)
        if not truth_path.is_file():
            print(f"error: truth file not found: {truth_path}", file=sys.stderr)
            return 2
        truth = load_truth(truth_path)
    if args.sat_states:
        states_path = Path(args.sat_states)
        if not states_path.is_file():
            print(f"error: satellite-state file not found: {states_path}", file=sys.stderr)
            return 2
        sat_states = load_sat_states(states_path)
    elif truth is not None:
        sat_states = truth.satellites

    ephemerides: dict[tuple[str, int], list[Ephemeris]] = {}
    rinex_stats = None
    if args.rinex:
        nav_path = Path(args.rinex)
        if not nav_path.is_file():
            print(f"error: RINEX nav file not found: {nav_path}", file=sys.stderr)
            return 2
        ephemerides, rinex_stats = load_rinex_nav(nav_path)
        if args.sat_states:
            print("note: --sat-states takes precedence over --rinex geometry")
        elif sat_states:
            print("note: --rinex takes precedence over truth.csv satellite rows")
            sat_states = {}

    report = build_report(
        log,
        source=str(path),
        velocities=velocities,
        truth=truth,
        sat_states=sat_states,
        ephemerides=ephemerides,
        rinex_stats=rinex_stats,
    )
    print(format_report(report))
    if args.json_out:
        target = Path(args.json_out)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        print(f"report: {target}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
