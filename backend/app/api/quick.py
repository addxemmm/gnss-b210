from __future__ import annotations

from typing import Literal

from fastapi import APIRouter, HTTPException
from pydantic import BaseModel, Field, field_validator

from ..config import settings
from ..models import OutageWindow
from ..services import defaults, quick
from ..services.jobs import parse_jammer, parse_mask_sector, parse_multipath

router = APIRouter(prefix="/api/v1/quick", tags=["quick"])


class QuickStart(BaseModel):
    mode: Literal["static", "route"] = "static"
    signal: str = "GPS L1 C/A"
    lat: float = Field(ge=-90, le=90)
    lon: float = Field(ge=-180, le=180)
    alt: float = Field(default=10, ge=-500, le=20000)
    geometry: dict | None = None
    force: bool | None = None
    preset: str = "car_city"
    motion_speed_mps: float | None = Field(default=None, gt=0, le=100)
    motion_accel_mps2: float | None = Field(default=None, gt=0, le=10)
    motion_decel_mps2: float | None = Field(default=None, gt=0, le=10)
    stop_at_end_s: float | None = Field(default=None, ge=0, le=3600)
    segments: list[dict] | None = None
    duration_s: float | None = Field(default=None, gt=0, le=600)
    fs: float | None = Field(default=None, ge=2_000_000, le=61_440_000)
    cn0: float | None = Field(default=None, ge=20, le=60)
    max_sat: int | None = Field(default=None, ge=1, le=32)
    gal_max_sat: int | None = Field(default=None, ge=0, le=32)
    bds_max_sat: int | None = Field(default=None, ge=0, le=32)
    route_hold_s: float | None = Field(default=None, ge=0, le=300)
    climb_m: float | None = Field(default=None, ge=-5000, le=5000)
    gain: float | None = Field(default=None, ge=0, le=89.75)
    atten_db: float | None = Field(default=None, ge=0, le=90)
    tx: bool | None = None
    tx_channel: int | None = Field(default=None, ge=0, le=1)
    loop: bool | None = None
    qzss_ignore_health: bool | None = None
    with_gps: bool | None = None
    outage_windows: list[OutageWindow] | None = None
    iono_model: Literal["off", "klobuchar"] | None = None
    tropo_model: Literal["off", "saastamoinen"] | None = None
    elev_cn0_model: Literal["off", "hemisphere"] = "off"
    mask_sectors: list[str] = Field(default_factory=list)
    multipath: str | None = None
    jammers: list[str] = Field(default_factory=list)
    start: str | None = None
    name: str | None = None

    @field_validator("mask_sectors")
    @classmethod
    def _check_mask_sectors(cls, values: list[str]) -> list[str]:
        return [parse_mask_sector(value) for value in values]

    @field_validator("multipath")
    @classmethod
    def _check_multipath(cls, value: str | None) -> str | None:
        return None if value is None else parse_multipath(value)

    @field_validator("jammers")
    @classmethod
    def _check_jammers(cls, values: list[str]) -> list[str]:
        return [parse_jammer(value) for value in values]


class QuickGain(BaseModel):
    gain: float = Field(ge=0, le=89.75)
    session_id: str | None = None


class DefaultsPatch(BaseModel):
    ephemeris_id: str | None = None
    duration_s: float | None = Field(default=None, gt=0, le=600)
    fs: float | None = Field(default=None, ge=2_000_000, le=61_440_000)
    cn0: float | None = Field(default=None, ge=20, le=60)
    elev_mask: float | None = Field(default=None, ge=0, le=90)
    max_sat: int | None = Field(default=None, ge=1, le=32)
    gal_max_sat: int | None = Field(default=None, ge=0, le=32)
    bds_max_sat: int | None = Field(default=None, ge=0, le=32)
    route_hold_s: float | None = Field(default=None, ge=0, le=300)
    gain: float | None = Field(default=None, ge=0, le=89.75)
    atten_db: float | None = Field(default=None, ge=0, le=90)
    start_mode: Literal["now", "ephemeris", "custom"] | None = None
    start: str | None = None
    loop: bool | None = None
    tx_after_generate: bool | None = None


@router.get("/status")
def status() -> dict:
    return quick.status()


# Signals the quick path can compile.  Keep this in sync with the synthesizer by
# deriving it from the signal profiles; a hand-written copy drifted once already
# and rejected L2C/L5/L1C/B1C/B2a/B2b/GLONASS with HTTP 400 even though the core
# supported them.
SUPPORTED_SIGNALS = frozenset(defaults.SIGNAL_PROFILES)


@router.post("/start")
def start(req: QuickStart) -> dict:
    if req.signal not in SUPPORTED_SIGNALS:
        raise HTTPException(
            status_code=400,
            detail=(
                f"未知信号 {req.signal}；可用信号："
                + "、".join(defaults.SIGNAL_PROFILES)
            ),
        )
    if req.tx and not settings.allow_tx:
        raise HTTPException(status_code=403, detail="GNSS_ALLOW_TX=0，真实发射被禁用")
    try:
        return quick.start(req.model_dump())
    except quick.SessionConflict as exc:
        raise HTTPException(
            status_code=409,
            detail={
                "reason": "session_active",
                "message": "another session owns the transmitter; "
                "retry with force=true to take over",
                "active_session": exc.session,
            },
        ) from exc
    except RuntimeError as exc:
        raise HTTPException(status_code=409, detail=str(exc)) from exc


@router.post("/gain")
def gain(req: QuickGain) -> dict:
    try:
        return quick.set_gain(req.gain, req.session_id)
    except quick.SessionMismatch as exc:
        raise HTTPException(
            status_code=409,
            detail={
                "reason": "session_mismatch",
                "message": "session_id does not match the active session",
                "active_session": exc.current,
                "requested_session": exc.requested,
            },
        ) from exc
    except RuntimeError as exc:
        raise HTTPException(status_code=409, detail=str(exc)) from exc


@router.post("/stop")
def stop(session_id: str | None = None) -> dict:
    try:
        return quick.stop(session_id)
    except quick.SessionMismatch as exc:
        raise HTTPException(
            status_code=409,
            detail={
                "reason": "session_mismatch",
                "message": "session_id does not match the active session",
                "active_session": exc.current,
                "requested_session": exc.requested,
            },
        ) from exc


@router.get("/log")
def log(lines: int = 60) -> dict:
    return {"log": quick.tail_tx_log(lines)}


@router.get("/defaults")
def get_defaults() -> dict:
    return defaults.resolved()


@router.put("/defaults")
def put_defaults(req: DefaultsPatch) -> dict:
    defaults.save(req.model_dump(exclude_unset=True))
    return defaults.resolved()
