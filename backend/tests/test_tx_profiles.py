"""Generic TX/profile invariants.

These checks are signal-agnostic: every entry added to ``SIGNAL_PROFILES`` or
``SIGNAL_RF`` must keep the transmit chain consistent (sample rate, B210 master
clock, chunk size, constellation flag).  They complement the per-signal tests
in ``test_signal_profiles.py``.
"""

from __future__ import annotations

import pytest

from app.services import defaults, quick


PROFILE_KEYS = {
    "fs",
    "cn0",
    "gain",
    "atten_db",
    "duration_s",
    "loop",
    "route_hold_s",
    "max_sat",
    "gal_max_sat",
    "bds_max_sat",
    "mcr_hz",
    "modulation",
    "note",
}

@pytest.mark.parametrize("signal", sorted(defaults.SIGNAL_PROFILES))
def test_profile_has_the_fields_the_tx_path_needs(signal: str) -> None:
    profile = defaults.SIGNAL_PROFILES[signal]
    assert PROFILE_KEYS <= set(profile), f"{signal} is missing {PROFILE_KEYS - set(profile)}"
    assert profile["fs"] > 0
    assert 0.0 <= profile["cn0"] <= 100.0
    assert 0.0 <= profile["gain"] <= 100.0
    assert profile["atten_db"] >= 0.0
    assert profile["duration_s"] > 0.0
    assert profile["route_hold_s"] >= 0.0
    assert profile["max_sat"] > 0


@pytest.mark.parametrize("signal", sorted(defaults.SIGNAL_PROFILES))
def test_profile_mcr_is_an_exact_integer_multiple_of_fs(signal: str) -> None:
    profile = defaults.SIGNAL_PROFILES[signal]
    fs = float(profile["fs"])
    mcr = float(profile["mcr_hz"])
    assert 40_000_000.0 <= mcr <= 61_440_000.0, f"{signal}: MCR {mcr} outside B210 range"
    decimation = mcr / fs
    assert abs(decimation - round(decimation)) < 1e-6, (
        f"{signal}: MCR {mcr} is not an integer multiple of fs {fs} "
        f"(ratio {decimation})"
    )
    # The helper used by the live path must reproduce the profile's MCR.
    assert quick._mcr_for_rate(fs) == int(round(mcr)), (
        f"{signal}: _mcr_for_rate({fs}) = {quick._mcr_for_rate(fs)}, "
        f"profile says {mcr}"
    )


@pytest.mark.parametrize("signal", sorted(defaults.SIGNAL_PROFILES))
def test_live_chunk_stays_within_the_shm_budget(signal: str) -> None:
    fs = float(defaults.SIGNAL_PROFILES[signal]["fs"])
    chunk_s = quick._live_chunk_seconds(fs)
    assert 10.0 <= chunk_s <= 300.0
    assert chunk_s % 10 == 0, f"{signal}: chunk {chunk_s} s is not a multiple of 10 s"
    # 4 bytes per complex sample; keep one chunk around 3 GB.
    assert 4.0 * fs * chunk_s <= 3.05e9, f"{signal}: chunk is too large for /dev/shm"


def test_signal_rf_and_profiles_cover_the_same_signals() -> None:
    assert set(quick.SIGNAL_RF) == set(defaults.SIGNAL_PROFILES)


def test_quick_api_admits_every_configured_signal() -> None:
    """The /quick/start guard must not lag behind the synthesizer.

    Regression: a hand-written whitelist in ``api/quick.py`` still only listed
    GPS L1 C/A, Galileo E1/E5a/E5b and BeiDou B1I/B3I, so selecting L2C, L5,
    L1C, B1C, B2a, B2b or GLONASS failed with HTTP 400 before the generator ever
    ran.
    """
    from app.api import quick as quick_api

    assert set(quick_api.SUPPORTED_SIGNALS) == set(quick.SIGNAL_RF)
    assert set(quick_api.SUPPORTED_SIGNALS) == set(defaults.SIGNAL_PROFILES)


