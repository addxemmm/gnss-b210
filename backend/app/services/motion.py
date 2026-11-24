"""Motion profile planning and trajectory sampling.

Pure standard library: WGS84 <-> ECEF, a local ENU tangent frame, polyline
arc-length parametrisation and a piecewise constant-acceleration speed plan.
"""

from __future__ import annotations

import bisect
import math
from dataclasses import dataclass

from ..motion_models import (
    PRESETS,
    MotionPreset,
    MotionProfile,
    TrajectoryPoint,
    TrajectoryRequest,
    TrajectoryResponse,
)

# WGS84 ellipsoid (GPS uses the same).
WGS84_A = 6_378_137.0
WGS84_F = 1.0 / 298.257223563
WGS84_B = WGS84_A * (1.0 - WGS84_F)
WGS84_E2 = WGS84_F * (2.0 - WGS84_F)

SHORT_ROUTE_M = 5.0
CLOSED_ROUTE_M = 1.0


def geodetic_to_ecef(lat_deg: float, lon_deg: float, alt_m: float) -> tuple[float, float, float]:
    """Convert WGS84 geodetic coordinates to ECEF metres."""

    lat = math.radians(lat_deg)
    lon = math.radians(lon_deg)
    sin_lat = math.sin(lat)
    cos_lat = math.cos(lat)
    n = WGS84_A / math.sqrt(1.0 - WGS84_E2 * sin_lat * sin_lat)
    x = (n + alt_m) * cos_lat * math.cos(lon)
    y = (n + alt_m) * cos_lat * math.sin(lon)
    z = (n * (1.0 - WGS84_E2) + alt_m) * sin_lat
    return x, y, z


def ecef_to_geodetic(x: float, y: float, z: float) -> tuple[float, float, float]:
    """Convert ECEF metres to WGS84 geodetic (lat/lon degrees, height metres)."""

    lon = math.atan2(y, x)
    p = math.hypot(x, y)
    if p < 1e-12:
        lat = math.copysign(math.pi / 2.0, z)
        return math.degrees(lat), 0.0, abs(z) - WGS84_B

    lat = math.atan2(z, p * (1.0 - WGS84_E2))
    n = WGS84_A
    height = 0.0
    for _ in range(10):
        sin_lat = math.sin(lat)
        cos_lat = math.cos(lat)
        n = WGS84_A / math.sqrt(1.0 - WGS84_E2 * sin_lat * sin_lat)
        height = p / cos_lat - n
        lat_new = math.atan2(z, p * (1.0 - WGS84_E2 * n / (n + height)))
        if abs(lat_new - lat) < 1e-14:
            lat = lat_new
            break
        lat = lat_new

    sin_lat = math.sin(lat)
    n = WGS84_A / math.sqrt(1.0 - WGS84_E2 * sin_lat * sin_lat)
    height = p / math.cos(lat) - n
    return math.degrees(lat), math.degrees(lon), height


class _Frame:
    """Local East/North/Up frame anchored at the first route vertex."""

    __slots__ = (
        "lat_deg",
        "lon_deg",
        "sin_lat",
        "cos_lat",
        "sin_lon",
        "cos_lon",
        "x0",
        "y0",
        "z0",
    )

    def __init__(self, lat_deg: float, lon_deg: float, alt_m: float) -> None:
        self.lat_deg = lat_deg
        self.lon_deg = lon_deg
        lat = math.radians(lat_deg)
        lon = math.radians(lon_deg)
        self.sin_lat = math.sin(lat)
        self.cos_lat = math.cos(lat)
        self.sin_lon = math.sin(lon)
        self.cos_lon = math.cos(lon)
        self.x0, self.y0, self.z0 = geodetic_to_ecef(lat_deg, lon_deg, alt_m)

    def to_enu(self, x: float, y: float, z: float) -> tuple[float, float, float]:
        dx = x - self.x0
        dy = y - self.y0
        dz = z - self.z0
        east = -self.sin_lon * dx + self.cos_lon * dy
        north = (
            -self.sin_lat * self.cos_lon * dx
            - self.sin_lat * self.sin_lon * dy
            + self.cos_lat * dz
        )
        up = (
            self.cos_lat * self.cos_lon * dx
            + self.cos_lat * self.sin_lon * dy
            + self.sin_lat * dz
        )
        return east, north, up

    def to_ecef(self, east: float, north: float, up: float = 0.0) -> tuple[float, float, float]:
        x = (
            self.x0
            - self.sin_lon * east
            - self.sin_lat * self.cos_lon * north
            + self.cos_lat * self.cos_lon * up
        )
        y = (
            self.y0
            + self.cos_lon * east
            - self.sin_lat * self.sin_lon * north
            + self.cos_lat * self.sin_lon * up
        )
        z = self.z0 + self.cos_lat * north + self.sin_lat * up
        return x, y, z


