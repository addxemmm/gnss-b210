import json
from datetime import UTC, datetime
from pathlib import Path

import pytest
import receiver_probe


def test_checksum_and_lat_parsing():
    assert receiver_probe._checksum("GPGGA,1") == (
        ord("G") ^ ord("P") ^ ord("G") ^ ord("G") ^ ord("A") ^ ord(",") ^ ord("1")
    )
    assert receiver_probe._lat("4807.038", "N") == pytest.approx(48.1173)
    assert receiver_probe._lat("01131.000", "W") == pytest.approx(-11.5166667)


def test_summarize_nmea_fix_and_signal_quality():
    text = (
        "$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,\n"
        "$GPGSA,A,3,04,05,09,12,24,,,,,,,,2.5,1.3,2.1\n"
        "$GPGSV,2,1,08,01,40,083,46,02,17,308,41,12,07,344,39,14,22,228,45\n"
        "$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W\n"
        "$GPGST,024603.00,3.2,6.6,4.7,47.3,5.8,5.6,22.0"
    )
    summary = receiver_probe.summarize_nmea(text, 2.0)
    assert summary.lines == 5
    assert summary.bad_checksum == 0
    assert summary.fix_quality == 1
    assert summary.fix_type == 3
    assert summary.used == 8
    assert summary.lat == pytest.approx(48.1173)
    assert summary.lon == pytest.approx(11.5166667)
    assert summary.alt == pytest.approx(545.4)
    assert summary.hdop == pytest.approx(1.3)
    assert summary.gst_rms == pytest.approx(3.2)
    assert summary.rmc_status == "A"
    assert summary.gsv["GPS"] == {1, 2, 12, 14}
    assert summary.cn0_max == pytest.approx(46.0)


def test_enu_error_matches_known_north_offset():
    east, north, up, dist = receiver_probe.enu_error(10.001, 20.0, 0.0, 10.0, 20.0, 0.0)
    assert east == pytest.approx(0.0, abs=0.05)
    assert north == pytest.approx(110.6, abs=0.5)
    assert up == pytest.approx(0.0, abs=0.05)
    assert dist == pytest.approx(110.6, abs=0.5)


def test_phone_stats_merges_multi_band_signals():
    stats = receiver_probe.PhoneStats()
    stats.add_state(
        {
            "utc": "2026-11-27 03:00:00 UTC",
            "fix": 3,
            "used": 5,
            "visible": 7,
            "location_fix": True,
            "gga_fix": True,
            "cn0_max": 47.0,
            "systems": {"GPS": {"visible": 7, "used": 5}},
            "satellites": [
                {
                    "sys": "GPS",
                    "prn": 5,
                    "band": "L1",
                    "freq_mhz": 1575.42,
                    "cn0": 44.0,
                    "used": True,
                    "eph": True,
                    "signals": [
                        {"band": "L1", "freq_mhz": 1575.42, "cn0": 44.0},
                        {"band": "L5", "freq_mhz": 1176.45, "cn0": 40.0},
                    ],
                }
            ],
            "location": {
                "lat": 10.0,
                "lon": 20.0,
                "alt_m": 30.0,
                "time_utc": "2026-11-27 03:00:00 UTC",
            },
            "speed_mps": 0.0,
        }
    )
    assert stats.max_fix == 3
    assert stats.max_used == 5
    assert stats.max_location_fix is True
    assert stats.max_gga_fix is True
    assert stats.last_fix == (10.0, 20.0, 30.0, "2026-11-27 03:00:00 UTC")
    assert stats.bands[("GPS", 1575.42)]["seen"] == 1
    assert stats.bands[("GPS", 1176.45)]["seen"] == 1
    assert stats.bands[("GPS", 1176.45)]["used"] == 1
    assert stats.bands[("GPS", 1176.45)]["max_cn0"] == pytest.approx(40.0)


