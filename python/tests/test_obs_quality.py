"""M16-2 UB482 OBSVMA / BESTVELA observation-quality evaluator tests."""

from __future__ import annotations

import json
import math
from datetime import datetime, timedelta
from pathlib import Path

import pytest

import obs_quality as oq
import receiver_probe

LAMBDA_L1 = oq.C_MPS / 1575.42e6
LAMBDA_B1I = oq.C_MPS / 1561.098e6
LAMBDA_E1 = oq.C_MPS / 1575.42e6

# Verbatim GPS and BDS records from out/omp/m14_3b_ub482.nmea (FINE epochs).
REAL_GPS_LINE = (
    "#OBSVMA,95,GPS,FINE,2447,448197000,0,0,18,3;2,0,4,22204905.268,-116687564.209878,"
    "346,1499,2627.835,2532,0,0.000,08181084,0,31,20553974.788,-108011866.120977,340,"
    "1499,-1020.277,2435,0,0.000,081810a4*e50b4a98"
)
REAL_BDS_LINE = (
    "#OBSVMA,98,GPS,FINE,2447,448222000,0,0,18,3;1,0,26,31000162.148,-161425978.557452,"
    "39,173,2054.439,4061,0,0.020,081c1e64*40e3fe5e"
)
REAL_GAL_RECORD = "0,21,23871309.543,-125444577.831007,144,200,-472.564,3796,0,0.020,085b1c44"


def _record(
    system_code: int,
    signal_id: int,
    prn: int,
    psr: float,
    adr: float,
    dopp: float,
    cn0: float,
    locktime: float,
    *,
    psr_std_m: float = 0.3,
    adr_std_cycles: float = 0.02,
    sys_freq: int = 0,
    phase_valid: bool = True,
    psr_valid: bool = True,
) -> str:
    status = 0x08000000 | (system_code << 16) | (signal_id << 21) | 0x40
    if phase_valid:
        status |= 0x400
    if psr_valid:
        status |= 0x1000
    return (
        f"{sys_freq},{prn},{psr:.3f},{adr:.6f},{int(round(psr_std_m * 100))},"
        f"{int(round(adr_std_cycles * 10000))},{dopp:.3f},{int(round(cn0 * 100))},0,"
        f"{locktime:.3f},{status:08x}"
    )


def _line(
    week: int,
    tow_s: float,
    records: list[str],
    *,
    time_status: str = "FINE",
    time_ref: str = "GPS",
    cpu_idle: int = 95,
    output_delay_ms: int = 3,
) -> str:
    payload = ",".join([str(len(records)), *records])
    body = (
        f"OBSVMA,{cpu_idle},{time_ref},{time_status},{week},{int(round(tow_s * 1000))},"
        f"0,0,18,{output_delay_ms};{payload}"
    )
    crc = oq._crc32_unicore(body.encode("ascii"))
    return f"#{body}*{crc:08x}"


def _bestvela(week: int, tow_s: float, hor: float, track: float, vert: float) -> str:
    payload = (
        f"SOL_COMPUTED,PSRDIFF,0.000,0.000,{hor:.4f},{track:.4f},{vert:.4f},"
        "0.0,0.0,0.0"
    )
    body = f"BESTVELA,COM1,0,96.0,FINE,{week},{tow_s:.3f},180,0,18;{payload}"
    crc = oq._crc32_unicore(body.encode("ascii"))
    return f"#{body}*{crc:08x}"


TRUTH_HEADER = (
    "utc,gps_week,gps_tow,elapsed_s,lat_deg,lon_deg,alt_m,ecef_x_m,ecef_y_m,"
    "ecef_z_m,ve_mps,vn_mps,vu_mps,system,signal,prn,az_deg,el_deg,range_m,"
    "range_rate_mps,doppler_hz,cn0_dbhz,iono_m,tropo_m"
)


def _truth_row(
    week: int,
    tow: float,
    *,
    lat: float = 0.0,
    lon: float = 0.0,
    alt: float = 0.0,
    ecef: tuple[float, float, float] | None = None,
    system: str = "GPS",
    prn: int = 1,
    range_m: float = 21_000_000.0,
    range_rate: float = 0.0,
) -> str:
    x, y, z = ecef if ecef is not None else (0.0, 0.0, 0.0)
    return (
        f"2026-12-04T00:00:00.000Z,{week},{tow:.3f},0.0,{lat:.9f},{lon:.9f},{alt:.3f},"
        f"{x:.3f},{y:.3f},{z:.3f},0.0,0.0,0.0,{system},L1,{prn},0,45,"
        f"{range_m:.3f},{range_rate:.4f},0.0,45,0,0"
    )


