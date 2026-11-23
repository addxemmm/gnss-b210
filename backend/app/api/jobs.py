from __future__ import annotations

from fastapi import APIRouter, HTTPException
from fastapi.responses import FileResponse
from pydantic import BaseModel, Field

from ..services import jobs

router = APIRouter(prefix="/api/v1/jobs", tags=["jobs"])


class JobParams(BaseModel):
    name: str = "demo"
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
    trajectory: str | None = None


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
