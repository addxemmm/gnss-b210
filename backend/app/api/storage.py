from __future__ import annotations

from fastapi import APIRouter, HTTPException
from pydantic import BaseModel, Field

from ..services import cleanup

router = APIRouter(prefix="/api/v1/storage", tags=["storage"])


class PolicyPatch(BaseModel):
    auto_clean: bool | None = None
    sweep_interval_min: float | None = Field(default=None, ge=1, le=1440)
    min_free_gb: float | None = Field(default=None, ge=0, le=100_000)
    max_total_gb: float | None = Field(default=None, ge=1, le=100_000)
    max_age_days: float | None = Field(default=None, ge=0.1, le=3650)
    keep_newest: int | None = Field(default=None, ge=1, le=10_000)
    keep_iq_newest: int | None = Field(default=None, ge=0, le=10_000)
    purge_iq_after_hours: float | None = Field(default=None, ge=0.1, le=87_600)
    keep_live: int | None = Field(default=None, ge=1, le=10_000)
    clean_shm: bool | None = None
    tmp_max_age_hours: float | None = Field(default=None, ge=0, le=87_600)
    prune_ephemeris_days: float | None = Field(default=None, ge=0, le=3650)
    keep_ephemeris: int | None = Field(default=None, ge=0, le=10_000)


class CleanupRequest(BaseModel):
    dry_run: bool = True
    policy: PolicyPatch | None = None


@router.get("")
def storage_report() -> dict:
    """Usage report plus the actions a sweep would take right now."""
    doc = cleanup.report()
    doc["plan"] = cleanup.sweep(dry_run=True, policy=doc["policy"])
    return doc


@router.get("/policy")
def get_policy() -> dict:
    return cleanup.load_policy()


@router.put("/policy")
def put_policy(req: PolicyPatch) -> dict:
    return cleanup.save_policy(req.model_dump(exclude_unset=True))


@router.post("/cleanup")
def run_cleanup(req: CleanupRequest) -> dict:
    patch = req.policy.model_dump(exclude_unset=True) if req.policy else {}
    policy = {**cleanup.load_policy(), **{k: v for k, v in patch.items() if v is not None}}
    return cleanup.sweep(dry_run=req.dry_run, policy=policy)


@router.post("/jobs/{job_id}/iq")
def purge_iq(job_id: str) -> dict:
    try:
        return cleanup.purge_job_iq(job_id)
    except KeyError as exc:
        raise HTTPException(status_code=404, detail="job not found") from exc
    except PermissionError as exc:
        raise HTTPException(status_code=409, detail=str(exc)) from exc


@router.delete("/jobs/{job_id}")
def delete_job(job_id: str) -> dict:
    try:
        return cleanup.delete_job(job_id)
    except KeyError as exc:
        raise HTTPException(status_code=404, detail="job not found") from exc
    except PermissionError as exc:
        raise HTTPException(status_code=409, detail=str(exc)) from exc
