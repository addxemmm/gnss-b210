#!/usr/bin/env python3
"""Probe the two bench receivers and turn their output into a pass/fail gate.

Two data sources are supported:

* ``ub482``  — the Unicore UB482 board exposes a 1 Hz NMEA stream on
  ``192.168.100.237:5001``.  We sample it, validate the NMEA checksums and
  report fix type, satellites, C/N0 and (optionally) the error against an
  expected WGS84 position.
* ``phone``  — GNSScope (``io.github.addxemmm.gnsscope``) writes NDJSON session
  logs under ``/sdcard/Android/data/io.github.addxemmm.gnsscope/files/logs``.
  We aggregate every ``type=state`` record: systems, frequencies, C/N0, fix.
  With ``--truth truth.csv`` the receiver fixes are compared against the
  simulator truth (position and speed) at the matching UTC epoch.

Examples
--------
    python3 receiver_probe.py ub482 --seconds 8
    python3 receiver_probe.py ub482 --expect-lat -1.2864 --expect-lon 36.8172
    python3 receiver_probe.py phone --log ./logs --per-session
    python3 receiver_probe.py phone --log ./logs --require BDS:1176.45 --min-cn0 25
    python3 receiver_probe.py phone --pull --serial e03e3272 --tag gps_l1_01
    python3 receiver_probe.py phone --pull --truth runs/.../truth.csv --json-out report.json

Exit code 0 means PASS, 1 means FAIL, 2 means usage/environment error.
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from bisect import bisect_left
from collections.abc import Iterable
from dataclasses import dataclass, field
from datetime import UTC, datetime
from pathlib import Path

WGS84_A = 6378137.0
WGS84_F = 1.0 / 298.257223563
WGS84_E2 = WGS84_F * (2.0 - WGS84_F)

UB482_HOST = "192.168.100.237"
UB482_PORT = 5001
UB482_CMD_PORT = 5002
PHONE_LOGS = "/sdcard/Android/data/io.github.addxemmm.gnsscope/files/logs"

TALKER_SYSTEM = {
    "GP": "GPS",
    "GL": "GLO",
    "GA": "GAL",
    "BD": "BDS",
    "GB": "BDS",
    "GQ": "QZS",
    "GI": "NAV",
    "GS": "SBA",
}


def _checksum(body: str) -> int:
    value = 0
    for char in body:
        value ^= ord(char)
    return value


def _lat(value: str, hemi: str) -> float | None:
    if not value or not hemi:
        return None
    deg = int(value[:2] if hemi in "NS" else value[:3])
    minutes = float(value[2:] if hemi in "NS" else value[3:])
    out = deg + minutes / 60.0
    return -out if hemi in "SW" else out


def _float(value: str) -> float | None:
    try:
        return float(value)
    except (TypeError, ValueError):
        return None


def _ecef(lat: float, lon: float, alt: float) -> tuple[float, float, float]:
    lat_r, lon_r = math.radians(lat), math.radians(lon)
    n = WGS84_A / math.sqrt(1.0 - WGS84_E2 * math.sin(lat_r) ** 2)
    x = (n + alt) * math.cos(lat_r) * math.cos(lon_r)
    y = (n + alt) * math.cos(lat_r) * math.sin(lon_r)
    z = (n * (1.0 - WGS84_E2) + alt) * math.sin(lat_r)
    return x, y, z


def enu_error(
    lat: float, lon: float, alt: float, ref_lat: float, ref_lon: float, ref_alt: float
) -> tuple[float, float, float, float]:
    """Return east/north/up and 3-D distance in metres."""
    x, y, z = _ecef(lat, lon, alt)
    rx, ry, rz = _ecef(ref_lat, ref_lon, ref_alt)
    dx, dy, dz = x - rx, y - ry, z - rz
    lat_r, lon_r = math.radians(ref_lat), math.radians(ref_lon)
    east = -math.sin(lon_r) * dx + math.cos(lon_r) * dy
    north = (
        -math.sin(lat_r) * math.cos(lon_r) * dx
        - math.sin(lat_r) * math.sin(lon_r) * dy
        + math.cos(lat_r) * dz
    )
    up = (
        math.cos(lat_r) * math.cos(lon_r) * dx
        + math.cos(lat_r) * math.sin(lon_r) * dy
        + math.sin(lat_r) * dz
    )
    return east, north, up, math.sqrt(east * east + north * north + up * up)


# --------------------------------------------------------------------------
# UB482 / NMEA
# --------------------------------------------------------------------------


@dataclass
class NmeaSummary:
    seconds: float = 0.0
    lines: int = 0
    bad_checksum: int = 0
    talkers: set[str] = field(default_factory=set)
    sentences: dict[str, int] = field(default_factory=dict)
    utc: str | None = None
    fix_quality: int = 0
    fix_type: int = 0
    used: int = 0
    hdop: float | None = None
    lat: float | None = None
    lon: float | None = None
    alt: float | None = None
    gsv: dict[str, set[int]] = field(default_factory=dict)
    cn0: list[float] = field(default_factory=list)
    gst_rms: float | None = None
    rmc_status: str | None = None

    @property
    def visible(self) -> int:
        return sum(len(prns) for prns in self.gsv.values())

    @property
    def cn0_max(self) -> float | None:
        return max(self.cn0) if self.cn0 else None

    @property
    def cn0_avg(self) -> float | None:
        return sum(self.cn0) / len(self.cn0) if self.cn0 else None


def summarize_nmea(text: str, seconds: float) -> NmeaSummary:
    summary = NmeaSummary(seconds=seconds)
    for raw in text.replace("\r", "\n").split("\n"):
        line = raw.strip()
        if not line.startswith("$"):
            continue
        lower_line = line.lower()
        if lower_line.startswith(("$command,", "$devicename,")):
            continue
        body, _, checksum = line[1:].partition("*")
        if checksum:
            try:
                expected = int(checksum[:2], 16)
            except ValueError:
                summary.bad_checksum += 1
                continue
            if _checksum(body) != expected:
                summary.bad_checksum += 1
                continue
        summary.lines += 1
        fields = body.split(",")
        kind = fields[0]
        summary.sentences[kind] = summary.sentences.get(kind, 0) + 1
        talker = kind[:2]
        summary.talkers.add(talker)
        if kind.endswith("GGA") and len(fields) > 9:
            summary.utc = fields[1] or summary.utc
            quality = _float(fields[6])
            q = int(quality) if quality is not None else 0
            summary.fix_quality = max(summary.fix_quality, q)
            used = _float(fields[7])
            if used is not None:
                summary.used = max(summary.used, int(used))
            lat = _lat(fields[2], fields[3])
            lon = _lat(fields[4], fields[5])
            alt = _float(fields[9])
            if q >= 1 or (summary.lat is None and lat is not None):
                summary.lat = lat if lat is not None else summary.lat
                summary.lon = lon if lon is not None else summary.lon
                summary.alt = alt if alt is not None else summary.alt
            hdop = _float(fields[8])
            summary.hdop = hdop if hdop is not None else summary.hdop
        elif kind.endswith("GSA") and len(fields) > 2:
            fix = _float(fields[2])
            if fix is not None:
                summary.fix_type = max(summary.fix_type, int(fix))
            # mode, fix, 12 x PRN, PDOP, HDOP, VDOP
            hdop = _float(fields[-2]) if len(fields) >= 4 else None
            summary.hdop = hdop if hdop is not None else summary.hdop
        elif kind.endswith("GSV") and len(fields) >= 4:
            system = TALKER_SYSTEM.get(talker, talker)
            bucket = summary.gsv.setdefault(system, set())
            for index in range(4, len(fields) - 3, 4):
                prn = _float(fields[index])
                if prn is not None:
                    bucket.add(int(prn))
                cn0 = _float(fields[index + 3]) if index + 3 < len(fields) else None
                if cn0 is not None and 0.0 < cn0 <= 99.0:
                    summary.cn0.append(cn0)
        elif kind.endswith("GST") and len(fields) > 2:
            # time, RMS, sigma-major, sigma-minor, orientation, lat, lon, alt
            rms = _float(fields[2])
            summary.gst_rms = rms if rms is not None else summary.gst_rms
        elif kind.endswith("RMC") and len(fields) > 2:
            summary.rmc_status = fields[2] or summary.rmc_status
    return summary


def query_ub482(host: str, port: int, command: str, wait: float = 2.0) -> list[str]:
    """Send one Unicore ASCII command and return the ``#...`` response lines."""
    sock = socket.create_connection((host, port), timeout=4.0)
    sock.settimeout(0.4)
    try:
        drain_until = time.monotonic() + 0.8
        while time.monotonic() < drain_until:
            try:
                sock.recv(4096)
            except TimeoutError:
                continue
            except OSError:
                break
        sock.sendall((command + "\r\n").encode("ascii"))
        buf = b""
        end = time.monotonic() + wait
        while time.monotonic() < end:
            try:
                chunk = sock.recv(8192)
            except TimeoutError:
                continue
            except OSError:
                break
            if not chunk:
                break
            buf += chunk
    finally:
        sock.close()
    return [
        line.strip()
        for line in buf.decode("ascii", "replace").replace("\r", "\n").split("\n")
        if line.strip().startswith("#")
    ]


