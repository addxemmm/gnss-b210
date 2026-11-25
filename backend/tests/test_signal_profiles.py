"""Signal-profile and master-clock regression tests for the new B3I/E5b paths."""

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
    assert profile["e5b"] is True
    assert profile["gps_l5"] is False
    assert profile["carrier"] == 1_207_140_000.0
    assert profile["min_fs"] == 20_460_000.0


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
