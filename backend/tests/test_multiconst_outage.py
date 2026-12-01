"""Tests for M7-1 same-frequency Multi L1 composites and M8-1 outage windows."""

from __future__ import annotations

from pathlib import Path

import pytest
from pydantic import ValidationError

from app.api import gnss as gnss_api
from app.api import jobs as jobs_api
from app.api import quick as quick_api
from app.models import OutageWindow
from app.services import defaults, jobs, quick


def test_capabilities_includes_multi_l1_composites() -> None:
    caps = gnss_api.capabilities()
    assert "Multi" in caps["systems"]
    assert "Multi L1 (GPS+GAL)" in caps["implemented"]
    assert "Multi L1 (GPS+GAL+QZSS)" in caps["implemented"]
    assert "Multi Wideband (BDS+GPS+GAL)" in caps["implemented"]
    multi_rows = [row for row in caps["signals"] if row["system"] == "Multi"]
    assert len(multi_rows) == 3
    l1_rows = [row for row in multi_rows if row["signal"].startswith("L1 ")]
    assert all(row["freq_mhz"] == 1575.42 and row["status"] == "implemented" for row in l1_rows)
    wide = next(row for row in multi_rows if row["signal"].startswith("Wideband"))
    assert wide["freq_mhz"] == 1568.259
    assert wide["min_fs_msps"] == 20.46
    assert wide["status"] == "implemented"


def test_wideband_profile_and_flags_stay_in_sync() -> None:
    sig = "Multi Wideband (BDS+GPS+GAL)"
    assert sig in defaults.SIGNAL_PROFILES
    assert defaults._SIGNAL_CARRIER[sig] == 1_568_259_000.0
    assert sig in quick.SIGNAL_RF
    assert sig in quick_api.SUPPORTED_SIGNALS
    flags = quick._signal_defaults(sig)
    assert flags["wideband"] is True
    assert flags["galileo"] is True
    assert flags["beidou"] is True


def test_multi_l1_profiles_and_flags_stay_in_sync() -> None:
    for sig, expect_qzss in [
        ("Multi L1 (GPS+GAL)", False),
        ("Multi L1 (GPS+GAL+QZSS)", True),
    ]:
        assert sig in defaults.SIGNAL_PROFILES
        assert defaults._SIGNAL_CARRIER[sig] == 1_575_420_000.0
        assert sig in quick.SIGNAL_RF
        assert sig in quick_api.SUPPORTED_SIGNALS
        assert sig in jobs._SIGNAL_FLAGS
        flags = quick._signal_defaults(sig)
        assert flags["galileo"] is True
        assert flags["qzss"] is expect_qzss


def test_outage_window_validation() -> None:
    win = OutageWindow(start_s=90.0, end_s=105.0)
    assert win.start_s == 90.0
    assert win.end_s == 105.0
    with pytest.raises(ValidationError):
        OutageWindow(start_s=-1.0, end_s=5.0)
    with pytest.raises(ValidationError):
        OutageWindow(start_s=50.0, end_s=50.0)
    with pytest.raises(ValidationError):
        OutageWindow(start_s=60.0, end_s=50.0)


def test_clip_outage_windows_shifts_across_live_chunks() -> None:
    windows = [{"start_s": 90.0, "end_s": 135.0}, {"start_s": 150.0, "end_s": 160.0}]
    # Chunk 0 [0, 60): no overlap
    assert quick._clip_outage_windows(windows, 0.0, 60.0) == []
    # Chunk 1 [60, 120): 90..120 -> 30..60
    assert quick._clip_outage_windows(windows, 60.0, 60.0) == [(30.0, 60.0)]
    # Chunk 2 [120, 180): 120..135 -> 0..15, 150..160 -> 30..40
    assert quick._clip_outage_windows(windows, 120.0, 60.0) == [(0.0, 15.0), (30.0, 40.0)]
    # Chunk 3 [180, 240): no overlap
    assert quick._clip_outage_windows(windows, 180.0, 60.0) == []


def test_jobs_build_cmd_forwards_multi_l1_and_outage(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(jobs.settings, "root", tmp_path)
    rinex = tmp_path / "brdc.n"
    rinex.write_text("", encoding="utf-8")
    req = jobs_api.JobParams(
        signal="Multi L1 (GPS+GAL+QZSS)",
        rinex=str(rinex),
        start="2026-11-25T00:00:00Z",
        outage_windows=[OutageWindow(start_s=90.0, end_s=105.0)],
    )
    job = {
        "id": "job-m71-m81",
        "params": req.model_dump(),
    }
    cmd = jobs._build_cmd(job)
    assert "--galileo" in cmd
    assert "--qzss" in cmd
    assert "--with-gps" in cmd
    assert "--no-gps" not in cmd
    idx = cmd.index("--outage")
    assert cmd[idx + 1] == "90:105"