def check_antenna(host: str, port: int) -> bool | None:
    """Return True when at least one antenna input is ON, False when all OFF."""
    try:
        lines = query_ub482(host, port, "ANTENNAA")
    except OSError as exc:
        print(f"antenna: query failed ({exc})")
        return None
    for line in lines:
        if not line.startswith("#ANTENNAA"):
            continue
        payload = line.split(";", 1)[-1]
        states = [part.strip().upper() for part in payload.split(",")[:3]]
        print(f"antenna: {', '.join(states)} (ANT1/ANT2/ANT3)")
        return any(state.startswith("ON") for state in states)
    print("antenna: no ANTENNAA response")
    return None


def parse_unicore_diagnostics(text: str) -> dict:
    """Extract #ANTENNAA, #BESTPOSA, #OBSVMA, and #*EPHEMA summaries."""
    antenna: list[str] | None = None
    bestpos: dict | None = None
    obsvma_max = 0
    ephem_prns: dict[str, set[str]] = {
        "GPS": set(),
        "BDS": set(),
        "GAL": set(),
        "GLO": set(),
        "QZS": set(),
    }
    ephem_prefixes = {
        "#GPSEPHEMA": "GPS",
        "#BDSEPHEMA": "BDS",
        "#GALEPHEMA": "GAL",
        "#GLOEPHEMA": "GLO",
        "#QZSEPHEMA": "QZS",
    }

    for raw in text.replace("\r", "\n").split("\n"):
        line = raw.strip()
        if not line.startswith("#") or ";" not in line:
            continue
        header, _, rest = line.partition(";")
        payload = rest.split("*", 1)[0]
        fields = [item.strip() for item in payload.split(",")]
        tag = header.split(",", 1)[0].upper()

        if tag == "#ANTENNAA" and len(fields) >= 3:
            antenna = [item.upper() for item in fields[:3]]
        elif tag == "#BESTPOSA" and len(fields) >= 5:
            svs = _float(fields[13]) if len(fields) > 13 else None
            soln_svs = _float(fields[14]) if len(fields) > 14 else None
            bestpos = {
                "sol_stat": fields[0],
                "pos_type": fields[1],
                "lat": _float(fields[2]),
                "lon": _float(fields[3]),
                "hgt": _float(fields[4]),
                "svs": int(svs) if svs is not None else None,
                "soln_svs": int(soln_svs) if soln_svs is not None else None,
            }
        elif tag == "#OBSVMA" and fields and fields[0]:
            cnt = _float(fields[0])
            if cnt is not None:
                obsvma_max = max(obsvma_max, int(cnt))
        elif tag in ephem_prefixes and fields and fields[0]:
            sys_key = ephem_prefixes[tag]
            if tag == "#GPSEPHEMA":
                prn_val = _float(fields[0])
                if prn_val is not None and int(prn_val) >= 33:
                    sys_key = "QZS"
            ephem_prns[sys_key].add(fields[0])

    return {
        "antenna": antenna,
        "bestpos": bestpos,
        "obsvma_max": obsvma_max,
        "ephem_counts": {k: len(v) for k, v in ephem_prns.items()},
    }