def _write_truth(path: Path, rows: list[str]) -> Path:
    path.write_text("\n".join([TRUTH_HEADER, *rows]) + "\n", encoding="utf-8")
    return path


# ---------------------------------------------------------------------------
# Parsing
# ---------------------------------------------------------------------------


def test_parse_real_obsvma_gps_value_decode():
    log = oq.parse_obsvma(REAL_GPS_LINE)
    assert log.messages == 1 and log.bad_crc == 0
    assert len(log.epochs) == 1
    epoch = log.epochs[0]
    assert epoch.time_status == "FINE"
    assert epoch.week == 2447
    assert epoch.tow == pytest.approx(448_197.0)
    assert [observation.prn for observation in epoch.observations] == [4, 31]

    first = epoch.observations[0]
    assert first.system == "GPS"
    assert first.signal == "L1 C/A"
    assert first.psr == pytest.approx(22_204_905.268)
    assert first.adr == pytest.approx(-116_687_564.209878)
    assert first.dopp == pytest.approx(2627.835)
    assert first.cn0 == pytest.approx(25.32)
    assert first.psr_std == pytest.approx(3.46)
    assert first.adr_std == pytest.approx(0.1499)
    assert first.locktime == pytest.approx(0.0)
    assert first.psr_valid is True
    assert first.phase_valid is False  # status 0x08181084 carries no phase lock
    assert first.wavelength == pytest.approx(LAMBDA_L1)


def test_parse_real_obsvma_bds_constellation_decode():
    log = oq.parse_obsvma(REAL_BDS_LINE)
    observation = log.epochs[0].observations[0]
    assert observation.system == "BDS"
    assert observation.signal == "B1I"
    assert observation.prn == 26
    assert observation.cn0 == pytest.approx(40.61)
    assert observation.locktime == pytest.approx(0.02)
    assert observation.wavelength == pytest.approx(LAMBDA_B1I)


def test_parse_galileo_and_glonass_records():
    gal_line = _line(2447, 120.0, [REAL_GAL_RECORD])
    gal = oq.parse_obsvma(gal_line).epochs[0].observations[0]
    assert gal.system == "GAL" and gal.signal == "E1C" and gal.prn == 21
    assert gal.wavelength == pytest.approx(LAMBDA_E1)

    # GLONASS L1 channel 3 -> 1602 MHz + 3 * 0.5625 MHz.
    glo_record = _record(1, 0, 11, 21_000_000.0, -104_000_000.0, -1200.0, 41.0, 5.0, sys_freq=10)
    glo_line = _line(2447, 121.0, [glo_record])
    glo = oq.parse_obsvma(glo_line).epochs[0].observations[0]
    assert glo.system == "GLO" and glo.signal == "G1 C/A"
    assert glo.wavelength == pytest.approx(oq.C_MPS / (1602.0e6 + 3 * 0.5625e6))


def test_parse_rejects_bad_crc_and_keeps_unknown_time_epochs():
    good = _line(2447, 200.0, [_record(0, 0, 5, 21_000_000.0, -110_000_000.0, 10.0, 40.0, 1.0)])
    bad = good[:-8] + "deadbeef"
    unknown = _line(0, 0.0, [_record(0, 0, 6, 21_000_000.0, -110_000_000.0, 10.0, 40.0, 1.0)], time_status="UNKNOWN")
    log = oq.parse_obsvma("\n".join([good, bad, unknown]))
    assert log.messages == 3
    assert log.bad_crc == 1
    assert len(log.epochs) == 2
    assert log.fine_epochs == 1
    assert log.epochs[-1].has_time is False


def test_messages_of_same_epoch_merge_and_deduplicate():
    record = _record(0, 0, 9, 21_000_000.0, -110_000_000.0, 10.0, 40.0, 4.0)
    line = _line(2447, 300.0, [record])
    log = oq.parse_obsvma("\n".join([line, line]))
    assert len(log.epochs) == 1
    assert len(log.epochs[0].observations) == 1
    assert log.epochs[0].message_count == 2


def test_parse_bestvela_to_enu():
    line = _bestvela(2447, 448_197.0, 1.0, 90.0, 0.5)
    velocities = oq.parse_bestvela(line)
    assert len(velocities) == 1
    velocity = velocities[0]
    assert velocity.week == 2447
    assert velocity.tow == pytest.approx(448_197.0)
    assert velocity.sol_status == "SOL_COMPUTED"
    assert velocity.vel_type == "PSRDIFF"
    assert velocity.horizontal_speed_mps == pytest.approx(1.0)
    assert velocity.track_deg == pytest.approx(90.0)
    assert velocity.vertical_speed_mps == pytest.approx(0.5)
    east, north, up = velocity.enu  # track 90 deg -> pure east
    assert east == pytest.approx(1.0)
    assert north == pytest.approx(0.0, abs=1e-12)
    assert up == pytest.approx(0.5)


