from __future__ import annotations

import json
import os
import tempfile
from pathlib import Path
from typing import Any

from .config import settings


def atomic_write_json(path: Path, data: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp = tempfile.mkstemp(prefix=path.name + ".", dir=str(path.parent))
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            json.dump(data, f, ensure_ascii=False, indent=2)
            f.flush()
            os.fsync(f.fileno())
        os.replace(tmp, path)
    finally:
        if os.path.exists(tmp):
            os.unlink(tmp)


def read_json(path: Path, default: Any = None) -> Any:
    if not path.exists():
        return default
    with path.open("r", encoding="utf-8") as f:
        return json.load(f)


def list_json(dir_path: Path) -> list[dict]:
    items: list[dict] = []
    if not dir_path.exists():
        return items
    for p in sorted(dir_path.glob("*.json")):
        try:
            items.append(read_json(p))
        except Exception:
            continue
    return items


def routes_dir() -> Path:
    return settings.data / "routes"


def scenes_dir() -> Path:
    return settings.data / "scenes"
