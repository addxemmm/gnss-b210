"""Offline tests for UB482 dynamic truth scoring, replay and outage recovery."""

from __future__ import annotations

import json
from datetime import UTC, datetime, timedelta
from pathlib import Path

import pytest
import receiver_probe

TRUTH_HEADER = (
    "utc,gps_week,gps_tow,elapsed_s,lat_deg,lon_deg,alt_m,ecef_x_m,ecef_y_m,"
    "ecef_z_m,ve_mps,vn_mps,vu_mps,system,signal,prn,az_deg,el_deg,range_m,"
    "range_rate_mps,doppler_hz,cn0_dbhz,iono_m,tropo_m"
)


def _nmea(body: str) -> str:
    return f"${body}*{receiver_probe._checksum(body):02X}"


def _dm(value: float) -> tuple[str, str]:
    hemi = "N" if value >= 0 else "S"
    value = abs(value)
    degrees = int(value)
    minutes = (value - degrees) * 60.0
    return f"{degrees:02d}{minutes:07.4f}", hemi


def _gga(when: datetime, lat: float, lon: float, quality: int = 1, used: int = 8) -> str:
    lat_dm, lat_hemi = _dm(lat)
    lon_dm, lon_hemi = _dm(lon)
    body = (
        f"GNGGA,{when:%H%M%S}.00,{lat_dm},{lat_hemi},{lon_dm},{lon_hemi},"
        f"{quality},{used:02d},0.9,50.0,M,0.0,M,,"
    )
    return _nmea(body)


def _rmc(
    when: datetime, lat: float, lon: float, speed_mps: float, with_date: bool = True
) -> str:
    lat_dm, lat_hemi = _dm(lat)
    lon_dm, lon_hemi = _dm(lon)
    date_field = f"{when:%d%m%y}" if with_date else ""
    body = (
        f"GNRMC,{when:%H%M%S}.00,A,{lat_dm},{lat_hemi},{lon_dm},{lon_hemi},"
        f"{speed_mps / 0.514444:.3f},45.0,{date_field},,,A"
    )
    return _nmea(body)


def _write_truth(
    path: Path,
    start: datetime,
    positions: list[tuple[float, float]],
    speed_mps: float,
    elapsed0: float = 0.0,
) -> None:
    lines = [TRUTH_HEADER]
    for index, (lat, lon) in enumerate(positions):
        when = start.timestamp() + index
        utc = datetime.fromtimestamp(when, tz=UTC).strftime("%Y-%m-%dT%H:%M:%S.000Z")
        lines.append(
            f"{utc},2446,441878.000000,{elapsed0 + index:.3f},{lat:.8f},{lon:.8f},50.000,"
            f"0,0,0,0.0,{speed_mps:.3f},0.0,GPS,L1 C/A,12,10,45,39000000,0,0,45,0,0"
        )
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def test_summarize_nmea_merges_gga_and_rmc_epoch():
    when = datetime(2026, 6, 1, 12, 0, 0, tzinfo=UTC)
    text = "\n".join(
        [
            _gga(when, 10.0001, 20.0001),
            _rmc(when, 10.0001, 20.0001, 22.0),
            _gga(datetime(2026, 6, 1, 12, 0, 1, tzinfo=UTC), 10.0002, 20.0002),
        ]
    )
    summary = receiver_probe.summarize_nmea(text, 2.0)
    assert len(summary.fix_samples) == 2
    first = summary.fix_samples[0]
    assert first.utc == when
    assert first.quality == 1
    assert first.used == 8
    assert first.speed_mps == pytest.approx(22.0, abs=0.01)
    assert first.course_deg == pytest.approx(45.0)
    assert first.alt == pytest.approx(50.0)


def test_gga_geoid_separation_converts_msl_to_ellipsoidal_altitude():
    when = datetime(2026, 12, 1, 4, 21, 0, tzinfo=UTC)
    body = (
        f"GNGGA,{when:%H%M%S}.00,3540.5724,N,13939.0195,E,1,10,1.2,"
        "-10.95,M,36.83,M,,"
    )
    summary = receiver_probe.summarize_nmea(_nmea(body), 1.0)
    assert summary.geoid_sep == pytest.approx(36.83)
    fix = summary.fix_samples[0]
    assert fix.alt == pytest.approx(-10.95)
    assert fix.alt_ell == pytest.approx(-10.95 + 36.83)


