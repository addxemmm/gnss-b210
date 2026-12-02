"""Session mutual exclusion for the single B210 (M11).

Wave 8 had two agents silently take over the transmitter, so `/quick/start`
must refuse a second session with a 409 unless the caller forces a takeover,
and `/quick/stop` must not be able to kill somebody else's session.
"""

from __future__ import annotations

import pytest

from app.services import quick


@pytest.fixture()
def active_session(monkeypatch: pytest.MonkeyPatch) -> dict:
    session = {
        "id": "s_120000",
        "state": "transmitting",
        "signal": "Multi L1 (GPS+GAL+QZSS)",
        "created_at": "2026-12-02T12:00:00+00:00",
        "tx_running": True,
        "tx_proc": None,
        "job_id": None,
        "stop_event": None,
    }
    monkeypatch.setattr(quick, "_session", session)
    return session


def test_second_start_conflicts_with_active_session(active_session: dict) -> None:
    with pytest.raises(quick.SessionConflict) as excinfo:
        quick._guard_active_session({"mode": "static"})
    detail = excinfo.value.session
    assert detail["id"] == "s_120000"
    assert detail["signal"] == "Multi L1 (GPS+GAL+QZSS)"
    assert detail["state"] == "transmitting"
    assert detail["started_at"] == "2026-12-02T12:00:00+00:00"


def test_force_start_returns_the_takeover_target(active_session: dict) -> None:
    assert quick._guard_active_session({"force": True}) is active_session


def test_idle_sessions_do_not_block(monkeypatch: pytest.MonkeyPatch) -> None:
    for state in ("stopped", "failed", "done", "ready"):
        monkeypatch.setattr(quick, "_session", {"id": "s_1", "state": state})
        assert quick._guard_active_session({}) is None


def test_stop_rejects_foreign_session_id(active_session: dict) -> None:
    with pytest.raises(quick.SessionMismatch) as excinfo:
        quick.stop("s_999999")
    assert excinfo.value.current == "s_120000"
    assert excinfo.value.requested == "s_999999"


def test_stop_without_session_id_still_works(active_session: dict) -> None:
    result = quick.stop()
    assert result["stopped"] is True
    assert active_session["state"] == "stopped"


def test_stop_with_matching_session_id_works(active_session: dict) -> None:
    result = quick.stop("s_120000")
    assert result["stopped"] is True
    assert active_session["state"] == "stopped"
