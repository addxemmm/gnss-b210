from __future__ import annotations

import os
import subprocess
from pathlib import Path
from typing import Literal

from fastapi import APIRouter, HTTPException
from fastapi.responses import FileResponse
from pydantic import BaseModel, Field, field_validator

from ..config import settings
from ..models import OutageWindow
from ..services import jobs, safety, sdr

router = APIRouter(prefix="/api/v1/jobs", tags=["jobs"])


class TxRequest(BaseModel):
    mode: Literal["dry_run", "tx"] = "dry_run"
    gain: float = Field(default=0, ge=0, le=89.75)
    confirm: bool = False
    duration_s: float | None = Field(default=None, gt=0, le=120)
    tx_channel: int = Field(default=0, ge=0, le=1)


class JobParams(BaseModel):
    name: str = "demo"
    signal: str = "GPS L1 C/A"
    rinex: str
    start: str
    duration_s: float = Field(default=30, gt=0, le=600)
    fs: float = Field(default=5_000_000, ge=2_000_000, le=61_440_000)
    freq: float = Field(default=1_575_420_000, ge=50e6, le=6e9)
    lat: float = 31.2304
    lon: float = 121.4737
    alt: float = 10
    cn0: float = Field(default=45, ge=20, le=60)
    elev_mask: float = Field(default=5, ge=0, le=90)
    max_sat: int = Field(default=12, ge=1, le=64)
    gal_max_sat: int = Field(default=8, ge=0, le=64)
    bds_max_sat: int = Field(default=10, ge=0, le=64)
    gain: float = Field(default=85.0, ge=0, le=89.75)
    atten_db: float = Field(default=0.0, ge=0, le=90)
    trajectory: str | None = None
    outage_windows: list[OutageWindow] | None = None
    elev_cn0_model: Literal["off", "hemisphere"] = "off"
    mask_sectors: list[str] = Field(default_factory=list)
    multipath: str | None = None
    jammers: list[str] = Field(default_factory=list)

    @field_validator("mask_sectors")
    @classmethod
    def _check_mask_sectors(cls, values: list[str]) -> list[str]:
        return [jobs.parse_mask_sector(value) for value in values]

    @field_validator("multipath")
    @classmethod
    def _check_multipath(cls, value: str | None) -> str | None:
        return None if value is None else jobs.parse_multipath(value)

    @field_validator("jammers")
    @classmethod
    def _check_jammers(cls, values: list[str]) -> list[str]:
        return [jobs.parse_jammer(value) for value in values]


class JobParamsPatch(BaseModel):
    duration_s: float | None = Field(default=None, gt=0, le=600)
    fs: float | None = Field(default=None, ge=2_000_000, le=61_440_000)
    freq: float | None = Field(default=None, ge=50e6, le=6e9)
    cn0: float | None = Field(default=None, ge=20, le=60)
    elev_mask: float | None = Field(default=None, ge=0, le=90)
    max_sat: int | None = Field(default=None, ge=1, le=64)
    gal_max_sat: int | None = Field(default=None, ge=0, le=64)
    bds_max_sat: int | None = Field(default=None, ge=0, le=64)
    gain: float | None = Field(default=None, ge=0, le=89.75)
    atten_db: float | None = Field(default=None, ge=0, le=90)
    start: str | None = None
    rinex: str | None = None
    trajectory: str | None = None
    signal: str | None = None
    outage_windows: list[OutageWindow] | None = None
    elev_cn0_model: Literal["off", "hemisphere"] | None = None
    mask_sectors: list[str] | None = None
    multipath: str | None = None
    jammers: list[str] | None = None

    @field_validator("mask_sectors")
    @classmethod
    def _check_mask_sectors(cls, values: list[str] | None) -> list[str] | None:
        return None if values is None else [jobs.parse_mask_sector(item) for item in values]

    @field_validator("multipath")
    @classmethod
    def _check_multipath(cls, value: str | None) -> str | None:
        return None if value is None else jobs.parse_multipath(value)

    @field_validator("jammers")
    @classmethod
    def _check_jammers(cls, values: list[str] | None) -> list[str] | None:
        return None if values is None else [jobs.parse_jammer(item) for item in values]


class JobPatch(BaseModel):
    name: str | None = None
    params: JobParamsPatch | None = None


class BulkDelete(BaseModel):
    ids: list[str] | None = None
    states: list[str] | None = None
    keep_latest: int | None = Field(default=None, ge=0, le=10_000)
    older_than_hours: float | None = Field(default=None, gt=0)


@router.post("")
def create(params: JobParams) -> dict:
    return jobs.create_job(params.model_dump())


@router.get("")
def list_all() -> dict:
    return {"items": jobs.list_jobs()}


@router.get("/{job_id}")
def get_one(job_id: str) -> dict:
    job = jobs.get_job(job_id)
    if not job:
        raise HTTPException(status_code=404, detail="not found")
    return job