class _Polyline:
    """A route projected into ENU and parameterised by cumulative arc length."""

    def __init__(self, coordinates: list[tuple[float, float]], altitude_m: float) -> None:
        self.altitude = altitude_m
        self.frame = _Frame(coordinates[0][1], coordinates[0][0], altitude_m)
        self.east: list[float] = []
        self.north: list[float] = []
        self.s: list[float] = [0.0]

        for lon, lat in coordinates:
            x, y, z = geodetic_to_ecef(lat, lon, altitude_m)
            east, north, _ = self.frame.to_enu(x, y, z)
            if self.east:
                step = math.hypot(east - self.east[-1], north - self.north[-1])
                if step < 1e-6:
                    continue
                self.s.append(self.s[-1] + step)
            self.east.append(east)
            self.north.append(north)

        self.total = self.s[-1]

    def _interp(self, s: float) -> tuple[float, float]:
        if s <= 0.0 or self.total <= 0.0:
            return self.east[0], self.north[0]
        if s >= self.total:
            return self.east[-1], self.north[-1]
        index = bisect.bisect_right(self.s, s) - 1
        index = min(max(index, 0), len(self.s) - 2)
        span = self.s[index + 1] - self.s[index]
        if span <= 1e-12:
            return self.east[index], self.north[index]
        fraction = (s - self.s[index]) / span
        east = self.east[index] + (self.east[index + 1] - self.east[index]) * fraction
        north = self.north[index] + (self.north[index + 1] - self.north[index]) * fraction
        return east, north

    def to_geodetic(self, s: float) -> tuple[float, float, tuple[float, float, float]]:
        east, north = self._interp(s)
        x, y, z = self.frame.to_ecef(east, north, 0.0)
        lat, lon, _ = ecef_to_geodetic(x, y, z)
        alt = self.altitude
        ecef = geodetic_to_ecef(lat, lon, alt)
        return lat, lon, ecef

    def heading(self, s: float) -> float:
        """Smoothed direction of travel in degrees clockwise from north."""

        window = 0.5
        s0 = max(0.0, s - window)
        s1 = min(self.total, s + window)
        if s1 - s0 < 1e-9:
            s0 = max(0.0, s - 0.01)
            s1 = min(self.total, s + 0.01)
        east0, north0 = self._interp(s0)
        east1, north1 = self._interp(s1)
        de = east1 - east0
        dn = north1 - north0
        if abs(de) < 1e-12 and abs(dn) < 1e-12:
            return 0.0
        return math.degrees(math.atan2(de, dn)) % 360.0

    def closed(self) -> bool:
        if self.total <= SHORT_ROUTE_M:
            return False
        gap = math.hypot(self.east[-1] - self.east[0], self.north[-1] - self.north[0])
        return gap < CLOSED_ROUTE_M


