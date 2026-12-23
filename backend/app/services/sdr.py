"""SDR driver and capability registry.

Describes the active USRP B210 backend alongside declarative capability
profiles for planned SDR targets (HackRF, bladeRF, ADALM-Pluto, LimeSDR,
USRP X310) so the control plane and UI can query hardware limits without
hardcoding B210 assumptions throughout the API layer.
"""

from __future__ import annotations

import math
from dataclasses import asdict, dataclass
from typing import Any


@dataclass(frozen=True, slots=True)
class SdrDriverSpec:
    """Declarative hardware and driver capability specification for an SDR target."""

    id: str
    name: str
    cli_driver: str
    status: str  # "active" | "planned"
    freq_min_hz: float
    freq_max_hz: float
    max_bw_hz: float
    sample_rate_min_hz: float
    sample_rate_max_hz: float
    mcr_min_hz: int | None
    mcr_max_hz: int | None
    tx_channels: int
    shared_tx_lo: bool
    gain_min_db: float
    gain_max_db: float
    requires_fpga_md5: bool
    serial_whitelist: bool
    supports_mcr: bool
    notes: str = ""

    def to_dict(self) -> dict[str, Any]:
        """Return a JSON-serializable representation of this driver spec."""
        return asdict(self)


ACTIVE_DRIVER_ID = "uhd_b210"

_DRIVER_LIST: tuple[SdrDriverSpec, ...] = (
    SdrDriverSpec(
        id="uhd_b210",
        name="Ettus USRP B210",
        cli_driver="uhd",
        status="active",
        freq_min_hz=50_000_000.0,
        freq_max_hz=6_000_000_000.0,
        max_bw_hz=56_000_000.0,
        sample_rate_min_hz=200_000.0,
        sample_rate_max_hz=61_440_000.0,
        mcr_min_hz=40_000_000,
        mcr_max_hz=61_440_000,
        tx_channels=2,
        shared_tx_lo=True,
        gain_min_db=0.0,
        gain_max_db=89.75,
        requires_fpga_md5=True,
        serial_whitelist=True,
        supports_mcr=True,
        notes=(
            "Active production driver; AD9361 shares a single TX LO across both "
            "TX channels (TX0/TX1), requires blackSDR FPGA MD5 verification and "
            "serial whitelist."
        ),
    ),
    SdrDriverSpec(
        id="hackrf",
        name="Great Scott Gadgets HackRF One",
        cli_driver="hackrf",
        status="planned",
        freq_min_hz=1_000_000.0,
        freq_max_hz=6_000_000_000.0,
        max_bw_hz=20_000_000.0,
        sample_rate_min_hz=2_000_000.0,
        sample_rate_max_hz=20_000_000.0,
        mcr_min_hz=None,
        mcr_max_hz=None,
        tx_channels=1,
        shared_tx_lo=False,
        gain_min_db=0.0,
        gain_max_db=47.0,
        requires_fpga_md5=False,
        serial_whitelist=False,
        supports_mcr=False,
        notes=(
            "Half-duplex 8-bit SDR; conditional HackrfSink is available with "
            "-DGNSS_TX_ENABLE_HACKRF=ON and libhackrf, but no physical unit is "
            "verified here, so status stays planned."
        ),
    ),
    SdrDriverSpec(
        id="bladerf",
        name="Nuand bladeRF 2.0 micro (xA4/xA9)",
        cli_driver="bladerf",
        status="planned",
        freq_min_hz=47_000_000.0,
        freq_max_hz=6_000_000_000.0,
        max_bw_hz=56_000_000.0,
        sample_rate_min_hz=520_834.0,
        sample_rate_max_hz=61_440_000.0,
        mcr_min_hz=None,
        mcr_max_hz=None,
        tx_channels=2,
        shared_tx_lo=True,
        gain_min_db=0.0,
        gain_max_db=66.0,
        requires_fpga_md5=False,
        serial_whitelist=False,
        supports_mcr=False,
        notes="AD9361-based 2x2 MIMO; shared TX LO across TX1/TX2.",
    ),
    SdrDriverSpec(
        id="pluto",
        name="Analog Devices ADALM-Pluto",
        cli_driver="pluto",
        status="planned",
        freq_min_hz=325_000_000.0,
        freq_max_hz=3_800_000_000.0,
        max_bw_hz=20_000_000.0,
        sample_rate_min_hz=520_834.0,
        sample_rate_max_hz=61_440_000.0,
        mcr_min_hz=None,
        mcr_max_hz=None,
        tx_channels=1,
        shared_tx_lo=True,
        gain_min_db=0.0,
        gain_max_db=89.75,
        requires_fpga_md5=False,
        serial_whitelist=False,
        supports_mcr=False,
        notes="AD9363 over USB 2.0 (~3-5 Msps practical continuous TX limit).",
    ),
    SdrDriverSpec(
        id="limesdr",
        name="Lime Microsystems LimeSDR",
        cli_driver="limesdr",
        status="planned",
        freq_min_hz=100_000.0,
        freq_max_hz=3_800_000_000.0,
        max_bw_hz=61_440_000.0,
        sample_rate_min_hz=100_000.0,
        sample_rate_max_hz=61_440_000.0,
        mcr_min_hz=None,
        mcr_max_hz=None,
        tx_channels=2,
        shared_tx_lo=True,
        gain_min_db=0.0,
        gain_max_db=73.0,
        requires_fpga_md5=False,
        serial_whitelist=False,
        supports_mcr=False,
        notes="LMS7002M 2x2 MIMO; shared TX PLL.",
    ),
    SdrDriverSpec(
        id="uhd_x310",
        name="Ettus USRP X310",
        cli_driver="uhd",
        status="planned",
        freq_min_hz=10_000_000.0,
        freq_max_hz=6_000_000_000.0,
        max_bw_hz=160_000_000.0,
        sample_rate_min_hz=195_313.0,
        sample_rate_max_hz=200_000_000.0,
        mcr_min_hz=184_320_000,
        mcr_max_hz=200_000_000,
        tx_channels=2,
        shared_tx_lo=False,
        gain_min_db=0.0,
        gain_max_db=31.5,
        requires_fpga_md5=False,
        serial_whitelist=False,
        supports_mcr=True,
        notes="10GbE / PCIe SDR with dual independent TX daughterboard LOs.",
    ),
)

