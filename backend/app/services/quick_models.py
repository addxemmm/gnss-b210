"""Shared constants, signal profiles, time helpers and session errors for quick runs."""

from __future__ import annotations

from datetime import UTC, datetime, timedelta

from . import sdr

# Live (continuous) mode: generate fixed chunks while the TX plays them.
LIVE_CHUNK_S = 300.0
LIVE_PREBUFFER = 1
LIVE_MAX_AHEAD = 3
# Live control file (M12-1): the transmitter polls `gain=<dB>` off the send path.
CONTROL_FILE_NAME = "control.txt"
# Safety cap for unattended live playback.  Normal validation sessions are
# stopped explicitly after 60-300 s; this only keeps an orphaned process from
# transmitting for hours.
LIVE_TX_CAP_S = 30 * 60.0
STREAM_STORAGE_WARN = "[WARN] /dev/shm free bytes insufficient; falling back to disk tmp/"

# RF carrier and minimum sample rate per single-system signal.  The sample
# rate has to cover the primary-code main lobe, otherwise the IQ aliases.
SIGNAL_RF: dict[str, tuple[float, float]] = {
    "GPS L1 C/A": (1_575_420_000.0, 2_500_000.0),
    "GPS L1C": (1_575_420_000.0, 2_046_000.0),
    "GPS L2C": (1_227_600_000.0, 2_046_000.0),
    "GPS L5": (1_176_450_000.0, 20_460_000.0),
    "Galileo E1": (1_575_420_000.0, 2_500_000.0),
    "Galileo E5a": (1_176_450_000.0, 20_460_000.0),
    "Galileo E5b": (1_207_140_000.0, 20_460_000.0),
    "BeiDou B1I": (1_561_098_000.0, 4_092_000.0),
    "BeiDou B1C": (1_575_420_000.0, 2_046_000.0),
    "BeiDou B2I": (1_207_140_000.0, 4_092_000.0),
    "BeiDou B2a": (1_176_450_000.0, 20_460_000.0),
    "BeiDou B2b": (1_207_140_000.0, 20_460_000.0),
    "BeiDou B3I": (1_268_520_000.0, 20_460_000.0),
    "GLONASS G1 C/A": (1_602_000_000.0, 10_000_000.0),
    "GLONASS G2 C/A": (1_246_000_000.0, 10_000_000.0),
    "QZSS L1 C/A": (1_575_420_000.0, 2_500_000.0),
    "Multi L1 (GPS+GAL)": (1_575_420_000.0, 2_500_000.0),
    "Multi L1 (GPS+GAL+QZSS)": (1_575_420_000.0, 2_500_000.0),
    "Multi Wideband (BDS+GPS+GAL)": (1_568_259_000.0, 20_460_000.0),
}


def _signal_defaults(signal: str) -> dict[str, object]:
    """Map a console signal name to the constellation flags and RF defaults."""
    carrier, min_fs = SIGNAL_RF.get(signal, SIGNAL_RF["GPS L1 C/A"])
    wideband = signal.startswith("Multi Wideband")
    return {
        "wideband": wideband,
        "galileo": wideband
        or (
            ("Galileo" in signal or "GAL" in signal)
            and "E5a" not in signal
            and "E5b" not in signal
        ),
        "beidou": wideband
        or (
            "BeiDou" in signal
            and "B2a" not in signal
            and "B2b" not in signal
            and "B2I" not in signal
            and "B1C" not in signal
        ),
        "b1c": "B1C" in signal,
        "b2a": "B2a" in signal,
        "b2b": "B2b" in signal,
        "b2i": "B2I" in signal,
        "b3i": "B3I" in signal,
        "e5a": "E5a" in signal,
        "e5b": "E5b" in signal,
        "gps_l5": signal == "GPS L5",
        "gps_l2c": signal == "GPS L2C",
        "l1c": signal == "GPS L1C",
        "glonass": "GLONASS" in signal and "G2" not in signal,
        "glonass_g2": "GLONASS" in signal and "G2" in signal,
        "qzss": "QZSS" in signal,
        "carrier": carrier,
        "min_fs": min_fs,
    }


def _now() -> str:
    return datetime.now(UTC).isoformat()


def _parse_iso(value: str) -> datetime:
    dt = datetime.fromisoformat(value.replace("Z", "+00:00"))
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=UTC)
    return dt.astimezone(UTC)


def _parse_utc(value: str) -> datetime:
    dt = datetime.fromisoformat(value.replace("Z", "+00:00"))
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=UTC)
    return dt.astimezone(UTC)


def _add_seconds(value: str, seconds: float) -> str:
    dt = _parse_iso(value) + timedelta(seconds=seconds)
    return dt.isoformat().replace("+00:00", "Z")


def _needs_retime(start_time: str, meta: dict) -> bool:
    """True when the requested instant is outside the uploaded nav file."""
    first = meta.get("first_epoch")
    last = meta.get("last_epoch")
    if not first or not last:
        return False
    try:
        start = _parse_utc(start_time)
        lo = _parse_utc(str(first))
        hi = _parse_utc(str(last))
    except ValueError:
        return False
    return start < lo or start > hi


def _validate_start(start_time: str, meta: dict) -> None:
    """Deprecated compatibility shim; arbitrary times are retimed instead."""
    _needs_retime(start_time, meta)


def _live_chunk_seconds(fs: float) -> float:
    """Chunk length that keeps a few IQ chunks inside /dev/shm.

    Target about 3 GB per chunk.  GPS at 2.5 Msps fits the historical 300 s;
    B1I at 4.092 Msps lands at 180 s; 20.46 Msps signals (L5/E5a/E5b/B3I) need
    30 s to stay near 3 GB.  The floor is 10 s so a future 61.44 Msps signal
    still fits instead of being forced to 60 s (4.9 GB at 20.46 Msps, ~20 GB
    with the 3-chunk read-ahead, which overflows a 16 GB tmpfs).  Every step is
    a multiple of 10 s, hence a whole number of 1 ms / 4 ms / 10 ms code
    periods, so chunk boundaries stay phase-continuous.
    """
    return float(max(10, min(300, int(3_000_000_000.0 / (4.0 * fs)) // 10 * 10)))


def _mcr_for_rate(fs: float) -> int:
    """Choose a B210 master clock rate that reproduces ``fs`` exactly."""
    return sdr.mcr_for_rate(fs)


def clamp_gain(gain: float) -> float:
    """Clamp a requested TX gain to the B210 range [0.0, 89.75]."""
    value = float(gain)
    if value != value:  # NaN
        raise RuntimeError("gain must be a number")
    return max(0.0, min(89.75, value))


class SessionConflict(RuntimeError):
    """A session already owns the transmitter (HTTP 409 unless force=true)."""

    def __init__(self, session: dict):
        super().__init__("a simulation is already running")
        self.session = {
            "id": session.get("id"),
            "signal": session.get("signal"),
            "state": session.get("state"),
            "started_at": session.get("created_at") or session.get("updated_at"),
            "tx_running": bool(session.get("tx_running")),
        }


class SessionMismatch(RuntimeError):
    """The caller tried to stop a session that it does not own."""

    def __init__(self, current: str | None, requested: str):
        super().__init__("session_id does not match the active session")
        self.current = current
        self.requested = requested