def read_ub482_serial(
    port: str,
    baud: int,
    seconds: float,
    cold_reset: bool = False,
    query_ephem: bool = True,
) -> tuple[str, float]:
    """Read UB482 NMEA + Unicore ASCII logs from a local serial port."""
    try:
        import serial  # type: ignore[import-untyped]
    except ImportError as exc:
        raise SystemExit("pyserial is required for --serial mode (pip install pyserial)") from exc

    try:
        ser = serial.Serial(port, baud, timeout=0.25, write_timeout=1.0)
    except Exception as exc:
        raise SystemExit(f"open serial {port}@{baud} failed: {exc}") from exc

    chunks: list[bytes] = []
    try:
        ser.reset_input_buffer()
        if cold_reset:
            # Clear cached NVM ephemeris/clock without erasing saved config (never freset).
            ser.write(b"reset\r\n")
            ser.flush()
            time.sleep(5.0)
            ser.reset_input_buffer()
            ser.write(b"OBSVMA COM1 1\r\n")
            ser.flush()

        started = time.monotonic()
        deadline = started + max(0.5, seconds)
        while time.monotonic() < deadline:
            data = ser.read(4096)
            if data:
                chunks.append(data)
        elapsed = time.monotonic() - started

        if query_ephem:
            cmds = [
                "ANTENNAA",
                "BESTPOSA",
                "GPSEPHEMA",
                "BDSEPHEMA",
                "GALEPHEMA",
                "GLOEPHEMA",
                "QZSEPHEMA",
            ]
            for cmd in cmds:
                ser.write((cmd + "\r\n").encode("ascii"))
                ser.flush()
                q_end = time.monotonic() + 1.3
                while time.monotonic() < q_end:
                    data = ser.read(4096)
                    if data:
                        chunks.append(data)
    finally:
        ser.close()

    return b"".join(chunks).decode("ascii", "replace"), elapsed


def read_ub482(
    host: str, port: int, seconds: float, retries: int = 5
) -> tuple[str, float]:
    """Read the NMEA stream, reconnecting if the peer drops the socket.

    The UB482 network bridge closes idle/overloaded TCP sessions, so a capture
    has to keep reconnecting until the wall-clock deadline instead of stopping
    at the first EOF.
    """
    started = time.monotonic()
    deadline = started + seconds
    chunks: list[bytes] = []
    failures = 0
    while time.monotonic() < deadline:
        try:
            sock = socket.create_connection((host, port), timeout=4.0)
        except OSError as exc:
            failures += 1
            if failures >= retries:
                raise SystemExit(f"connect {host}:{port} failed: {exc}") from exc
            time.sleep(0.5)
            continue
        failures = 0
        sock.settimeout(0.5)
        try:
            while time.monotonic() < deadline:
                try:
                    chunk = sock.recv(8192)
                except TimeoutError:
                    continue
                except OSError:
                    break
                if not chunk:
                    break
                chunks.append(chunk)
        finally:
            sock.close()
        time.sleep(0.05)
    return b"".join(chunks).decode("ascii", "replace"), time.monotonic() - started


