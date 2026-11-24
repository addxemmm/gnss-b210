"""Time-scale preview for the task console.

The simulator broadcasts the selected start time inside each constellation's
navigation message.  This endpoint only converts a UTC instant into the
week/second-of-week labels shown to the operator; it does not change the
signal itself.
"""

from __future__ import annotations

from datetime import UTC, datetime, timedelta

from fastapi import APIRouter, HTTPException, Query

router = APIRouter(prefix="/api/v1/time", tags=["time"])

GPS_EPOCH = datetime(1980, 1, 6, tzinfo=UTC)
SECONDS_PER_WEEK = 604_800.0
# GPS-UTC leap seconds since 2017-01-01.  The simulator is used for current
# dates; a future leap-second table can replace this constant.
LEAP_SECONDS = 18
BDT_WEEK_OFFSET = 1356
BDT_SECOND_OFFSET = 14.0
GAL_WEEK_OFFSET = 1024


def _parse_utc(value: str | None) -> datetime:
    if not value:
        return datetime.now(UTC).replace(microsecond=0)
    try:
        text = value.replace("Z", "+00:00")
        dt = datetime.fromisoformat(text)
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=f"无效 UTC 时间：{value}") from exc
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=UTC)
    return dt.astimezone(UTC).replace(microsecond=0)


def _scale(dt: datetime, offset_s: float, week_offset: int, week_mod: int) -> dict:
    absolute = (dt + timedelta(seconds=offset_s) - GPS_EPOCH).total_seconds()
    week = int(absolute // SECONDS_PER_WEEK)
    tow = absolute - week * SECONDS_PER_WEEK
    shifted = week - week_offset
    return {
        "week": shifted,
        "week_mod": shifted % week_mod,
        "tow": tow,
        "datetime": (GPS_EPOCH + timedelta(seconds=absolute)).isoformat().replace("+00:00", "Z"),
    }


@router.get("/scales")
def scales(utc: str | None = Query(default=None)) -> dict:
    dt = _parse_utc(utc)
    gps = _scale(dt, LEAP_SECONDS, 0, 1024)
    gal = _scale(dt, LEAP_SECONDS, GAL_WEEK_OFFSET, 4096)
    bds = _scale(dt, LEAP_SECONDS - BDT_SECOND_OFFSET, BDT_WEEK_OFFSET, 256)
    return {
        "utc": dt.isoformat().replace("+00:00", "Z"),
        "leap_seconds": LEAP_SECONDS,
        "gps": gps,
        "galileo": gal,
        "bds": bds,
    }