@router.patch("/{job_id}")
def update(job_id: str, req: JobPatch) -> dict:
    try:
        return jobs.update_job(job_id, req.model_dump(exclude_unset=True))
    except KeyError as exc:
        raise HTTPException(status_code=404, detail="not found") from exc
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc)) from exc


@router.delete("/{job_id}")
def delete(job_id: str) -> dict:
    try:
        return jobs.delete_job(job_id)
    except KeyError as exc:
        raise HTTPException(status_code=404, detail="not found") from exc


@router.post("/bulk-delete")
def bulk_delete(req: BulkDelete) -> dict:
    return jobs.bulk_delete_jobs(
        ids=req.ids,
        states=req.states,
        keep_latest=req.keep_latest,
        older_than_hours=req.older_than_hours,
    )


@router.post("/{job_id}/start")
def start(job_id: str) -> dict:
    try:
        return jobs.start_job(job_id)
    except KeyError as exc:
        raise HTTPException(status_code=404, detail="not found") from exc


@router.post("/{job_id}/stop")
def stop(job_id: str) -> dict:
    return jobs.stop_job(job_id)


@router.get("/{job_id}/logs")
def logs(job_id: str, tail: int = 200) -> dict:
    return {"log": jobs.tail_log(job_id, tail)}


@router.get("/{job_id}/artifacts/{name}")
def artifact(job_id: str, name: str) -> FileResponse:
    p = jobs.job_dir(job_id) / "out" / name
    if not p.exists() or not p.is_file():
        raise HTTPException(status_code=404, detail="not found")
    return FileResponse(p, filename=name)


@router.post("/{job_id}/tx")
def tx(job_id: str, req: TxRequest) -> dict:
    job = jobs.get_job(job_id)
    if not job:
        raise HTTPException(status_code=404, detail="job not found")
    iq = jobs.job_dir(job_id) / "out" / "rf.iq"
    if not iq.exists():
        raise HTTPException(status_code=400, detail="rf.iq not generated yet")
    if req.mode == "tx":
        if not settings.allow_tx or not req.confirm:
            reason = "real TX requires GNSS_ALLOW_TX=1 and confirm=true"
            safety.record_tx_audit(
                "api_jobs_tx",
                False,
                reason,
                {
                    "job_id": job_id,
                    "gain": req.gain,
                    "tx_channel": req.tx_channel,
                    "serial": settings.device_serial,
                },
            )
            raise HTTPException(status_code=403, detail=reason)
        fpga_ok, fpga_reason = safety.verify_fpga_for_tx()
        if not fpga_ok:
            safety.record_tx_audit(
                "api_jobs_tx",
                False,
                fpga_reason,
                {
                    "job_id": job_id,
                    "gain": req.gain,
                    "tx_channel": req.tx_channel,
                    "serial": settings.device_serial,
                },
            )
            raise HTTPException(status_code=403, detail=fpga_reason)
    else:
        fpga_reason = "dry_run"
    tx_bin = Path(
        os.environ.get(
            "GNSS_TX_BIN", settings.root / "app" / "cpp" / "build" / "gnss-tx"
        )
    )
    if not tx_bin.exists():
        raise HTTPException(status_code=400, detail=f"gnss-tx not built: {tx_bin}")
    p = job["params"]
    fs = float(p.get("fs", 5_000_000))
    mcr = sdr.mcr_for_rate(fs)
    bw = sdr.bandwidth_for_rate(fs)
    duration = req.duration_s or min(float(p.get("duration_s", 30)), 30)
    cmd = [
        str(tx_bin),
        "--file", str(iq),
        "--rate", str(fs),
        "--freq", str(p.get("freq", 1_575_420_000)),
        "--gain", str(req.gain),
        "--bandwidth", str(bw),
        "--duration", str(duration),
        "--mcr", str(mcr),
        "--channel", str(req.tx_channel),
        "--args", f"serial={settings.device_serial}",
        "--start-delay", "2",
    ]
    if req.mode == "tx":
        cmd.append("--tx")
        safety.record_tx_audit(
            "api_jobs_tx",
            True,
            fpga_reason,
            {
                "job_id": job_id,
                "freq": p.get("freq", 1_575_420_000),
                "fs": fs,
                "mcr": mcr,
                "duration_s": duration,
                "gain": req.gain,
                "tx_channel": req.tx_channel,
                "serial": settings.device_serial,
            },
        )
    env = os.environ.copy()
    if req.mode == "tx":
        env["GNSS_ALLOW_TX"] = "1"
    proc = subprocess.run(
        cmd,
        capture_output=True,
        text=True,
        timeout=max(120, int(duration) + 30),
        env=env,
    )
    return {
        "mode": req.mode,
        "exit_code": proc.returncode,
        "command": cmd,
        "output": (proc.stdout + proc.stderr)[-8000:],
    }
