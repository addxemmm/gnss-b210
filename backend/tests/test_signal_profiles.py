"""Signal-profile and master-clock regression tests for the new B3I/E5b paths."""

from pathlib import Path

from app.services import jobs
from app.services.quick import SIGNAL_RF, _mcr_for_rate, _signal_defaults


def test_b3i_signal_profile() -> None:
    profile = _signal_defaults("BeiDou B3I")
    assert profile["galileo"] is False
    assert profile["beidou"] is True
    assert profile["b3i"] is True
    assert profile["e5b"] is False
    assert profile["gps_l5"] is False
    assert profile["carrier"] == 1_268_520_000.0
    assert profile["min_fs"] == 20_460_000.0
    assert SIGNAL_RF["BeiDou B3I"] == (1_268_520_000.0, 20_460_000.0)


def test_e5b_signal_profile() -> None:
    profile = _signal_defaults("Galileo E5b")
    assert profile["galileo"] is False
    assert profile["beidou"] is False
    assert profile["b3i"] is False
    assert profile["e5a"] is False
    assert profile["e5b"] is True
    assert profile["gps_l5"] is False
    assert profile["carrier"] == 1_207_140_000.0
    assert profile["min_fs"] == 20_460_000.0


def test_e5a_signal_profile() -> None:
    profile = _signal_defaults("Galileo E5a")
    assert profile["galileo"] is False
    assert profile["beidou"] is False
    assert profile["b3i"] is False
    assert profile["e5a"] is True
    assert profile["e5b"] is False
    assert profile["gps_l5"] is False
    assert profile["carrier"] == 1_176_450_000.0
    assert profile["min_fs"] == 20_460_000.0
    assert SIGNAL_RF["Galileo E5a"] == (1_176_450_000.0, 20_460_000.0)


def test_gps_l5_signal_profile() -> None:
    profile = _signal_defaults("GPS L5")
    assert profile["galileo"] is False
    assert profile["beidou"] is False
    assert profile["b3i"] is False
    assert profile["e5b"] is False
    assert profile["gps_l5"] is True
    assert profile["carrier"] == 1_176_450_000.0
    assert profile["min_fs"] == 20_460_000.0
    assert SIGNAL_RF["GPS L5"] == (1_176_450_000.0, 20_460_000.0)


def test_b1i_profile_is_not_marked_b3i() -> None:
    profile = _signal_defaults("BeiDou B1I")
    assert profile["beidou"] is True
    assert profile["b3i"] is False
    assert profile["e5b"] is False
    assert profile["gps_l5"] is False
    assert profile["carrier"] == 1_561_098_000.0
    assert profile["min_fs"] == 4_092_000.0


def test_mcr_uses_integer_multiples() -> None:
    assert _mcr_for_rate(20_460_000.0) == 40_920_000
    assert _mcr_for_rate(4_092_000.0) == 40_920_000
    assert _mcr_for_rate(2_500_000.0) == 40_000_000
    assert _mcr_for_rate(5_000_000.0) == 40_000_000


def test_link_modes_expose_shield_box_and_near_field() -> None:
    from app.services.defaults import LINK_MODES

    assert LINK_MODES["shield_box"]["gain_db"] == 85.0
    assert LINK_MODES["shield_box"]["b1i_long_run_gain_db"] == 89.75
    assert LINK_MODES["near_field"]["gain_db"] == 45.0


def test_wideband_profile_and_cli_flags() -> None:
    from app.services import defaults

    profile = _signal_defaults("Multi Wideband (BDS+GPS+GAL)")
    assert profile["wideband"] is True
    assert profile["galileo"] is True
    assert profile["beidou"] is True
    assert profile["carrier"] == 1_568_259_000.0
    assert profile["min_fs"] == 20_460_000.0
    assert SIGNAL_RF["Multi Wideband (BDS+GPS+GAL)"] == (1_568_259_000.0, 20_460_000.0)
    assert defaults.SIGNAL_PROFILES["Multi Wideband (BDS+GPS+GAL)"]["fs"] == 20_460_000.0
    assert defaults.SIGNAL_PROFILES["Multi Wideband (BDS+GPS+GAL)"]["mcr_hz"] == 40_920_000
    assert defaults.SIGNAL_PROFILES["Multi Wideband (BDS+GPS+GAL)"]["gain"] == 89.75
    assert _mcr_for_rate(25_000_000.0) == 50_000_000
    flags = jobs._SIGNAL_FLAGS["Multi Wideband (BDS+GPS+GAL)"]
    assert flags["wideband_b1i_l1"] is True
    assert flags["beidou"] is True and flags["galileo"] is True


