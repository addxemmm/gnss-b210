import csv
import json
from datetime import UTC, datetime, timedelta
from pathlib import Path

import pytest
import ttff_bench

BASE = datetime(2026, 11, 28, 9, 0, 0, tzinfo=UTC)


def _utc(offset_s: float) -> str:
    return (BASE + timedelta(seconds=offset_s)).strftime("%Y-%m-%d %H:%M:%S UTC")


def _state(offset_s: float, fix: int, hacc: float | None = None, **extra: object) -> dict:
    record: dict = {
        "type": "state",
        "utc": _utc(offset_s),
        "fix": fix,
        "used": 7 if fix >= 3 else 0,
        "visible": 12,
        "cn0_max": 45.5,
    }
    if hacc is not None:
        record["location"] = {
            "lat": -1.2864,
            "lon": 36.8172,
            "alt_m": 1795.0,
            "time_utc": _utc(offset_s),
            "hacc_m": hacc,
        }
    record.update(extra)
    return record


def _write_session(
    path: Path,
    states: list[dict],
    tag: str | None = "unit_test",
    header: bool = True,
) -> Path:
    lines: list[dict] = []
    if header:
        lines.append(
            {
                "type": "session_start",
                "utc": _utc(0),
                "device": "synthetic",
                "android": "13",
                "tag": tag or "",
            }
        )
    lines.extend(states)
    lines.append({"type": "session_end", "utc": _utc(600)})
    path.write_text(
        "\n".join(json.dumps(line) for line in lines) + "\n", encoding="utf-8"
    )
    return path


# --------------------------------------------------------------------------
# UTC parsing and percentile maths
# --------------------------------------------------------------------------


@pytest.mark.parametrize(
    ("text", "expected"),
    [
        ("2026-11-28 09:00:00 UTC", datetime(2026, 11, 28, 9, 0, tzinfo=UTC)),
        ("2026-11-28T09:00:00Z", datetime(2026, 11, 28, 9, 0, tzinfo=UTC)),
        ("2026-11-28T09:00:00+00:00", datetime(2026, 11, 28, 9, 0, tzinfo=UTC)),
        (
            "2026-11-28 17:00:00+08:00",
            datetime(2026, 11, 28, 9, 0, tzinfo=UTC),
        ),
        (
            "2026-11-28 09:00:00.250 UTC",
            datetime(2026, 11, 28, 9, 0, 0, 250000, tzinfo=UTC),
        ),
        ("2026-11-28 09:00:00", datetime(2026, 11, 28, 9, 0, tzinfo=UTC)),
        ("  2026-11-28T09:00:00Z  ", datetime(2026, 11, 28, 9, 0, tzinfo=UTC)),
    ],
)
def test_parse_utc_table(text: str, expected: datetime) -> None:
    parsed = ttff_bench.parse_utc(text)
    assert parsed == expected
    assert parsed is not None and parsed.tzinfo is not None
    assert parsed.utcoffset() == timedelta(0)


@pytest.mark.parametrize("text", ["", "   ", "yesterday", "2026-13-01 00:00:00 UTC"])
def test_parse_utc_rejects_garbage(text: str) -> None:
    assert ttff_bench.parse_utc(text) is None


def test_parse_utc_accepts_datetime_and_none() -> None:
    assert ttff_bench.parse_utc(None) is None
    aware = datetime(2026, 11, 28, 17, 0, tzinfo=datetime.now().astimezone().tzinfo)
    assert ttff_bench.parse_utc(aware) == aware.astimezone(UTC)


def test_percentile_linear_interpolation() -> None:
    assert ttff_bench.percentile([], 0.5) is None
    assert ttff_bench.percentile([5.0], 0.9) == 5.0
    values = [4.0, 1.0, 3.0, 2.0]
    assert ttff_bench.percentile(values, 0.0) == 1.0
    assert ttff_bench.percentile(values, 0.5) == 2.5
    assert ttff_bench.percentile(values, 0.9) == pytest.approx(3.7)
    assert ttff_bench.percentile(values, 1.0) == 4.0
    with pytest.raises(ValueError):
        ttff_bench.percentile(values, 1.5)


# --------------------------------------------------------------------------
# TTFF and hAcc summaries
# --------------------------------------------------------------------------


