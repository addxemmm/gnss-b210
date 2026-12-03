"""Retention policy and cleanup service."""

from __future__ import annotations

import json
from datetime import UTC, datetime, timedelta
from pathlib import Path

import pytest

from app.config import settings
from app.services import cleanup

MB = 1024 * 1024


@pytest.fixture()
def root(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Path:
    jobs = tmp_path / "jobs"
    jobs.mkdir()
    data = tmp_path / "data"
    (data / "config").mkdir(parents=True)
    monkeypatch.setattr(settings, "root", tmp_path)
    monkeypatch.setattr(settings, "jobs", jobs)
    monkeypatch.setattr(settings, "data", data)
    monkeypatch.setattr(settings, "logs", tmp_path / "logs")
    return tmp_path


def make_job(
    root: Path,
    job_id: str,
    age_hours: float,
    state: str = "finished",
    iq_mb: int = 1,
) -> Path:
    created = datetime.now(UTC) - timedelta(hours=age_hours)
    d = root / "jobs" / job_id
    (d / "out").mkdir(parents=True)
    (d / "out" / "rf.iq").write_bytes(b"\0" * (iq_mb * MB))
    (d / "out" / "truth.csv").write_text("t,lat,lon\n0,1,2\n", encoding="utf-8")
    doc = {
        "id": job_id,
        "name": job_id,
        "state": state,
        "created_at": created.isoformat().replace("+00:00", "Z"),
        "artifacts": ["rf.iq", "truth.csv"],
        "params": {"duration_s": 10, "fs": 1_000_000, "quick": True},
    }
    (d / "job.json").write_text(json.dumps(doc), encoding="utf-8")
    return d


def policy(**overrides: object) -> dict:
    doc = {**cleanup.DEFAULT_POLICY, "min_free_gb": 0.0, **overrides}
    return doc


def test_policy_roundtrip(root: Path) -> None:
    assert cleanup.load_policy()["keep_iq_newest"] == cleanup.DEFAULT_POLICY["keep_iq_newest"]
    saved = cleanup.save_policy({"keep_iq_newest": 1, "max_age_days": 3})
    assert saved["keep_iq_newest"] == 1
    assert saved["max_age_days"] == 3
    assert cleanup.load_policy()["keep_iq_newest"] == 1
    assert cleanup.policy_path().exists()


def test_purge_iq_keeps_metadata(root: Path) -> None:
    old = make_job(root, "j_old0000001", age_hours=100)
    new = make_job(root, "j_new0000001", age_hours=1)

    result = cleanup.sweep(
        dry_run=False,
        policy=policy(keep_iq_newest=1, purge_iq_after_hours=48, max_age_days=30),
    )

    assert result["freed_bytes"] > 0
    assert not (old / "out" / "rf.iq").exists()
    assert (old / "out" / "truth.csv").exists()
    doc = json.loads((old / "job.json").read_text(encoding="utf-8"))
    assert doc["iq_purged"] is True
    assert "rf.iq" not in doc["artifacts"]
    assert (new / "out" / "rf.iq").exists()


def test_delete_old_jobs(root: Path) -> None:
    old = make_job(root, "j_old0000002", age_hours=24 * 20)
    new = make_job(root, "j_new0000002", age_hours=1)

    cleanup.sweep(
        dry_run=False,
        policy=policy(max_age_days=14, purge_iq_after_hours=1_000, keep_iq_newest=9),
    )

    assert not old.exists()
    assert new.exists()


def test_running_job_is_protected(root: Path) -> None:
    running = make_job(root, "j_run0000001", age_hours=24 * 30, state="running")
    cleanup.sweep(
        dry_run=False,
        policy=policy(max_age_days=1, purge_iq_after_hours=1, keep_iq_newest=0),
    )
    assert running.exists()
    assert (running / "out" / "rf.iq").exists()


def test_delete_and_purge_single_job(root: Path) -> None:
    job = make_job(root, "j_del0000001", age_hours=2)
    running = make_job(root, "j_run0000002", age_hours=2, state="running")

    with pytest.raises(PermissionError):
        cleanup.delete_job("j_run0000002")

    purged = cleanup.purge_job_iq("j_del0000001")
    assert purged["freed_bytes"] > 0
    assert not (job / "out" / "rf.iq").exists()

    removed = cleanup.delete_job("j_del0000001")
    assert removed["removed"] is True
    assert not job.exists()
    assert running.exists()


def test_entries_expose_has_truth(root: Path) -> None:
    job = make_job(root, "j_truth000001", age_hours=1)
    live = root / "jobs" / "live_20261203_000000"
    live.mkdir()
    (live / "truth.csv").write_text("utc,lat_deg,lon_deg\n0,1,2\n", encoding="utf-8")
    empty_live = root / "jobs" / "live_20261203_000001"
    empty_live.mkdir()

    assert (job / "out" / "truth.csv").is_file()
    assert cleanup.get_entry("j_truth000001")["has_truth"] is True
    assert cleanup.get_entry(live.name)["has_truth"] is True
    assert cleanup.get_entry(empty_live.name)["has_truth"] is False


def test_report_shape(root: Path) -> None:
    make_job(root, "j_rep0000001", age_hours=1, iq_mb=2)
    doc = cleanup.report()
    assert doc["disk"]["total_gb"] > 0
    assert doc["totals"]["jobs_bytes"] > 0
    assert doc["totals"]["iq_bytes"] >= 2 * MB
    keys = {c["key"] for c in doc["categories"]}
    assert {"jobs", "data_out", "logs"} <= keys
    assert doc["jobs"][0]["has_iq"] is True
    assert doc["policy"]["auto_clean"] in {True, False}


def test_estimate_iq_bytes() -> None:
    # 90 s at 2.5 Msps, int16 I/Q -> ~900 MB.
    size = cleanup.estimate_iq_bytes(90, 2_500_000)
    assert 900 * MB < size < 1_000 * MB


def test_bare_active_job_id_is_protected_under_runs_dir(
    root: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    import sys
    import types

    try:
        from app.services import quick
    except ImportError:
        quick = types.ModuleType("app.services.quick")
        monkeypatch.setitem(sys.modules, "app.services.quick", quick)

    active_job = make_job(root, "j_act0000001", age_hours=24 * 30, state="finished")
    other_job = make_job(root, "j_oth0000001", age_hours=24 * 30, state="finished")

    monkeypatch.setattr(
        quick,
        "active_ids",
        lambda: {"job_id": "j_act0000001", "stream_dir": ""},
        raising=False,
    )

    protected = cleanup._protected()
    assert str(active_job.resolve()) in protected
    assert str(other_job.resolve()) not in protected

    cleanup.sweep(
        dry_run=False,
        policy=policy(max_age_days=1, purge_iq_after_hours=1, keep_iq_newest=0),
    )
    assert active_job.exists()
    assert (active_job / "out" / "rf.iq").exists()
    assert not other_job.exists()

    with pytest.raises(PermissionError):
        cleanup.delete_job("j_act0000001")


def test_safety_verify_and_record_tx_audit(
    root: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    from app.services import health, safety

    monkeypatch.setattr(
        health,
        "fpga_status",
        lambda: {
            "path": "/usr/share/uhd/images/usrp_b210_fpga.bin",
            "md5": "deadbeef",
            "expected": "f8a3511c7a2a5d13ed07a494b49c874e",
            "ok": False,
        },
    )
    ok, reason = safety.verify_fpga_for_tx()
    assert ok is False
    assert "mismatch" in reason.lower()

    audit_path = safety.record_tx_audit(
        "quick",
        False,
        reason,
        {"signal": "GPS L1 C/A", "freq": 1_575_420_000.0},
    )
    assert audit_path == root / "logs" / "tx_audit.ndjson"

    monkeypatch.setattr(
        health,
        "fpga_status",
        lambda: {
            "path": "/usr/share/uhd/images/usrp_b210_fpga.bin",
            "md5": "f8a3511c7a2a5d13ed07a494b49c874e",
            "expected": "f8a3511c7a2a5d13ed07a494b49c874e",
            "ok": True,
        },
    )
    ok2, reason2 = safety.verify_fpga_for_tx()
    assert ok2 is True
    safety.record_tx_audit(
        "api_jobs_tx",
        True,
        reason2,
        {"job_id": "j_1", "tx_channel": 0},
    )

    lines = audit_path.read_text(encoding="utf-8").splitlines()
    assert len(lines) == 2
    first = json.loads(lines[0])
    second = json.loads(lines[1])
    assert first["source"] == "quick"
    assert first["allowed"] is False
    assert first["params"]["signal"] == "GPS L1 C/A"
    assert second["source"] == "api_jobs_tx"
    assert second["allowed"] is True
    assert second["params"]["tx_channel"] == 0
