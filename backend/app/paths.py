"""Single source of truth for the GNSS data layout.

Two layouts are supported so an existing installation can be migrated without
downtime or data loss:

``v1`` (legacy)
    ::

        <root>/data/{config,in,eph,routes,trajectories,scenes,motion,out,val}
        <root>/jobs/{j_*,live_*,out,gnss_live_*}

``v2`` (current)
    ::

        <root>/config/            defaults.json, storage.json, ui.json, ...
        <root>/inputs/            user-supplied, non-reproducible data
        <root>/library/           shared material
        <root>/library/ephemeris/ eph_<sha10>/
        <root>/library/routes/  trajectories/  scenes/  motion/
        <root>/runs/              one self-contained directory per run
        <root>/tmp/               scratch: live chunks, build dirs
        <root>/archive/           cold data (may point to another disk)
        <root>/logs/  cal/  fpga/

Selection order: ``GNSS_STORAGE_LAYOUT`` env var, ``<root>/.storage-layout``
marker, presence of ``runs/``, presence of ``data/`` or ``jobs/``.  Nothing in
this module moves or deletes data; that is the job of
``services/storage_layout.py``.
"""

from __future__ import annotations

import os
from pathlib import Path

from .config import settings

MARKER = ".storage-layout"
LAYOUT_ENV = "GNSS_STORAGE_LAYOUT"
TMP_ENV = "GNSS_TMP_DIR"
ARCHIVE_ENV = "GNSS_ARCHIVE_DIR"


def _env_path(name: str) -> Path | None:
    raw = os.environ.get(name, "").strip()
    return Path(raw).expanduser() if raw else None


def _forced_version() -> int | None:
    raw = os.environ.get(LAYOUT_ENV, "").strip()
    return int(raw) if raw in {"1", "2"} else None


def _marker_version(root: Path) -> int | None:
    try:
        raw = (root / MARKER).read_text(encoding="utf-8").strip()
    except (OSError, ValueError):
        return None
    return int(raw) if raw in {"1", "2"} else None


def detect_version(root: Path) -> int:
    """Return 1 for the legacy layout, 2 for the current one."""
    forced = _forced_version()
    if forced is not None:
        return forced
    marker = _marker_version(root)
    if marker is not None:
        return marker
    # Legacy directories win while any of them still exists, so an interrupted
    # migration remains resumable instead of silently switching to v2.
    if (root / "data").exists() or (root / "jobs").exists():
        return 1
    if (root / "runs").exists():
        return 2
    return 2


class Layout:
    """Resolved paths for one root directory."""

    def __init__(self, root: Path | None = None) -> None:
        self.root = Path(root or settings.root)
        self.version = detect_version(self.root)
        self.legacy_data = self.root / "data"
        self.legacy_jobs = self.root / "jobs"

    # -- always the same in both layouts ---------------------------------- #

    @property
    def logs(self) -> Path:
        return self.root / "logs"

    @property
    def cal(self) -> Path:
        return self.root / "cal"

    @property
    def fpga(self) -> Path:
        return self.root / "fpga"

    @property
    def tmp(self) -> Path:
        return _env_path(TMP_ENV) or self.root / "tmp"

    @property
    def archive(self) -> Path:
        return _env_path(ARCHIVE_ENV) or self.root / "archive"

    # -- data classes ----------------------------------------------------- #

    @property
    def config(self) -> Path:
        if self.version == 2:
            return self.root / "config"
        return self.legacy_data / "config"

    @property
    def inputs(self) -> Path:
        if self.version == 2:
            return self.root / "inputs"
        return self.legacy_data / "in"

    @property
    def library(self) -> Path:
        if self.version == 2:
            return self.root / "library"
        return self.legacy_data

    @property
    def ephemeris(self) -> Path:
        if self.version == 2:
            return self.library / "ephemeris"
        return self.legacy_data / "eph"

    @property
    def routes(self) -> Path:
        if self.version == 2:
            return self.library / "routes"
        return self.legacy_data / "routes"

    @property
    def trajectories(self) -> Path:
        if self.version == 2:
            return self.library / "trajectories"
        return self.legacy_data / "trajectories"

    @property
    def scenes(self) -> Path:
        if self.version == 2:
            return self.library / "scenes"
        return self.legacy_data / "scenes"

    @property
    def motion(self) -> Path:
        if self.version == 2:
            return self.library / "motion"
        return self.legacy_data / "motion"

    @property
    def runs(self) -> Path:
        if self.version == 2:
            return self.root / "runs"
        return self.legacy_jobs

    @property
    def legacy_out(self) -> Path | None:
        """``data/out`` exists only in v1 and is archived during migration."""
        return self.legacy_data / "out" if self.version == 1 else None

    def dirs(self) -> list[Path]:
        """Directories that must exist for the resolved layout."""
        if self.version == 2:
            return [
                self.config,
                self.inputs,
                self.ephemeris,
                self.routes,
                self.trajectories,
                self.scenes,
                self.motion,
                self.runs,
                self.tmp,
                self.archive,
                self.logs,
                self.cal,
                self.fpga,
            ]
        return [
            self.config,
            self.inputs,
            self.ephemeris,
            self.routes,
            self.trajectories,
            self.scenes,
            self.motion,
            self.legacy_jobs,
            self.tmp,
            self.logs,
            self.cal,
            self.fpga,
        ]

    def ensure(self) -> None:
        for path in self.dirs():
            path.mkdir(parents=True, exist_ok=True)

    def describe(self) -> dict[str, object]:
        return {
            "version": self.version,
            "root": str(self.root),
            "tmp": str(self.tmp),
            "archive": str(self.archive),
            "runs": str(self.runs),
        }


def store(root: Path | None = None) -> Layout:
    """Return the layout for *root* (defaults to ``settings.root``)."""
    return Layout(root)
