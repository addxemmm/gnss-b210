from __future__ import annotations

import json
from pathlib import Path

import phone_sidecar
import pytest


def _write_session(path: Path, tag: str, states: list[dict]) -> None:
    records = [{"type": "session_start", "tag": tag, "utc": "2026-11-30 05:00:00 UTC"}]
    records.extend(states)
    path.write_text("\n".join(json.dumps(item) for item in records) + "\n", encoding="utf-8")


def _state(cn0: float, eph: bool = True) -> dict:
    return {
        "type": "state",
        "utc": "2026-11-30 05:00:01 UTC",
        "fix": 3,
        "used": 2,
        "visible": 3,
        "systems": {"GPS": {"visible": 2, "used": 2}, "GAL": {"visible": 1, "used": 0}},
        "satellites": [
            {"sys": "GPS", "prn": 12, "cn0": cn0, "eph": eph},
            {"sys": "GAL", "prn": 5, "cn0": cn0 - 6.0, "eph": False},
            {"sys": "GAL", "prn": 6, "cn0": 0.0, "eph": False},
        ],
    }


def test_summarize_session_reports_systems_and_rf(tmp_path: Path) -> None:
    log = tmp_path / "sidecar.ndjson"
    _write_session(log, "sidecar", [_state(40.0), _state(46.0)])
    summary = phone_sidecar.summarize_session(log, min_cn0=38.0)
    assert summary["states"] == 2
    assert summary["fix_max"] == 3
    assert summary["used_max"] == 2
    assert summary["systems"]["GPS"]["visible"] == 2
    assert summary["systems"]["GAL"]["visible"] == 1
    assert summary["eph_systems"] == ["GPS"]
    assert summary["cn0_median_dbhz"] == pytest.approx(40.0)
    assert summary["cn0_max_dbhz"] == pytest.approx(46.0)
    assert summary["rf_effective"] is True

    low = phone_sidecar.summarize_session(log, min_cn0=50.0)
    assert low["rf_effective"] is False


def test_find_session_prefers_tag(tmp_path: Path) -> None:
    old = tmp_path / "a.ndjson"
    new = tmp_path / "b.ndjson"
    _write_session(old, "other", [_state(20.0)])
    _write_session(new, "wanted", [_state(44.0)])
    assert phone_sidecar.find_session(tmp_path, "wanted") == new
    assert phone_sidecar.find_session(tmp_path) in (old, new)


def _measurement(agc: float, adr_states: list[int]) -> dict:
    sats = [
        {
            "sys": "GPS",
            "svid": 10 + index,
            "freq_hz": 1575420030.0,
            "cn0": 40.0,
            "pr_rate": -300.0,
            "adr_state": adr_state,
            "agc_db": agc,
        }
        for index, adr_state in enumerate(adr_states)
    ]
    return {
        "type": "measurement",
        "utc": "2026-11-30 05:00:01 UTC",
        "clock_ns": 123456789,
        "agc_db": agc,
        "sats": sats,
    }


def test_summarize_session_parses_measurements(tmp_path: Path) -> None:
    log = tmp_path / "meas.ndjson"
    _write_session(
        log,
        "meas",
        [
            _state(40.0),
            _measurement(40.0, [1, 8, 5, 3]),
            _measurement(42.0, [1, 1]),
            _measurement(44.0, [5]),
        ],
    )
    summary = phone_sidecar.summarize_session(log)
    assert summary["states"] == 1
    assert summary["measurement_epochs"] == 3
    # Five 40 dB values (epoch + 4 sats), three 42 dB, two 44 dB -> median 41.
    assert summary["agc_median_db"] == pytest.approx(41.0)
    assert summary["agc_min_db"] == pytest.approx(40.0)
    assert summary["agc_max_db"] == pytest.approx(44.0)
    # adr_state 5 (valid+cycle slip) x2 and 3 (valid+reset); 8 is valid-less, 1 is clean.
    assert summary["cycle_slip_count"] == 3