@pytest.mark.parametrize("signal", sorted(defaults.SIGNAL_PROFILES))
def test_quick_start_route_accepts_profile_signal(
    signal: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    from app.api import quick as quick_api

    monkeypatch.setattr(
        quick_api.quick,
        "start",
        lambda req: {"started": True, "signal": req["signal"]},
    )
    req = quick_api.QuickStart(signal=signal, lat=-1.2864, lon=36.8172, alt=1795)
    assert quick_api.start(req) == {"started": True, "signal": signal}


def test_quick_start_route_rejects_unknown_signal() -> None:
    from fastapi import HTTPException

    from app.api import quick as quick_api

    req = quick_api.QuickStart(signal="GPS L9", lat=0.0, lon=0.0)
    with pytest.raises(HTTPException) as excinfo:
        quick_api.start(req)
    assert excinfo.value.status_code == 400


@pytest.mark.parametrize("signal", sorted(quick.SIGNAL_RF))
def test_signal_rf_matches_the_profile_rate(signal: str) -> None:
    carrier, min_fs = quick.SIGNAL_RF[signal]
    profile = defaults.SIGNAL_PROFILES[signal]
    assert carrier > 0
    assert min_fs > 0
    # The profile may pick a rate above the Nyquist minimum (e.g. L1C uses
    # 2.5 Msps while its minimum is 2.046 Msps), but it must never be below it.
    assert float(profile["fs"]) >= float(min_fs) - 1e-9, (
        f"{signal}: profile fs {profile['fs']} is below the minimum {min_fs}"
    )


@pytest.mark.parametrize("signal", sorted(quick.SIGNAL_RF))
def test_signal_maps_to_consistent_constellation_flags(signal: str) -> None:
    flags = quick._signal_defaults(signal)
    carrier, min_fs = quick.SIGNAL_RF[signal]
    assert flags["carrier"] == carrier
    assert flags["min_fs"] == min_fs

    active = {
        name
        for name, value in flags.items()
        if name not in ("carrier", "min_fs") and value is True
    }
    if signal == "GPS L1 C/A":
        assert active == set(), f"{signal}: L1 C/A should not set a constellation flag"
    else:
        assert active, f"{signal}: no constellation flag set"

    if signal.startswith("Galileo"):
        assert active <= {"galileo", "e5a", "e5b"}, f"{signal}: {active}"
        assert len(active) == 1, f"{signal}: expected one Galileo flag, got {active}"
    elif signal.startswith("BeiDou"):
        assert active <= {"beidou", "b2a", "b2b", "b2i", "b3i", "b1c"}, f"{signal}: {active}"
        assert len(active) in (1, 2), f"{signal}: unexpected flags {active}"
    elif signal.startswith("GPS"):
        assert active <= {"gps_l5", "gps_l2c", "l1c", "gps_l1c"}, f"{signal}: {active}"
        assert len(active) <= 1, f"{signal}: expected at most one GPS flag, got {active}"
    elif signal.startswith("GLONASS"):
        assert active <= {"glonass", "glonass_g2"}, f"{signal}: {active}"
        assert len(active) == 1, f"{signal}: expected one GLONASS flag, got {active}"
    elif signal.startswith("QZSS"):
        assert active == {"qzss"}, f"{signal}: {active}"

    expected = {
        "GPS L5": "gps_l5",
        "GPS L2C": "gps_l2c",
        "GPS L1C": "l1c",
        "Galileo E1": "galileo",
        "Galileo E5a": "e5a",
        "Galileo E5b": "e5b",
        "BeiDou B1I": "beidou",
        "BeiDou B2I": "b2i",
        "BeiDou B3I": "b3i",
        "BeiDou B2a": "b2a",
        "BeiDou B2b": "b2b",
        "GLONASS G1 C/A": "glonass",
        "GLONASS G2 C/A": "glonass_g2",
        "QZSS L1 C/A": "qzss",
    }
    if signal in expected:
        assert expected[signal] in active, (
            f"{signal}: expected flag {expected[signal]!r} in {active}"
        )