def cmd_ub482(args: argparse.Namespace) -> int:
    antenna_ok = None
    if args.serial:
        source = f"serial:{args.serial}@{args.baud}"
        text, elapsed = read_ub482_serial(
            args.serial,
            args.baud,
            args.seconds,
            cold_reset=args.cold_reset,
            query_ephem=True,
        )
    else:
        source = f"{args.host}:{args.port}"
        if not args.no_antenna:
            antenna_ok = check_antenna(args.host, args.cmd_port)
            if antenna_ok is False:
                print("WARNING: all antenna inputs are OFF; no RF can reach the receiver")
        text, elapsed = read_ub482(args.host, args.port, args.seconds)

    summary = summarize_nmea(text, elapsed)
    diag = parse_unicore_diagnostics(text)
    if args.serial and diag["antenna"] is not None:
        states = diag["antenna"]
        print(f"antenna: {', '.join(states)} (ANT1/ANT2/ANT3)")
        antenna_ok = any(state.startswith("ON") for state in states)

    if args.save:
        save_path = Path(args.save)
        save_path.parent.mkdir(parents=True, exist_ok=True)
        save_path.write_text(text, encoding="utf-8")
    print(
        f"UB482 {source}  sampled {elapsed:.1f}s  "
        f"lines={summary.lines}  bad_checksum={summary.bad_checksum}"
    )
    print(
        f"UTC={summary.utc or '-'}  GGA quality={summary.fix_quality}  "
        f"GSA fix={summary.fix_type}  used={summary.used}  "
        f"visible={summary.visible}  HDOP={summary.hdop if summary.hdop is not None else '-'}  "
        f"RMC={summary.rmc_status or '-'}"
    )
    if diag["bestpos"] or diag["obsvma_max"] or any(diag["ephem_counts"].values()):
        bp = diag["bestpos"]
        bp_str = (
            f"{bp['sol_stat']}/{bp['pos_type']} (svs={bp['svs']}, soln={bp['soln_svs']})"
            if bp
            else "-"
        )
        ep_str = ", ".join(f"{k}={v}" for k, v in diag["ephem_counts"].items())
        print(f"Unicore: BESTPOSA={bp_str}  OBSVMA_max={diag['obsvma_max']}  ephem=[{ep_str}]")

    if summary.lat is not None and summary.lon is not None:
        print(
            f"position={summary.lat:.8f},{summary.lon:.8f},"
            f"{summary.alt if summary.alt is not None else 0.0:.2f} m"
        )
    gsv = ", ".join(
        f"{system}={len(prns)}" for system, prns in sorted(summary.gsv.items())
    )
    print(f"GSV satellites: {gsv or 'none'}")
    if summary.cn0:
        print(
            f"C/N0: max={summary.cn0_max:.1f} avg={summary.cn0_avg:.1f} n={len(summary.cn0)} dB-Hz"
        )
    if summary.gst_rms is not None:
        print(f"GST RMS={summary.gst_rms:.2f} m")
    print(
        f"sentences: {', '.join(f'{k}x{v}' for k, v in sorted(summary.sentences.items()))}"
    )

    has_fix = summary.fix_type >= 2 or (
        summary.fix_type == 0 and summary.fix_quality >= 1
    )
    passed = has_fix and summary.used >= 4
    if args.require_antenna and antenna_ok is False:
        passed = False
    error_report: dict | None = None
    if args.expect_lat is not None and args.expect_lon is not None:
        if summary.lat is None or summary.lon is None or not has_fix:
            print("expected position given, but the receiver has no 2-D/3-D fix")
            passed = False
        else:
            east, north, up, dist = enu_error(
                summary.lat,
                summary.lon,
                summary.alt or 0.0,
                args.expect_lat,
                args.expect_lon,
                args.expect_alt,
            )
            error_report = {
                "east_m": round(east, 2),
                "north_m": round(north, 2),
                "up_m": round(up, 2),
                "error_3d_m": round(dist, 2),
                "tolerance_m": args.tolerance_m,
            }
            print(
                f"error: E {east:+.1f} m  N {north:+.1f} m  U {up:+.1f} m  "
                f"3D {dist:.1f} m (tolerance {args.tolerance_m:.1f})"
            )
            passed = passed and dist <= args.tolerance_m
    if args.min_cn0 is not None:
        cmax = summary.cn0_max
        cn0_ok = bool(cmax and cmax >= args.min_cn0)
        print(f"min C/N0 {args.min_cn0:.1f} dB-Hz: {'ok' if cn0_ok else 'FAIL'}")
        passed = passed and cn0_ok

    if args.json_out:
        report = {
            "passed": passed,
            "source": source,
            "cold_reset": bool(getattr(args, "cold_reset", False)),
            "elapsed_s": round(elapsed, 2),
            "nmea": {
                "lines": summary.lines,
                "bad_checksum": summary.bad_checksum,
                "utc": summary.utc,
                "fix_quality": summary.fix_quality,
                "fix_type": summary.fix_type,
                "used": summary.used,
                "visible": summary.visible,
                "hdop": summary.hdop,
                "rmc_status": summary.rmc_status,
                "lat": summary.lat,
                "lon": summary.lon,
                "alt": summary.alt,
                "gsv": {k: sorted(v) for k, v in summary.gsv.items()},
                "cn0_max": summary.cn0_max,
                "cn0_avg": summary.cn0_avg,
                "gst_rms": summary.gst_rms,
            },
            "unicore": diag,
            "error": error_report,
        }
        target = Path(args.json_out)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        print(f"report: {target}")

    print("RESULT:", "PASS" if passed else "FAIL")
    return 0 if passed else 1


# --------------------------------------------------------------------------
# Phone / GNSScope NDJSON
# --------------------------------------------------------------------------


@dataclass(frozen=True)
class PhoneFix:
    utc: datetime | None
    lat: float
    lon: float
    alt: float
    speed_mps: float | None


