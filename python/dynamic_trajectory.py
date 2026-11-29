#!/usr/bin/env python3
"""Generate a 10 Hz dynamic trajectory CSV for GNSS-SDR dynamic validation.

Profile: ``static_s`` stationary, then a smooth acceleration to ``speed_mps``
east, followed by a 90-degree turn north at two thirds of the motion time.
The last position is printed so the caller can pass it to validate_iq.sh.
"""

from __future__ import annotations

import argparse
import math
from pathlib import Path

EARTH_R = 6_371_000.0


def build(
    lat0: float, lon0: float, alt: float, duration: float, speed: float, static_s: float
) -> list[tuple[float, float, float, float]]:
    rows: list[tuple[float, float, float, float]] = []
    motion = max(0.0, duration - static_s)
    turn_s = motion * 2.0 / 3.0
    accel_s = min(10.0, motion / 4.0) if motion > 0 else 0.0
    east = 0.0
    north = 0.0
    lat = lat0
    lon = lon0
    dt = 0.1
    steps = int(round(duration / dt))
    m_per_deg_lat = EARTH_R * math.pi / 180.0
    m_per_deg_lon = m_per_deg_lat * math.cos(math.radians(lat0))
    for step in range(steps + 1):
        t = step * dt
        if t <= static_s or motion <= 0:
            rows.append((t, lat, lon, alt))
            continue
        # speed ramp at the beginning of motion
        def speed_at(tt: float) -> float:
            if tt >= motion:
                return 0.0 if tt >= duration else speed
            local = tt - static_s
            if local < accel_s:
                return speed * local / accel_s
            return speed

        v = speed_at(t)
        heading_east = (t - static_s) < turn_s
        ds = v * dt
        if heading_east:
            lon += ds / m_per_deg_lon
        else:
            # 90-degree turn: move north for the remaining motion, then hold
            lat += ds / m_per_deg_lat
        rows.append((t, lat, lon, alt))
    return rows


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--lat", type=float, required=True)
    parser.add_argument("--lon", type=float, required=True)
    parser.add_argument("--alt", type=float, default=0.0)
    parser.add_argument("--duration", type=float, default=240.0)
    parser.add_argument("--static-s", type=float, default=120.0)
    parser.add_argument("--speed", type=float, default=15.0)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    rows = build(args.lat, args.lon, args.alt, args.duration, args.speed, args.static_s)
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