@dataclass
class _Segment:
    """Constant-acceleration segment of the speed plan."""

    t0: float
    t1: float
    s0: float
    v0: float
    accel: float
    phase: str

    def state(self, t: float, total: float) -> tuple[float, float, float, str]:
        dt = max(0.0, min(t, self.t1) - self.t0)
        speed = max(0.0, self.v0 + self.accel * dt)
        distance = min(total, self.s0 + self.v0 * dt + 0.5 * self.accel * dt * dt)
        return distance, speed, self.accel, self.phase


class _Plan:
    """Ordered speed segments, built by appending ramps/holds."""

    def __init__(self, total: float) -> None:
        self.total = total
        self.segments: list[_Segment] = []
        self.time = 0.0
        self.distance = 0.0
        self.speed = 0.0
        self.done = False
        self.warnings: list[str] = []

    def hold(self, phase: str, duration: float) -> None:
        self._add(phase, 0.0, duration)

    def ramp(
        self,
        v_end: float,
        rate_mag: float,
        duration: float | None = None,
        phase: str = "accel",
    ) -> None:
        if self.done:
            return
        v_end = max(0.0, v_end)
        rate = max(rate_mag, 1e-6)
        dv = v_end - self.speed
        if abs(dv) < 1e-9:
            if duration and duration > 0.0:
                self.hold(phase, duration)
            return
        ramp_time = abs(dv) / rate
        if duration is not None:
            duration = max(0.0, duration)
            if duration <= 1e-9:
                return
            ramp_time = min(ramp_time, duration)
        self._add(phase, dv / ramp_time, ramp_time)
        if duration is not None and duration > ramp_time + 1e-9:
            self.hold(phase, duration - ramp_time)

    def _add(self, phase: str, accel: float, duration: float) -> None:
        if self.done or duration <= 1e-12:
            return
        v0 = self.speed
        s0 = self.distance
        distance = v0 * duration + 0.5 * accel * duration * duration
        if s0 + distance > self.total + 1e-6:
            remaining = self.total - s0
            hit_time = duration
            if remaining <= 1e-9:
                return
            if abs(accel) < 1e-12:
                hit_time = remaining / v0 if v0 > 1e-12 else 0.0
            else:
                disc = v0 * v0 + 2.0 * accel * remaining
                if disc >= 0.0:
                    root = (-v0 + math.sqrt(disc)) / accel
                    if 0.0 < root <= duration:
                        hit_time = root
            if hit_time <= 1e-9:
                return
            duration = hit_time
            self.done = True
            self.warnings.append(
                "profile requests more distance than the route; trajectory truncated at route end"
            )
        self.segments.append(
            _Segment(self.time, self.time + duration, s0, v0, accel, phase)
        )
        self.time += duration
        self.distance = min(
            self.total, s0 + v0 * duration + 0.5 * accel * duration * duration
        )
        self.speed = max(0.0, v0 + accel * duration)


def _build_auto(plan: _Plan, profile: MotionProfile, preset: MotionPreset) -> None:
    target = profile.target_speed_mps or preset.target_speed_mps
    accel = profile.accel_mps2 or preset.accel_mps2
    decel = profile.decel_mps2 or preset.decel_mps2
    if plan.total <= 0.0 or target <= 0.0:
        return

    accel_distance = target * target / (2.0 * accel)
    decel_distance = target * target / (2.0 * decel)
    if accel_distance + decel_distance <= plan.total:
        peak = target
    else:
        peak = math.sqrt(
            max(0.0, 2.0 * plan.total * accel * decel / (accel + decel))
        )
    cruise_distance = max(
        0.0,
        plan.total - peak * peak / (2.0 * accel) - peak * peak / (2.0 * decel),
    )

    if peak <= 1e-9:
        return
    plan.ramp(peak, accel, phase="accel")
    if cruise_distance > 1e-6 and not plan.done:
        plan.hold("cruise", cruise_distance / peak)
    plan.ramp(0.0, decel, phase="decel")
    if profile.stop_at_end_s > 0.0 and not plan.done:
        plan.hold("stop", profile.stop_at_end_s)