def test_e5a_build_cmd_includes_the_cli_flag(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(jobs, "job_dir", lambda job_id: tmp_path / job_id)
    job = {
        "id": "e5a-test",
        "params": {
            "rinex": "nav.rnx",
            "start": "2026-11-25T09:00:00Z",
            "galileo_e5a": True,
            "gal_max_sat": 8,
        },
    }
    cmd = jobs._build_cmd(job)
    assert "--galileo-e5a" in cmd
    assert "--gal-max-sat" in cmd
    assert cmd[cmd.index("--galileo-e5a") + 1] == "--gal-max-sat"


def test_gps_l2c_signal_profile() -> None:
    profile = _signal_defaults("GPS L2C")
    assert profile["galileo"] is False
    assert profile["beidou"] is False
    assert profile["b3i"] is False
    assert profile["e5a"] is False
    assert profile["e5b"] is False
    assert profile["gps_l5"] is False
    assert profile["gps_l2c"] is True
    assert profile["carrier"] == 1_227_600_000.0
    assert profile["min_fs"] == 2_046_000.0
    assert SIGNAL_RF["GPS L2C"] == (1_227_600_000.0, 2_046_000.0)


def test_gps_l2c_uses_the_40_92_mhz_master_clock() -> None:
    # 2.046 Msps * 20 = 40.92 MHz, an exact B210 decimation.
    assert _mcr_for_rate(2_046_000.0) == 40_920_000


def test_gps_l2c_build_cmd_includes_the_cli_flag(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(jobs, "job_dir", lambda job_id: tmp_path / job_id)
    job = {
        "id": "l2c-test",
        "params": {
            "rinex": "nav.rnx",
            "start": "2026-11-25T09:00:00Z",
            "gps_l2c": True,
        },
    }
    cmd = jobs._build_cmd(job)
    assert "--gps-l2c" in cmd


def test_gps_l2c_profile_is_registered() -> None:
    from app.services.defaults import SIGNAL_PROFILES

    profile = SIGNAL_PROFILES["GPS L2C"]
    assert profile["fs"] == 2_046_000.0
    assert profile["mcr_hz"] == 40_920_000
    assert profile["modulation"] == "BPSK(1)"


def test_b2a_signal_profile() -> None:
    profile = _signal_defaults("BeiDou B2a")
    assert profile["galileo"] is False
    assert profile["beidou"] is False
    assert profile["b2a"] is True
    assert profile["b3i"] is False
    assert profile["e5b"] is False
    assert profile["gps_l5"] is False
    assert profile["carrier"] == 1_176_450_000.0
    assert profile["min_fs"] == 20_460_000.0
    assert SIGNAL_RF["BeiDou B2a"] == (1_176_450_000.0, 20_460_000.0)


def test_b2a_does_not_enable_b1i_or_b3i() -> None:
    profile = _signal_defaults("BeiDou B2a")
    assert profile["beidou"] is False
    assert profile["b3i"] is False


def test_b2a_build_cmd_includes_the_cli_flag(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(jobs, "job_dir", lambda job_id: tmp_path / job_id)
    job = {
        "id": "b2a-test",
        "params": {
            "rinex": "nav.rnx",
            "start": "2026-11-25T09:00:00Z",
            "beidou_b2a": True,
            "bds_max_sat": 10,
        },
    }
    cmd = jobs._build_cmd(job)
    assert "--beidou-b2a" in cmd
    assert "--beidou" not in cmd
    assert cmd[cmd.index("--beidou-b2a") + 1] == "--bds-max-sat"


def test_b2a_profile_is_registered() -> None:
    from app.services.defaults import SIGNAL_PROFILES

    profile = SIGNAL_PROFILES["BeiDou B2a"]
    assert profile["fs"] == 20_460_000.0
    assert profile["mcr_hz"] == 40_920_000
    assert profile["modulation"] == "BPSK(10)"
    assert "自检" in profile["note"]


def test_b2a_capability_is_implemented_with_self_check_note() -> None:
    from app.api.gnss import SIGNALS

    b2a = next(s for s in SIGNALS if s["system"] == "BeiDou" and s["signal"] == "B2a")
    assert b2a["status"] == "implemented"
    assert "自检" in b2a["note"]
    assert b2a["min_fs_msps"] == 20.46
    assert b2a["freq_mhz"] == 1176.45


def test_b2b_signal_profile() -> None:
    profile = _signal_defaults("BeiDou B2b")
    assert profile["galileo"] is False
    assert profile["beidou"] is False
    assert profile["b2a"] is False
    assert profile["b2b"] is True
    assert profile["b3i"] is False
    assert profile["e5b"] is False
    assert profile["gps_l5"] is False
    assert profile["carrier"] == 1_207_140_000.0
    assert profile["min_fs"] == 20_460_000.0
    assert SIGNAL_RF["BeiDou B2b"] == (1_207_140_000.0, 20_460_000.0)


def test_b2b_does_not_enable_b1i_b2a_or_b3i() -> None:
    profile = _signal_defaults("BeiDou B2b")
    assert profile["beidou"] is False
    assert profile["b2a"] is False
    assert profile["b3i"] is False


def test_b2b_build_cmd_includes_the_cli_flag(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(jobs, "job_dir", lambda job_id: tmp_path / job_id)
    job = {
        "id": "b2b-test",
        "params": {
            "rinex": "nav.rnx",
            "start": "2026-11-25T09:00:00Z",
            "beidou_b2b": True,
            "bds_max_sat": 10,
        },
    }
    cmd = jobs._build_cmd(job)
    assert "--beidou-b2b" in cmd
    assert "--beidou-b2a" not in cmd
    assert "--beidou" not in cmd
    assert cmd[cmd.index("--beidou-b2b") + 1] == "--bds-max-sat"


def test_b2b_profile_is_registered() -> None:
    from app.services.defaults import _SIGNAL_CARRIER, SIGNAL_PROFILES

    profile = SIGNAL_PROFILES["BeiDou B2b"]
    assert profile["fs"] == 20_460_000.0
    assert profile["mcr_hz"] == 40_920_000
    assert profile["modulation"] == "BPSK(10)"
    assert "自检" in profile["note"]
    assert _SIGNAL_CARRIER["BeiDou B2b"] == 1_207_140_000.0


def test_b2b_capability_is_implemented_with_self_check_note() -> None:
    from app.api.gnss import SIGNALS

    b2b = next(s for s in SIGNALS if s["system"] == "BeiDou" and s["signal"] == "B2b")
    assert b2b["status"] == "implemented"
    assert "自检" in b2b["note"]
    assert "B-CNAV3" in b2b["note"]
    assert b2b["min_fs_msps"] == 20.46
    assert b2b["freq_mhz"] == 1207.14


def test_gps_l1c_signal_profile() -> None:
    profile = _signal_defaults("GPS L1C")
    assert profile["galileo"] is False
    assert profile["beidou"] is False
    assert profile["b3i"] is False
    assert profile["e5a"] is False
    assert profile["e5b"] is False
    assert profile["gps_l5"] is False
    assert profile["gps_l2c"] is False
    assert profile["l1c"] is True
    assert profile["carrier"] == 1_575_420_000.0
    assert profile["min_fs"] == 2_046_000.0
    assert SIGNAL_RF["GPS L1C"] == (1_575_420_000.0, 2_046_000.0)


def test_gps_l1c_build_cmd_includes_the_cli_flag(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(jobs, "job_dir", lambda job_id: tmp_path / job_id)
    job = {
        "id": "l1c-test",
        "params": {
            "rinex": "nav.rnx",
            "start": "2026-11-25T09:00:00Z",
            "gps_l1c": True,
        },
    }
    cmd = jobs._build_cmd(job)
    assert "--gps-l1c" in cmd


def test_gps_l1c_profile_is_registered() -> None:
    from app.services.defaults import SIGNAL_PROFILES

    profile = SIGNAL_PROFILES["GPS L1C"]
    assert profile["fs"] == 2_500_000.0
    assert profile["mcr_hz"] == 40_000_000
    assert "TMBOC" in profile["modulation"]
    assert "self-check" in profile["note"] or "自检" in profile["note"]


def test_gps_l1c_capability_is_implemented_but_self_check_only() -> None:
    from app.api.gnss import SIGNALS

    entry = next(s for s in SIGNALS if s["system"] == "GPS" and s["signal"] == "L1C")
    assert entry["status"] == "implemented"
    assert entry["min_fs_msps"] == 2.046
    assert "自检" in entry["note"]


def test_b1c_signal_profile() -> None:
    profile = _signal_defaults("BeiDou B1C")
    assert profile["galileo"] is False
    assert profile["beidou"] is False
    assert profile["b1c"] is True
    assert profile["b2a"] is False
    assert profile["b3i"] is False
    assert profile["carrier"] == 1_575_420_000.0
    assert profile["min_fs"] == 2_046_000.0
    assert SIGNAL_RF["BeiDou B1C"] == (1_575_420_000.0, 2_046_000.0)


def test_b1c_does_not_enable_b1i_or_b3i() -> None:
    profile = _signal_defaults("BeiDou B1C")
    assert profile["beidou"] is False
    assert profile["b3i"] is False
    assert profile["b2a"] is False


def test_b1c_build_cmd_includes_the_cli_flag(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(jobs, "job_dir", lambda job_id: tmp_path / job_id)
    job = {
        "id": "b1c-test",
        "params": {
            "rinex": "nav.rnx",
            "start": "2026-11-25T09:00:00Z",
            "beidou_b1c": True,
            "bds_max_sat": 10,
        },
    }
    cmd = jobs._build_cmd(job)
    assert "--beidou-b1c" in cmd
    assert "--beidou" not in cmd
    assert cmd[cmd.index("--beidou-b1c") + 1] == "--bds-max-sat"


def test_b1c_profile_is_registered() -> None:
    from app.services.defaults import _SIGNAL_CARRIER, SIGNAL_PROFILES

    profile = SIGNAL_PROFILES["BeiDou B1C"]
    assert profile["fs"] == 20_460_000.0
    assert profile["mcr_hz"] == 40_920_000
    assert "QMBOC" in profile["modulation"]
    assert "自检" in profile["note"]
    assert _SIGNAL_CARRIER["BeiDou B1C"] == 1_575_420_000.0


def test_b1c_capability_is_implemented_with_self_check_note() -> None:
    from app.api.gnss import SIGNALS

    entry = next(s for s in SIGNALS if s["system"] == "BeiDou" and s["signal"] == "B1C")
    assert entry["status"] == "implemented"
    assert "自检" in entry["note"]
    assert entry["min_fs_msps"] == 2.046
    assert entry["freq_mhz"] == 1575.42


def test_glonass_signal_profile() -> None:
    profile = _signal_defaults("GLONASS G1 C/A")
    assert profile["glonass"] is True
    assert profile["galileo"] is False
    assert profile["beidou"] is False
    assert profile["gps_l5"] is False
    assert profile["gps_l2c"] is False
    assert profile["carrier"] == 1_602_000_000.0
    assert profile["min_fs"] == 10_000_000.0
    assert SIGNAL_RF["GLONASS G1 C/A"] == (1_602_000_000.0, 10_000_000.0)


def test_glonass_uses_a_40_mhz_master_clock() -> None:
    # 10 Msps * 4 = 40 MHz, an exact B210 decimation.
    assert _mcr_for_rate(10_000_000.0) == 40_000_000


def test_glonass_build_cmd_includes_the_cli_flag(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(jobs, "job_dir", lambda job_id: tmp_path / job_id)
    job = {
        "id": "glo-test",
        "params": {
            "rinex": "nav.rnx",
            "start": "2026-11-24T06:00:00Z",
            "glonass": True,
        },
    }
    cmd = jobs._build_cmd(job)
    assert "--glonass" in cmd


def test_glonass_profile_is_registered() -> None:
    from app.services.defaults import _SIGNAL_CARRIER, SIGNAL_PROFILES

    profile = SIGNAL_PROFILES["GLONASS G1 C/A"]
    assert profile["fs"] == 10_000_000.0
    assert profile["mcr_hz"] == 40_000_000
    assert profile["modulation"] == "BPSK(0.5)"
    assert _SIGNAL_CARRIER["GLONASS G1 C/A"] == 1_602_000_000.0


def test_glonass_g2_signal_profile() -> None:
    profile = _signal_defaults("GLONASS G2 C/A")
    assert profile["glonass"] is False
    assert profile["glonass_g2"] is True
    assert profile["galileo"] is False
    assert profile["beidou"] is False
    assert profile["carrier"] == 1_246_000_000.0
    assert profile["min_fs"] == 10_000_000.0
    assert SIGNAL_RF["GLONASS G2 C/A"] == (1_246_000_000.0, 10_000_000.0)


def test_glonass_g2_build_cmd_includes_the_cli_flag(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(jobs, "job_dir", lambda job_id: tmp_path / job_id)
    job = {
        "id": "glo-g2-test",
        "params": {
            "rinex": "nav.rnx",
            "start": "2026-11-24T06:00:00Z",
            "signal": "GLONASS G2 C/A",
        },
    }
    cmd = jobs._build_cmd(job)
    assert "--glonass-g2" in cmd
    assert "--glonass" not in cmd
    assert "--no-gps" in cmd


def test_glonass_g2_profile_and_capability() -> None:
    from app.api.gnss import SIGNALS
    from app.services.defaults import _SIGNAL_CARRIER, SIGNAL_PROFILES

    profile = SIGNAL_PROFILES["GLONASS G2 C/A"]
    assert profile["fs"] == 10_000_000.0
    assert profile["mcr_hz"] == 40_000_000
    assert profile["modulation"] == "BPSK(0.5)"
    assert _SIGNAL_CARRIER["GLONASS G2 C/A"] == 1_246_000_000.0

    entry = next(s for s in SIGNALS if s["system"] == "GLONASS" and s["signal"] == "G2 C/A")
    assert entry["status"] == "implemented"
    assert entry["freq_mhz"] == 1246.0
    assert entry["min_fs_msps"] == 10.0


def test_b2i_signal_profile() -> None:
    profile = _signal_defaults("BeiDou B2I")
    assert profile["beidou"] is False
    assert profile["b2i"] is True
    assert profile["b3i"] is False
    assert profile["b2a"] is False
    assert profile["b2b"] is False
    assert profile["carrier"] == 1_207_140_000.0
    assert profile["min_fs"] == 4_092_000.0
    assert SIGNAL_RF["BeiDou B2I"] == (1_207_140_000.0, 4_092_000.0)


def test_b2i_build_cmd_includes_the_cli_flag(tmp_path: Path, monkeypatch) -> None:
    monkeypatch.setattr(jobs, "job_dir", lambda job_id: tmp_path / job_id)
    job = {
        "id": "b2i-test",
        "params": {
            "rinex": "nav.rnx",
            "start": "2026-11-25T09:00:00Z",
            "signal": "BeiDou B2I",
            "bds_max_sat": 10,
        },
    }
    cmd = jobs._build_cmd(job)
    assert "--beidou-b2i" in cmd
    assert "--beidou" not in cmd
    assert "--no-gps" in cmd
    assert cmd[cmd.index("--beidou-b2i") + 1] == "--bds-max-sat"


def test_b2i_profile_and_capability() -> None:
    from app.api.gnss import SIGNALS
    from app.services.defaults import _SIGNAL_CARRIER, SIGNAL_PROFILES

    profile = SIGNAL_PROFILES["BeiDou B2I"]
    assert profile["fs"] == 4_092_000.0
    assert profile["mcr_hz"] == 40_920_000
    assert profile["modulation"] == "BPSK(2)"
    assert _SIGNAL_CARRIER["BeiDou B2I"] == 1_207_140_000.0

    entry = next(s for s in SIGNALS if s["system"] == "BeiDou" and s["signal"] == "B2I")
    assert entry["status"] == "implemented"
    assert entry["freq_mhz"] == 1207.14
    assert entry["min_fs_msps"] == 4.092


def test_quick_start_accepts_qzss_with_gps() -> None:
    from app.api.quick import QuickStart

    req = QuickStart(signal="QZSS L1 C/A", lat=35.6762, lon=139.6503, with_gps=True)
    assert req.with_gps is True
    assert req.qzss_ignore_health is None