@dataclass
class PhoneStats:
    sessions: int = 0
    states: int = 0
    first_utc: str | None = None
    last_utc: str | None = None
    max_fix: int = 0
    max_used: int = 0
    max_visible: int = 0
    max_location_fix: bool = False
    max_gga_fix: bool = False
    systems: dict[str, dict[str, int]] = field(default_factory=dict)
    bands: dict[tuple[str, float], dict[str, float | int]] = field(default_factory=dict)
    last_fix: tuple[float, float, float, str] | None = None
    last_fix_at: datetime | None = None
    cn0_max: float = 0.0
    fix_samples: list[PhoneFix] = field(default_factory=list)

    def add_state(self, state: dict) -> None:
        self.states += 1
        utc = state.get("utc")
        self.first_utc = self.first_utc or utc
        self.last_utc = utc or self.last_utc
        fix = state.get("fix")
        if isinstance(fix, int):
            self.max_fix = max(self.max_fix, fix)
        used = state.get("used")
        if isinstance(used, int):
            self.max_used = max(self.max_used, used)
        visible = state.get("visible")
        if isinstance(visible, int):
            self.max_visible = max(self.max_visible, visible)
        location_fix = state.get("location_fix")
        gga_fix = state.get("gga_fix")
        if isinstance(location_fix, bool):
            self.max_location_fix = self.max_location_fix or location_fix
        if isinstance(gga_fix, bool):
            self.max_gga_fix = self.max_gga_fix or gga_fix
        cn0 = state.get("cn0_max")
        if isinstance(cn0, (int, float)):
            self.cn0_max = max(self.cn0_max, float(cn0))
        for name, values in (state.get("systems") or {}).items():
            slot = self.systems.setdefault(name, {"visible": 0, "used": 0})
            slot["visible"] = max(slot["visible"], int(values.get("visible") or 0))
            slot["used"] = max(slot["used"], int(values.get("used") or 0))
        for sat in state.get("satellites") or []:
            system = str(sat.get("sys") or "?")
            prn = int(sat.get("prn") or 0)
            primary_freq = round(float(sat.get("freq_mhz") or 0.0), 3)
            primary_cn0 = float(sat.get("cn0") or 0.0)
            signals = sat.get("signals") or []
            observed: list[tuple[float, float]] = []
            for sig in signals:
                freq = round(float(sig.get("freq_mhz") or 0.0), 3)
                sig_cn0 = float(sig.get("cn0") or 0.0)
                if freq > 0:
                    observed.append((freq, sig_cn0))
            if not observed:
                observed.append((primary_freq, primary_cn0))
            for index, (freq, sig_cn0) in enumerate(observed):
                band = self.bands.setdefault(
                    (system, freq),
                    {
                        "seen": 0,
                        "used": 0,
                        "eph": 0,
                        "alm": 0,
                        "max_cn0": 0.0,
                        "prns": set(),
                    },
                )
                band["seen"] = int(band["seen"]) + 1
                if sat.get("used"):
                    band["used"] = int(band["used"]) + 1
                if index == 0:
                    if sat.get("eph"):
                        band["eph"] = int(band["eph"]) + 1
                    if sat.get("alm"):
                        band["alm"] = int(band["alm"]) + 1
                band["max_cn0"] = max(float(band["max_cn0"]), sig_cn0)
                band["prns"].add(prn)  # type: ignore[union-attr]
        location = state.get("location") or {}
        has_location = (
            location.get("lat") is not None and location.get("lon") is not None
        )
        if has_location:
            valid = (
                bool(location_fix)
                or bool(gga_fix)
                or (isinstance(fix, int) and fix >= 2)
            )
            if valid:
                lat = float(location["lat"])
                lon = float(location["lon"])
                alt = float(location.get("alt_m") or 0.0)
                speed = state.get("speed_mps")
                if not isinstance(speed, (int, float)):
                    speed = location.get("speed_mps")
                speed_value = float(speed) if isinstance(speed, (int, float)) else None
                when_text = location.get("time_utc") or state.get("nmea_utc") or utc
                self.last_fix = (lat, lon, alt, str(when_text or ""))
                self.last_fix_at = _parse_utc(str(when_text or ""))
                self.fix_samples.append(
                    PhoneFix(
                        utc=_parse_utc(str(when_text or "")) or _parse_utc(utc),
                        lat=lat,
                        lon=lon,
                        alt=alt,
                        speed_mps=speed_value,
                    )
                )


def _parse_utc(value: str | None) -> datetime | None:
    if not value:
        return None
    text = value.strip().replace(" UTC", "").replace("Z", "+00:00")
    try:
        parsed = datetime.fromisoformat(text)
    except ValueError:
        return None
    return parsed.replace(tzinfo=parsed.tzinfo or UTC)


@dataclass(frozen=True)
class TruthSample:
    utc: datetime
    lat: float
    lon: float
    alt: float
    ve: float
    vn: float
    vu: float

    @property
    def speed_mps(self) -> float:
        return math.sqrt(self.ve * self.ve + self.vn * self.vn + self.vu * self.vu)


