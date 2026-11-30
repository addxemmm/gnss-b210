from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

import loopback_cal


def test_dry_run_lists_all_8_gnss_bands_without_touching_hardware(tmp_path: Path) -> None:
    out_json = tmp_path / "plan.json"
    rc = loopback_cal.main(["--out-json", str(out_json)])
    assert rc == 0
    data = json.loads(out_json.read_text(encoding="utf-8"))
    assert data["mode"] == "dry_run"
    assert len(data["planned_sweep"]) == 8
    freqs = {row["rf_freq_hz"] for row in data["planned_sweep"]}
    assert 1_575_420_000.0 in freqs
    assert 1_176_450_000.0 in freqs
    assert 1_602_000_000.0 in freqs


def test_execute_without_confirmation_is_refused(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    def _boom(*args, **kwargs):  # pragma: no cover - must never be called
        raise AssertionError("subprocess must not execute without loopback confirmation")

    monkeypatch.setattr(subprocess, "Popen", _boom)
    monkeypatch.setattr(subprocess, "run", _boom)
    rc = loopback_cal.main(["--execute"])
    assert rc == 2


def test_generate_and_measure_cw_iq_recovers_tone_power_and_ppm(tmp_path: Path) -> None:
    iq_path = tmp_path / "tone.iq"
    fs = 2_000_000.0
    rf_freq = 1_575_420_000.0
    # Inject +150 Hz clock offset on top of nominal 125_000 Hz baseband tone.
    nominal_offset = 125_000.0
    clock_err_hz = 150.0
    loopback_cal.generate_cw_iq(
        iq_path,
        freq_offset_hz=nominal_offset + clock_err_hz,
        fs_hz=fs,
        duration_s=0.02,
        amplitude_lsb=16_384.0,
    )
    out_json = tmp_path / "offline.json"
    rc = loopback_cal.main(
        [
            "--input-iq",
            str(iq_path),
            "--fs",
            str(fs),
            "--rf-freq-hz",
            str(rf_freq),
            "--tone-offset-hz",
            str(nominal_offset),
            "--out-json",
            str(out_json),
        ]
    )
    assert rc == 0
    m = json.loads(out_json.read_text(encoding="utf-8"))["measurements"][0]
    assert abs(m["freq_error_hz"] - clock_err_hz) < 15.0
    expected_ppm = (clock_err_hz / rf_freq) * 1e6
    assert abs(m["ppm_offset"] - expected_ppm) < 0.02
    # 16384 / 32768 = 0.5 -> -6.02 dBFS
    assert -6.5 <= m["tone_power_dbfs"] <= -5.5
    assert m["snr_db"] > 60.0
