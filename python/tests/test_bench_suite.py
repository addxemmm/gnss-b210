"""Mock-only tests for the shielded-box bench suite (no server/COM5/ADB/RF)."""

from __future__ import annotations

import json
from datetime import UTC, datetime
from pathlib import Path

import pytest

import bench_suite


def preflight_ok() -> dict:
    return {
        "schema": 1,
        "ok": True,
        "blocking": [],
        "warnings": [],
        "checks": [
            {"id": check_id, "ok": True, "required": True, "detail": "ok"}
            for check_id in ("fpga_md5", "usb3_5000m", "no_tx")
        ],
    }


class FakeHooks:
    """Deterministic stand-ins for bench_preflight, quick/*, probes and ADB."""

    def __init__(self) -> None:
        self.preflight_calls = 0
        self.started: list[dict] = []
        self.stops = 0
        self.no_tx_calls = 0
        self.status_calls = 0
        self.preflight_report = preflight_ok()
        self.start_doc = {
            "id": "s_test",
            "state": "transmitting",
            "underflows": 0,
            "source_stalls": 0,
        }
        self.status_doc: dict = {"session": {"underflows": 0, "source_stalls": 0}}
        self.start_error: Exception | None = None
        self.probe_error: Exception | None = None
        self.ub482_result: dict = {
            "passed": True,
            "nmea": {"used": 12, "visible": 16, "cn0_max": 46.5},
            "error": {"error_3d_m": 2.5},
        }
        self.phone_result: dict = {
            "passed": True,
            "fix": {"used_max": 10, "visible_max": 14, "cn0_max": 44.0},
            "truth": {"last_3d_m": 4.0},
        }
        self.obs_result: dict = {"passed": True, "epochs": 10}
        self.no_tx_result = True
        self.stop_result = {"stopped": True}
        self.ub482_pass = True

    def preflight(self) -> dict:
        self.preflight_calls += 1
        return self.preflight_report

    def start(self, payload: dict) -> dict:
        if self.start_error is not None:
            raise self.start_error
        self.started.append(payload)
        return dict(self.start_doc)

    def stop(self) -> dict:
        self.stops += 1
        return dict(self.stop_result)

    def status(self) -> dict:
        self.status_calls += 1
        return dict(self.status_doc)

    def verify_no_tx(self) -> bool:
        self.no_tx_calls += 1
        return self.no_tx_result

    def ub482(self, case: bench_suite.Case, case_dir: Path) -> dict:
        if self.probe_error is not None:
            raise self.probe_error
        return {**self.ub482_result, "passed": self.ub482_pass}

    def phone(self, case: bench_suite.Case, case_dir: Path) -> dict:
        return dict(self.phone_result)

    def obs_quality(self, case: bench_suite.Case, case_dir: Path) -> dict:
        return dict(self.obs_result)


def make_runner(
    hooks: FakeHooks, *, max_consecutive_failures: int = 2, use_status: bool = True
) -> bench_suite.SuiteRunner:
    return bench_suite.SuiteRunner(
        preflight_fn=hooks.preflight,
        start_tx_fn=hooks.start,
        stop_tx_fn=hooks.stop,
        verify_no_tx_fn=hooks.verify_no_tx,
        probe_ub482_fn=hooks.ub482,
        probe_phone_fn=hooks.phone,
        obs_quality_fn=hooks.obs_quality,
        status_fn=hooks.status if use_status else None,
        max_consecutive_failures=max_consecutive_failures,
    )


def test_profiles_are_deterministic_and_cover_the_contract() -> None:
    assert set(bench_suite.PROFILES) == {"smoke", "standard", "impairments", "full"}
    assert [c.name for c in bench_suite.PROFILES["smoke"]] == ["gps_l1ca", "multi_wideband"]
    assert [c.name for c in bench_suite.PROFILES["standard"]] == [
        "gps_l1ca",
        "bds_b1i",
        "gal_e1",
        "glo_g1",
        "multi_l1",
        "multi_wideband",
    ]
    assert [c.name for c in bench_suite.PROFILES["full"]] == [
        *[c.name for c in bench_suite.PROFILES["standard"]],
        *[c.name for c in bench_suite.PROFILES["impairments"]],
    ]
    for case in bench_suite.PROFILES["full"]:
        payload = case.payload
        assert payload["signal"] == case.signal
        assert payload["mode"] == "static"
        assert payload["loop"] is True and payload["tx"] is True
        assert payload["lat"] == bench_suite.BENCH_LAT
        assert payload["lon"] == bench_suite.BENCH_LON
        assert payload["fs"] > 0 and payload["gain"] > 0

    by_name = {c.name: c for c in bench_suite.PROFILES["impairments"]}
    assert by_name["atmo_on"].payload["iono_model"] == "klobuchar"
    assert by_name["atmo_on"].payload["tropo_model"] == "saastamoinen"
    assert by_name["urban_canyon"].payload["elev_cn0_model"] == "hemisphere"
    assert by_name["urban_canyon"].payload["mask_sectors"] == ["330:30:40", "150:210:35"]
    assert by_name["jammer_band"].payload["jammers"] == ["band:0:18:45:65"]