@dataclass
class TruthSeries:
    samples: list[TruthSample]
    stamps: list[datetime]

    @classmethod
    def load(cls, path: str | Path) -> TruthSeries:
        source = Path(path)
        if not source.is_file():
            raise SystemExit(f"truth file not found: {source}")
        unique: dict[datetime, TruthSample] = {}
        with source.open(encoding="utf-8", newline="") as handle:
            reader = csv.DictReader(handle)
            fields = set(reader.fieldnames or [])
            required = {"utc", "lat_deg", "lon_deg", "alt_m"}
            missing = required - fields
            if missing:
                raise SystemExit(
                    f"truth file missing columns: {', '.join(sorted(missing))}"
                )
            for row in reader:
                when = _parse_utc(row.get("utc"))
                if when is None or when in unique:
                    continue
                try:
                    unique[when] = TruthSample(
                        utc=when,
                        lat=float(row["lat_deg"]),
                        lon=float(row["lon_deg"]),
                        alt=float(row.get("alt_m") or 0.0),
                        ve=float(row.get("ve_mps") or 0.0),
                        vn=float(row.get("vn_mps") or 0.0),
                        vu=float(row.get("vu_mps") or 0.0),
                    )
                except (TypeError, ValueError):
                    continue
        if not unique:
            raise SystemExit(f"no valid truth epochs in {source}")
        samples = [unique[stamp] for stamp in sorted(unique)]
        return cls(samples=samples, stamps=[sample.utc for sample in samples])

    def at(self, when: datetime | None, max_delta_s: float = 2.0) -> TruthSample | None:
        if when is None or not self.samples:
            return None
        index = bisect_left(self.stamps, when)
        best: TruthSample | None = None
        best_delta = max_delta_s
        for candidate in (index - 1, index):
            if 0 <= candidate < len(self.samples):
                sample = self.samples[candidate]
                delta = abs((sample.utc - when).total_seconds())
                if delta <= best_delta:
                    best = sample
                    best_delta = delta
        return best


def compare_truth(
    stats: PhoneStats,
    series: TruthSeries,
    tolerance_m: float,
    speed_tolerance_mps: float,
) -> dict:
    matched = 0
    errors: list[tuple[float, float, float, float, float]] = []
    speed_errors: list[float] = []
    last: dict | None = None
    for fix in stats.fix_samples:
        truth = series.at(fix.utc)
        if truth is None:
            continue
        east, north, up, dist3d = enu_error(
            fix.lat, fix.lon, fix.alt, truth.lat, truth.lon, truth.alt
        )
        horizontal = math.hypot(east, north)
        errors.append((east, north, up, dist3d, horizontal))
        if fix.speed_mps is not None:
            speed_errors.append(fix.speed_mps - truth.speed_mps)
        matched += 1
        last = {
            "utc": truth.utc.isoformat(),
            "east_m": east,
            "north_m": north,
            "up_m": up,
            "horizontal_m": horizontal,
            "distance_3d_m": dist3d,
            "speed_error_mps": speed_errors[-1] if speed_errors else None,
        }
    summary: dict = {
        "matched": matched,
        "tolerance_m": tolerance_m,
        "speed_tolerance_mps": speed_tolerance_mps,
    }
    if errors:
        summary.update(
            {
                "last_horizontal_m": errors[-1][4],
                "last_3d_m": errors[-1][3],
                "max_horizontal_m": max(item[4] for item in errors),
                "max_3d_m": max(item[3] for item in errors),
            }
        )
    if speed_errors:
        summary.update(
            {
                "last_speed_error_mps": speed_errors[-1],
                "max_speed_error_mps": max(abs(item) for item in speed_errors),
            }
        )
    summary["last"] = last
    return summary


def phone_files(paths: Iterable[str], latest: int | None = None) -> list[Path]:
    files: list[Path] = []
    for item in paths:
        path = Path(item)
        if path.is_dir():
            files.extend(sorted(path.glob("*.ndjson")))
        elif path.is_file():
            files.append(path)
        else:
            raise SystemExit(f"no such log: {path}")
    if not files:
        raise SystemExit("no *.ndjson logs found")
    if latest is not None:
        files = sorted(files, key=lambda p: p.stat().st_mtime)[-latest:]
    return files


def pull_phone_logs(serial: str | None) -> Path:
    if shutil.which("adb") is None:
        raise SystemExit("adb not found in PATH")
    target = Path(tempfile.mkdtemp(prefix="gnsscope_"))
    cmd = ["adb"]
    if serial:
        cmd += ["-s", serial]
    cmd += ["pull", PHONE_LOGS, str(target)]
    proc = subprocess.run(
        cmd, check=False, capture_output=True, encoding="utf-8", errors="replace"
    )
    if proc.returncode != 0:
        raise SystemExit(f"adb pull failed: {proc.stderr.strip()}")
    if proc.stdout.strip():
        print(proc.stdout.strip().splitlines()[-1])
    return target / "logs"


def _band_report(stats: PhoneStats) -> list[dict]:
    report = []
    for (system, freq), values in sorted(stats.bands.items()):
        report.append(
            {
                "system": system,
                "freq_mhz": freq,
                "seen": int(values["seen"]),
                "used": int(values["used"]),
                "eph": int(values["eph"]),
                "alm": int(values["alm"]),
                "max_cn0": float(values["max_cn0"]),
                "prns": len(values["prns"]),
            }
        )
    return report