# ---------------------------------------------------------------------------
# Quality metrics
# ---------------------------------------------------------------------------


def _continuous_epochs(count: int = 5) -> list[str]:
    lines = []
    for index in range(count):
        # 10 Hz carrier phase ramp consistent with Doppler 10 Hz.
        lines.append(
            _line(
                2447,
                400.0 + index,
                [_record(0, 0, 7, 21_000_000.0 - 4.0 * index, -110_000_000.0 + 10.0 * index, 10.0, 42.0, index + 1.0)],
            )
        )
    return lines


def test_quality_locktime_reset_counts_as_cycle_slip():
    lines = _continuous_epochs(4)
    # Lock time drops from 4 s to 0 -> slip; ADR jumps by a full cycle.
    lines.append(
        _line(2447, 404.0, [_record(0, 0, 7, 20_999_984.0, -110_000_010.0, 10.0, 42.0, 0.0)])
    )
    quality = oq.compute_quality(oq.parse_obsvma("\n".join(lines)).epochs)
    tracking = quality["tracking"]
    assert tracking["locktime_resets"] == 1
    assert tracking["cycle_slips"] == 1
    assert tracking["per_sv"][0]["cycle_slips"] == 1


def test_quality_adr_jump_with_clean_code_noise_is_counted():
    lines = _continuous_epochs(2)
    # Lock time keeps counting but carrier phase jumps 5 cycles.
    lines.append(
        _line(
            2447,
            402.0,
            [_record(0, 0, 7, 20_999_992.0, -110_000_000.0 + 30.0 + 5.0, 10.0, 42.0, 3.0)],
        )
    )
    quality = oq.compute_quality(oq.parse_obsvma("\n".join(lines)).epochs)
    assert quality["tracking"]["locktime_resets"] == 0
    assert quality["tracking"]["adr_jumps"] == 1


def test_code_carrier_consistency_reports_rms():
    lines = _continuous_epochs(5)
    quality = oq.compute_quality(oq.parse_obsvma("\n".join(lines)).epochs)
    # Each epoch moves 4 m in code and 4.0006 m in carrier (10 Hz * L1 lambda).
    assert quality["code_carrier_samples"] >= 3
    assert quality["code_carrier_rms_m"] is not None


# ---------------------------------------------------------------------------
# Velocity residuals
# ---------------------------------------------------------------------------


def test_velocity_residuals_against_finite_difference_truth(tmp_path: Path):
    rows = []
    for index in range(11):
        # 10 Hz east-bound 10 m/s track along the equator (+Y is east at
        # lat=0/lon=0; the X offset keeps the first epoch ECEF non-zero).
        rows.append(
            _truth_row(
                2447,
                500.0 + 0.1 * index,
                lat=0.0,
                lon=0.0,
                ecef=(6_378_137.0, 1.0 * index, 0.0),
            )
        )
    truth = oq.load_truth(_write_truth(tmp_path / "truth.csv", rows))
    assert truth.epochs[5].vel_enu is not None
    assert truth.epochs[5].vel_enu[0] == pytest.approx(10.0, abs=1e-3)

    velocities = oq.parse_bestvela(_bestvela(2447, 500.5, 10.0, 90.0, 0.0))
    result = oq.compute_velocity_residuals(velocities, truth)
    assert result["count"] == 1
    assert result["v_h_rms_mps"] == pytest.approx(0.0, abs=1e-3)
    assert result["v_u_rms_mps"] == pytest.approx(0.0, abs=1e-6)
    assert result["pass"] is True


def test_velocity_residuals_skip_epochs_without_truth(tmp_path: Path):
    rows = [_truth_row(2447, 600.0 + 0.1 * index, ecef=(10.0 * index, 0.0, 0.0)) for index in range(5)]
    truth = oq.load_truth(_write_truth(tmp_path / "truth.csv", rows))
    velocities = oq.parse_bestvela(_bestvela(2447, 900.0, 5.0, 0.0, 0.0))
    result = oq.compute_velocity_residuals(velocities, truth, tolerance_s=0.5)
    assert result["count"] == 0
    assert result["skipped"] == 1
    assert result["pass"] is False


# ---------------------------------------------------------------------------
# Clock-removed pseudorange / Doppler residuals
# ---------------------------------------------------------------------------