def _build_explicit(plan: _Plan, profile: MotionProfile, preset: MotionPreset) -> None:
    target = profile.target_speed_mps or preset.target_speed_mps
    accel = profile.accel_mps2 or preset.accel_mps2
    decel = profile.decel_mps2 or preset.decel_mps2

    for phase in profile.phases:
        if plan.done:
            break
        if plan.distance >= plan.total - 1e-9 and phase.type not in ("idle", "stop"):
            plan.warnings.append(
                "route end reached before all phases were applied; remaining phases skipped"
            )
            plan.done = True
            break
        if phase.type in ("idle", "stop"):
            if plan.speed > 1e-9:
                plan.ramp(0.0, decel, phase="brake")
            duration = phase.duration_s
            if duration is None:
                duration = phase.stop_s if phase.stop_s is not None else 1.0
            plan.hold(phase.type, duration)
            continue

        if phase.type in ("decel", "brake"):
            v_end = phase.target_speed_mps if phase.target_speed_mps is not None else 0.0
            rate = phase.decel_mps2 or decel
            plan.ramp(v_end, rate, phase.duration_s, phase=phase.type)
            continue

        if phase.type in ("accel", "launch"):
            v_end = phase.target_speed_mps if phase.target_speed_mps is not None else target
            rate = phase.accel_mps2 or accel
            plan.ramp(v_end, rate, phase.duration_s, phase=phase.type)
            continue

        # cruise / turn: keep moving, optionally ramp to the requested speed.
        v_end = phase.target_speed_mps if phase.target_speed_mps is not None else target
        rate = accel if v_end >= plan.speed else decel
        if phase.duration_s is None:
            plan.ramp(v_end, rate, phase=phase.type)
            if plan.speed > 1e-9 and not plan.done:
                remaining = plan.total - plan.distance
                if remaining > 1e-6:
                    plan.hold(phase.type, remaining / plan.speed)
        else:
            plan.ramp(v_end, rate, phase.duration_s, phase=phase.type)

    if plan.done:
        return

    if profile.stop_at_end_s > 0.0:
        if plan.speed > 1e-9:
            plan.ramp(0.0, decel, phase="decel")
        plan.hold("stop", profile.stop_at_end_s)
        return

    remaining = plan.total - plan.distance
    if remaining > 1.0 and plan.speed > 0.05:
        plan.warnings.append(
            f"phase list covers {plan.distance:.1f} m of the {plan.total:.1f} m route; "
            "trajectory ends early"
        )


def _plan_preset(profile: MotionProfile) -> MotionPreset:
    return PRESETS.get(profile.preset, PRESETS["car_city"])


def _single_point(
    poly: _Polyline, phase: str = "idle"
) -> TrajectoryPoint:
    lat, lon, (x, y, z) = poly.to_geodetic(0.0)
    return TrajectoryPoint(
        t=0.0,
        lat=round(lat, 7),
        lon=round(lon, 7),
        alt=round(poly.altitude, 3),
        x=round(x, 3),
        y=round(y, 3),
        z=round(z, 3),
        speed_mps=0.0,
        heading_deg=round(poly.heading(0.0), 3),
        accel_mps2=0.0,
        phase=phase,
    )


def _sample(
    plan: _Plan, poly: _Polyline, rate_hz: float
) -> tuple[list[TrajectoryPoint], float]:
    if not plan.segments:
        return [], 0.0

    duration = plan.segments[-1].t1
    step = 1.0 / rate_hz
    count = int(math.floor(duration / step + 1e-9))
    times = [index * step for index in range(count + 1)]
    if duration - times[-1] > 1e-9:
        times.append(duration)

    points: list[TrajectoryPoint] = []
    index = 0
    for t in times:
        while (
            index + 1 < len(plan.segments)
            and t >= plan.segments[index].t1 - 1e-12
        ):
            index += 1
        segment = plan.segments[index]
        distance, speed, accel, phase = segment.state(t, plan.total)
        lat, lon, (x, y, z) = poly.to_geodetic(distance)
        heading = poly.heading(distance)
        points.append(
            TrajectoryPoint(
                t=round(t, 4),
                lat=round(lat, 7),
                lon=round(lon, 7),
                alt=round(poly.altitude, 3),
                x=round(x, 3),
                y=round(y, 3),
                z=round(z, 3),
                speed_mps=round(speed, 4),
                heading_deg=round(heading, 3),
                accel_mps2=round(accel, 4),
                phase=phase,
            )
        )
    return points, duration