def test_dry_run_never_calls_http_or_hardware(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    def forbidden(*args, **kwargs):
        raise AssertionError("dry-run must not touch HTTP, serial, ADB or RF")

    monkeypatch.setattr(bench_suite, "_http_json", forbidden)
    monkeypatch.setattr(bench_suite, "_ssh_text", forbidden)
    monkeypatch.setattr(bench_suite, "_run_script", forbidden)

    rc = bench_suite.main(
        ["--profile", "full", "--out-dir", str(tmp_path / "dry")]
    )
    assert rc == 0
    out = capsys.readouterr().out
    assert "[dry-run] profile=full cases=10" in out
    for name in ("gps_l1ca", "atmo_on", "urban_canyon", "jammer_band"):
        assert name in out

    doc = json.loads((tmp_path / "dry" / "bench_suite_results.json").read_text(encoding="utf-8"))
    assert doc["dry_run"] is True
    assert doc["preflight"] is None
    assert {case["status"] for case in doc["cases"]} == {"planned"}
    assert len(doc["cases"]) == 10
    assert not (tmp_path / "dry" / "cases").exists()

    dual = json.loads((tmp_path / "dry" / "dual_rx_latest.json").read_text(encoding="utf-8"))
    assert dual["available"] is False
    assert dual["dry_run"] is True
    assert set(dual["summary"]) == {"ub482", "phone", "underflows", "source_stalls"}
    assert set(dual["tracks"]) == {"truth", "ub482", "phone"}

    assert (tmp_path / "dry" / "bench_suite_report.html").is_file()
    assert (tmp_path / "dry" / "bench_suite_report.md").is_file()


def test_execute_without_confirmation_refuses_before_any_io(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    def forbidden(*args, **kwargs):
        raise AssertionError("a refused execute must not touch the bench")

    monkeypatch.setattr(bench_suite, "_http_json", forbidden)
    monkeypatch.setattr(bench_suite, "_ssh_text", forbidden)
    monkeypatch.setattr(bench_suite, "_run_script", forbidden)

    out_dir = tmp_path / "refused"
    rc = bench_suite.main(["--execute", "--profile", "smoke", "--out-dir", str(out_dir)])
    assert rc != 0
    assert rc == 2
    assert "confirm-shielded-bench" in capsys.readouterr().err
    assert not out_dir.exists()


def test_blocking_preflight_aborts_before_start(tmp_path: Path) -> None:
    hooks = FakeHooks()
    hooks.preflight_report = {
        "schema": 1,
        "ok": False,
        "blocking": ["fpga_md5"],
        "warnings": [],
        "checks": [
            {"id": "fpga_md5", "ok": False, "required": True, "detail": "deadbeef"},
            {"id": "usb3_5000m", "ok": True, "required": True, "detail": "ok"},
            {"id": "no_tx", "ok": True, "required": True, "detail": "ok"},
        ],
    }
    runner = make_runner(hooks)
    doc = runner.run("smoke", tmp_path / "run")

    assert hooks.preflight_calls == 1
    assert hooks.started == []
    assert hooks.stops == 0
    assert doc["aborted"] is True
    assert doc["stopped_early"] is True
    assert doc["stop_reason"] == "preflight_blocked"
    assert doc["preflight_blockers"] == ["fpga_md5"]
    assert {case["status"] for case in doc["cases"]} == {"skipped"}
    assert bench_suite.exit_code(doc) == 3
    assert (tmp_path / "run" / "bench_suite_report.html").is_file()


def test_missing_required_preflight_check_blocks(tmp_path: Path) -> None:
    hooks = FakeHooks()
    hooks.preflight_report = {
        "schema": 1,
        "ok": True,
        "blocking": [],
        "checks": [{"id": "fpga_md5", "ok": True, "required": True}],
    }
    doc = make_runner(hooks).run("smoke", tmp_path / "run")
    assert doc["stop_reason"] == "preflight_blocked"
    assert "missing:no_tx" in doc["preflight_blockers"]
    assert hooks.started == []


def test_preflight_exception_aborts_before_start(tmp_path: Path) -> None:
    hooks = FakeHooks()

    def explode() -> dict:
        raise RuntimeError("ssh unreachable")

    hooks.preflight = explode  # type: ignore[method-assign]
    doc = make_runner(hooks).run("smoke", tmp_path / "run")

    assert hooks.started == []
    assert hooks.stops == 0
    assert doc["stop_reason"] == "preflight_blocked"
    assert any("preflight_error" in item for item in doc["preflight_blockers"])
    assert {case["status"] for case in doc["cases"]} == {"skipped"}


def test_dry_run_and_execute_are_mutually_exclusive(
    capsys: pytest.CaptureFixture[str],
) -> None:
    rc = bench_suite.main(["--dry-run", "--execute"])
    assert rc == 2
    assert "mutually exclusive" in capsys.readouterr().err


def test_finally_stops_tx_when_probe_raises(tmp_path: Path) -> None:
    hooks = FakeHooks()
    hooks.probe_error = RuntimeError("UB482 capture failed")
    doc = make_runner(hooks).run("smoke", tmp_path / "run", cases=bench_suite.PROFILES["smoke"][:1])

    assert len(hooks.started) == 1
    assert hooks.stops == 1
    assert hooks.no_tx_calls == 1
    case = doc["cases"][0]
    assert case["status"] == "failed"
    assert "ub482_error" in case["reason"]
    assert "UB482 capture failed" in case["reason"]
    assert case["stop"]["ok"] is True and case["stop"]["no_tx"] is True


def test_finally_stops_tx_when_start_raises(tmp_path: Path) -> None:
    hooks = FakeHooks()
    hooks.start_error = RuntimeError("backend unreachable")
    doc = make_runner(hooks).run("smoke", tmp_path / "run", cases=bench_suite.PROFILES["smoke"][:1])

    assert hooks.started == []
    assert hooks.stops == 1
    assert hooks.no_tx_calls == 1
    case = doc["cases"][0]
    assert case["status"] == "failed"
    assert "start_error" in case["reason"]
    assert doc["ok"] is False


def test_stop_without_a_session_is_benign_when_no_tx_is_verified(tmp_path: Path) -> None:
    hooks = FakeHooks()
    hooks.start_error = RuntimeError("backend unreachable")
    hooks.stop_result = {"stopped": False, "reason": "no session"}
    doc = make_runner(hooks).run(
        "smoke", tmp_path / "run", cases=bench_suite.PROFILES["smoke"][:1]
    )

    case = doc["cases"][0]
    assert doc["aborted"] is False
    assert doc["stop_reason"] is None
    assert case["stop"] == {"ok": False, "no_tx": True, "error": None}
    assert "stop_tx_failed" not in (case["reason"] or "")
    assert "no_tx_unverified" not in (case["reason"] or "")


def test_two_consecutive_failures_stop_the_suite(tmp_path: Path) -> None:
    hooks = FakeHooks()
    hooks.ub482_pass = False
    doc = make_runner(hooks, max_consecutive_failures=2).run(
        "standard", tmp_path / "run"
    )

    assert len(hooks.started) == 2
    assert hooks.stops == 2
    assert doc["stopped_early"] is True
    assert doc["aborted"] is True
    assert doc["stop_reason"] == "consecutive_failures_limit"
    statuses = [case["status"] for case in doc["cases"]]
    assert statuses == ["failed", "failed", "skipped", "skipped", "skipped", "skipped"]
    assert all(
        case["reason"] == "consecutive_failures_limit"
        for case in doc["cases"]
        if case["status"] == "skipped"
    )
    assert bench_suite.exit_code(doc) == 1


def test_a_pass_resets_the_failure_counter(tmp_path: Path) -> None:
    hooks = FakeHooks()
    outcomes = iter([False, True, False, False, True])
    hooks.ub482 = lambda case, case_dir: {
        "passed": next(outcomes),
        "nmea": {"cn0_max": 40.0},
    }
    doc = make_runner(hooks, max_consecutive_failures=2).run(
        "standard", tmp_path / "run"
    )

    assert [case["status"] for case in doc["cases"]] == [
        "failed",
        "passed",
        "failed",
        "failed",
        "skipped",
        "skipped",
    ]
    assert doc["stop_reason"] == "consecutive_failures_limit"
    assert len(hooks.started) == 4


def test_stop_verification_failure_aborts_immediately(tmp_path: Path) -> None:
    hooks = FakeHooks()
    hooks.no_tx_result = False
    doc = make_runner(hooks).run("standard", tmp_path / "run")

    assert doc["stopped_early"] is True
    assert doc["stop_reason"] == "stop_tx_failed"
    assert len(hooks.started) == 1
    assert doc["cases"][0]["stop"]["no_tx"] is False
    assert doc["cases"][0]["status"] == "failed"
    assert {case["status"] for case in doc["cases"][1:]} == {"skipped"}


def test_reports_contain_summary_metrics(tmp_path: Path) -> None:
    hooks = FakeHooks()
    doc = make_runner(hooks).run("smoke", tmp_path / "run")

    assert doc["ok"] is True
    assert doc["summary"]["passed"] == 2
    assert doc["summary"]["failed"] == 0
    assert doc["summary"]["ub482"]["probed"] == 2
    assert doc["summary"]["ub482"]["passed"] == 2
    assert doc["summary"]["ub482"]["cn0_max_dbhz"] == 46.5
    assert doc["summary"]["phone"]["passed"] == 2
    assert doc["summary"]["phone"]["used_svs_max"] == 10.0
    assert doc["summary"]["underflows"] == 0
    assert doc["summary"]["source_stalls"] == 0

    html_text = (tmp_path / "run" / "bench_suite_report.html").read_text(encoding="utf-8")
    assert "GNSS-B210 Shielded-Box Bench Suite" in html_text
    assert "gps_l1ca" in html_text and "multi_wideband" in html_text
    assert "PASS" in html_text
    assert "Underflows" in html_text

    md_text = (tmp_path / "run" / "bench_suite_report.md").read_text(encoding="utf-8")
    assert "## Summary" in md_text
    assert "| gps_l1ca | GPS L1 C/A | passed |" in md_text
    assert "UB482 probes passed | 2/2" in md_text
    assert "TX underflows | 0" in md_text

    dual = json.loads((tmp_path / "run" / "dual_rx_latest.json").read_text(encoding="utf-8"))
    assert dual["available"] is True
    assert dual["run_id"] == doc["run_id"]
    assert dual["profile"] == "smoke"
    assert len(dual["cases"]) == 2
    assert dual["summary"]["ub482"]["passed"] == 2
    assert dual["summary"]["underflows"] == 0
    assert len(dual["tracks"]["truth"]) == 2
    assert len(dual["tracks"]["ub482"]) == 2
    assert len(dual["tracks"]["phone"]) == 2
    assert datetime.fromisoformat(dual["generated_utc"]).tzinfo is not None


def test_summary_accumulates_underflows_and_stalls(tmp_path: Path) -> None:
    hooks = FakeHooks()
    hooks.start_doc = {"id": "s_test", "state": "transmitting"}
    hooks.status_doc = {"session": {"underflows": 3, "source_stalls": 1}}
    doc = make_runner(hooks, max_consecutive_failures=5).run("smoke", tmp_path / "run")

    assert doc["summary"]["underflows"] == 6
    assert doc["summary"]["source_stalls"] == 2
    assert all("underflows:3" in case["reason"] for case in doc["cases"])
    assert doc["ok"] is False


def test_dual_rx_custom_path_is_honored(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    hooks = FakeHooks()
    monkeypatch.setattr(
        bench_suite,
        "build_default_hooks",
        lambda **kwargs: {
            "preflight_fn": hooks.preflight,
            "start_tx_fn": hooks.start,
            "stop_tx_fn": hooks.stop,
            "status_fn": hooks.status,
            "verify_no_tx_fn": hooks.verify_no_tx,
            "probe_ub482_fn": hooks.ub482,
            "probe_phone_fn": hooks.phone,
            "obs_quality_fn": hooks.obs_quality,
        },
    )
    custom = tmp_path / "shared" / "dual_rx_latest.json"
    rc = bench_suite.main(
        [
            "--execute",
            "--confirm-shielded-bench",
            "--profile",
            "smoke",
            "--out-dir",
            str(tmp_path / "run"),
            "--dual-rx-json",
            str(custom),
        ]
    )
    assert rc == 0
    assert len(hooks.started) == 2
    dual = json.loads(custom.read_text(encoding="utf-8"))
    assert dual["profile"] == "smoke"
    assert dual["available"] is True
    assert len(dual["cases"]) == 2


def test_custom_dual_rx_path_from_runner(tmp_path: Path) -> None:
    # SuiteRunner writes dual_rx_latest.json next to the reports; main()
    # re-emits it at --dual-rx-json.  Verify build_dual_rx is the same payload.
    hooks = FakeHooks()
    doc = make_runner(hooks).run("smoke", tmp_path / "run")
    dual = bench_suite.build_dual_rx(doc)
    assert dual["run_id"] == doc["run_id"]
    assert dual["available"] is True
    assert dual["summary"]["phone"]["probed"] == 2