def test_clock_removed_residuals_on_synthetic_truth_satellites(tmp_path: Path):
    week = 2447
    base_tow = 700.0
    satellites = [
        ("GPS", 5, 21_500_000.0, -450.0, LAMBDA_L1),
        ("GPS", 12, 23_000_000.0, 620.0, LAMBDA_L1),
        ("BDS", 7, 36_000_000.0, 150.0, LAMBDA_B1I),
        ("BDS", 21, 38_000_000.0, -80.0, LAMBDA_B1I),
    ]
    rows: list[str] = []
    lines: list[str] = []
    for index in range(5):
        tow = base_tow + index
        rows.append(_truth_row(week, tow, lat=39.9, lon=116.4, ecef=(1.0, 2.0, 3.0)))
        for sat_index, (system, prn, range_m, rate, _wavelength) in enumerate(satellites):
            rows.append(
                _truth_row(
                    week,
                    tow,
                    system=system,
                    prn=prn,
                    range_m=range_m + rate * index,
                    range_rate=rate,
                )
            )
        records = []
        for sat_index, (system, prn, range_m, rate, wavelength) in enumerate(satellites):
            system_code, signal_id = (0, 0) if system == "GPS" else (4, 0)
            psr = (
                range_m
                + rate * index
                + 1000.0
                + 50.0 * sat_index
                + 0.2 * math.sin(1.7 * index + sat_index)
            )
            dopp = -rate / wavelength + 0.01 * (sat_index - 1.5)
            records.append(
                _record(
                    system_code,
                    signal_id,
                    prn,
                    psr,
                    -psr / wavelength,
                    dopp,
                    42.0,
                    float(index + 1),
                )
            )
        lines.append(_line(week, tow, records))

    truth = oq.load_truth(_write_truth(tmp_path / "truth.csv", rows))
    log = oq.parse_obsvma("\n".join(lines))
    report = oq.build_report(
        log,
        source="synthetic",
        velocities=[],
        truth=truth,
        sat_states=truth.satellites,
        ephemerides={},
        rinex_stats=None,
    )
    residuals = report["residuals"]
    assert residuals["geometry_source"] == "satellite-states"
    assert residuals["psr_samples"] == 20
    assert residuals["doppler_samples"] == 20
    assert 0.02 < residuals["psr_rms_m"] < 0.4
    assert residuals["psr_rms_clock_only_m"] > 20.0
    assert residuals["psr_pass"] is True
    assert residuals["doppler_rms_mps"] < 0.02
    assert residuals["doppler_pass"] is True


# ---------------------------------------------------------------------------
# RINEX geometry
# ---------------------------------------------------------------------------


def _circular_orbit_ephemeris(
    week: int, toe_sow: float, radius: float = 26_560_000.0
) -> tuple[str, dict[str, float]]:
    mu = oq.RINEX_MU["GPS"]
    mean_motion = math.sqrt(mu / radius**3)
    calendar = datetime(1980, 1, 6) + timedelta(weeks=week, seconds=toe_sow)

    def line(values: list[float]) -> str:
        return "".join(f"{value:19.12E}" for value in values) + "\n"

    header = (
        "     2              NAVIGATION DATA                         RINEX VERSION / TYPE\n"
        "                                                            END OF HEADER\n"
    )
    epoch = (
        f" 1 {calendar.year % 100:02d} {calendar.month:2d} {calendar.day:2d} "
        f"{calendar.hour:2d} {calendar.minute:2d} {calendar.second:4.1f}"
        " 0.000000000000D+00 0.000000000000D+00 0.000000000000D+00\n"
    )
    values = [
        0.0, 0.0, 0.0, 0.0,  # IODE Crs dn M0
        0.0, 0.0, 0.0, math.sqrt(radius),  # Cuc e Cus sqrtA
        toe_sow, 0.0, 0.0, 0.0,  # Toe Cic Omg0 Cis
        0.0, 0.0, 0.0, 0.0,  # i0 Crc omg OmgDot
        0.0, 0.0, float(week), 0.0,  # IDOT codes week L2P
        0.0, 0.0, 0.0, 0.0,  # accuracy health TGD IODC
        0.0, 0.0, 0.0, 0.0,  # ttx fit
    ]
    body = "".join(line(values[index : index + 4]) for index in range(0, 28, 4))
    return header + epoch + body, {"mean_motion": mean_motion, "radius": radius}