def test_normal_ttff_and_hacc_window(tmp_path: Path) -> None:
    states = [_state(second, 0) for second in range(42)]
    hacc = {42: 2.0, 43: 3.0, 44: 4.0, 45: 6.0, 46: 8.0}
    states += [_state(second, 3, value) for second, value in hacc.items()]
    states.append(_state(100, 3, 99.0))  # beyond the 30 s window
    session = ttff_bench.load_session(_write_session(tmp_path / "a.ndjson", states))

    result = ttff_bench.summarize_session(session, start=None, stable_s=30.0)

    assert result.status == ttff_bench.STATUS_FIXED
    assert result.anchor_source == "session_start"
    assert result.ttff_s == pytest.approx(42.0)
    assert result.first_fix is not None and result.first_fix.used == 7
    assert result.hacc.source == "location.hacc_m"
    assert result.hacc.samples == 5
    assert result.hacc.p50_m == pytest.approx(4.0)
    assert result.hacc.p90_m == pytest.approx(7.2)
    assert result.hacc.max_m == pytest.approx(8.0)
    assert result.hacc.reason is None


def test_stable_window_includes_exact_boundary_only(tmp_path: Path) -> None:
    states = [
        _state(10, 3, 1.0),
        _state(20, 3, 2.0),
        _state(40, 3, 500.0),
        _state(41, 3, 999.0),
    ]
    session = ttff_bench.load_session(_write_session(tmp_path / "b.ndjson", states))

    windowed = ttff_bench.summarize_session(session, start=None, stable_s=30.0)
    assert windowed.hacc.samples == 3
    assert windowed.hacc.values_m == [1.0, 2.0, 500.0]

    tight = ttff_bench.summarize_session(session, start=None, stable_s=5.0)
    assert tight.hacc.samples == 1
    assert tight.hacc.p90_m == pytest.approx(1.0)


def test_missing_fix_reports_null_cleanly(tmp_path: Path) -> None:
    states = [_state(second, 0, 12.0) for second in range(10)]
    session = ttff_bench.load_session(_write_session(tmp_path / "c.ndjson", states))

    result = ttff_bench.summarize_session(session, start=None, stable_s=30.0)
    summary = ttff_bench.build_summary([result], None, None, 30.0)

    assert result.status == ttff_bench.STATUS_NO_FIX
    assert result.ttff_s is None
    assert result.hacc.p50_m is None
    assert result.hacc.samples == 0
    assert result.reason and "no state satisfying the fix rule" in result.reason
    assert summary["aggregate"]["fixed"] == 0
    assert summary["aggregate"]["success_rate"] == 0.0
    assert summary["aggregate"]["ttff_s"] is None


def test_missing_accuracy_reports_reason(tmp_path: Path) -> None:
    states = [_state(5, 3), _state(6, 3)]
    session = ttff_bench.load_session(_write_session(tmp_path / "d.ndjson", states))

    result = ttff_bench.summarize_session(session, start=None, stable_s=30.0)
    assert result.status == ttff_bench.STATUS_FIXED
    assert result.hacc.source is None
    assert result.hacc.samples == 0
    assert result.hacc.reason is not None
    assert "no hAcc field" in result.hacc.reason


def test_hacc_prefers_location_field_over_top_level_accuracy(tmp_path: Path) -> None:
    state = _state(5, 3, 3.0)
    state["accuracy"] = 9.0
    session = ttff_bench.load_session(
        _write_session(tmp_path / "e.ndjson", [state])
    )

    result = ttff_bench.summarize_session(session, start=None, stable_s=30.0)
    assert result.hacc.source == "location.hacc_m"
    assert result.hacc.values_m == [3.0]


def test_fix_fallback_requires_absent_fix_field(tmp_path: Path) -> None:
    fallback = ttff_bench.parse_state(
        {"utc": _utc(5), "gga_fix": True, "solution": "3d"}
    )
    assert ttff_bench.is_3d_fix(fallback)

    strict = ttff_bench.parse_state(
        {"utc": _utc(5), "fix": 2, "gga_fix": True, "location_fix": True}
    )
    assert not ttff_bench.is_3d_fix(strict)


def test_anchor_falls_back_to_first_state_without_header(tmp_path: Path) -> None:
    states = [_state(second, 0) for second in range(4)]
    states.append(_state(4, 3, 5.0))
    session = ttff_bench.load_session(
        _write_session(tmp_path / "f.ndjson", states, header=False)
    )

    result = ttff_bench.summarize_session(session, start=None, stable_s=30.0)
    assert result.anchor_source == "first_state"
    assert result.ttff_s == pytest.approx(4.0)