def test_truth_scoring_uses_ellipsoidal_altitude(tmp_path):
    """Tokyo geoid separation must not inflate the 3-D gate by ~37 m."""
    start = datetime(2026, 12, 1, 4, 21, 0, tzinfo=UTC)
    nmea = tmp_path / "tokyo.nmea"
    truth = tmp_path / "truth.csv"
    report = tmp_path / "tokyo.json"
    positions = [(35.6762, 139.6503) for _ in range(5)]
    lines = []
    for index in range(5):
        when = datetime.fromtimestamp(start.timestamp() + index, tz=UTC)
        lat_dm, lat_hemi = _dm(35.6762)
        lon_dm, _ = _dm(139.6503)
        lon_hemi = "E"
        body = (
            f"GNGGA,{when:%H%M%S}.00,{lat_dm},{lat_hemi},{lon_dm},{lon_hemi},"
            "1,10,1.2,13.17,M,36.83,M,,"
        )
        lines.append(_nmea(body))
        lines.append(_rmc(when, 35.6762, 139.6503, 0.0))
    nmea.write_text("\n".join(lines) + "\n", encoding="utf-8")
    _write_truth(truth, start, positions, 0.0)  # truth altitude is 50 m ellipsoidal

    rc = receiver_probe.main(
        [
            "ub482",
            "--replay",
            str(nmea),
            "--truth",
            str(truth),
            "--min-matched",
            "5",
            "--json-out",
            str(report),
        ]
    )
    assert rc == 0
    score = json.loads(report.read_text(encoding="utf-8"))["truth"]
    assert score["p95_3d_m"] <= 2.0


def test_summarize_nmea_anchors_missing_date_and_rolls_over_midnight():
    anchor = datetime(2026, 6, 1, 12, 0, 0, tzinfo=UTC)
    late = datetime(2026, 6, 1, 23, 59, 59, tzinfo=UTC)
    early = datetime(2026, 6, 2, 0, 0, 0, tzinfo=UTC)
    text = "\n".join(
        [
            _rmc(late, 10.0, 20.0, 0.0, with_date=False),
            _rmc(early, 10.0001, 20.0, 0.0, with_date=False),
        ]
    )
    summary = receiver_probe.summarize_nmea(text, 2.0, date_anchor=anchor)
    assert [fix.utc for fix in summary.fix_samples] == [late, early]


def test_replay_scores_percentiles_displacement_and_speed(tmp_path, capsys):
    start = datetime(2026, 6, 1, 3, 0, 0, tzinfo=UTC)
    nmea = tmp_path / "dyn.nmea"
    truth = tmp_path / "truth.csv"
    report = tmp_path / "dyn.json"
    positions = [(10.0 + 0.0002 * index, 20.0) for index in range(10)]
    lines = []
    for index, (lat, lon) in enumerate(positions):
        when = datetime.fromtimestamp(start.timestamp() + index, tz=UTC)
        lines.append(_gga(when, lat + 0.000045, lon))
        lines.append(_rmc(when, lat + 0.000045, lon, 22.2))
    nmea.write_text("\n".join(lines) + "\n", encoding="utf-8")
    _write_truth(truth, start, positions, 22.2)

    rc = receiver_probe.main(
        [
            "ub482",
            "--replay",
            str(nmea),
            "--truth",
            str(truth),
            "--min-displacement-m",
            "150",
            "--min-matched",
            "10",
            "--truth-tolerance-m",
            "30",
            "--truth-speed-tolerance-mps",
            "1.5",
            "--json-out",
            str(report),
        ]
    )
    assert rc == 0
    data = json.loads(report.read_text(encoding="utf-8"))
    assert data["passed"] is True
    assert data["replay"] == str(nmea)
    score = data["truth"]
    assert score["matched"] == 10
    assert score["displacement_m"] > 190.0
    assert score["p50_horizontal_m"] == pytest.approx(5.0, abs=0.6)
    assert score["p95_horizontal_m"] <= 15.0
    assert score["p95_3d_m"] <= 30.0
    assert score["speed_rmse_mps"] <= 0.05
    assert score["outage_gap_epochs"] == 0
    assert "truth: matched 10 epoch(s)" in capsys.readouterr().out


