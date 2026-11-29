"""Mock-only tests for the automated TTFF runner (no phone/server/radio)."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

import ttff_runner
from ttff_runner import RunRecord, Runner, build_payload, find_session


class FakeQuick:
    def __init__(self) -> None:
        self.started = 0
        self.stopped = 0
        self.no_tx = 0

    def start(self, payload: dict) -> dict:
        self.started += 1
        return {"state": "queued"}

    def status(self) -> dict:
        return {}

    def stop(self) -> dict:
        self.stopped += 1
        return {"stopped": True}

    def wait_transmitting(self, timeout: float = 120.0) -> dict:
        return {"tx_started_at": "2026-11-29T10:00:00+00:00"}

    def ensure_no_tx(self, timeout: float = 30.0) -> None:
        self.no_tx += 1


class FakePhone:
    def __init__(self) -> None:
        self.reboots = 0
        self.ready = 0

    def reboot_and_wait(self, timeout: float = 240.0) -> None:
        self.reboots += 1

    def ensure_ready(self) -> None:
        self.ready += 1


def make_runner(tmp_path: Path, capture=None) -> Runner:
    return Runner(
        quick=FakeQuick(),
        phone=FakePhone(),
        capture=capture or (lambda tag, out_dir, seconds: None),
        out_root=tmp_path,
        capture_s=1.0,
        ttff_limit_s=150.0,
    )


def write_session(path: Path, tag: str, states: list[dict]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    lines = [
        json.dumps({"type": "session_start", "utc": "2026-11-29 10:00:00 UTC", "tag": tag}),
        *[json.dumps({"type": "state", **state}) for state in states],
    ]
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def test_payload_is_static_loop_and_carries_signal_defaults() -> None:
    payload = build_payload(ttff_runner.SIGNALS["bds_b1i"])
    assert payload["mode"] == "static"
    assert payload["signal"] == "BeiDou B1I"
    assert payload["loop"] is True and payload["tx"] is True
    assert payload["fs"] == 4_092_000.0
    assert payload["cn0"] == 50.0
    assert payload["gain"] == 89.75
    assert payload["bds_max_sat"] == 10


def test_finally_stops_tx_when_capture_raises(tmp_path: Path) -> None:
    def boom(tag: str, out_dir: Path, seconds: float) -> None:
        raise RuntimeError("capture failed")

    runner = make_runner(tmp_path, capture=boom)
    record = runner.run_once("bds_b1i", 1)
    assert record.status == "error"
    assert "capture failed" in (record.reason or "")
    assert runner.quick.stopped == 1  # type: ignore[attr-defined]
    assert runner.quick.started == 1  # type: ignore[attr-defined]


def test_score_uses_tx_start_anchor(tmp_path: Path) -> None:
    tag = "m23_test"
    session = tmp_path / "run" / "pull" / "logs" / "session_x.ndjson"
    write_session(
        session,
        tag,
        [
            {"utc": "2026-11-29 10:00:10 UTC", "fix": 0},
            {
                "utc": "2026-11-29 10:00:40 UTC",
                "fix": 3,
                "used": 5,
                "location": {"lat": 1.0, "lon": 2.0, "alt_m": 3.0},
            },
        ],
    )
    runner = make_runner(tmp_path)
    record = RunRecord("bds_b1i", 1, tag, "2026-11-29T09:59:00+00:00")
    record.tx_started_utc = "2026-11-29T10:00:00+00:00"
    scored = runner._score(record, tmp_path / "run", tag)
    assert scored.status == "fixed"
    assert scored.ttff_s == pytest.approx(40.0)


def test_find_session_matches_tag(tmp_path: Path) -> None:
    logs = tmp_path / "logs"
    write_session(logs / "a.ndjson", "other", [])
    write_session(logs / "b.ndjson", "wanted", [])
    assert find_session(logs, "wanted").name == "b.ndjson"  # type: ignore[union-attr]
    assert find_session(tmp_path / "missing", "wanted") is None


def test_two_consecutive_slow_runs_stop_the_signal(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    runner = make_runner(tmp_path)
    values = iter([30.0, 200.0, 210.0, 40.0])
    calls: list[int] = []

    def fake_once(key: str, index: int) -> RunRecord:
        calls.append(index)
        value = next(values)
        record = RunRecord(key, index, f"t{index}", ttff_runner.utc_now())
        record.ttff_s = value
        record.status = "fixed" if value is not None else "no_fix"
        runner.results.append(record)
        return record

    monkeypatch.setattr(runner, "run_once", fake_once)
    outcome = runner.run_signal("bds_b1i", 10)
    assert outcome == "stop_loss"
    assert calls == [1, 2, 3]


def test_error_runs_are_retried_on_resume(tmp_path: Path) -> None:
    runner = make_runner(tmp_path)
    runner.results.append(
        RunRecord("gal_e1", 1, "t1", ttff_runner.utc_now(), status="error")
    )
    runner.results.append(
        RunRecord("gal_e1", 2, "t2", ttff_runner.utc_now(), status="fixed", ttff_s=50.0)
    )
    assert runner.completed("gal_e1", 1) is False
    assert runner.completed("gal_e1", 2) is True


def test_resume_skips_completed_runs(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    runner = make_runner(tmp_path)
    runner.results.append(RunRecord("bds_b1i", 1, "t1", ttff_runner.utc_now()))
    calls: list[int] = []

    def fake_once(key: str, index: int) -> RunRecord:
        calls.append(index)
        record = RunRecord(key, index, f"t{index}", ttff_runner.utc_now())
        record.ttff_s = 20.0
        record.status = "fixed"
        runner.results.append(record)
        return record

    monkeypatch.setattr(runner, "run_once", fake_once)
    outcome = runner.run_signal("bds_b1i", 3, resume=True)
    assert outcome == "done"
    assert calls == [2, 3]


def test_capture_pulls_only_the_newest_session(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    calls: list[tuple] = []

    monkeypatch.setattr(ttff_runner.pv, "start_session", lambda *a, **k: None)
    monkeypatch.setattr(ttff_runner.pv, "wait_capture", lambda *a, **k: None)
    monkeypatch.setattr(ttff_runner.pv, "stop_session", lambda *a, **k: None)
    monkeypatch.setattr(ttff_runner.pv, "dump_logcat", lambda *a, **k: None)

    class Proc:
        stdout = "session_new.ndjson\nsession_old.ndjson\n"

    def fake_adb(*args, **kwargs):
        calls.append(args)
        return Proc()

    monkeypatch.setattr(ttff_runner.pv, "run_adb", fake_adb)
    ttff_runner.capture_phone("serial", "tag", tmp_path, 1.0)
    pulls = [args for args in calls if "pull" in args]
    assert len(pulls) == 1
    assert pulls[0][-2].endswith("session_new.ndjson")


def test_retry_failed_marks_slow_and_no_fix_runs_incomplete(tmp_path: Path) -> None:
    runner = make_runner(tmp_path)
    runner.results.append(RunRecord("gal_e1", 1, "t1", ttff_runner.utc_now(), status="no_fix"))
    runner.results.append(
        RunRecord("gal_e1", 2, "t2", ttff_runner.utc_now(), status="fixed", ttff_s=180.0)
    )
    runner.results.append(
        RunRecord("gal_e1", 3, "t3", ttff_runner.utc_now(), status="fixed", ttff_s=50.0)
    )
    runner.retry_failed = True
    assert runner.completed("gal_e1", 1) is False
    assert runner.completed("gal_e1", 2) is False
    assert runner.completed("gal_e1", 3) is True


def test_save_results_writes_json_and_csv(tmp_path: Path) -> None:
    runner = make_runner(tmp_path)
    runner.results.append(
        RunRecord("gal_e1", 1, "t1", "2026-11-29T10:00:00+00:00", ttff_s=42.0, status="fixed")
    )
    runner.save_results()
    doc = json.loads((tmp_path / "results.json").read_text(encoding="utf-8"))
    assert doc["runs"][0]["ttff_s"] == 42.0
    header = (tmp_path / "results.csv").read_text(encoding="utf-8").splitlines()[0]
    assert "ttff_s" in header and "signal" in header
