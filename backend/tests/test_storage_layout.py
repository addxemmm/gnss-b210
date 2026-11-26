"""Layout detection, v1 -> v2 migration and class-based retention."""

from __future__ import annotations

import json
import os
import time
from pathlib import Path

import pytest

from app.config import settings
from app.paths import MARKER, store
from app.services import cleanup, storage_layout


def _legacy_root(tmp_path: Path) -> Path:
    (tmp_path / "data" / "config").mkdir(parents=True)
    (tmp_path / "data" / "eph" / "eph_aaaaaaaaaa").mkdir(parents=True)
    (tmp_path / "data" / "eph" / "eph_aaaaaaaaaa" / "nav.rnx").write_text("nav")
    (tmp_path / "data" / "eph" / "eph_aaaaaaaaaa" / "meta.json").write_text(
        json.dumps(
            {
                "id": "eph_aaaaaaaaaa",
                "path": str(tmp_path / "data" / "eph" / "eph_aaaaaaaaaa" / "nav.rnx"),
            }
        )
    )
    (tmp_path / "data" / "routes").mkdir(parents=True)
    (tmp_path / "data" / "routes" / "r_1.json").write_text("{}")
    (tmp_path / "jobs" / "j_0000000001" / "out").mkdir(parents=True)
    (tmp_path / "jobs" / "j_0000000001" / "out" / "rf.iq").write_bytes(b"\0" * 1024)
    (tmp_path / "jobs" / "j_0000000001" / "job.json").write_text(
        json.dumps(
            {
                "id": "j_0000000001",
                "state": "finished",
                "created_at": "2026-01-01T00:00:00Z",
                "params": {
                    "rinex": str(tmp_path / "data" / "eph" / "eph_aaaaaaaaaa" / "nav.rnx")
                },
            }
        )
    )
    (tmp_path / "jobs" / "out").mkdir()
    (tmp_path / "jobs" / "out" / "rf.iq").write_bytes(b"\0" * 512)
    (tmp_path / "jobs" / "gnss_live_20260101_000000").mkdir()
    return tmp_path


def test_empty_root_defaults_to_v2(tmp_path: Path) -> None:
    layout = store(tmp_path)
    assert layout.version == 2
    assert layout.config == tmp_path / "config"
    assert layout.runs == tmp_path / "runs"
    layout.ensure()
    assert layout.ephemeris.is_dir() and layout.tmp.is_dir()


def test_legacy_root_is_v1(tmp_path: Path) -> None:
    _legacy_root(tmp_path)
    layout = store(tmp_path)
    assert layout.version == 1
    assert layout.config == tmp_path / "data" / "config"
    assert layout.ephemeris == tmp_path / "data" / "eph"
    assert layout.runs == tmp_path / "jobs"


def test_marker_wins(tmp_path: Path) -> None:
    _legacy_root(tmp_path)
    (tmp_path / MARKER).write_text("2\n", encoding="utf-8")
    assert store(tmp_path).version == 2


def test_migration_dry_run_changes_nothing(tmp_path: Path) -> None:
    _legacy_root(tmp_path)
    before = sorted(p.name for p in tmp_path.iterdir())
    doc = storage_layout.apply(tmp_path, dry_run=True)
    assert doc["moves"]
    assert not doc["migrated"]
    assert sorted(p.name for p in tmp_path.iterdir()) == before