def _write_session(
    path: Path, tag: str, utc: str, lat: float, lon: float, speed: float
):
    records = [
        {
            "type": "session_start",
            "utc": utc,
            "device": "Xiaomi Mi 10",
            "android": "13",
            "tag": tag,
            "timezone_offset_min": 480,
        },
        {
            "type": "state",
            "utc": utc,
            "tag": tag,
            "fix": 3,
            "used": 5,
            "visible": 6,
            "location_fix": True,
            "gga_fix": True,
            "cn0_max": 45.0,
            "systems": {"GPS": {"visible": 6, "used": 5}},
            "satellites": [
                {
                    "sys": "GPS",
                    "prn": 12,
                    "band": "L1",
                    "freq_mhz": 1575.42,
                    "cn0": 45.0,
                    "used": True,
                    "eph": True,
                    "signals": [{"band": "L1", "freq_mhz": 1575.42, "cn0": 45.0}],
                }
            ],
            "location": {
                "lat": lat,
                "lon": lon,
                "alt_m": 40.0,
                "time_utc": utc,
            },
            "speed_mps": speed,
            "speed_kmh": speed * 3.6,
        },
        {"type": "session_end", "utc": utc},
    ]
    path.write_text(
        "\n".join(json.dumps(item) for item in records) + "\n", encoding="utf-8"
    )


def _write_truth(path: Path, utc: str, lat: float, lon: float):
    lines = [
        (
            "utc,gps_week,gps_tow,elapsed_s,lat_deg,lon_deg,alt_m,ecef_x_m,ecef_y_m,"
            "ecef_z_m,ve_mps,vn_mps,vu_mps,system,signal,prn,az_deg,el_deg,range_m,"
            "range_rate_mps,doppler_hz,cn0_dbhz,iono_m,tropo_m"
        ),
        (
            f"{utc},2446,441878.000000,0.000,{lat:.8f},{lon:.8f},40.000,0,0,0,"
            "0.0,0.0,0.0,GPS,L1 C/A,12,10,45,39000000,0,0,45,0,0"
        ),
    ]
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def test_phone_probe_truth_comparison_passes(tmp_path, capsys):
    log = tmp_path / "session.ndjson"
    truth = tmp_path / "truth.csv"
    report = tmp_path / "report.json"
    _write_session(log, "run-1", "2026-11-27 03:00:00 UTC", 10.0, 20.0, 0.1)
    _write_truth(truth, "2026-11-27T03:00:00.000Z", 10.00001, 20.0)

    rc = receiver_probe.main(
        [
            "phone",
            "--log",
            str(log),
            "--tag",
            "run-1",
            "--truth",
            str(truth),
            "--truth-tolerance-m",
            "5",
            "--json-out",
            str(report),
        ]
    )
    assert rc == 0
    data = json.loads(report.read_text(encoding="utf-8"))
    assert data["passed"] is True
    assert data["states"] == 1
    assert data["last_fix"]["lat"] == pytest.approx(10.0)
    assert data["truth"]["matched"] == 1
    assert data["truth"]["last_horizontal_m"] < 5.0
    assert "RESULT: PASS" in capsys.readouterr().out


def test_phone_probe_tag_filter_and_speed_failure(tmp_path):
    log = tmp_path / "session.ndjson"
    truth = tmp_path / "truth.csv"
    report = tmp_path / "report.json"
    _write_session(log, "run-1", "2026-11-27 03:00:00 UTC", 10.0, 20.0, 9.0)
    _write_truth(truth, "2026-11-27T03:00:00.000Z", 10.0, 20.0)

    rc = receiver_probe.main(
        [
            "phone",
            "--log",
            str(log),
            "--tag",
            "other-run",
            "--json-out",
            str(report),
        ]
    )
    assert rc == 1
    data = json.loads(report.read_text(encoding="utf-8"))
    assert data["states"] == 0
    assert data["passed"] is False

    rc = receiver_probe.main(
        [
            "phone",
            "--log",
            str(log),
            "--tag",
            "run-1",
            "--truth",
            str(truth),
            "--truth-speed-tolerance-mps",
            "1",
        ]
    )
    assert rc == 1


