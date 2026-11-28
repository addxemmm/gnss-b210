"""Tests for the SSOT progress renderer (python/render_progress.py)."""

from __future__ import annotations

import copy
import json
from pathlib import Path

import pytest

import render_progress

REPO_ROOT = Path(__file__).resolve().parents[2]
REAL_STATUS = REPO_ROOT / "docs" / "tracking" / "status.json"


def test_real_status_schema_and_metrics() -> None:
    data = json.loads(REAL_STATUS.read_text(encoding="utf-8"))
    metrics = render_progress.validate_status(data)
    assert metrics.total == 16
    assert metrics.code_pass == 16
    assert metrics.self_check_pass == 16
    assert metrics.gnss_sdr_static_pass == 11
    assert metrics.ub482_static_pass >= 2
    assert metrics.phone_static_pass == 4
    assert metrics.phone_dynamic_pass == 4


def test_render_and_check_roundtrip(tmp_path: Path) -> None:
    rc = render_progress.run(REAL_STATUS, tmp_path, check=False)
    assert rc == 0

    html_file = tmp_path / "PROGRESS_TABLE.html"
    md_file = tmp_path / "PROGRESS_TABLE.md"
    assert html_file.exists()
    assert md_file.exists()

    html_text = html_file.read_text(encoding="utf-8")
    md_text = md_file.read_text(encoding="utf-8")
    for required in ("GPS L1 C/A", "Galileo E1", "BeiDou B1I", "GLONASS G1 C/A", "QZSS L1 C/A", "BeiDou B2b"):
        assert required in html_text
        assert required in md_text
    assert "data-filter-sys" in html_text
    assert "UB482_PASS" in html_text
    assert "sig-search" in html_text
    assert "当前立即可执行的下一步" in html_text
    assert "Next Up" in md_text

    assert render_progress.run(REAL_STATUS, tmp_path, check=True) == 0

    md_file.write_text(md_text + "\nmanual edit\n", encoding="utf-8")
    assert render_progress.run(REAL_STATUS, tmp_path, check=True) == 1


def test_invalid_status_raises() -> None:
    data = copy.deepcopy(json.loads(REAL_STATUS.read_text(encoding="utf-8")))
    data["signals"][0]["phone"]["static"] = "unknown_status"
    with pytest.raises(ValueError, match="invalid status"):
        render_progress.validate_status(data)