DRIVERS: dict[str, SdrDriverSpec] = {spec.id: spec for spec in _DRIVER_LIST}


def get_driver(driver_id: str = ACTIVE_DRIVER_ID) -> SdrDriverSpec:
    """Return the capability spec for ``driver_id``."""
    if driver_id not in DRIVERS:
        raise KeyError(f"unknown SDR driver: {driver_id}")
    return DRIVERS[driver_id]


def active_driver() -> SdrDriverSpec:
    """Return the currently active SDR driver specification."""
    return DRIVERS[ACTIVE_DRIVER_ID]


def list_drivers() -> list[dict[str, Any]]:
    """Return JSON-serializable specs for all registered drivers."""
    return [spec.to_dict() for spec in _DRIVER_LIST]


def mcr_for_rate(fs: float, driver_id: str = ACTIVE_DRIVER_ID) -> int:
    """Choose a master clock rate that reproduces ``fs`` by integer decimation.

    For USRP B210, picks the smallest integer multiple of ``fs`` inside the
    supported 40..61.44 MHz range (e.g. 2.5/5/10 Msps -> 40 MHz, 2.046/4.092/
    20.46 Msps -> 40.92 MHz), falling back to ``mcr_min_hz`` when no exact
    multiple exists.
    """
    if fs <= 0:
        raise ValueError(f"sample rate must be positive, got {fs}")
    spec = get_driver(driver_id)
    if not spec.supports_mcr or spec.mcr_min_hz is None or spec.mcr_max_hz is None:
        return int(round(fs))
    lo = float(spec.mcr_min_hz)
    hi = float(spec.mcr_max_hz)
    first = max(1, math.ceil(lo / fs))
    for factor in range(first, first + 64):
        base = fs * factor
        if base > hi:
            break
        if abs(base - round(base)) < 1e-6:
            return int(round(base))
    return int(spec.mcr_min_hz)


def bandwidth_for_rate(fs: float, driver_id: str = ACTIVE_DRIVER_ID) -> int:
    """Clamp analog TX bandwidth for ``fs`` to the driver's supported bounds."""
    spec = get_driver(driver_id)
    return int(min(spec.max_bw_hz, max(spec.sample_rate_min_hz, fs)))


def validate_tx_params(
    freq_hz: float,
    fs_hz: float,
    channel: int = 0,
    gain_db: float | None = None,
    driver_id: str = ACTIVE_DRIVER_ID,
) -> None:
    """Validate RF center frequency, sample rate, channel and gain for a driver."""
    spec = get_driver(driver_id)
    if not (spec.freq_min_hz <= freq_hz <= spec.freq_max_hz):
        raise ValueError(
            f"{spec.id}: freq {freq_hz} Hz outside [{spec.freq_min_hz}, {spec.freq_max_hz}]"
        )
    if not (spec.sample_rate_min_hz <= fs_hz <= spec.sample_rate_max_hz):
        raise ValueError(
            f"{spec.id}: fs {fs_hz} Hz outside "
            f"[{spec.sample_rate_min_hz}, {spec.sample_rate_max_hz}]"
        )
    if not (0 <= channel < spec.tx_channels):
        raise ValueError(
            f"{spec.id}: tx_channel {channel} outside [0, {spec.tx_channels - 1}]"
        )
    if gain_db is not None and not (spec.gain_min_db <= gain_db <= spec.gain_max_db):
        raise ValueError(
            f"{spec.id}: gain {gain_db} dB outside [{spec.gain_min_db}, {spec.gain_max_db}]"
        )
