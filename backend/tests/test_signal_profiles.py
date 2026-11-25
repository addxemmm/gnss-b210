"""Signal-profile and master-clock regression tests for the new B3I path."""

from app.services.quick import SIGNAL_RF, _mcr_for_rate, _signal_defaults


def test_b3i_signal_profile() -> None:
    galileo, beidou, b3i, carrier, min_fs = _signal_defaults("BeiDou B3I")
    assert galileo is False
    assert beidou is True
    assert b3i is True
    assert carrier == 1_268_520_000.0
    assert min_fs == 20_460_000.0
    assert SIGNAL_RF["BeiDou B3I"] == (1_268_520_000.0, 20_460_000.0)


def test_b1i_profile_is_not_marked_b3i() -> None:
    _, beidou, b3i, carrier, min_fs = _signal_defaults("BeiDou B1I")
    assert beidou is True
    assert b3i is False
    assert carrier == 1_561_098_000.0
    assert min_fs == 4_092_000.0


def test_mcr_uses_integer_multiples() -> None:
    assert _mcr_for_rate(20_460_000.0) == 40_920_000
    assert _mcr_for_rate(4_092_000.0) == 40_920_000
    assert _mcr_for_rate(2_500_000.0) == 40_000_000
    assert _mcr_for_rate(5_000_000.0) == 40_000_000