def test_band_only_accepts_visibility_without_fix(tmp_path):
    log = tmp_path / "session.ndjson"
    session = {
        "type": "session_start",
        "tag": "l5",
        "utc": "2026-11-27 03:00:00 UTC",
    }
    state = {
        "type": "state",
        "utc": "2026-11-27 03:00:01 UTC",
        "tag": "l5",
        "fix": 0,
        "used": 0,
        "visible": 2,
        "location_fix": False,
        "gga_fix": False,
        "satellites": [
            {
                "sys": "GPS",
                "prn": 5,
                "band": "L5",
                "freq_mhz": 1176.45,
                "cn0": 37.0,
                "used": False,
                "eph": True,
                "signals": [{"band": "L5", "freq_mhz": 1176.45, "cn0": 37.0}],
            }
        ],
    }
    log.write_text(
        json.dumps(session) + "\n" + json.dumps(state) + "\n", encoding="utf-8"
    )
    rc = receiver_probe.main(
        [
            "phone",
            "--log",
            str(log),
            "--band-only",
            "--require",
            "GPS:1176.45",
            "--require-eph",
            "GPS",
            "--min-cn0",
            "30",
        ]
    )
    assert rc == 0


def test_truth_series_nearest_epoch(tmp_path):
    truth = tmp_path / "truth.csv"
    _write_truth(truth, "2026-11-27T03:00:00.000Z", 10.0, 20.0)
    series = receiver_probe.TruthSeries.load(truth)
    assert series.at(datetime(2026, 11, 27, 3, 0, 1, tzinfo=UTC)) is not None
    assert series.at(datetime(2026, 11, 27, 3, 0, 10, tzinfo=UTC)) is None


def test_phone_files_latest_and_missing(tmp_path):
    first = tmp_path / "a.ndjson"
    second = tmp_path / "b.ndjson"
    first.write_text("", encoding="utf-8")
    second.write_text("", encoding="utf-8")
    files = receiver_probe.phone_files([str(tmp_path)], latest=1)
    assert [path.name for path in files] == ["b.ndjson"]
    with pytest.raises(SystemExit):
        receiver_probe.phone_files([str(tmp_path / "missing.ndjson")])


def test_summarize_nmea_preserves_peak_multi_constellation_fix():
    text = (
        "$GNGGA,123519,3954.252,N,11624.444,E,1,07,1.0,50.0,M,0.0,M,,\n"
        "$GPGGA,123519,,,,0,00,,,M,,M,,\n"
        "$BDGSA,A,3,06,07,08,09,10,11,12,,,,,,2.0,1.0,1.7\n"
        "$GPGSA,,1,,,,,,,,,,,,,,,\n"
        "$BDGSV,2,1,08,06,45,120,46,07,50,210,47\n"
    )
    summary = receiver_probe.summarize_nmea(text, 5.0)
    assert summary.fix_quality == 1
    assert summary.fix_type == 3
    assert summary.used == 7
    assert summary.lat == pytest.approx(39.9042)
    assert summary.lon == pytest.approx(116.4074)
    assert summary.gsv["BDS"] == {6, 7}
    assert summary.cn0_max == pytest.approx(47.0)


