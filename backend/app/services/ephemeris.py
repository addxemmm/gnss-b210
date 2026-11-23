from __future__ import annotations

import gzip
import hashlib
import re
import shutil
import urllib.error
import urllib.request
import uuid
from datetime import datetime, timedelta, timezone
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


def _record_epoch(line: str) -> datetime | None:
    """Parse the first line of a RINEX 2/3 navigation record."""
    m2 = re.match(
        r"^\s*\d{1,2}\s+(\d{2})\s+(\d{1,2})\s+(\d{1,2})\s+(\d{1,2})\s+(\d{1,2})\s+(\d{1,2})",
        line,
    )
    if m2:
        yy, mo, dd, hh, mi, ss = (int(x) for x in m2.groups())
        year = 2000 + yy if yy < 80 else 1900 + yy
        try:
            return datetime(year, mo, dd, hh, mi, ss, tzinfo=timezone.utc)
        except ValueError:
            return None
    m3 = re.match(
        r"^[A-Z]\d{2}\s+(\d{4})\s+(\d{1,2})\s+(\d{1,2})\s+(\d{1,2})\s+(\d{1,2})\s+(\d{1,2})",
        line,
    )
    if m3:
        y, mo, dd, hh, mi, ss = (int(x) for x in m3.groups())
        try:
            return datetime(y, mo, dd, hh, mi, ss, tzinfo=timezone.utc)
        except ValueError:
            return None
    return None


def file_time_range(path: Path) -> tuple[str | None, str | None]:
    text = path.read_text(encoding="utf-8", errors="replace")
    lines = text.splitlines()
    try:
        start = next(i for i, line in enumerate(lines) if "END OF HEADER" in line) + 1
    except StopIteration:
        return None, None
    times = [t for t in (_record_epoch(line) for line in lines[start:]) if t]
    if not times:
        return None, None
    return times[0].isoformat(), times[-1].isoformat()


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
    first_epoch, last_epoch = file_time_range(path)
    return {
        "rinex_version": version,
        "records_approx": records,
        "has_header": has_header,
        "size_bytes": path.stat().st_size,
        "first_epoch": first_epoch,
        "last_epoch": last_epoch,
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
    return save_bytes(raw, upload.filename or "nav.rnx")


def save_bytes(raw: bytes, filename: str) -> dict:
    if not raw:
        raise ValueError("empty file")
    eph_dir().mkdir(parents=True, exist_ok=True)
    eph_id = "eph_" + uuid.uuid4().hex[:10]
    d = eph_dir() / eph_id
    d.mkdir(parents=True, exist_ok=True)
    suffix = Path(filename or "nav.rnx").suffix or ".rnx"
    path = d / f"nav{suffix}"
    path.write_bytes(raw)
    info = _inspect(path)
    if not info["has_header"]:
        shutil.rmtree(d, ignore_errors=True)
        raise ValueError("not a RINEX file (missing END OF HEADER)")
    meta = {
        "id": eph_id,
        "filename": filename,
        "path": str(path),
        "sha256": _sha256(path),
        "uploaded_at": datetime.now(timezone.utc).isoformat(),
        **info,
    }
    atomic_write_json(d / "meta.json", meta)
    return meta


def fetch_latest() -> dict:
    """Download the current UTC day's mixed broadcast navigation file (BKG)."""
    now = datetime.now(timezone.utc)
    year = now.year
    doy = now.timetuple().tm_yday
    base = f"https://igs.bkg.bund.de/root_ftp/IGS/BRDC/{year}/{doy:03d}"
    names = [
        f"BRDC00WRD_S_{year}{doy:03d}0000_01D_MN.rnx.gz",
        f"BRDC00WRD_R_{year}{doy:03d}0000_01D_MN.rnx.gz",
    ]
    errors: list[str] = []
    for name in names:
        url = f"{base}/{name}"
        try:
            request = urllib.request.Request(url, headers={"User-Agent": "gnss-b210/0.1"})
            with urllib.request.urlopen(request, timeout=45) as response:
                payload = response.read()
            raw = gzip.decompress(payload) if name.endswith(".gz") else payload
            return save_bytes(raw, name.removesuffix(".gz"))
        except (urllib.error.URLError, OSError, ValueError) as exc:
            errors.append(f"{name}: {exc}")
    raise ValueError("无法下载当天星历：" + "; ".join(errors))


def delete_ephemeris(eph_id: str) -> bool:
    d = eph_dir() / eph_id
    if not d.exists():
        return False
    shutil.rmtree(d)
    return True
