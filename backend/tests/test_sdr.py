"""Multi-SDR driver registry and USRP B210 MCR invariant tests."""

from __future__ import annotations

import pytest

from app.services import sdr


def test_driver_registry_contains_active_and_planned_drivers() -> None:
    expected = {"uhd_b210", "hackrf", "bladerf", "pluto", "limesdr", "uhd_x310"}
    assert expected <= set(sdr.DRIVERS)
    active = sdr.active_driver()
    assert active.id == "uhd_b210"
    assert active.status == "active"
    assert active.cli_driver == "uhd"
    for name in ("hackrf", "bladerf", "pluto", "limesdr", "uhd_x310"):
        assert sdr.get_driver(name).status == "planned"


def test_b210_hardware_capabilities() -> None:
    b210 = sdr.get_driver("uhd_b210")
    assert b210.freq_min_hz == 50_000_000.0
    assert b210.freq_max_hz == 6_000_000_000.0
    assert b210.max_bw_hz == 56_000_000.0
    assert b210.tx_channels == 2
    assert b210.shared_tx_lo is True
    assert b210.requires_fpga_md5 is True
    assert b210.serial_whitelist is True
    assert b210.mcr_min_hz == 40_000_000
    assert b210.mcr_max_hz == 61_440_000


@pytest.mark.parametrize(
    ("fs", "expected_mcr"),
    [
        (2_046_000.0, 40_920_000),
        (2_500_000.0, 40_000_000),
        (4_092_000.0, 40_920_000),
        (5_000_000.0, 40_000_000),
        (10_000_000.0, 40_000_000),
        (20_460_000.0, 40_920_000),
        (30_720_000.0, 61_440_000),
        (61_440_000.0, 61_440_000),
    ],
)
def test_b210_mcr_is_exact_integer_multiple(fs: float, expected_mcr: int) -> None:
    mcr = sdr.mcr_for_rate(fs, "uhd_b210")
    assert mcr == expected_mcr
    assert 40_000_000 <= mcr <= 61_440_000
    ratio = mcr / fs
    assert abs(ratio - round(ratio)) < 1e-9


def test_mcr_fallback_and_validation() -> None:
    assert sdr.mcr_for_rate(35_000_000.0, "uhd_b210") == 40_000_000
    assert sdr.mcr_for_rate(8_000_000.0, "hackrf") == 8_000_000
    with pytest.raises(ValueError):
        sdr.mcr_for_rate(0.0)
    with pytest.raises(KeyError):
        sdr.get_driver("unknown_sdr")


def test_bandwidth_and_param_validation() -> None:
    assert sdr.bandwidth_for_rate(100_000.0) == 200_000
    assert sdr.bandwidth_for_rate(20_460_000.0) == 20_460_000
    assert sdr.bandwidth_for_rate(61_440_000.0) == 56_000_000
    sdr.validate_tx_params(1_575_420_000.0, 2_500_000.0, channel=1, gain_db=85.0)
    with pytest.raises(ValueError):
        sdr.validate_tx_params(1_575_420_000.0, 2_500_000.0, channel=2)
    with pytest.raises(ValueError):
        sdr.validate_tx_params(10_000_000.0, 2_500_000.0, channel=0)


def test_list_drivers_returns_dicts() -> None:
    items = sdr.list_drivers()
    assert len(items) == len(sdr.DRIVERS)
    assert items[0]["id"] == "uhd_b210"
    assert "max_bw_hz" in items[0]
