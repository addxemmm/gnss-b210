from __future__ import annotations

from pathlib import Path
from types import SimpleNamespace

from app.services import quick


def _session(tmp_path: Path, *lines: str) -> dict:
    log = tmp_path / "tx.log"
    log.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return {
        "state": "transmitting",
        "stream_dir": str(tmp_path),
        "job_id": None,
        "signal": "BeiDou B1I",
    }


def test_public_parses_live_underflows_and_rate(tmp_path: Path) -> None:
    session = _session(
        tmp_path,
        "$ gnss-tx --follow-dir /dev/shm/gnss_live",
        "tx0: rate=10.000 Msps freq=1602.000 MHz gain=45.00 dB",
        "progress: 120.5 s / 1800.0 s | 1 / 2 samples (50.0%) | 10.000 Msps | underflows=4",
    )
    out = quick._public(session)
    assert out["tx_sent_s"] == 120.5
    assert out["underflows"] == 4
    assert out["tx_rate_msps"] == 10.0


def test_public_parses_final_log_line(tmp_path: Path) -> None:
    session = _session(
        tmp_path,
        "progress: 1790.0 s / 1800.0 s | 1 / 2 samples (99.4%) | 20.460 Msps | underflows=0",
        "done | samples=1 (1800.0 s) | wall=1800.2 s | avg=20.460 Msps | "
        "underflows=0 | async_errors=0 | send_timeouts=0",
    )
    out = quick._public(session)
    # The newest line wins; the progress line still supplies tx_sent_s.
    assert out["underflows"] == 0
    assert out["tx_rate_msps"] == 20.46
    assert out["tx_sent_s"] == 1790.0


def test_public_without_tx_log_has_no_optional_keys(tmp_path: Path) -> None:
    out = quick._public({"state": "generating", "stream_dir": str(tmp_path), "job_id": None})
    assert "underflows" not in out
    assert "tx_rate_msps" not in out


def test_shm_free_gb_reads_tmpfs(monkeypatch) -> None:
    fake = SimpleNamespace(free=13 * 1024**3)
    monkeypatch.setattr(quick.shutil, "disk_usage", lambda path: fake)
    assert quick._shm_free_gb() == 13.0

    def boom(path: str) -> SimpleNamespace:
        raise OSError("no /dev/shm")

    monkeypatch.setattr(quick.shutil, "disk_usage", boom)
    assert quick._shm_free_gb() is None


def test_status_exposes_shm_free_gb(monkeypatch) -> None:
    monkeypatch.setattr(quick, "_session", None)
    monkeypatch.setattr(quick, "_cached_health", lambda: {
        "device": {},
        "fpga": {},
        "clock": {},
        "warnings": [],
    })
    monkeypatch.setattr(quick, "_shm_free_gb", lambda: 12.5)
    monkeypatch.setattr(quick.defaults, "resolved", lambda: {})
    doc = quick.status()
    assert doc["shm_free_gb"] == 12.5
    assert doc["session"] is None
