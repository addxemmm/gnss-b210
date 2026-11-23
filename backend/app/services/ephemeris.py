from __future__ import annotations

import hashlib
import re
import shutil
import uuid
from datetime import datetime, timezone
from pathlib import Path

from fastapi import UploadFile

from ..config import settings
from ..storage import atomic_write_json, read_json


def eph_dir() -> Path:
    return settings.data / "eph"


def _sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def _inspect(path: Path) -> dict:
    text = path.read_text(encoding="utf-8", errors="replace")
    lines = text.splitlines()
    version = "unknown"
    for line in lines[:40]:
        if "RINEX VERSION / TYPE" in line:
            version = line[:9].strip() or "unknown"
            break
    has_header = "END OF HEADER" in text
    records = 0
    if has_header:
        start = next(i for i, line in enumerate(lines) if "END OF HEADER" in line) + 1
        for line in lines[start:]:
            if re.match(r"^\s?\d{1,2}\s+\d{2}\s+\d{1,2}\s+\d{1,2}", line):
                records += 1
            elif re.match(r"^[A-Z]\d{2}\s+\d{4}", line):
                records += 1
    return {
        "rinex_version": version,
        "records_approx": records,
        "has_header": has_header,
        "size_bytes": path.stat().st_size,
    }


def list_ephemeris() -> list[dict]:
    items: list[dict] = []
    if not eph_dir().exists():
        return items
    for meta_path in sorted(eph_dir().glob("*/meta.json")):
        doc = read_json(meta_path)
        if doc:
            items.append(doc)
    return items


def get_ephemeris(eph_id: str) -> dict | None:
    return read_json(eph_dir() / eph_id / "meta.json")


async def save_upload(upload: UploadFile) -> dict:
    raw = await upload.read()
    if not raw:
        raise ValueError("empty file")
    eph_dir().mkdir(parents=True, exist_ok=True)
    eph_id = "eph_" + uuid.uuid4().hex[:10]
    d = eph_dir() / eph_id
    d.mkdir(parents=True, exist_ok=True)
    suffix = Path(upload.filename or "nav.rnx").suffix or ".rnx"
    path = d / f"nav{suffix}"
    path.write_bytes(raw)
    info = _inspect(path)
    if not info["has_header"]:
        shutil.rmtree(d, ignore_errors=True)
        raise ValueError("not a RINEX file (missing END OF HEADER)")
    meta = {
        "id": eph_id,
        "filename": upload.filename,
        "path": str(path),
        "sha256": _sha256(path),
        "uploaded_at": datetime.now(timezone.utc).isoformat(),
        **info,
    }
    atomic_write_json(d / "meta.json", meta)
    return meta


def delete_ephemeris(eph_id: str) -> bool:
    d = eph_dir() / eph_id
    if not d.exists():
        return False
    shutil.rmtree(d)
    return True