def test_summarize_session_without_measurements_keeps_keys(tmp_path: Path) -> None:
    log = tmp_path / "state_only.ndjson"
    _write_session(log, "state", [_state(45.0)])
    summary = phone_sidecar.summarize_session(log)
    assert summary["measurement_epochs"] == 0
    assert summary["agc_median_db"] is None
    assert summary["agc_min_db"] is None
    assert summary["agc_max_db"] is None
    assert summary["cycle_slip_count"] == 0


def test_parser_accepts_m16_flags() -> None:
    args = phone_sidecar.build_parser().parse_args(
        [
            "--serial",
            "e03e3272",
            "--tag",
            "m16_1_selftest",
            "--clear-aiding",
            "--raw-meas",
            "--full-fix-timeout",
            "180",
            "--seconds",
            "10",
        ]
    )
    assert args.tag == "m16_1_selftest"
    assert args.clear_aiding is True
    assert args.raw_meas is True
    assert args.full_fix_timeout == 180.0
    assert args.seconds == 10.0


def test_parser_defaults_keep_backward_compatibility() -> None:
    args = phone_sidecar.build_parser().parse_args([])
    assert args.tag is None
    assert args.clear_aiding is False
    assert args.raw_meas is False
    assert args.full_fix_timeout is None
    assert args.seconds == 15.0


def test_snapshot_sends_clear_aiding_before_start(tmp_path: Path, monkeypatch) -> None:
    class Ok:
        returncode = 0
        stdout = ""
        stderr = ""

    calls: list[tuple[str, ...]] = []

    def fake_run(serial: str, *args: str, **kwargs):
        calls.append(args)
        return Ok()

    monkeypatch.setattr(phone_sidecar, "run_adb", fake_run)
    monkeypatch.setattr(phone_sidecar.time, "sleep", lambda _seconds: None)
    payload = phone_sidecar.snapshot(
        "e03e3272",
        0.0,
        "m16_1_selftest",
        tmp_path / "pull",
        clear_aiding=True,
        raw_meas=True,
    )
    actions = [args[args.index("-a") + 1] for args in calls if "-a" in args]
    assert actions.index(phone_sidecar.ACTION_CLEAR_AIDING) < actions.index(
        phone_sidecar.ACTION_START
    )
    start_args = next(args for args in calls if phone_sidecar.ACTION_START in args)
    assert list(start_args[start_args.index("--ez") : start_args.index("--ez") + 3]) == [
        "--ez",
        "raw_meas",
        "true",
    ]
    assert payload["clear_aiding"] is True
    assert payload["raw_meas"] is True
    assert payload["status"] == "no_session"


def test_main_uses_exact_tag_for_single_snapshot(tmp_path: Path, monkeypatch) -> None:
    tags: list[str] = []

    def fake_snapshot(serial, seconds, tag, workdir, **kwargs):
        tags.append(tag)
        return {"connected": True, "status": "ok", "tag": tag}

    monkeypatch.setattr(phone_sidecar, "detect_serial", lambda explicit=None: "e03e3272")
    monkeypatch.setattr(phone_sidecar, "snapshot", fake_snapshot)
    rc = phone_sidecar.main(["--tag", "solo", "--out-dir", str(tmp_path)])
    assert rc == 0
    assert tags == ["solo"]


def test_main_indexes_explicit_tag_for_multiple_snapshots(tmp_path: Path, monkeypatch) -> None:
    tags: list[str] = []

    def fake_snapshot(serial, seconds, tag, workdir, **kwargs):
        tags.append(tag)
        return {"connected": True, "status": "ok", "tag": tag}

    monkeypatch.setattr(phone_sidecar, "detect_serial", lambda explicit=None: "e03e3272")
    monkeypatch.setattr(phone_sidecar, "snapshot", fake_snapshot)
    monkeypatch.setattr(phone_sidecar.time, "sleep", lambda _seconds: None)
    rc = phone_sidecar.main(["--tag", "multi", "--count", "2", "--out-dir", str(tmp_path)])
    assert rc == 0
    assert tags == ["multi_0", "multi_1"]


