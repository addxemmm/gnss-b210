"""Offline tests for the shielded-box link calibration (M4-2c)."""

from __future__ import annotations

import json
from pathlib import Path

import box_link_cal


def _sample(gain: float, ub_cn0: float, phone_cn0: float, fix: int = 40) -> dict:
    return {
        "gain_db": gain,
        "ub482": {"cn0_max": ub_cn0, "fix_epochs": fix, "used": 8, "visible": 9},
        "phone": {"cn0_median_dbhz": phone_cn0, "visible": 10, "used": 6},
    }


def test_dry_run_plan_covers_bands_and_gains(tmp_path: Path):
    out = tmp_path / "plan.json"
    rc = box_link_cal.main(["--out-json", str(out)])
    assert rc == 0
    doc = json.loads(out.read_text(encoding="utf-8"))
    assert doc["mode"] == "dry_run"
    assert [b["band"] for b in doc["bands"]] == ["gps_l1", "bds_b1i", "gal_e1", "glo_g1"]
    assert doc["bands"][0]["gains_db"] == [85.0, 80.0, 89.75]
    assert doc["bands"][0]["warmup_s"] == 70.0


def test_execute_requires_shielded_bench_confirmation(capsys):
    rc = box_link_cal.main(["--execute"])
    assert rc == 2
    assert "REFUSED" in capsys.readouterr().err


def test_unknown_band_is_rejected(capsys):
    rc = box_link_cal.main(["--bands", "nope"])
    assert rc == 2
    assert "unknown band" in capsys.readouterr().err


def test_analyse_band_recovers_unit_slope_and_lock_threshold():
    samples = [
        _sample(80.0, 34.0, 40.0, fix=0),
        _sample(85.0, 39.0, 45.0, fix=12),
        _sample(89.75, 43.75, 49.75, fix=60),
    ]
    analysis = box_link_cal.analyse_band(samples)
    assert analysis["ub482_cn0_slope_db_per_db"] == 1.0
    assert analysis["phone_cn0_slope_db_per_db"] == 1.0
    assert analysis["ub482_lock_threshold_db"] == 85.0
    assert analysis["phone_minus_ub482_cn0_db"] == 6.0
    assert analysis["tcxo_ppm"] is None


def test_analyse_band_handles_missing_receiver_data():
    analysis = box_link_cal.analyse_band(
        [
            {"gain_db": 85.0, "ub482": {"cn0_max": None}, "phone": {"cn0_median_dbhz": None}},
            {"gain_db": 80.0, "ub482": {}, "phone": {}},
        ]
    )
    assert analysis["ub482_cn0_slope_db_per_db"] is None
    assert analysis["ub482_lock_threshold_db"] is None
    assert analysis["phone_minus_ub482_cn0_db"] is None


def test_payload_matches_signal_profile():
    payload = box_link_cal._payload("gal_e1", 85.0, 25.0)
    assert payload["signal"] == "Galileo E1"
    assert payload["fs"] == 5_000_000.0
    assert payload["gain"] == 85.0
    assert payload["loop"] is True and payload["tx"] is True
    assert payload["gal_max_sat"] == 12


def test_markdown_summary_lists_each_band():
    report = {
        "generated_utc": "2026-12-02T00:00:00+00:00",
        "device": "serial=2548123",
        "bands": [
            {
                "band": "gps_l1",
                "analysis": {
                    "ub482_cn0_slope_db_per_db": 1.0,
                    "ub482_lock_threshold_db": 85.0,
                    "phone_minus_ub482_cn0_db": 6.0,
                },
            }
        ],
    }
    text = box_link_cal.render_markdown(report)
    assert "| gps_l1 | 1.0 | 85.0 | 6.0 |" in text


class FakeQuick:
    def __init__(self, gain_reply=None):
        self.started = []
        self.stopped = 0
        self.gain_calls = []
        self.gain_reply = gain_reply
        self._session = {"id": "s_120000"}

    def ensure_no_tx(self):
        return None

    def start(self, payload):
        self.started.append(payload)
        return self._session

    def wait_transmitting(self, timeout=120.0):
        return self._session

    def stop(self):
        self.stopped += 1
        return {"stopped": True}

    def _curl(self, method, path, payload=None):
        if path == "/api/v1/quick/gain":
            self.gain_calls.append(payload)
            if self.gain_reply == "error":
                return '{"detail": "boom"}'
            return '{"ok": true, "session_id": "s_120000", "gain": %s}' % payload["gain"]
        if path == "/api/v1/quick/status":
            return (
                '{"session": {"underflows": 0, "source_stalls": 0, '
                '"tx_rate_msps": 5.0, "gain_online": 75.0}}'
            )
        raise AssertionError(path)


def _patch_measurements(monkeypatch):
    monkeypatch.setattr(box_link_cal.time, "sleep", lambda _s: None)
    monkeypatch.setattr(
        box_link_cal,
        "_measure_ub482",
        lambda serial, seconds: {
            "fix_epochs": 20,
            "fix_quality": 1,
            "used": 8,
            "visible": 9,
            "cn0_max": 40.0,
            "cn0_avg": 39.0,
            "obsvma_max": 9,
            "seconds": seconds,
        },
    )
    monkeypatch.setattr(
        box_link_cal,
        "_phone_detail",
        lambda serial, seconds: {
            "connected": True,
            "visible_max": 9,
            "used_max": 7,
            "cn0_median_dbhz": 41.0,
            "cn0_max_dbhz": 43.0,
            "systems": {"GPS": {}},
        },
    )
    monkeypatch.setattr(
        box_link_cal.receiver_probe, "read_ub482_serial", lambda *a, **k: ("", 1.0)
    )


def test_run_uses_one_session_and_live_gain(monkeypatch):
    _patch_measurements(monkeypatch)
    quick = FakeQuick()
    report = box_link_cal.run(
        quick,
        ["gps_l1"],
        [85.0, 80.0, 75.0],
        5.0,
        "COM5",
        "phone",
        warmup_s=0.0,
        settle_s=0.0,
    )
    assert len(quick.started) == 1, "gain sweep must not restart the session"
    assert quick.stopped == 1
    assert [c["gain"] for c in quick.gain_calls] == [80.0, 75.0]
    assert all(c["session_id"] == "s_120000" for c in quick.gain_calls)
    band = report["bands"][0]
    assert [s["gain_db"] for s in band["samples"]] == [85.0, 80.0, 75.0]
    assert band["analysis"]["max_underflows"] == 0
    assert band["analysis"]["max_source_stalls"] == 0
    assert report["mode"] == "executed_live_gain_sweep"


def test_set_gain_rejects_backend_error():
    quick = FakeQuick(gain_reply="error")
    try:
        box_link_cal._set_gain(quick, 70.0, "s_120000")
    except RuntimeError as exc:
        assert "rejected" in str(exc)
    else:
        raise AssertionError("expected RuntimeError")
