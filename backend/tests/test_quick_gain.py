"""Live gain control (M12-1): control-file writes, ownership, audit, cleanup."""

from __future__ import annotations

from pathlib import Path

import pytest

from app.services import quick


@pytest.fixture()
def live_session(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> dict:
    control = tmp_path / quick.CONTROL_FILE_NAME
    control.write_text("gain=85.00\n", encoding="utf-8")
    session = {
        "id": "s_120000",
        "state": "transmitting",
        "signal": "GPS L1 C/A",
        "gain": 85.0,
        "control_path": str(control),
        "tx_proc": None,
        "job_id": None,
        "stop_event": None,
    }
    monkeypatch.setattr(quick, "_session", session)
    return session


def test_set_gain_writes_control_file_and_session(live_session: dict, monkeypatch) -> None:
    audits: list[tuple] = []
    monkeypatch.setattr(
        quick.safety, "record_tx_audit", lambda *args, **kwargs: audits.append((args, kwargs))
    )

    result = quick.set_gain(65.5)

    assert result == {"ok": True, "session_id": "s_120000", "gain": 65.5}
    assert live_session["gain"] == 65.5
    control = Path(live_session["control_path"])
    assert control.read_text(encoding="utf-8").strip() == "gain=65.50"
    assert not control.with_name(control.name + ".tmp").exists()
    assert audits and audits[0][0][0] == "quick_gain"
    assert audits[0][0][3]["gain"] == 65.5


def test_set_gain_rejects_foreign_session(live_session: dict) -> None:
    with pytest.raises(quick.SessionMismatch):
        quick.set_gain(70.0, "s_999999")
    assert live_session["gain"] == 85.0


def test_set_gain_requires_transmitting_session(live_session: dict) -> None:
    live_session["state"] = "stopped"
    with pytest.raises(RuntimeError, match="transmitting"):
        quick.set_gain(70.0)


def test_set_gain_requires_control_channel(live_session: dict) -> None:
    live_session["control_path"] = None
    with pytest.raises(RuntimeError, match="control file"):
        quick.set_gain(70.0)


def test_set_gain_clamps_out_of_range(live_session: dict, monkeypatch) -> None:
    monkeypatch.setattr(quick.safety, "record_tx_audit", lambda *a, **k: None)
    assert quick.set_gain(-5.0)["gain"] == 0.0
    assert quick.set_gain(120.0)["gain"] == 89.75


def test_clamp_gain_bounds() -> None:
    assert quick.clamp_gain(45.0) == 45.0
    assert quick.clamp_gain(-1.0) == 0.0
    assert quick.clamp_gain(100.0) == 89.75
    with pytest.raises(RuntimeError):
        quick.clamp_gain(float("nan"))


def test_stop_removes_control_file(live_session: dict) -> None:
    control = Path(live_session["control_path"])
    assert control.exists()
    quick.stop()
    assert not control.exists()
    assert live_session["control_path"] is None


def test_telemetry_parses_stalls_and_online_gain() -> None:
    lines = [
        "progress: 10.0 s / 1800.0 s | 50,000,000 / 9,000,000,000 samples "
        "(0.6%) | 5.000 Msps | underflows=0",
        "[control] set_tx_gain=65.50 dB",
        "report: 12,000,000 samples, source_stalls=3",
        "progress: 11.0 s / 1800.0 s | 55,000,000 / 9,000,000,000 samples "
        "(0.6%) | 5.000 Msps | underflows=2",
    ]
    telemetry = quick._parse_tx_telemetry(lines)
    assert telemetry["underflows"] == 2
    assert telemetry["tx_rate_msps"] == 5.0
    assert telemetry["source_stalls"] == 3
    assert telemetry["gain_online"] == 65.5