def _validate(
    points: list[TrajectoryPoint],
    preset: MotionPreset,
    profile: MotionProfile,
    warnings: list[str],
) -> None:
    if not points:
        return

    target = profile.target_speed_mps or preset.target_speed_mps
    max_speed = max(point.speed_mps for point in points)
    if max_speed > target * 1.05 + 1e-6:
        warnings.append(
            f"speed {max_speed:.2f} m/s exceeds target {target:.2f} m/s by more than 5%"
        )

    accel_limit = max(preset.accel_mps2, preset.decel_mps2) * 1.1
    max_accel = max(abs(point.accel_mps2) for point in points)
    if max_accel > accel_limit + 1e-6:
        warnings.append(
            f"acceleration {max_accel:.2f} m/s^2 exceeds preset limit "
            f"{accel_limit:.2f} m/s^2"
        )

    max_yaw_rate = 0.0
    max_lat_accel = 0.0
    heading_jumps = 0
    for index in range(1, len(points)):
        previous = points[index - 1]
        current = points[index]
        dt = current.t - previous.t
        if dt <= 1e-9:
            continue
        delta = abs((current.heading_deg - previous.heading_deg + 180.0) % 360.0 - 180.0)
        yaw_rate = delta / dt
        speed = 0.5 * (previous.speed_mps + current.speed_mps)
        max_yaw_rate = max(max_yaw_rate, yaw_rate)
        max_lat_accel = max(max_lat_accel, speed * math.radians(yaw_rate))
        if delta > 90.0:
            heading_jumps += 1

    if max_yaw_rate > preset.max_yaw_rate_dps * 1.1 + 1e-6:
        warnings.append(
            f"yaw rate {max_yaw_rate:.1f} deg/s exceeds preset "
            f"{preset.max_yaw_rate_dps:.0f} deg/s (sharp route geometry)"
        )
    if max_lat_accel > preset.max_lat_accel * 1.1 + 1e-6:
        warnings.append(
            f"lateral acceleration {max_lat_accel:.2f} m/s^2 exceeds preset "
            f"{preset.max_lat_accel:.2f} m/s^2"
        )
    if heading_jumps:
        warnings.append(
            f"{heading_jumps} heading jump(s) greater than 90 deg between samples"
        )