def test_find_session_prefers_newest_tagged_session(tmp_path: Path) -> None:
    from datetime import datetime, timezone

    older = tmp_path / "session_20261204_155218.ndjson"
    newer = tmp_path / "session_20261204_155333.ndjson"
    older.write_text(
        json.dumps(
            {"type": "session_start", "tag": "m16_1_selftest", "utc": "2026-12-04 07:52:18 UTC"}
        )
        + "\n",
        encoding="utf-8",
    )
    newer.write_text(
        json.dumps(
            {"type": "session_start", "tag": "m16_1_selftest", "utc": "2026-12-04 07:53:33 UTC"}
        )
        + "\n",
        encoding="utf-8",
    )
    # Simulate adb pull giving both files the same transfer mtime.
    stamp = datetime(2026, 12, 4, 8, 0, tzinfo=timezone.utc).timestamp()
    import os

    os.utime(older, (stamp, stamp))
    os.utime(newer, (stamp, stamp))
    assert phone_sidecar.find_session(tmp_path, "m16_1_selftest") == newer
    assert phone_sidecar.find_session(tmp_path) == newer
    assert phone_sidecar.find_session(tmp_path, "missing") is None


def test_no_device_is_not_an_error(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(phone_sidecar, "detect_serial", lambda explicit=None: None)
    report = tmp_path / "sidecar.json"
    rc = phone_sidecar.main(["--json-out", str(report)])
    assert rc == 0
    payload = json.loads(report.read_text(encoding="utf-8"))
    assert payload["connected"] is False
    assert payload["status"] == "no_device"


def test_snapshot_reports_start_failure(tmp_path: Path, monkeypatch) -> None:
    class Failed:
        returncode = 1
        stdout = ""
        stderr = "no activity"

    monkeypatch.setattr(phone_sidecar, "run_adb", lambda *a, **k: Failed())
    payload = phone_sidecar.snapshot("e03e3272", 0.0, "tag", tmp_path / "pull")
    assert payload["connected"] is True
    assert payload["status"] == "start_failed"
    assert "no activity" in payload["error"]


class _AdbResult:
    def __init__(self, returncode: int = 0, stdout: str = "", stderr: str = "") -> None:
        self.returncode = returncode
        self.stdout = stdout
        self.stderr = stderr


def test_snapshot_pulls_only_the_matching_remote_session(
    tmp_path: Path, monkeypatch
) -> None:
    old_remote = f"{phone_sidecar.PHONE_LOGS}/session_20261218_110000.ndjson"
    new_remote = f"{phone_sidecar.PHONE_LOGS}/session_20261218_120000.ndjson"
    list_calls = 0
    pull_calls: list[tuple[str, ...]] = []

    def fake_run(serial: str, *args: str, **kwargs):
        nonlocal list_calls
        if args[:3] == ("shell", "ls", "-t"):
            list_calls += 1
            if list_calls == 1:
                return _AdbResult(stdout=f"{old_remote}\n")
            return _AdbResult(stdout=f"{new_remote}\n{old_remote}\n")
        if args[0] == "pull":
            pull_calls.append(args)
            target = Path(args[2])
            _write_session(target, "target_tag", [_state(42.0)])
            return _AdbResult()
        return _AdbResult()

    monkeypatch.setattr(phone_sidecar, "run_adb", fake_run)
    monkeypatch.setattr(phone_sidecar.time, "sleep", lambda _seconds: None)
    workdir = tmp_path / "pull"
    payload = phone_sidecar.snapshot("e03e3272", 0.0, "target_tag", workdir)
    assert payload["status"] == "ok"
    assert payload["session"] == "session_20261218_120000.ndjson"
    assert payload["rf_effective"] is True
    assert len(pull_calls) == 1
    assert pull_calls[0] == (
        "pull",
        new_remote,
        str(workdir / "session_20261218_120000.ndjson"),
    )


def test_snapshot_checks_session_tags_newest_first(
    tmp_path: Path, monkeypatch
) -> None:
    newest = f"{phone_sidecar.PHONE_LOGS}/session_20261218_120000.ndjson"
    older = f"{phone_sidecar.PHONE_LOGS}/session_20261218_110000.ndjson"
    tags_by_name = {
        "session_20261218_120000.ndjson": "other_tag",
        "session_20261218_110000.ndjson": "wanted",
    }
    pull_calls: list[tuple[str, ...]] = []

    def fake_run(serial: str, *args: str, **kwargs):
        if args[:3] == ("shell", "ls", "-t"):
            return _AdbResult(stdout=f"{newest}\n{older}\n")
        if args[0] == "pull":
            pull_calls.append(args)
            remote_name = Path(args[1]).name
            _write_session(Path(args[2]), tags_by_name[remote_name], [_state(40.0)])
            return _AdbResult()
        return _AdbResult()

    monkeypatch.setattr(phone_sidecar, "run_adb", fake_run)
    monkeypatch.setattr(phone_sidecar.time, "sleep", lambda _seconds: None)
    payload = phone_sidecar.snapshot("e03e3272", 0.0, "wanted", tmp_path / "pull")
    assert payload["status"] == "ok"
    assert payload["session"] == "session_20261218_110000.ndjson"
    assert [call[1] for call in pull_calls] == [newest, older]


def test_snapshot_falls_back_to_full_pull_when_ls_fails(
    tmp_path: Path, monkeypatch
) -> None:
    pull_calls: list[tuple[str, ...]] = []

    def fake_run(serial: str, *args: str, **kwargs):
        if args[:3] == ("shell", "ls", "-t"):
            return _AdbResult(returncode=2, stderr="No such file or directory")
        if args[0] == "pull":
            pull_calls.append(args)
            target_dir = Path(args[2])
            _write_session(
                target_dir / "session_20261218_120000.ndjson",
                "fallback_tag",
                [_state(44.0)],
            )
            return _AdbResult()
        return _AdbResult()

    monkeypatch.setattr(phone_sidecar, "run_adb", fake_run)
    monkeypatch.setattr(phone_sidecar.time, "sleep", lambda _seconds: None)
    workdir = tmp_path / "pull"
    payload = phone_sidecar.snapshot("e03e3272", 0.0, "fallback_tag", workdir)
    assert payload["status"] == "ok"
    assert payload["session"] == "session_20261218_120000.ndjson"
    assert pull_calls == [("pull", phone_sidecar.PHONE_LOGS, str(workdir))]


def test_snapshot_falls_back_to_full_pull_when_target_pull_fails(
    tmp_path: Path, monkeypatch
) -> None:
    remote = f"{phone_sidecar.PHONE_LOGS}/session_20261218_120000.ndjson"
    pull_calls: list[tuple[str, ...]] = []

    def fake_run(serial: str, *args: str, **kwargs):
        if args[:3] == ("shell", "ls", "-t"):
            return _AdbResult(stdout=f"{remote}\n")
        if args[0] == "pull":
            pull_calls.append(args)
            if args[1] == phone_sidecar.PHONE_LOGS:
                _write_session(
                    Path(args[2]) / "session_20261218_120000.ndjson",
                    "retry_tag",
                    [_state(41.0)],
                )
                return _AdbResult()
            return _AdbResult(returncode=1, stderr="remote object vanished")
        return _AdbResult()

    monkeypatch.setattr(phone_sidecar, "run_adb", fake_run)
    monkeypatch.setattr(phone_sidecar.time, "sleep", lambda _seconds: None)
    payload = phone_sidecar.snapshot("e03e3272", 0.0, "retry_tag", tmp_path / "pull")
    assert payload["status"] == "ok"
    assert pull_calls[-1] == (
        "pull",
        phone_sidecar.PHONE_LOGS,
        str(tmp_path / "pull"),
    )


def test_offline_log_summary_writes_json(tmp_path: Path) -> None:
    _write_session(tmp_path / "offline.ndjson", "offline", [_state(42.0)])
    report = tmp_path / "summary.json"
    rc = phone_sidecar.main(["--log", str(tmp_path), "--json-out", str(report)])
    assert rc == 0
    payload = json.loads(report.read_text(encoding="utf-8"))
    assert payload["connected"] is True
    assert payload["rf_effective"] is True
