#!/usr/bin/env python3
"""UB482 primary -> secondary short-gap handover driver (M3-5).

The backend can only run one transmitter session at a time, so a true
simultaneous dual-band transmission is impossible with one B210.  This tool
performs the next best experiment:

1. transmit the primary band until UB482 has a stable observation set;
2. stop it and immediately start the secondary band (gap measured);
3. capture only UB482 ``OBSVMA`` bytes (no receiver commands at all);
4. report whether secondary observations appear with a short gap.

It never sends ``CONFIG``/``freset``/``saveconfig`` and never changes the
receiver configuration.
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import time
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any, Callable, Protocol

from ttff_runner import SshQuick, parse_dt, utc_now

# Primary / secondary signal profiles (static, loop=true).
PROFILES: dict[str, dict[str, Any]] = {
    "b1i": {
        "signal": "BeiDou B1I", "lat": 39.9042, "lon": 116.4074, "alt": 50.0,
        "fs": 4_092_000.0, "cn0": 50.0, "gain": 45.0, "bds_max_sat": 10,
    },
    "b3i": {
        "signal": "BeiDou B3I", "lat": 39.9042, "lon": 116.4074, "alt": 50.0,
        "fs": 20_460_000.0, "cn0": 50.0, "gain": 45.0, "bds_max_sat": 10,
    },
    "b2i": {
        "signal": "BeiDou B2I", "lat": 39.9042, "lon": 116.4074, "alt": 50.0,
        "fs": 4_092_000.0, "cn0": 50.0, "gain": 45.0, "bds_max_sat": 10,
    },
    "g1": {
        "signal": "GLONASS G1 C/A", "lat": 55.7558, "lon": 37.6173, "alt": 150.0,
        "fs": 10_000_000.0, "cn0": 50.0, "gain": 45.0,
    },
    "g2": {
        "signal": "GLONASS G2 C/A", "lat": 55.7558, "lon": 37.6173, "alt": 150.0,
        "fs": 10_000_000.0, "cn0": 50.0, "gain": 45.0,
    },
    "l1": {
        "signal": "GPS L1 C/A", "lat": -1.2864, "lon": 36.8172, "alt": 1795.0,
        "fs": 2_500_000.0, "cn0": 50.0, "gain": 45.0,
    },
    "l2c": {
        "signal": "GPS L2C", "lat": -1.2864, "lon": 36.8172, "alt": 1795.0,
        "fs": 2_046_000.0, "cn0": 50.0, "gain": 45.0,
    },
}

PAIRS = ("b1i-b3i", "b1i-b2i", "g1-g2", "l1-l2c")


def build_payload(key: str, tag: str, gain: float | None = None) -> dict[str, Any]:
    profile = PROFILES[key]
    payload = {
        "mode": "static",
        "name": tag,
        "duration_s": 120,
        "loop": True,
        "tx": True,
        **profile,
    }
    if gain is not None:
        payload["gain"] = float(gain)
    return payload


@dataclass
class ObsEpoch:
    tow_ms: int
    count: int
    prns: list[str]
    psr_min: float | None
    psr_max: float | None
    systems: list[str] = field(default_factory=list)


def parse_obsvma(text: str) -> list[ObsEpoch]:
    """Parse UB482 ASCII OBSVMA records (obs-count + 11 fields per obs)."""
    epochs: list[ObsEpoch] = []
    for line in text.splitlines():
        if not line.startswith("#OBSVMA") or ";" not in line:
            continue
        header, _, rest = line.partition(";")
        header_fields = header.split(",")
        tow = 0
        for item in header_fields:
            if item.strip().isdigit() and len(item.strip()) >= 6:
                tow = int(item.strip())
        payload = rest.split("*", 1)[0]
        fields = payload.split(",")
        try:
            count = int(fields[0])
        except (ValueError, IndexError):
            continue
        prns: list[str] = []
        psrs: list[float] = []
        systems: set[str] = set()
        for index in range(count):
            rec = fields[1 + index * 11 : 1 + (index + 1) * 11]
            if len(rec) < 11:
                continue
            prns.append(rec[1])
            try:
                psrs.append(float(rec[2]))
            except ValueError:
                pass
            systems.add(rec[10][:2])
        epochs.append(
            ObsEpoch(
                tow_ms=tow,
                count=count,
                prns=prns,
                psr_min=min(psrs) if psrs else None,
                psr_max=max(psrs) if psrs else None,
                systems=sorted(systems),
            )
        )
    return epochs


def capture_obsvma(port: str, baud: int, seconds: float) -> str:
    import serial  # type: ignore[import-untyped]

    ser = serial.Serial(port, baud, timeout=0.5)
    end = time.monotonic() + max(1.0, seconds)
    chunks: list[str] = []
    try:
        while time.monotonic() < end:
            data = ser.readline()
            if data:
                chunks.append(data.decode("ascii", "replace"))
    finally:
        ser.close()
    return "".join(chunks)


class Quick(Protocol):
    def start(self, payload: dict[str, Any]) -> dict[str, Any]: ...
    def stop(self) -> dict[str, Any]: ...
    def wait_transmitting(self, timeout: float = 120.0) -> dict[str, Any]: ...
    def ensure_no_tx(self, timeout: float = 30.0) -> None: ...


def run_handover(
    quick: Quick,
    capture: Callable[[float], str],
    primary: str,
    secondary: str,
    prep_s: float = 60.0,
    secondary_warm_s: float = 30.0,
    secondary_capture_s: float = 60.0,
    primary_capture_s: float = 20.0,
    probe: Callable[[float], dict[str, Any]] | None = None,
    probe_s: float = 0.0,
    require_primary: bool = True,
    gain: float | None = None,
) -> dict[str, Any]:
    result: dict[str, Any] = {
        "generated_utc": utc_now(),
        "primary": primary,
        "secondary": secondary,
        "primary_epochs": 0,
        "secondary_epochs": 0,
        "gap_s": None,
        "status": "unknown",
    }
    stopped = False
    try:
        quick.ensure_no_tx()
        quick.start(build_payload(primary, f"handover_{primary}", gain))
        quick.wait_transmitting()
        time.sleep(prep_s)
        primary_obs = parse_obsvma(capture(primary_capture_s))
        result["primary_epochs"] = sum(1 for e in primary_obs if e.count > 0)
        result["primary_last"] = asdict(primary_obs[-1]) if primary_obs else None
        quick.stop()
        stopped = True
        stop_dt = parse_dt(utc_now())

        if require_primary and result["primary_epochs"] == 0:
            result["status"] = "primary_no_obs"
            result["reason"] = "primary band produced 0 OBSVMA epochs; skipping secondary"
            return result

        quick.start(build_payload(secondary, f"handover_{secondary}", gain))
        tx = quick.wait_transmitting()
        tx_dt = parse_dt(tx.get("tx_started_at"))
        if stop_dt and tx_dt:
            result["gap_s"] = round((tx_dt - stop_dt).total_seconds(), 3)
        time.sleep(secondary_warm_s)
        secondary_obs = parse_obsvma(capture(secondary_capture_s))
        result["secondary_epochs"] = sum(1 for e in secondary_obs if e.count > 0)
        result["secondary_last"] = asdict(secondary_obs[-1]) if secondary_obs else None
        if probe is not None and probe_s > 0:
            try:
                result["unicore"] = probe(probe_s)
            except Exception as exc:
                result["probe_error"] = str(exc)
        result["status"] = (
            "secondary_observed" if result["secondary_epochs"] else "no_secondary_obs"
        )
    except Exception as exc:
        result["status"] = "error"
        result["reason"] = str(exc)
    finally:
        try:
            quick.stop()
            quick.ensure_no_tx()
            stopped = True
        except Exception as exc:
            result["reason"] = f"{result.get('reason', '')}; stop failed: {exc}"
    result["stopped"] = stopped
    return result


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--pair", choices=PAIRS, default="b1i-b3i")
    parser.add_argument("--ssh", default="gnss-b210")
    parser.add_argument("--serial", default="COM5")
    parser.add_argument("--baud", type=int, default=115200)
    parser.add_argument("--prep-s", type=float, default=60.0)
    parser.add_argument("--secondary-warm-s", type=float, default=30.0)
    parser.add_argument("--secondary-capture-s", type=float, default=60.0)
    parser.add_argument("--out-dir", type=Path, default=Path("out/ub482_handover"))
    parser.add_argument(
        "--gain",
        type=float,
        default=85.0,
        help="TX gain override for both legs (default 85 dB for the shielded bench)",
    )
    parser.add_argument("--allow-empty-primary", action="store_true")
    parser.add_argument("--dry-run", action="store_true")
    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    primary, secondary = args.pair.split("-")
    if args.dry_run:
        print(f"primary: {json.dumps(build_payload(primary, 'handover_primary'))}")
        print(f"secondary: {json.dumps(build_payload(secondary, 'handover_secondary'))}")
        print(f"gap target < 5 s; out={args.out_dir}")
        return 0
    result = run_handover(
        quick=SshQuick(args.ssh),
        capture=lambda seconds: capture_obsvma(args.serial, args.baud, seconds),
        primary=primary,
        secondary=secondary,
        prep_s=args.prep_s,
        secondary_warm_s=args.secondary_warm_s,
        secondary_capture_s=args.secondary_capture_s,
        require_primary=not args.allow_empty_primary,
        gain=args.gain,
    )
    args.out_dir.mkdir(parents=True, exist_ok=True)
    path = args.out_dir / f"{args.pair}.json"
    path.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(result, ensure_ascii=False))
    print(f"report: {path}")
    return 0 if result["status"] != "error" else 1


if __name__ == "__main__":
    raise SystemExit(main())