def test_no_anchor_reports_status(tmp_path: Path) -> None:
    states = [{"type": "state", "fix": 3, "used": 6}]
    session = ttff_bench.load_session(
        _write_session(tmp_path / "g.ndjson", states, header=False)
    )

    result = ttff_bench.summarize_session(session, start=None, stable_s=30.0)
    assert result.status == ttff_bench.STATUS_NO_ANCHOR
    assert result.ttff_s is None
    assert result.reason and "anchor TTFF" in result.reason


# --------------------------------------------------------------------------
# CLI: anchors, filters, outputs
# --------------------------------------------------------------------------


def test_cli_start_anchor_and_outputs(tmp_path: Path) -> None:
    states = [_state(second, 0) for second in range(10)]
    states.append(_state(10, 3, 2.0))
    log = _write_session(tmp_path / "h.ndjson", states, tag="gps_l1")
    json_out = tmp_path / "out" / "summary.json"
    csv_out = tmp_path / "out" / "summary.csv"

    code = ttff_bench.main(
        [
            "--log",
            str(log),
            "--start",
            _utc(0),
            "--json-out",
            str(json_out),
            "--csv-out",
            str(csv_out),
        ]
    )

    assert code == 0
    summary = json.loads(json_out.read_text(encoding="utf-8"))
    assert summary["tag"] is None
    assert summary["sessions"][0]["anchor_source"] == "cli"
    assert summary["sessions"][0]["ttff_s"] == pytest.approx(10.0)

    with csv_out.open(encoding="utf-8", newline="") as handle:
        rows = list(csv.DictReader(handle))
    assert list(rows[0]) == list(ttff_bench.CSV_COLUMNS)
    assert len(rows) == 1
    assert rows[0]["log"] == "h.ndjson"
    assert float(rows[0]["ttff_s"]) == pytest.approx(10.0)
    assert b"\r" not in csv_out.read_bytes()
    assert b"\r" not in json_out.read_bytes()
    assert b"\r" not in Path(ttff_bench.__file__).read_bytes()


def test_cli_tag_filter_and_aggregate(tmp_path: Path) -> None:
    early = [_state(second, 0) for second in range(10)]
    early.append(_state(10, 3, 2.0))
    late = [_state(second, 0) for second in range(20)]
    late.append(_state(20, 3, 3.0))
    _write_session(tmp_path / "gps.ndjson", early, tag="gps_l1")
    _write_session(tmp_path / "bds.ndjson", late, tag="bds_b1i")

    filtered = tmp_path / "filtered.json"
    assert (
        ttff_bench.main(
            ["--log", str(tmp_path), "--tag", "bds_b1i", "--json-out", str(filtered)]
        )
        == 0
    )
    summary = json.loads(filtered.read_text(encoding="utf-8"))
    assert len(summary["sessions"]) == 1
    assert summary["sessions"][0]["ttff_s"] == pytest.approx(20.0)
    assert summary["aggregate"]["sessions"] == 1

    combined = tmp_path / "combined.json"
    assert (
        ttff_bench.main(["--log", str(tmp_path), "--json-out", str(combined)]) == 0
    )
    aggregate = json.loads(combined.read_text(encoding="utf-8"))["aggregate"]
    assert aggregate["sessions"] == 2
    assert aggregate["fixed"] == 2
    assert aggregate["ttff_s"]["p50"] == pytest.approx(15.0)
    assert aggregate["ttff_s"]["max"] == pytest.approx(20.0)
    assert aggregate["hacc_m"]["samples"] == 2

    with pytest.raises(SystemExit):
        ttff_bench.main(["--log", str(tmp_path), "--tag", "gal_e1"])


def test_cli_fails_without_fix_and_honours_max_ttff(tmp_path: Path) -> None:
    states = [_state(second, 0) for second in range(5)]
    no_fix = _write_session(tmp_path / "nofix.ndjson", states)
    assert ttff_bench.main(["--log", str(no_fix)]) == 1

    slow = [_state(second, 0) for second in range(10)]
    slow.append(_state(10, 3, 2.0))
    log = _write_session(tmp_path / "slow.ndjson", slow)
    assert ttff_bench.main(["--log", str(log), "--max-ttff-s", "30"]) == 0
    assert ttff_bench.main(["--log", str(log), "--max-ttff-s", "5"]) == 1


def test_cli_rejects_bad_start(tmp_path: Path) -> None:
    log = _write_session(tmp_path / "x.ndjson", [_state(1, 3)])
    with pytest.raises(SystemExit):
        ttff_bench.main(["--log", str(log), "--start", "not-a-time"])