def cmd_phone(args: argparse.Namespace) -> int:
    stats = PhoneStats()
    files: list[Path]
    if args.pull:
        files = phone_files([str(pull_phone_logs(args.serial))], args.latest)
    else:
        files = phone_files(args.log or [], args.latest)
    since = _parse_utc(args.since) if args.since else None
    tags_seen: set[str] = set()
    used_files: list[str] = []
    skipped_files: list[str] = []
    for path in files:
        stats.sessions += 1
        before = stats.states
        session_ok = args.tag is None
        file_tag = ""
        with path.open(encoding="utf-8", errors="replace") as handle:
            for line in handle:
                line = line.strip()
                if not line:
                    continue
                try:
                    record = json.loads(line)
                except json.JSONDecodeError:
                    continue
                kind = record.get("type")
                if kind == "session_start":
                    file_tag = str(record.get("tag") or "")
                    tags_seen.add(file_tag)
                    session_ok = args.tag is None or file_tag == args.tag
                    continue
                if kind != "state":
                    continue
                if not session_ok:
                    continue
                if args.tag is not None:
                    state_tag = record.get("tag")
                    if state_tag not in (None, args.tag):
                        continue
                if since is not None:
                    stamp = _parse_utc(record.get("utc"))
                    if stamp is not None and stamp < since:
                        continue
                stats.add_state(record)
        added = stats.states - before
        if added:
            used_files.append(path.name)
        else:
            skipped_files.append(path.name)
        if args.per_session:
            print(
                f"session {path.name}: states={added}"
                + (f" tag={file_tag}" if file_tag else "")
                + ("" if added else " (skipped)")
            )

    print(
        f"GNSScope logs: {len(used_files)} used / {len(files)} session(s), "
        f"{stats.states} state records, {stats.first_utc} -> {stats.last_utc}"
    )
    if args.tag is not None:
        print(
            f"tag filter: {args.tag}  seen tags: {', '.join(sorted(tags_seen)) or 'none'}"
        )
    valid_fix = stats.max_location_fix or stats.max_gga_fix or stats.max_fix >= 2
    print(
        f"fix max={stats.max_fix}  location_fix={stats.max_location_fix}  "
        f"gga_fix={stats.max_gga_fix}  used max={stats.max_used}  "
        f"visible max={stats.max_visible}  C/N0 max={stats.cn0_max:.1f} dB-Hz"
    )
    systems = ", ".join(
        f"{name} {values['used']}/{values['visible']} used/visible"
        for name, values in sorted(stats.systems.items())
    )
    print(f"systems: {systems or 'none'}")
    if stats.bands:
        print("bands (sys, freq, seen, used, max C/N0, distinct PRN):")
        for (system, freq), values in sorted(stats.bands.items()):
            print(
                f"  {system:4} {freq:9.3f} MHz  seen={int(values['seen']):6d}  "
                f"used={int(values['used']):5d}  eph={int(values['eph']):5d}  "
                f"max={float(values['max_cn0']):5.1f}  prns={len(values['prns'])}"
            )
    if stats.last_fix:
        lat, lon, alt, when = stats.last_fix
        print(f"last 2D/3D fix: {lat:.8f},{lon:.8f},{alt:.1f} m @ {when}")

    if args.band_only:
        passed = bool(stats.bands)
    else:
        passed = valid_fix and stats.max_used >= args.min_used

    if args.expect_lat is not None and args.expect_lon is not None:
        if stats.last_fix is None:
            print("expected position given, but no 2-D/3-D fix in the logs")
            passed = False
        else:
            lat, lon, alt, _ = stats.last_fix
            east, north, up, dist = enu_error(
                lat, lon, alt, args.expect_lat, args.expect_lon, args.expect_alt
            )
            print(
                f"error: E {east:+.1f} m  N {north:+.1f} m  U {up:+.1f} m  "
                f"3D {dist:.1f} m (tolerance {args.tolerance_m:.1f})"
            )
            passed = passed and dist <= args.tolerance_m

    requirements: list[dict] = []
    for requirement in args.require or []:
        try:
            system, freq_text = requirement.split(":", 1)
            wanted = round(float(freq_text), 3)
        except ValueError:
            raise SystemExit(
                f"bad --require {requirement!r}, expected SYS:FREQ"
            ) from None
        match = [
            values
            for (name, freq), values in stats.bands.items()
            if name == system and abs(freq - wanted) < 0.01
        ]
        if not match:
            print(f"required band {system} {wanted:.3f} MHz: NOT SEEN")
            requirements.append(
                {"system": system, "freq_mhz": wanted, "seen": False, "ok": False}
            )
            passed = False
            continue
        values = match[0]
        ok = float(values["max_cn0"]) >= (args.min_cn0 or 0.0)
        print(
            f"required band {system} {wanted:.3f} MHz: seen={int(values['seen'])}, "
            f"max C/N0={float(values['max_cn0']):.1f} dB-Hz -> {'ok' if ok else 'FAIL'}"
        )
        requirements.append(
            {
                "system": system,
                "freq_mhz": wanted,
                "seen": True,
                "max_cn0": float(values["max_cn0"]),
                "ok": ok,
            }
        )
        passed = passed and ok

    eph_requirements: list[dict] = []
    for system in args.require_eph or []:
        matches = [
            (freq, values)
            for (name, freq), values in stats.bands.items()
            if name == system and int(values["eph"]) > 0
        ]
        if not matches:
            print(f"required ephemeris {system}: NOT DECODED")
            eph_requirements.append({"system": system, "ok": False, "prns": 0})
            passed = False
            continue
        prns = set()
        max_eph = 0
        for _freq, values in matches:
            prns.update(values["prns"])
            max_eph = max(max_eph, int(values["eph"]))
        print(
            f"required ephemeris {system}: eph={max_eph} records, "
            f"{len(prns)} distinct PRN(s) -> ok"
        )
        eph_requirements.append({"system": system, "ok": True, "prns": len(prns)})

    truth_summary: dict | None = None
    if args.truth:
        series = TruthSeries.load(args.truth)
        truth_summary = compare_truth(
            stats, series, args.truth_tolerance_m, args.truth_speed_tolerance_mps
        )
        print(
            f"truth: matched {truth_summary['matched']} fix epoch(s); "
            f"last horizontal {truth_summary.get('last_horizontal_m', float('nan')):.1f} m, "
            f"3D {truth_summary.get('last_3d_m', float('nan')):.1f} m, "
            f"speed err {truth_summary.get('last_speed_error_mps', float('nan')):+.2f} m/s"
        )
        if truth_summary["matched"] == 0:
            print("truth: no receiver fix time matched a truth epoch")
            passed = False
        else:
            passed = (
                passed and truth_summary["last_horizontal_m"] <= args.truth_tolerance_m
            )
            if "last_speed_error_mps" in truth_summary:
                passed = (
                    passed
                    and abs(truth_summary["last_speed_error_mps"])
                    <= args.truth_speed_tolerance_mps
                )

    report = {
        "passed": passed,
        "tag": args.tag,
        "tags_seen": sorted(tags_seen),
        "sessions": len(files),
        "used_sessions": used_files,
        "skipped_sessions": skipped_files,
        "states": stats.states,
        "first_utc": stats.first_utc,
        "last_utc": stats.last_utc,
        "fix": {
            "max": stats.max_fix,
            "location_fix": stats.max_location_fix,
            "gga_fix": stats.max_gga_fix,
            "used_max": stats.max_used,
            "visible_max": stats.max_visible,
            "cn0_max": stats.cn0_max,
        },
        "systems": stats.systems,
        "bands": _band_report(stats),
        "last_fix": (
            {
                "lat": stats.last_fix[0],
                "lon": stats.last_fix[1],
                "alt_m": stats.last_fix[2],
                "time_utc": stats.last_fix[3],
            }
            if stats.last_fix
            else None
        ),
        "requirements": requirements,
        "eph_requirements": eph_requirements,
        "truth": truth_summary,
    }
    if args.json_out:
        target = Path(args.json_out)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        print(f"report: {target}")
    print("RESULT:", "PASS" if passed else "FAIL")
    return 0 if passed else 1


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = parser.add_subparsers(dest="command", required=True)

    ub = sub.add_parser("ub482", help="sample the UB482 NMEA TCP or local serial stream")
    ub.add_argument("--host", default=UB482_HOST)
    ub.add_argument("--port", type=int, default=UB482_PORT)
    ub.add_argument("--cmd-port", type=int, default=UB482_CMD_PORT)
    ub.add_argument("--serial", help="local serial port instead of TCP, e.g. COM5")
    ub.add_argument("--baud", type=int, default=115200, help="serial baud rate")
    ub.add_argument(
        "--cold-reset",
        action="store_true",
        help="send non-destructive 'reset' over serial before sampling",
    )
    ub.add_argument("--no-antenna", action="store_true", help="skip the ANTENNAA check")
    ub.add_argument(
        "--require-antenna",
        action="store_true",
        help="fail when ANTENNAA reports all inputs OFF (conducted setups may legitimately be OFF)",
    )
    ub.add_argument("--seconds", type=float, default=8.0)
    ub.add_argument("--save", help="write the raw capture to this file")
    ub.add_argument("--json-out", help="write a machine-readable report to this path")
    ub.add_argument("--expect-lat", type=float)
    ub.add_argument("--expect-lon", type=float)
    ub.add_argument("--expect-alt", type=float, default=0.0)
    ub.add_argument("--tolerance-m", type=float, default=30.0)
    ub.add_argument("--min-cn0", type=float)
    ub.set_defaults(func=cmd_ub482)

    phone = sub.add_parser("phone", help="summarise GNSScope NDJSON session logs")
    phone.add_argument(
        "--log", nargs="*", help="one or more *.ndjson files or directories"
    )
    phone.add_argument(
        "--pull", action="store_true", help="adb pull the phone logs first"
    )
    phone.add_argument(
        "--serial", help="adb serial (default: the only attached device)"
    )
    phone.add_argument("--per-session", action="store_true")
    phone.add_argument("--latest", type=int, help="only the N newest session files")
    phone.add_argument("--since", help="ignore states older than this UTC time")
    phone.add_argument("--tag", help="only sessions whose session_start tag matches")
    phone.add_argument(
        "--min-used",
        type=int,
        default=4,
        help="minimum satellites used in fix (default 4)",
    )
    phone.add_argument(
        "--band-only",
        action="store_true",
        help="pass on band visibility/C-N0 without requiring a position fix (L5 style checks)",
    )
    phone.add_argument("--expect-lat", type=float)
    phone.add_argument("--expect-lon", type=float)
    phone.add_argument("--expect-alt", type=float, default=0.0)
    phone.add_argument("--tolerance-m", type=float, default=30.0)
    phone.add_argument(
        "--truth", help="truth.csv from the transmitter run for time-matched comparison"
    )
    phone.add_argument("--truth-tolerance-m", type=float, default=50.0)
    phone.add_argument("--truth-speed-tolerance-mps", type=float, default=2.0)
    phone.add_argument(
        "--json-out", help="write a machine-readable report to this path"
    )
    phone.add_argument(
        "--require",
        action="append",
        metavar="SYS:FREQ",
        help="require a constellation/frequency to be seen, e.g. BDS:1176.45",
    )
    phone.add_argument(
        "--require-eph",
        action="append",
        metavar="SYS",
        help="require decoded ephemeris for a constellation, e.g. QZS",
    )
    phone.add_argument("--min-cn0", type=float)
    phone.set_defaults(func=cmd_phone)
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    return int(args.func(args))


if __name__ == "__main__":
    sys.exit(main())
