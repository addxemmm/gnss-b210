from __future__ import annotations

from fastapi import APIRouter, File, HTTPException, UploadFile

from ..services import ephemeris

router = APIRouter(prefix="/api/v1/ephemeris", tags=["ephemeris"])
_UPLOAD_FILE = File(...)


@router.get("")
def list_all() -> dict:
    return {"items": ephemeris.list_ephemeris()}


@router.post("/upload")
async def upload(file: UploadFile = _UPLOAD_FILE) -> dict:
    try:
        return await ephemeris.save_upload(file)
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc)) from exc


@router.post("/fetch-latest")
def fetch_latest() -> dict:
    try:
        return ephemeris.fetch_latest()
    except ValueError as exc:
        raise HTTPException(status_code=502, detail=str(exc)) from exc


@router.get("/{eph_id}")
def get_one(eph_id: str) -> dict:
    doc = ephemeris.get_ephemeris(eph_id)
    if not doc:
        raise HTTPException(status_code=404, detail="not found")
    return doc


@router.delete("/{eph_id}")
def delete_one(eph_id: str) -> dict:
    if not ephemeris.delete_ephemeris(eph_id):
        raise HTTPException(status_code=404, detail="not found")
    return {"deleted": eph_id}
