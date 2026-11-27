import json
from argparse import Namespace
from pathlib import Path

import phone_validate
import pytest


def test_start_and_stop_commands_are_explicit():
    args = phone_validate.start_args("run-42", keep_screen_on=True)
    assert args[:3] == ["shell", "am", "start"]
    assert "-n" in args and phone_validate.ACTIVITY in args
    assert "io.github.addxemmm.gnsscope.action.START" in args
    assert "run-42" in args
    assert "keep_screen_on" in args
    stop = phone_validate.stop_args()
    assert "io.github.addxemmm.gnsscope.action.STOP" in stop


def test_session_tag_and_find_session(tmp_path):
    older = tmp_path / "session_1.ndjson"
    newer = tmp_path / "session_2.ndjson"
    older.write_text(
        json.dumps({"type": "session_start", "tag": "wanted"}) + "\n", encoding="utf-8"
    )
    newer.write_text(
        json.dumps({"type": "session_start", "tag": "other"}) + "\n", encoding="utf-8"
    )
    assert phone_validate.session_tag(older) == "wanted"
    assert phone_validate.find_session(tmp_path, "wanted") == older
    assert phone_validate.find_session(tmp_path, "missing") == newer
    with pytest.raises(SystemExit):
        phone_validate.find_session(tmp_path / "empty", "x")


def test_build_probe_args_carries_truth_and_band_options(tmp_path):
    options = Namespace(
        require=["GPS:1176.45"],
        require_eph=["QZS"],
        truth=Path("truth.csv"),
        truth_tolerance_m=25.0,
        truth_speed_tolerance_mps=1.5,
        expect_lat=-1.2864,
        expect_lon=36.8172,
        expect_alt=1795.0,
        tolerance_m=30.0,
        min_cn0=25.0,
        min_used=4,
        band_only=True,
    )
    args = phone_validate.build_probe_args(
        tmp_path / "session.ndjson", "tag-1", options, tmp_path / "report.json"
    )
    assert args[0] == "phone"
    assert "--log" in args
    assert "--tag" in args and "tag-1" in args
    assert "--require" in args and "GPS:1176.45" in args
    assert "--require-eph" in args and "QZS" in args
    assert "--truth" in args and "truth.csv" in args
    assert "--truth-tolerance-m" in args and "25.0" in args
    assert "--truth-speed-tolerance-mps" in args and "1.5" in args
    assert "--expect-lat" in args and "-1.2864" in args
    assert "--expect-lon" in args and "36.8172" in args
    assert "--band-only" in args
    assert "--json-out" in args


def test_default_tag_is_filesystem_safe():
    tag = phone_validate.default_tag()
    assert tag.startswith("phone_")
    assert all(char.isalnum() or char in "_-" for char in tag)
