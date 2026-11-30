#!/usr/bin/env python3
"""Generate a 10 Hz dynamic trajectory CSV for GNSS-SDR dynamic validation.

Profile: ``static_s`` stationary cold-start prefix, smooth cosine acceleration
to ``speed`` m/s east, smooth 90-degree turn north around the midpoint of
motion, and smooth deceleration to rest at the end so narrow-band tracking loops
stay locked without G-step discontinuities.  The final coordinates are printed
to stdout for validate_iq.sh.
"""

from __future__ import annotations

import argparse
import math
from pathlib import Path

EARTH_R = 6_371_000.0


def _smootherstep(x: float) -> float:
    """5th-order smoothstep with zero first and second derivatives at 0/1."""
    x = min(1.0, max(0.0, x))
    return x * x * x * (x * (x * 6.0 - 15.0) + 10.0)


def build(
    lat0: float,
    lon0: float,
    alt: float,
    duration: float,
    speed: float,
    static_s: float,
    climb_m: float = 0.0,
) -> list[tuple[float, float, float, float]]:
    rows: list[tuple[float, float, float, float]] = []
    motion = max(0.0, duration - static_s)
    accel_s = min(10.0, motion / 4.0) if motion > 0 else 0.0
    decel_s = min(10.0, motion / 6.0) if motion > 0 else 0.0
    turn_start = motion * 0.5
    turn_dur = min(15.0, motion / 4.0) if motion > 0 else 0.0

    lat = lat0
    lon = lon0
    dt = 0.1
    steps = int(round(duration / dt))
    m_per_deg_lat = EARTH_R * math.pi / 180.0
    m_per_deg_lon = m_per_deg_lat * math.cos(math.radians(lat0))

    for step in range(steps + 1):
        t = step * dt
        local = t - static_s
        alt_now = (
            alt + climb_m * _smootherstep(local / motion)
            if motion > 0.0 and local > 0.0
            else alt
        )
        if local <= 0.0 or motion <= 0.0:
            rows.append((t, lat, lon, alt_now))
            continue

        if local >= motion:
            v = 0.0
        elif accel_s > 0.0 and local < accel_s:
            v = speed * 0.5 * (1.0 - math.cos(math.pi * local / accel_s))
        elif decel_s > 0.0 and local > (motion - decel_s):
            rem = max(0.0, motion - local)
            v = speed * 0.5 * (1.0 - math.cos(math.pi * rem / decel_s))
        else:
            v = speed

        if local <= turn_start or turn_dur <= 0.0:
            heading = 0.0
        elif local >= turn_start + turn_dur:
            heading = math.pi / 2.0
        else:
            frac = (local - turn_start) / turn_dur
            heading = (math.pi / 2.0) * 0.5 * (1.0 - math.cos(math.pi * frac))

        ve = v * math.cos(heading)
        vn = v * math.sin(heading)
        lon += (ve * dt) / m_per_deg_lon
        lat += (vn * dt) / m_per_deg_lat
        rows.append((t, lat, lon, alt_now))
    return rows


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--lat", type=float, required=True)
    parser.add_argument("--lon", type=float, required=True)
    parser.add_argument("--alt", type=float, default=0.0)
    parser.add_argument("--duration", type=float, default=240.0)
    parser.add_argument("--static-s", type=float, default=120.0)
    parser.add_argument("--speed", type=float, default=15.0)
    parser.add_argument(
        "--climb-m",
        type=float,
        default=0.0,
        help="smooth 3-D altitude change over the motion phase (metres)",
    )
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    rows = build(
        args.lat,
        args.lon,
        args.alt,
        args.duration,
        args.speed,
        args.static_s,
        args.climb_m,
    )
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open("w", encoding="utf-8", newline="\n") as handle:
        handle.write("t,lat,lon,alt\n")
        for t, lat, lon, alt in rows:
            handle.write(f"{t:.1f},{lat:.9f},{lon:.9f},{alt:.3f}\n")
    last = rows[-1]
    print(f"{last[1]:.9f},{last[2]:.9f},{last[3]:.3f}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
