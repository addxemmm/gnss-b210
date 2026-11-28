"""Live streaming truth.csv continuity, route duration alignment and storage.

The live path generates one chunk at a time and each chunk carries its own
``truth.csv``.  These tests pin the three P0-0 fixes:

* older truth epochs are preserved when a chunk is published;
* non-streaming routes are rounded up to the 0.1 s duration grid;
* the tmpfs/disk decision is visible through ``stream_storage`` and
  ``generate.log``.
"""

from __future__ import annotations

from pathlib import Path

import pytest

from app.services import quick

HEADER = (
    "utc,gps_week,gps_tow,elapsed_s,lat_deg,lon_deg,alt_m,ecef_x_m,"
    "ecef_y_m,ecef_z_m,ve_mps,vn_mps,vu_mps,system,signal,prn,az_deg,"
    "el_deg,range_m,range_rate_mps,doppler_hz,cn0_dbhz,iono_m,tropo_m"
)


def _write_truth(path: Path, epochs: list[str]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    rows = "".join(f"{epoch},2446,100000.000,0.0,1.0,2.0,3.0\n" for epoch in epochs)
    path.write_text(HEADER + "\n" + rows, encoding="utf-8")


def _read_truth(path: Path) -> list[str]:
    return path.read_text(encoding="utf-8").splitlines()


def test_live_tx_cap_is_a_short_safety_limit() -> None:
    # Long unattended deception is out of scope; the cap only bounds leaks.
    assert quick.LIVE_TX_CAP_S <= 1800.0


def test_first_chunk_installs_truth(tmp_path: Path) -> None:
    build = tmp_path / "build"
    stream = tmp_path / "stream"
    stream.mkdir()
    _write_truth(build / "truth.csv", ["2026-11-28T00:00:00.000Z"])

    quick._publish_live_truth(build, stream, 0)

    assert not (build / "truth.csv").exists()
    lines = _read_truth(stream / "truth.csv")
    assert lines[0] == HEADER
    assert lines[1].startswith("2026-11-28T00:00:00.000Z,")
    assert len(lines) == 2


def test_later_chunks_append_without_repeating_the_header(tmp_path: Path) -> None:
    build = tmp_path / "build"
    stream = tmp_path / "stream"
    stream.mkdir()
    _write_truth(stream / "truth.csv", ["2026-11-28T00:00:00.000Z"])
    _write_truth(
        build / "truth.csv",
        ["2026-11-28T00:05:00.000Z", "2026-11-28T00:05:00.100Z"],
    )

    quick._publish_live_truth(build, stream, 1)

    assert not (build / "truth.csv").exists()
    lines = _read_truth(stream / "truth.csv")
    assert lines[0] == HEADER
    assert [line.split(",")[0] for line in lines[1:]] == [
        "2026-11-28T00:00:00.000Z",
        "2026-11-28T00:05:00.000Z",
        "2026-11-28T00:05:00.100Z",
    ]
    assert sum(1 for line in lines if line == HEADER) == 1


def test_boundary_epoch_is_not_duplicated(tmp_path: Path) -> None:
    build = tmp_path / "build"
    stream = tmp_path / "stream"
    stream.mkdir()
    _write_truth(
        stream / "truth.csv",
        ["2026-11-28T00:04:59.900Z", "2026-11-28T00:05:00.000Z"],
    )
    _write_truth(
        build / "truth.csv",
        ["2026-11-28T00:05:00.000Z", "2026-11-28T00:05:00.100Z"],
    )

    quick._publish_live_truth(build, stream, 1)

    epochs = [line.split(",")[0] for line in _read_truth(stream / "truth.csv")[1:]]
    assert epochs == [
        "2026-11-28T00:04:59.900Z",
        "2026-11-28T00:05:00.000Z",
        "2026-11-28T00:05:00.100Z",
    ]


def test_append_repairs_a_missing_trailing_newline(tmp_path: Path) -> None:
    build = tmp_path / "build"
    stream = tmp_path / "stream"
    stream.mkdir()
    dst = stream / "truth.csv"
    dst.write_text(
        HEADER + "\n2026-11-28T00:05:00.000Z,2446,100000.000,0.0,1.0,2.0,3.0",
        encoding="utf-8",
    )
    _write_truth(build / "truth.csv", ["2026-11-28T00:05:00.100Z"])

    quick._publish_live_truth(build, stream, 1)

    rows = _read_truth(dst)
    assert len(rows) == 3
    assert rows[1].endswith("3.0")
    assert rows[2].startswith("2026-11-28T00:05:00.100Z,")


def test_later_chunk_replaces_when_stream_truth_is_missing(tmp_path: Path) -> None:
    build = tmp_path / "build"
    stream = tmp_path / "stream"
    stream.mkdir()
    _write_truth(build / "truth.csv", ["2026-11-28T00:05:00.000Z"])

    quick._publish_live_truth(build, stream, 2)

    lines = _read_truth(stream / "truth.csv")
    assert lines[0] == HEADER
    assert lines[1].startswith("2026-11-28T00:05:00.000Z,")


def test_publish_is_a_noop_without_a_chunk_truth(tmp_path: Path) -> None:
    build = tmp_path / "build"
    stream = tmp_path / "stream"
    stream.mkdir()

    quick._publish_live_truth(build, stream, 0)

    assert not (stream / "truth.csv").exists()


def _write_trajectory(path: Path, last_t: float) -> None:
    path.write_text(
        "t,lat,lon,alt\n"
        f"0.000000,31.230400000,121.473700000,10.000\n"
        f"{last_t:.6f},31.240400000,121.473700000,10.000\n",
        encoding="utf-8",
    )


def test_route_duration_rounds_up_to_the_0_1s_grid(tmp_path: Path) -> None:
    path = tmp_path / "traj.csv"
    _write_trajectory(path, 365.096)
    meta = {"path": str(path), "duration_s": 365.096}

    duration = quick._align_route_duration(meta, 365.096)

    assert duration == pytest.approx(365.1)
    assert meta["duration_s"] == pytest.approx(365.3)
    rows = path.read_text(encoding="utf-8").splitlines()
    assert float(rows[-1].split(",")[0]) == pytest.approx(365.3)


def test_route_duration_keeps_a_longer_requested_duration(tmp_path: Path) -> None:
    path = tmp_path / "traj.csv"
    _write_trajectory(path, 365.096)
    meta = {"path": str(path), "duration_s": 365.096}

    duration = quick._align_route_duration(meta, 400.0)

    assert duration == pytest.approx(400.0)
    assert meta["duration_s"] == pytest.approx(400.2)
    rows = path.read_text(encoding="utf-8").splitlines()
    assert float(rows[-1].split(",")[0]) == pytest.approx(400.2)


def test_route_duration_keeps_grid_values_stable(tmp_path: Path) -> None:
    path = tmp_path / "traj.csv"
    _write_trajectory(path, 365.0)
    meta = {"path": str(path), "duration_s": 365.00000000000006}

    duration = quick._align_route_duration(meta, 365.00000000000006)

    assert duration == pytest.approx(365.0)


def test_route_duration_does_not_truncate_existing_tail(tmp_path: Path) -> None:
    path = tmp_path / "traj.csv"
    _write_trajectory(path, 400.2)
    meta = {"path": str(path), "duration_s": 400.0}

    duration = quick._align_route_duration(meta, 400.0)

    assert duration == pytest.approx(400.0)
    assert meta["duration_s"] == pytest.approx(400.2)
    rows = path.read_text(encoding="utf-8").splitlines()
    assert len(rows) == 3
    assert float(rows[-1].split(",")[0]) == pytest.approx(400.2)


def test_stream_storage_prefers_shm_when_it_fits(tmp_path: Path) -> None:
    shm = tmp_path / "shm"
    tmp_dir = tmp_path / "tmp"
    shm.mkdir()
    tmp_dir.mkdir()

    path, storage = quick._choose_stream_dir(shm, tmp_dir, need_bytes=1, stamp="20261128")

    assert storage == "shm"
    assert path == shm / "gnss_live_20261128"


def test_stream_storage_falls_back_to_disk(tmp_path: Path) -> None:
    shm = tmp_path / "shm"
    tmp_dir = tmp_path / "tmp"
    shm.mkdir()
    tmp_dir.mkdir()

    path, storage = quick._choose_stream_dir(shm, tmp_dir, need_bytes=1 << 62, stamp="20261128")

    assert storage == "disk"
    assert path == tmp_dir / "gnss_live_20261128"


def test_stream_storage_falls_back_when_shm_is_absent(tmp_path: Path) -> None:
    tmp_dir = tmp_path / "tmp"
    tmp_dir.mkdir()

    path, storage = quick._choose_stream_dir(
        tmp_path / "missing", tmp_dir, need_bytes=1, stamp="20261128"
    )

    assert storage == "disk"
    assert path.parent == tmp_dir


def test_disk_fallback_is_written_to_generate_log(tmp_path: Path) -> None:
    stream = tmp_path / "stream"
    stream.mkdir()

    quick._note_stream_storage(stream, "disk", 12_000_000_000)

    log = (stream / "generate.log").read_text(encoding="utf-8")
    assert quick.STREAM_STORAGE_WARN in log
    assert "12000000000" in log


def test_shm_stream_does_not_warn(tmp_path: Path) -> None:
    stream = tmp_path / "stream"
    stream.mkdir()

    quick._note_stream_storage(stream, "shm", 1)

    assert not (stream / "generate.log").exists()


def test_public_status_exposes_stream_storage_not_the_raw_dir() -> None:
    session = {
        "job_id": None,
        "state": "transmitting",
        "stream_storage": "shm",
        "stream_dir": "/dev/shm/gnss_live_20261128",
    }

    out = quick._public(session)

    assert out["stream_storage"] == "shm"
    assert "stream_dir" not in out
