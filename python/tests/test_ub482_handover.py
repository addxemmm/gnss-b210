"""Mock-only tests for the UB482 primary->secondary handover driver."""

from __future__ import annotations

import json

import pytest

import ub482_handover as ho


PRIMARY_LINE = (
    "#OBSVMA,98,GPS,FINE,2446,555675000,0,0,18,2;2,0,47,20000000.0,-100000000.0,"
    "17,103,300.0,4700,0,20.0,08191c24,0,48,21000000.0,-105000000.0,16,100,"
    "100.0,4650,0,21.0,08191c44*0000"
)
SECONDARY_LINE = (
    "#OBSVMA,98,GPS,FINE,2446,555700000,0,0,18,1;1,-3,45,22000000.0,-110000000.0,"
    "18,104,200.0,4550,0,22.0,28191c24*0000"
)


def test_parse_obsvma_uses_11_field_records() -> None:
    epochs = ho.parse_obsvma(PRIMARY_LINE + "\n" + SECONDARY_LINE + "\n")
    assert len(epochs) == 2
    assert epochs[0].count == 2
    assert epochs[0].prns == ["47", "48"]
    assert epochs[0].psr_min == pytest.approx(20_000_000.0)
    assert epochs[0].psr_max == pytest.approx(21_000_000.0)
    assert epochs[1].prns == ["45"]


def test_payload_is_static_loop() -> None:
    payload = ho.build_payload("b1i", "handover_b1i")
    assert payload["signal"] == "BeiDou B1I"
    assert payload["mode"] == "static"
    assert payload["loop"] is True and payload["tx"] is True
    assert payload["fs"] == 4_092_000.0
    assert ho.build_payload("b1i", "x", gain=85.0)["gain"] == 85.0


class FakeQuick:
    def __init__(self) -> None:
        self.signals: list[str] = []
        self.stopped = 0
        self.no_tx = 0

    def start(self, payload: dict) -> dict:
        self.signals.append(payload["signal"])
        return {"id": "s_x"}

    def stop(self) -> dict:
        self.stopped += 1
        return {"stopped": True}

    def wait_transmitting(self, timeout: float = 120.0) -> dict:
        return {"tx_started_at": ho.utc_now()}

    def ensure_no_tx(self, timeout: float = 30.0) -> None:
        self.no_tx += 1


def test_handover_reports_secondary_observations(monkeypatch: pytest.MonkeyPatch) -> None:
    quick = FakeQuick()
    monkeypatch.setattr(ho.time, "sleep", lambda _seconds: None)
    calls = iter([PRIMARY_LINE, SECONDARY_LINE])
    result = ho.run_handover(
        quick,
        capture=lambda seconds: next(calls),
        primary="b1i",
        secondary="b3i",
        prep_s=0,
        secondary_warm_s=0,
        secondary_capture_s=0,
        primary_capture_s=0,
    )
    assert result["status"] == "secondary_observed"
    assert result["primary_epochs"] == 1
    assert result["secondary_epochs"] == 1
    assert quick.signals == ["BeiDou B1I", "BeiDou B3I"]
    assert quick.stopped >= 2
    assert result["gap_s"] is not None


def test_handover_stops_on_capture_error(monkeypatch: pytest.MonkeyPatch) -> None:
    quick = FakeQuick()
    monkeypatch.setattr(ho.time, "sleep", lambda _seconds: None)

    def boom(seconds: float) -> str:
        raise RuntimeError("serial lost")

    result = ho.run_handover(
        quick,
        capture=boom,
        primary="g1",
        secondary="g2",
        prep_s=0,
        secondary_warm_s=0,
        secondary_capture_s=0,
        primary_capture_s=0,
    )
    assert result["status"] == "error"
    assert "serial lost" in result["reason"]
    assert quick.stopped >= 1


def test_handover_aborts_when_primary_has_no_obs(monkeypatch: pytest.MonkeyPatch) -> None:
    quick = FakeQuick()
    monkeypatch.setattr(ho.time, "sleep", lambda _seconds: None)
    empty_line = "#OBSVMA,98,GPS,FINE,2446,555675000,0,0,18,0;0*0000"
    result = ho.run_handover(
        quick,
        capture=lambda seconds: empty_line,
        primary="b1i",
        secondary="b3i",
        prep_s=0,
        secondary_warm_s=0,
        secondary_capture_s=0,
        primary_capture_s=0,
    )
    assert result["status"] == "primary_no_obs"
    assert result["primary_epochs"] == 0
    assert quick.signals == ["BeiDou B1I"]
    assert quick.stopped >= 1


def test_dry_run_prints_pair(capsys: pytest.CaptureFixture[str]) -> None:
    assert ho.main(["--pair", "g1-g2", "--dry-run"]) == 0
    out = capsys.readouterr().out
    assert "GLONASS G1" in out and "GLONASS G2" in out