def test_rinex_geometry_matches_independent_circular_orbit(tmp_path: Path):
    week = 2447
    toe_sow = 100_000.0
    text, orbit = _circular_orbit_ephemeris(week, toe_sow)
    nav_path = tmp_path / "brdc.n"
    nav_path.write_text(text, encoding="utf-8")
    ephemerides, stats = oq.load_rinex_nav(nav_path)
    assert stats["supported"] == 1
    eph = ephemerides[("GPS", 1)][0]

    absolute = week * oq.GPS_WEEK_S + toe_sow + 5.0
    position = oq._satellite_position(eph, week, toe_sow + 5.0)
    assert math.dist(position, (0.0, 0.0, 0.0)) == pytest.approx(orbit["radius"], rel=1e-9)

    omega_e = oq.RINEX_OMEGA_E["GPS"]
    receiver = (6_378_137.0, 0.0, 0.0)

    def reference_range(t_sow: float) -> float:
        tau = 0.075
        rotated = (0.0, 0.0, 0.0)
        for _ in range(12):
            # Position at transmission time plus the Sagnac rotation reduces to
            # a single angle: n*(t_tx - toe) - omega_e * t_rx.
            angle = orbit["mean_motion"] * (t_sow - tau - toe_sow) - omega_e * t_sow
            x = orbit["radius"] * math.cos(angle)
            y = orbit["radius"] * math.sin(angle)
            rotated = (x, y, 0.0)
            new_tau = math.dist(rotated, receiver) / oq.C_MPS
            if abs(new_tau - tau) < 1e-12:
                break
            tau = new_tau
        return math.dist(rotated, receiver)

    t_sow = toe_sow + 5.0
    expected_range = reference_range(t_sow)
    expected_rate = (
        reference_range(t_sow + 1e-3) - reference_range(t_sow - 1e-3)
    ) / 2e-3
    range_m, range_rate = oq._geometry_from_rinex(eph, receiver, (0.0, 0.0, 0.0), week, t_sow)
    assert range_m == pytest.approx(expected_range, abs=1e-3)
    assert range_rate == pytest.approx(expected_rate, abs=1e-3)


def test_rinex_residual_path_end_to_end(tmp_path: Path, capsys):
    week = 2447
    toe_sow = 100_000.0
    nav_text, orbit = _circular_orbit_ephemeris(week, toe_sow)
    nav_path = tmp_path / "brdc.n"
    nav_path.write_text(nav_text, encoding="utf-8")

    receiver = (6_378_137.0, 0.0, 0.0)
    rows = [
        _truth_row(
            week,
            toe_sow + 5.0,
            lat=0.0,
            lon=0.0,
            ecef=receiver,
            system="GPS",
            prn=1,
            range_m=21_000_000.0,
            range_rate=0.0,
        )
    ]
    truth_path = _write_truth(tmp_path / "truth.csv", rows)
    ephemerides, _ = oq.load_rinex_nav(nav_path)
    eph = ephemerides[("GPS", 1)][0]
    range_m, range_rate = oq._geometry_from_rinex(
        eph, receiver, (0.0, 0.0, 0.0), week, toe_sow + 5.0
    )
    noise = 0.15
    record = _record(
        0,
        0,
        1,
        range_m + 1000.0 + noise,
        -range_m / LAMBDA_L1,
        -range_rate / LAMBDA_L1,
        45.0,
        10.0,
    )
    log_path = tmp_path / "replay.nmea"
    log_path.write_text(_line(week, toe_sow + 5.0, [record]) + "\n", encoding="utf-8")
    json_path = tmp_path / "report.json"

    code = oq.main(
        [
            "--replay",
            str(log_path),
            "--truth",
            str(truth_path),
            "--rinex",
            str(nav_path),
            "--json-out",
            str(json_path),
        ]
    )
    assert code == 0
    report = json.loads(json_path.read_text(encoding="utf-8"))
    assert report["residuals"]["geometry_source"] == "rinex"
    assert report["residuals"]["satellite_clock_removed"] is True
    # One satellite/epoch cannot separate its bias, so the clock-removed RMS
    # is zero by construction; the parse and geometry path is what is proven.
    assert report["residuals"]["psr_samples"] == 1
    assert report["residuals"]["doppler_samples"] == 1
    assert report["residuals"]["psr_rms_m"] == pytest.approx(0.0, abs=1e-6)
    assert "pseudorange residual (rinex" in capsys.readouterr().out


# ---------------------------------------------------------------------------
# CLI and receiver_probe integration
# ---------------------------------------------------------------------------


def test_replay_cli_smoke(tmp_path: Path, capsys):
    lines = _continuous_epochs(3)
    log_path = tmp_path / "replay.nmea"
    log_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    json_path = tmp_path / "report.json"

    code = oq.main(["--replay", str(log_path), "--json-out", str(json_path)])
    assert code == 0
    output = capsys.readouterr().out
    assert "3 epoch(s)" in output
    report = json.loads(json_path.read_text(encoding="utf-8"))
    assert report["time"]["epochs"] == 3
    assert report["time"]["fine_epochs"] == 3
    assert report["obs"]["observations"] == 3
    assert report["quality"]["tracking"]["cycle_slips"] == 0
    assert report["residuals"] is None
    assert any("no #BESTVELA" in warning for warning in report["warnings"])


