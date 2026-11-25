from __future__ import annotations

from typing import Literal

from fastapi import APIRouter, HTTPException
from pydantic import BaseModel, Field

from ..config import settings
from ..services import defaults, quick

router = APIRouter(prefix="/api/v1/quick", tags=["quick"])


class QuickStart(BaseModel):
    mode: Literal["static", "route"] = "static"
    signal: str = "GPS L1 C/A"
    lat: float = Field(ge=-90, le=90)
    lon: float = Field(ge=-180, le=180)
    alt: float = Field(default=10, ge=-500, le=20000)
    geometry: dict | None = None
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
    gain: float | None = Field(default=None, ge=0, le=89.75)
    atten_db: float | None = Field(default=None, ge=0, le=90)
    tx: bool | None = None
    loop: bool | None = None
    start: str | None = None
    name: str | None = None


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


SUPPORTED_SIGNALS = {
    "GPS L1 C/A",
    "Galileo E1",
    "Galileo E5a",
    "Galileo E5b",
    "BeiDou B1I",
    "BeiDou B3I",
}


@router.post("/start")
def start(req: QuickStart) -> dict:
    if req.signal not in SUPPORTED_SIGNALS:
        raise HTTPException(
            status_code=400,
            detail=(
                f"信号 {req.signal} 尚未实现，当前支持 GPS L1 C/A、"
                "Galileo E1/E5a/E5b 与 BeiDou B1I/B3I（单系统）"
            ),
        )
    if req.tx and not settings.allow_tx:
        raise HTTPException(status_code=403, detail="GNSS_ALLOW_TX=0，真实发射被禁用")
    try:
        return quick.start(req.model_dump())
    except RuntimeError as exc:
        raise HTTPException(status_code=409, detail=str(exc)) from exc


@router.post("/stop")
def stop() -> dict:
    return quick.stop()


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