def _generate_segmented(req: TrajectoryRequest) -> TrajectoryResponse:
    """Build a continuous trajectory from queued legs with per-leg speed/stop."""
    preset = _plan_preset(req.profile)
    default_speed = req.profile.target_speed_mps or preset.target_speed_mps
    default_accel = req.profile.accel_mps2 or preset.accel_mps2
    default_decel = req.profile.decel_mps2 or preset.decel_mps2

    coords: list[tuple[float, float]] = []
    limits: list[tuple[float, float, float, float, float]] = []
    total = 0.0
    for seg in req.segments:
        raw = [(float(c[0]), float(c[1])) for c in seg.geometry["coordinates"]]
        if len(raw) < 2:
            continue
        seg_len = _Polyline(raw, req.altitude_m).total
        if coords and raw[0] == coords[-1]:
            raw = raw[1:]
        if not raw:
            continue
        coords.extend(raw)
        total += seg_len
        limits.append(
            (
                total,
                seg.speed_mps or default_speed,
                seg.accel_mps2 or default_accel,
                seg.decel_mps2 or default_decel,
                seg.stop_s,
            )
        )
    if len(coords) < 2 or total < SHORT_ROUTE_M:
        poly = _Polyline(coords or [(0.0, 0.0)], req.altitude_m)
        return TrajectoryResponse(
            points=[_single_point(poly)],
            distance_m=round(total, 3),
            duration_s=0.0,
            warnings=["segmented route is too short; returning a stationary point"],
        )

    poly = _Polyline(coords, req.altitude_m)
    total = poly.total
    warnings: list[str] = []
    # Normalize boundaries to the combined polyline length.
    scale = total / limits[-1][0] if limits and limits[-1][0] > 0 else 1.0
    bounds = [(end * scale, v, a, d, stop) for end, v, a, d, stop in limits]
    final_stop = max(0.0, req.profile.stop_at_end_s)

    ds = 0.5
    n = max(2, int(math.ceil(total / ds)) + 1)
    s_grid = [min(i * ds, total) for i in range(n)]
    boundaries = [b[0] for b in bounds]

    def limit_at(s: float) -> tuple[float, float, float, float]:
        i = min(len(bounds) - 1, bisect.bisect_left(boundaries, s))
        end, v, a, d, stop = bounds[i]
        return v, a, d, stop

    # Blocks separated by stops; each block starts and ends at zero speed.
    block_ends = [b[0] for b in bounds if b[4] > 0.0]
    if not block_ends or block_ends[-1] < total - 1e-6:
        block_ends.append(total)

    points: list[TrajectoryPoint] = []
    clock = 0.0
    block_start = 0.0
    for block_end in block_ends:
        if block_end <= block_start + 1e-9:
            continue
        i0 = bisect.bisect_left(s_grid, block_start)
        i1 = bisect.bisect_right(s_grid, block_end) - 1
        idx = list(range(i0, i1 + 1))
        if len(idx) < 2:
            block_start = block_end
            continue
        ss = [s_grid[i] for i in idx]
        m = len(ss)
        v = [0.0] * m
        for j in range(1, m):
            lim, a, _, _ = limit_at(ss[j])
            v[j] = min(lim, math.sqrt(max(0.0, v[j - 1] ** 2 + 2.0 * a * (ss[j] - ss[j - 1]))))
        speed_end = 0.0
        for j in range(m - 2, -1, -1):
            lim, _, d, _ = limit_at(ss[j])
            v[j] = min(v[j], math.sqrt(max(0.0, v[j + 1] ** 2 + 2.0 * d * (ss[j + 1] - ss[j]))))
        v[0] = 0.0
        v[-1] = speed_end

        ts = [0.0] * m
        for j in range(m - 1):
            avg = 0.5 * (v[j] + v[j + 1])
            dt = (ss[j + 1] - ss[j]) / avg if avg > 1e-6 else 0.0
            ts[j + 1] = ts[j] + dt
        block_duration = ts[-1]

        step = 1.0 / req.rate_hz
        t = 0.0
        while t <= block_duration + 1e-9:
            j = min(m - 2, max(0, bisect.bisect_right(ts, t) - 1))
            span = ts[j + 1] - ts[j]
            f = 0.0 if span <= 1e-12 else max(0.0, min(1.0, (t - ts[j]) / span))
            s = ss[j] + (ss[j + 1] - ss[j]) * f
            speed = v[j] + (v[j + 1] - v[j]) * f
            accel = (v[j + 1] ** 2 - v[j] ** 2) / (2.0 * max(1e-9, ss[j + 1] - ss[j]))
            lat, lon, (x, y, z) = poly.to_geodetic(s)
            phase = "cruise"
            if speed < 0.05:
                phase = "stop"
            elif accel > 0.05:
                phase = "accel"
            elif accel < -0.05:
                phase = "decel"
            points.append(
                TrajectoryPoint(
                    t=round(clock + t, 4),
                    lat=round(lat, 7),
                    lon=round(lon, 7),
                    alt=round(poly.altitude, 3),
                    x=round(x, 3),
                    y=round(y, 3),
                    z=round(z, 3),
                    speed_mps=round(speed, 4),
                    heading_deg=round(poly.heading(s), 3),
                    accel_mps2=round(accel, 4),
                    phase=phase,
                )
            )
            t += step
        clock += block_duration
        # Dwell at a stop boundary (the final stop comes from the last leg).
        stop_s = 0.0
        for end, _, _, _, stop in bounds:
            if abs(end - block_end) < 1e-6:
                stop_s = stop
                break
        if abs(block_end - total) < 1e-6:
            stop_s = max(stop_s, final_stop)
        if stop_s > 0.0:
            hold_t = 0.0
            while hold_t < stop_s - 1e-9:
                hold_t += step
                lat, lon, (x, y, z) = poly.to_geodetic(block_end)
                points.append(
                    TrajectoryPoint(
                        t=round(clock + hold_t, 4),
                        lat=round(lat, 7),
                        lon=round(lon, 7),
                        alt=round(poly.altitude, 3),
                        x=round(x, 3),
                        y=round(y, 3),
                        z=round(z, 3),
                        speed_mps=0.0,
                        heading_deg=round(poly.heading(block_end), 3),
                        accel_mps2=0.0,
                        phase="stop",
                    )
                )
            clock += stop_s
        block_start = block_end

    dedup: list[TrajectoryPoint] = []
    for p in points:
        if dedup and p.t <= dedup[-1].t + 1e-9:
            continue
        dedup.append(p)
    points = dedup
    duration = points[-1].t if points else 0.0
    return TrajectoryResponse(
        points=points,
        distance_m=round(total, 3),
        duration_s=round(duration, 3),
        warnings=warnings,
    )