def test_replay_cli_rejects_missing_file(tmp_path: Path):
    assert oq.main(["--replay", str(tmp_path / "missing.nmea")]) == 2


def test_receiver_probe_extracts_bestvela_summary():
    text = (
        _bestvela(2447, 448_197.0, 0.8, 90.0, 0.2)
        + "\n"
        + _line(2447, 448_197.0, [_record(0, 0, 4, 22_000_000.0, -110_000_000.0, 5.0, 40.0, 1.0)])
    )
    diag = receiver_probe.parse_unicore_diagnostics(text)
    assert diag["obsvma_max"] == 1
    bestvel = diag["bestvel"]
    assert bestvel["sol_stat"] == "SOL_COMPUTED"
    assert bestvel["vel_type"] == "PSRDIFF"
    assert bestvel["hor_spd_mps"] == pytest.approx(0.8)
    assert bestvel["v_e_mps"] == pytest.approx(0.8)
    assert bestvel["v_n_mps"] == pytest.approx(0.0, abs=1e-12)
    assert bestvel["vert_spd_mps"] == pytest.approx(0.2)


def test_receiver_probe_bestvel_is_absent_for_legacy_capture():
    text = _line(2447, 448_197.0, [_record(0, 0, 4, 22_000_000.0, -110_000_000.0, 5.0, 40.0, 1.0)])
    diag = receiver_probe.parse_unicore_diagnostics(text)
    assert diag["bestvel"] is None
    assert diag["obsvma_max"] == 1


def test_receiver_probe_chunked_forwards_bestvel_query(monkeypatch):
    calls: list[dict] = []

    def fake(port, baud, seconds, cold_reset=False, query_ephem=True, **kwargs):
        calls.append({"seconds": seconds, "query_ephem": query_ephem, **kwargs})
        return f"block{seconds}", seconds

    monkeypatch.setattr(receiver_probe, "read_ub482_serial", fake)
    text, elapsed = receiver_probe.read_ub482_serial_chunked(
        "COM5", 115200, 30.0, chunk_s=10.0, query_bestvel=True
    )
    assert text and elapsed == 30.0
    assert all(call.get("query_bestvel") is True for call in calls)
    assert calls[-1]["query_ephem"] is True


def test_sat_states_file_feeds_residual_path(tmp_path: Path):
    week = 2447
    tow = 800.0
    log_path = tmp_path / "replay.nmea"
    log_path.write_text(
        _line(
            week,
            tow,
            [_record(0, 0, 3, 21_500_000.0 + 25.0, -113_000_000.0, 40.0, 42.0, 5.0)],
        )
        + "\n",
        encoding="utf-8",
    )
    states_path = tmp_path / "states.csv"
    states_path.write_text(
        "gps_week,gps_tow,system,prn,range_m,range_rate_mps\n"
        f"{week},{tow},GPS,3,21500000.0,40.0\n",
        encoding="utf-8",
    )
    json_path = tmp_path / "report.json"
    code = oq.main(
        [
            "--replay",
            str(log_path),
            "--sat-states",
            str(states_path),
            "--json-out",
            str(json_path),
        ]
    )
    assert code == 0
    report = json.loads(json_path.read_text(encoding="utf-8"))
    assert report["residuals"]["geometry_source"] == "satellite-states"
    assert report["residuals"]["psr_samples"] == 1
    assert report["residuals"]["doppler_samples"] == 1


def test_receiver_probe_parser_accepts_bestvel_flag():
    args = receiver_probe.build_parser().parse_args(["ub482", "--serial", "COM5", "--bestvel"])
    assert args.bestvel is True
    default = receiver_probe.build_parser().parse_args(["ub482", "--serial", "COM5"])
    assert default.bestvel is False


# ---------------------------------------------------------------------------
# Channel-tracking status decoding and L1-derived L2P artefacts
# ---------------------------------------------------------------------------

# Verbatim secondary GPS record from out/omp/m16_3a_ub482.nmea (epoch 7).
REAL_DERIVED_L2P_RECORD = (
    "0,2,21380026.935,-87547636.000000,2044,1499,-48.874,2830,0,0.000,0130104b"
)