def test_replay_fails_speed_and_displacement_gates(tmp_path):
    start = datetime(2026, 6, 1, 3, 0, 0, tzinfo=UTC)
    nmea = tmp_path / "dyn.nmea"
    truth = tmp_path / "truth.csv"
    report = tmp_path / "dyn.json"
    positions = [(10.0, 20.0) for _ in range(5)]
    lines = []
    for index in range(5):
        when = datetime.fromtimestamp(start.timestamp() + index, tz=UTC)
        lines.append(_gga(when, 10.0, 20.0))
        lines.append(_rmc(when, 10.0, 20.0, 0.0))
    nmea.write_text("\n".join(lines) + "\n", encoding="utf-8")
    _write_truth(truth, start, positions, 22.0)

    rc = receiver_probe.main(
        [
            "ub482",
            "--replay",
            str(nmea),
            "--truth",
            str(truth),
            "--min-displacement-m",
            "100",
            "--json-out",
            str(report),
        ]
    )
    assert rc == 1
    score = json.loads(report.read_text(encoding="utf-8"))["truth"]
    assert score["gates"]["displacement"] is False
    assert score["gates"]["speed_rmse"] is False
    assert score["gates"]["p95_horizontal"] is True


def test_expect_outage_counts_lost_epochs_and_reacquisition(tmp_path):
    start = datetime(2026, 6, 1, 3, 0, 0, tzinfo=UTC)
    nmea = tmp_path / "tunnel.nmea"
    truth = tmp_path / "truth.csv"
    report = tmp_path / "tunnel.json"
    positions = [(10.0 + 0.0002 * index, 20.0) for index in range(30)]
    lines = []
    for index, (lat, lon) in enumerate(positions):
        if 10 <= index <= 14:
            continue  # tunnel outage: no fix epochs at all
        when = datetime.fromtimestamp(start.timestamp() + index, tz=UTC)
        lines.append(_gga(when, lat, lon))
        lines.append(_rmc(when, lat, lon, 22.2))
    nmea.write_text("\n".join(lines) + "\n", encoding="utf-8")
    _write_truth(truth, start, positions, 22.2)

    rc = receiver_probe.main(
        [
            "ub482",
            "--replay",
            str(nmea),
            "--truth",
            str(truth),
            "--min-displacement-m",
            "500",
            "--min-matched",
            "20",
            "--expect-outage",
            "10:15",
            "--json-out",
            str(report),
        ]
    )
    assert rc == 0
    score = json.loads(report.read_text(encoding="utf-8"))["truth"]
    assert score["outage_window_s"] == [10.0, 15.0]
    assert score["outage_fix_epochs"] == 0
    # Missing epochs 10..14, so the gap crosses five 1 Hz epochs.
    assert score["outage_gap_epochs"] == 5
    # First post-outage epoch is 15 s, exactly at the window end.
    assert score["reacq_s"] == pytest.approx(0.0)


def test_ub482_parser_accepts_dynamic_flags():
    args = receiver_probe.build_parser().parse_args(
        [
            "ub482",
            "--replay",
            "out/ub482_dyn/gps.nmea",
            "--truth",
            "truth.csv",
            "--truth-tolerance-m",
            "30",
            "--truth-speed-tolerance-mps",
            "1.5",
            "--min-displacement-m",
            "800",
            "--min-matched",
            "200",
            "--expect-outage",
            "210:230",
        ]
    )
    assert args.replay == "out/ub482_dyn/gps.nmea"
    assert args.min_displacement_m == 800
    assert args.min_matched == 200
    assert args.expect_outage == "210:230"


def test_speed_lag_diagnostic_explains_stop_transient():
    start = datetime(2026, 6, 1, 3, 0, 0, tzinfo=UTC)
    samples = [
        receiver_probe.TruthSample(
            utc=start + timedelta(seconds=index),
            lat=10.0,
            lon=20.0,
            alt=0.0,
            ve=0.0,
            vn=10.0 if index < 4 else 0.0,
            vu=0.0,
        )
        for index in range(5)
    ]
    truth = receiver_probe.TruthSeries(
        samples=samples, stamps=[sample.utc for sample in samples]
    )
    fixes = [
        receiver_probe.NmeaFix(
            utc=start + timedelta(seconds=index),
            lat=10.0,
            lon=20.0,
            alt=0.0,
            quality=1,
            used=8,
            hdop=1.0,
            speed_mps=10.0,
            course_deg=0.0,
        )
        for index in range(5)
    ]
    summary = receiver_probe.NmeaSummary(seconds=5.0, fix_samples=fixes)
    score = receiver_probe.compare_nmea_truth(summary, truth, min_matched=5)
    assert score["max_speed_error_mps"] == pytest.approx(5.0, abs=0.01)
    assert score["max_speed_error_utc"] == (start + timedelta(seconds=4)).isoformat()
    assert score["speed_transition_epochs"] == 1
    assert score["speed_lag_median_s"] == -1