def test_migration_moves_and_marks(tmp_path: Path) -> None:
    _legacy_root(tmp_path)
    doc = storage_layout.apply(tmp_path, dry_run=False)
    assert not doc["errors"]
    assert doc["migrated"] is True

    layout = store(tmp_path)
    assert layout.version == 2
    assert (tmp_path / MARKER).exists()
    assert (tmp_path / "config").is_dir()
    assert (tmp_path / "library" / "ephemeris" / "eph_aaaaaaaaaa" / "nav.rnx").exists()
    meta = json.loads(
        (tmp_path / "library" / "ephemeris" / "eph_aaaaaaaaaa" / "meta.json").read_text()
    )
    assert meta["path"] == str(
        tmp_path / "library" / "ephemeris" / "eph_aaaaaaaaaa" / "nav.rnx"
    )
    assert (tmp_path / "library" / "routes" / "r_1.json").exists()
    assert (tmp_path / "runs" / "j_0000000001" / "out" / "rf.iq").exists()
    job = json.loads((tmp_path / "runs" / "j_0000000001" / "job.json").read_text())
    assert job["params"]["rinex"] == str(
        tmp_path / "library" / "ephemeris" / "eph_aaaaaaaaaa" / "nav.rnx"
    )
    assert (tmp_path / "archive" / "legacy" / "jobs-out" / "rf.iq").exists()
    assert (tmp_path / "tmp" / "legacy" / "gnss_live_20260101_000000").is_dir()
    assert not (tmp_path / "data").exists()

    again = storage_layout.apply(tmp_path, dry_run=False)
    assert again["migrated"] is False
    assert again["reason"] == "already on layout v2"


def test_repair_paths_is_idempotent(v2_root: Path) -> None:
    layout = store(v2_root)
    meta = layout.ephemeris / "eph_x" / "meta.json"
    meta.parent.mkdir()
    old = str(v2_root / "data" / "eph" / "eph_x" / "nav.rnx")
    meta.write_text(json.dumps({"path": old}))

    doc = storage_layout.repair_paths(v2_root, dry_run=False)
    assert str(meta) in doc["changed"]
    assert json.loads(meta.read_text())["path"] == str(
        layout.ephemeris / "eph_x" / "nav.rnx"
    )
    again = storage_layout.repair_paths(v2_root, dry_run=False)
    assert again["changed"] == []


def test_migration_refuses_running_job(tmp_path: Path) -> None:
    _legacy_root(tmp_path)
    job = tmp_path / "jobs" / "j_0000000001" / "job.json"
    job.write_text(json.dumps({"id": "j_0000000001", "state": "running"}))
    doc = storage_layout.apply(tmp_path, dry_run=False)
    assert doc["migrated"] is False
    assert doc["blocked"]
    assert not (tmp_path / MARKER).exists()


@pytest.fixture()
def v2_root(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    monkeypatch.setattr(settings, "root", tmp_path)
    layout = store(tmp_path)
    layout.ensure()
    return tmp_path


def test_tmp_is_swept(v2_root: Path) -> None:
    layout = store(v2_root)
    scratch = layout.tmp / "old-build"
    scratch.mkdir()
    (scratch / "chunk.iq").write_bytes(b"\0" * 2048)
    old = time.time() - 48 * 3600
    os.utime(scratch, (old, old))

    fresh = layout.tmp / "fresh-build"
    fresh.mkdir()

    result = cleanup.sweep(
        dry_run=False,
        policy={**cleanup.DEFAULT_POLICY, "tmp_max_age_hours": 24, "min_free_gb": 0},
    )
    assert any(a["action"] == "delete_tmp" for a in result["actions"])
    assert not scratch.exists()
    assert fresh.exists()


def test_ephemeris_prune_keeps_current_and_newest(v2_root: Path) -> None:
    layout = store(v2_root)
    old = time.time() - 90 * 86400
    for name in ("eph_old0000000", "eph_old0000001", "eph_new0000000"):
        d = layout.ephemeris / name
        d.mkdir()
        (d / "nav.rnx").write_text("x")
    os.utime(layout.ephemeris / "eph_old0000000", (old, old))
    current = layout.ephemeris / "eph_old0000001"
    os.utime(current, None)
    (layout.config / "defaults.json").write_text(
        json.dumps({"ephemeris_id": "eph_old0000001"})
    )

    cleanup.sweep(
        dry_run=False,
        policy={
            **cleanup.DEFAULT_POLICY,
            "min_free_gb": 0,
            "prune_ephemeris_days": 30,
            "keep_ephemeris": 1,
        },
    )
    assert not (layout.ephemeris / "eph_old0000000").exists()
    assert current.exists()
    assert (layout.ephemeris / "eph_new0000000").exists()