def generate_trajectory(req: TrajectoryRequest) -> TrajectoryResponse:
    """Build a sampled trajectory from a GeoJSON LineString and a profile."""

    if req.segments:
        return _generate_segmented(req)
    if not req.geometry or not req.geometry.get("coordinates"):
        raise ValueError("geometry or segments required")
    coordinates = [
        (float(coord[0]), float(coord[1])) for coord in req.geometry["coordinates"]
    ]
    poly = _Polyline(coordinates, req.altitude_m)
    warnings: list[str] = []

    if poly.total < SHORT_ROUTE_M:
        warnings.append(
            f"route is only {poly.total:.2f} m (< {SHORT_ROUTE_M:g} m); "
            "returning a single stationary point"
        )
        return TrajectoryResponse(
            points=[_single_point(poly)],
            distance_m=round(poly.total, 3),
            duration_s=0.0,
            warnings=warnings,
        )

    if poly.closed():
        warnings.append(
            "closed route detected; a single lap is generated (laps are not repeated)"
        )

    preset = _plan_preset(req.profile)
    if req.profile.preset == "custom" and (
        req.profile.target_speed_mps is None
        or req.profile.accel_mps2 is None
        or req.profile.decel_mps2 is None
    ):
        warnings.append(
            "custom preset is missing speed/acceleration values; car_city defaults used"
        )

    plan = _Plan(poly.total)
    if req.profile.phases:
        _build_explicit(plan, req.profile, preset)
    else:
        _build_auto(plan, req.profile, preset)

    if not plan.segments:
        warnings.append("profile produced no motion; returning a single stationary point")
        return TrajectoryResponse(
            points=[_single_point(poly)],
            distance_m=round(poly.total, 3),
            duration_s=0.0,
            warnings=warnings,
        )

    points, duration = _sample(plan, poly, req.rate_hz)
    warnings.extend(plan.warnings)
    _validate(points, preset, req.profile, warnings)

    unique_warnings: list[str] = []
    seen: set[str] = set()
    for warning in warnings:
        if warning not in seen:
            seen.add(warning)
            unique_warnings.append(warning)

    return TrajectoryResponse(
        points=points,
        distance_m=round(poly.total, 3),
        duration_s=round(duration, 4),
        warnings=unique_warnings,
    )