def test_parse_unicore_diagnostics():
    text = (
        "#ANTENNAA,COM1,0,98.0,UNKNOWN,0,0.0,100,0,18;OFF,OFF,OFF,0*a608bc33\n"
        "#OBSVMA,98,GPS,UNKNOWN,0,0,0,0,18,2;0*981998e3\n"
        "#OBSVMA,98,GPS,FINE,2446,1000.0,0,0,18,2;8,12,0,0*1234\n"
        "#BESTPOSA,COM1,0,98.0,FINE,2446,1000.0,0,0,18,2;SOL_COMPUTED,SINGLE,39.90420000,116.40740000,50.0,0.0,WGS84,1.0,1.0,1.0,\"\",0.0,0.0,8,7,7,0,0,0,0,0*00\n"
        "#GPSEPHEMA,COM1,0,98.0,FINE,2446,1000.0,0,0,18,2;1,100.0*00\n"
        "#GPSEPHEMA,COM1,0,98.0,FINE,2446,1000.0,0,0,18,2;2,100.0*00\n"
        "#BDSEPHEMA,COM1,0,98.0,FINE,2446,1000.0,0,0,18,2;6,100.0*00\n"
    )
    diag = receiver_probe.parse_unicore_diagnostics(text)
    assert diag["antenna"] == ["OFF", "OFF", "OFF"]
    assert diag["obsvma_max"] == 8
    assert diag["bestpos"]["sol_stat"] == "SOL_COMPUTED"
    assert diag["bestpos"]["svs"] == 8
    assert diag["bestpos"]["soln_svs"] == 7
    assert diag["ephem_counts"]["GPS"] == 2
    assert diag["ephem_counts"]["BDS"] == 1
    assert diag["ephem_counts"]["GAL"] == 0


def test_ub482_parser_accepts_serial_and_cold_reset():
    args = receiver_probe.build_parser().parse_args(
        [
            "ub482",
            "--serial",
            "COM5",
            "--baud",
            "115200",
            "--cold-reset",
            "--seconds",
            "30",
            "--json-out",
            "out.json",
        ]
    )
    assert args.serial == "COM5"
    assert args.baud == 115200
    assert args.cold_reset is True
    assert args.json_out == "out.json"


def test_summarize_nmea_ignores_unicore_command_echo():
    text = (
        "$command,BESTPOSA,response: OK*1f\n"
        "$devicename,UB482*00\n"
        "$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,\n"
    )
    summary = receiver_probe.summarize_nmea(text, 2.0)
    assert summary.lines == 1
    assert summary.bad_checksum == 0
    assert summary.fix_quality == 1


def test_parse_unicore_diagnostics_maps_qzss_prn_in_gpsephema():
    text = (
        "#GPSEPHEMA,COM1,0,98.0,FINE,2446,1000.0,0,0,18,2;34,100.0*00\n"
        "#GPSEPHEMA,COM1,0,98.0,FINE,2446,1000.0,0,0,18,2;35,100.0*00\n"
    )
    diag = receiver_probe.parse_unicore_diagnostics(text)
    assert diag["ephem_counts"]["QZS"] == 2
    assert diag["ephem_counts"]["GPS"] == 0


def test_serial_chunked_reopens_and_queries_only_last(monkeypatch):
    calls: list[tuple[float, bool, bool]] = []

    def fake(port, baud, seconds, cold_reset=False, query_ephem=True):
        calls.append((seconds, cold_reset, query_ephem))
        return f"block{seconds}", seconds

    monkeypatch.setattr(receiver_probe, "read_ub482_serial", fake)
    text, elapsed = receiver_probe.read_ub482_serial_chunked(
        "COM5", 115200, 500.0, chunk_s=240.0, cold_reset=True
    )
    assert [call[0] for call in calls] == [240.0, 240.0, 20.0]
    assert calls[0][1] is True
    assert all(call[1] is False for call in calls[1:])
    assert calls[-1][2] is True
    assert all(call[2] is False for call in calls[:-1])
    assert elapsed == 500.0
    assert text == "block240.0block240.0block20.0"


def test_serial_chunked_disabled_is_single_read(monkeypatch):
    calls = []
    monkeypatch.setattr(
        receiver_probe,
        "read_ub482_serial",
        lambda *a, **k: (calls.append(k) or ("x", 30.0)),
    )
    text, elapsed = receiver_probe.read_ub482_serial_chunked(
        "COM5", 115200, 30.0, chunk_s=0.0
    )
    assert text == "x"
    assert elapsed == 30.0
    assert len(calls) == 1


def test_ub482_parser_accepts_serial_chunk():
    args = receiver_probe.build_parser().parse_args(
        ["ub482", "--serial", "COM5", "--seconds", "900", "--serial-chunk-s", "240"]
    )
    assert args.serial_chunk_s == 240.0