def test_ch_tr_status_decodes_signal_id_l2c_flag_and_channel():
    gal = oq._decode_observation(REAL_GAL_RECORD.split(","), "0")
    assert gal is not None
    assert (gal.system, gal.signal) == ("GAL", "E1C")
    assert gal.channel == 4

    # Table 7-56: signal type = bits 21-25, L2C flag = bit 26, channel = bits 4-9.
    status = 0x08000000 | (1 << 26) | (9 << 21) | (42 << 4) | 0x1000
    record = f"0,5,21000000.0,-100000.0,10,100,0.0,4000,0,1.0,{status:08x}"
    l2c = oq._decode_observation(record.split(","), "0")
    assert l2c is not None
    assert l2c.system == "GPS"
    assert l2c.signal == "L2C"
    assert l2c.channel == 42
    assert l2c.wavelength == pytest.approx(oq.C_MPS / 1227.60e6)


def test_derived_l2p_duplicate_is_dropped_by_default():
    derived = oq._decode_observation(REAL_DERIVED_L2P_RECORD.split(","), "0")
    assert derived is not None
    assert (derived.system, derived.signal) == ("GPS", "L2P")
    assert derived.psr_valid is True
    assert derived.phase_valid is False
    assert derived.channel == 4
    assert derived.wavelength == pytest.approx(oq.C_MPS / 1227.60e6)

    l1 = _record(0, 0, 2, 21_380_000.0, -112_000_000.0, -60.0, 42.0, 1.0)
    line = _line(2447, 120.0, [l1, REAL_DERIVED_L2P_RECORD])
    kept = oq.parse_obsvma(line)
    assert [o.signal for o in kept.epochs[0].observations] == ["L1 C/A"]

    raw = oq.parse_obsvma(line, drop_derived_l2p=False)
    assert {o.signal for o in raw.epochs[0].observations} == {"L1 C/A", "L2P"}

    # A solitary L2P record (no same-epoch L1 C/A duplicate) is not suppressed.
    only = oq.parse_obsvma(_line(2447, 121.0, [REAL_DERIVED_L2P_RECORD]))
    assert [o.signal for o in only.epochs[0].observations] == ["L2P"]


# ---------------------------------------------------------------------------
# Satellite clock + per-constellation ISB removal and RINEX 3 parsing
# ---------------------------------------------------------------------------


def test_satellite_clock_includes_relativistic_and_tgd():
    mu = oq.RINEX_MU["GPS"]
    radius = 26_560_000.0
    eph = oq.Ephemeris(
        system="GPS",
        prn=5,
        week=2447,
        toe_sow=100_000.0,
        af0=1.0e-4,
        af1=2.0e-11,
        af2=1.0e-19,
        crs=0.0,
        delta_n=4.0e-9,
        m0=0.7,
        cuc=0.0,
        eccentricity=0.01,
        cus=0.0,
        sqrt_a=math.sqrt(radius),
        cic=0.0,
        omega0=0.0,
        cis=0.0,
        i0=0.9,
        crc=0.0,
        omega=0.3,
        omega_dot=0.0,
        idot=0.0,
        tgd=3.0e-8,
    )
    tk = 3.0
    n = math.sqrt(mu / radius**3) + eph.delta_n
    mean = eph.m0 + n * tk
    eccentric = mean
    for _ in range(8):
        eccentric = mean + eph.eccentricity * math.sin(eccentric)
    relativistic = (
        -2.0 * math.sqrt(mu) / (oq.C_MPS**2)
        * eph.eccentricity * eph.sqrt_a * math.sin(eccentric)
    )
    expected = (
        eph.af0 + eph.af1 * tk + eph.af2 * tk * tk + relativistic - eph.tgd
    )
    actual = oq._satellite_clock(eph, 2447, 100_000.0 + tk)
    assert actual == pytest.approx(expected, abs=1e-14)


