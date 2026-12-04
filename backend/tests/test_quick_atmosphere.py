"""Atmosphere model passthrough: /quick/start -> gnss-sim (M15-1).

The console exposes ``iono_model``/``tropo_model``; both the one-shot job path
(``jobs._build_cmd``) and the live chunk path (``quick._live_cmd``) must only
emit ``--iono``/``--tropo`` when a non-default model is selected, so the legacy
"off" argv stays bit-for-bit identical.
"""

from __future__ import annotations

from pathlib import Path

import pytest
from fastapi import FastAPI
from fastapi.testclient import TestClient
from pydantic import ValidationError

from app.api.quick import QuickStart
from app.api.quick import router as quick_router
from app.services import jobs, quick


def test_quick_start_accepts_atmosphere_models() -> None:
    req = QuickStart(
        lat=31.2, lon=121.4, iono_model="klobuchar", tropo_model="saastamoinen"
    )
    assert req.iono_model == "klobuchar"
    assert req.tropo_model == "saastamoinen"
    assert QuickStart(lat=0, lon=0).iono_model is None


@pytest.mark.parametrize(
    ("field", "value"),
    [("iono_model", "nequick"), ("tropo_model", "hopfield")],
)
def test_quick_start_rejects_unknown_models(field: str, value: str) -> None:
    with pytest.raises(ValidationError):
        QuickStart(lat=0, lon=0, **{field: value})


def test_quick_start_returns_422_for_unknown_model() -> None:
    app = FastAPI()
    app.include_router(quick_router)
    client = TestClient(app)
    response = client.post(
        "/api/v1/quick/start",
        json={"lat": 0, "lon": 0, "iono_model": "nequick"},
    )
    assert response.status_code == 422


BASE_PARAMS = {
    "rinex": "/tmp/brdc.nav",
    "start": "2026-12-04T00:00:00Z",
    "duration_s": 10.0,
    "chunk_s": 10.0,
    "fs": 5_000_000,
    "freq": 1_575_420_000,
    "lat": 31.2,
    "lon": 121.4,
    "alt": 10.0,
    "cn0": 45.0,
    "elev_mask": 5.0,
    "max_sat": 12,
    "atten_db": 0.0,
    "iono_model": "off",
    "tropo_model": "off",
}


def _job_cmd(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, **overrides: object
) -> list[str]:
    monkeypatch.setattr(jobs, "job_dir", lambda job_id: tmp_path / "jobs" / job_id)
    return jobs._build_cmd({"id": "j_test", "params": {**BASE_PARAMS, **overrides}})


def _flag_value(cmd: list[str], flag: str) -> str | None:
    if flag not in cmd:
        return None
    return cmd[cmd.index(flag) + 1]


def test_job_default_atmosphere_emits_no_flags(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    cmd = _job_cmd(tmp_path, monkeypatch)
    assert "--iono" not in cmd
    assert "--tropo" not in cmd


def test_job_klobuchar_and_saastamoinen_flags(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    cmd = _job_cmd(
        tmp_path, monkeypatch, iono_model="klobuchar", tropo_model="saastamoinen"
    )
    assert _flag_value(cmd, "--iono") == "klobuchar"
    assert _flag_value(cmd, "--tropo") == "saastamoinen"


def test_job_explicit_off_emits_no_flags(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    cmd = _job_cmd(tmp_path, monkeypatch, iono_model="off", tropo_model="off")
    assert "--iono" not in cmd
    assert "--tropo" not in cmd


def _live_cmd(tmp_path: Path, **overrides: object) -> list[str]:
    plan = {"lat": 31.2, "lon": 121.4, "alt": 10.0}
    return quick._live_cmd(
        {**BASE_PARAMS, **overrides}, plan, tmp_path / "build", 0.0, False
    )


def test_live_default_atmosphere_emits_no_flags(tmp_path: Path) -> None:
    cmd = _live_cmd(tmp_path)
    assert "--iono" not in cmd
    assert "--tropo" not in cmd


def test_live_klobuchar_and_saastamoinen_flags(tmp_path: Path) -> None:
    cmd = _live_cmd(
        tmp_path, iono_model="klobuchar", tropo_model="saastamoinen"
    )
    assert _flag_value(cmd, "--iono") == "klobuchar"
    assert _flag_value(cmd, "--tropo") == "saastamoinen"


def test_start_records_models_in_session(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(quick, "_session", None)
    monkeypatch.setattr(quick, "_prepare_and_run", lambda session, req: None)
    try:
        public = quick.start(
            {
                "mode": "static",
                "lat": 31.2,
                "lon": 121.4,
                "alt": 10.0,
                "iono_model": "klobuchar",
                "tropo_model": "saastamoinen",
            }
        )
    finally:
        quick._session = None
    assert public["iono_model"] == "klobuchar"
    assert public["tropo_model"] == "saastamoinen"