def test_satellite_clock_and_per_constellation_isb_removal(tmp_path: Path):
    week = 2447
    toe = 100_000.0
    radius = 26_560_000.0
    receiver = (6_378_137.0, 0.0, 0.0)
    isb_bds_m = 340_000.0
    rx_clock_s = 1.0e-3
    ephemerides: dict[tuple[str, int], list[oq.Ephemeris]] = {}
    for system, prn, af0 in (
        ("GPS", 1, 1.0e-4),
        ("GPS", 2, -2.0e-4),
        ("BDS", 7, 3.0e-4),
        ("BDS", 8, -1.0e-4),
    ):
        mu = oq.RINEX_MU[system]
        ephemerides[(system, prn)] = [
            oq.Ephemeris(
                system=system,
                prn=prn,
                week=week,
                toe_sow=toe,
                af0=af0,
                af1=2.0e-11,
                af2=0.0,
                crs=0.0,
                delta_n=0.0,
                m0=0.4 * prn,
                cuc=0.0,
                eccentricity=0.0,
                cus=0.0,
                sqrt_a=math.sqrt(radius + 10_000.0 * prn),
                cic=0.0,
                omega0=0.1 * prn,
                cis=0.0,
                i0=0.9,
                crc=0.0,
                omega=0.2,
                omega_dot=0.0,
                idot=0.0,
                tgd=1.0e-8,
            )
        ]
        assert math.sqrt(mu / radius**3) > 0.0

    rows = [
        _truth_row(week, toe + index, ecef=receiver) for index in range(3)
    ]
    truth = oq.load_truth(_write_truth(tmp_path / "truth.csv", rows))

    lines: list[str] = []
    for index in range(3):
        tow = toe + index
        records: list[str] = []
        for (system, prn), candidates in ephemerides.items():
            eph = candidates[0]
            rng, rate = oq._geometry_from_rinex(
                eph, receiver, (0.0, 0.0, 0.0), week, tow
            )
            tk = tow - toe - (14.0 if system == "BDS" else 0.0)
            clock = eph.af0 + eph.af1 * tk + eph.af2 * tk * tk - eph.tgd
            isb = isb_bds_m if system == "BDS" else 0.0
            psr = rng + oq.C_MPS * (rx_clock_s + 5.0e-7 * index - clock) + isb
            wavelength = LAMBDA_L1 if system == "GPS" else LAMBDA_B1I
            system_code, signal_id = (0, 0) if system == "GPS" else (4, 0)
            records.append(
                _record(
                    system_code,
                    signal_id,
                    prn,
                    psr,
                    -psr / wavelength,
                    -rate / wavelength,
                    42.0,
                    float(index + 1),
                )
            )
        lines.append(_line(week, tow, records))

    log = oq.parse_obsvma("\n".join(lines))
    residuals = oq.compute_residuals(
        log.epochs,
        truth=truth,
        ephemerides=ephemerides,
        sat_states={},
        geometry_source="rinex",
    )
    assert residuals["satellite_clock_removed"] is True
    assert residuals["psr_samples"] == 12
    assert residuals["doppler_samples"] == 12
    assert residuals["psr_rms_m"] == pytest.approx(0.0, abs=1e-4)
    assert residuals["doppler_rms_mps"] == pytest.approx(0.0, abs=1e-4)
    assert residuals["psr_pass"] is True
    assert residuals["doppler_pass"] is True
    gps_clock = residuals["systems"]["GPS"]["clock_bias_mean_m"]
    bds_clock = residuals["systems"]["BDS"]["clock_bias_mean_m"]
    assert bds_clock - gps_clock == pytest.approx(isb_bds_m, abs=1e-2)


def _rinex3_slot_line(values: list[float]) -> str:
    return "    " + "".join(f"{value:19.12E}" for value in values)


def test_rinex3_fixed_slot_parser_preserves_tgd_and_bds_week(tmp_path: Path):
    header = (
        "     3.05           N: GNSS NAV DATA    M: MIXED            RINEX VERSION / TYPE\n"
        "                                                            END OF HEADER\n"
    )

    def record(system_letter: str, prn: int, week_field: float, toe: float, tgd: float) -> str:
        orbit = [0.0] * 28
        orbit[0] = 1.0
        orbit[7] = 5153.8
        orbit[8] = toe
        orbit[16] = 1.0e-10
        orbit[18] = week_field
        orbit[22] = tgd
        epoch = (
            f"{system_letter}{prn:02d} 2026 11 24 08 00 00"
            f"{1.0e-4:15.12E}{2.0e-12:15.12E}{0.0:15.12E}\n"
        )
        body = "".join(_rinex3_slot_line(orbit[index : index + 4]) + "\n" for index in range(0, 28, 4))
        return epoch + body

    nav = header + record("G", 1, 2446.0, 201_600.0, 1.25e-9) + record("C", 7, 1090.0, 172_800.0, -4.3e-9)
    nav_path = tmp_path / "mix.rnx"
    nav_path.write_text(nav, encoding="utf-8")
    ephemerides, stats = oq.load_rinex_nav(nav_path)
    assert stats["supported"] == 2
    assert stats["malformed"] == 0
    gps = ephemerides[("GPS", 1)][0]
    assert gps.week == 2446 and gps.toe_sow == pytest.approx(201_600.0)
    assert gps.tgd == pytest.approx(1.25e-9)
    assert gps.idot == pytest.approx(1.0e-10)
    bds = ephemerides[("BDS", 7)][0]
    assert bds.week == 2446  # BDT week 1090 + 1356 = GPS week
    assert bds.toe_sow == pytest.approx(172_800.0)
    assert bds.tgd == pytest.approx(-4.3e-9)
