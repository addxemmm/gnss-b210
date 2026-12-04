"""M15-2 physical impairment passthrough (M17-1).

The console sends CLI-style impairment specs.  Both the quick live path
(``quick._live_cmd``) and the one-shot job path (``jobs._build_cmd``) must
validate them and only emit flags when non-default, so the legacy argv stays
bit-for-bit identical.
"""

from __future__ import annotations

from pathlib import Path

import pytest
from fastapi import FastAPI
from fastapi.testclient import TestClient
from pydantic import ValidationError

from app.api.jobs import JobParams, JobParamsPatch
from app.api.jobs import router as jobs_router
from app.api.quick import QuickStart
from app.api.quick import router as quick_router
from app.services import jobs, quick

IMPAIRMENTS = {
    "elev_cn0_model": "hemisphere",
    "mask_sectors": ["330:30:40", "0:90:10"],
    "multipath": "1.5:6:0.5",
    "jammers": ["cw:0:10:0:5", "band:2000000:8:2.5:9"],
}


def test_quick_start_accepts_impairments() -> None:
    req = QuickStart(lat=31.2, lon=121.4, **IMPAIRMENTS)
    assert req.elev_cn0_model == "hemisphere"
    assert req.mask_sectors == ["330:30:40", "0:90:10"]
    assert req.multipath == "1.5:6:0.5"
    assert req.jammers == ["cw:0:10:0:5", "band:2000000:8:2.5:9"]


def test_quick_start_defaults_are_off() -> None:
    req = QuickStart(lat=0, lon=0)
    assert req.elev_cn0_model == "off"
    assert req.mask_sectors == []
    assert req.multipath is None
    assert req.jammers == []


@pytest.mark.parametrize(
    ("field", "value"),
    [
        ("mask_sectors", ["0:10"]),
        ("mask_sectors", ["0:361:5"]),
        ("mask_sectors", ["-1:10:5"]),
        ("mask_sectors", ["0:10:91"]),
        ("mask_sectors", ["0:10:-1"]),
        ("mask_sectors", ["a:b:c"]),
        ("multipath", "0:6:0"),
        ("multipath", "1:-6:0"),
        ("multipath", "1:6"),
        ("multipath", "x:6:0"),
        ("jammers", ["bogus:0:10:0:5"]),
        ("jammers", ["cw:0:10:5:5"]),
        ("jammers", ["cw:0:10:5:4"]),
        ("jammers", ["cw:0:10:-1:5"]),
        ("jammers", ["cw:0:10:0"]),
        ("elev_cn0_model", "nequick"),
    ],
)
def test_quick_start_rejects_bad_impairments(field: str, value: object) -> None:
    with pytest.raises(ValidationError):
        QuickStart(lat=0, lon=0, **{field: value})


def test_quick_start_impairment_returns_422() -> None:
    app = FastAPI()
    app.include_router(quick_router)
    client = TestClient(app)
    response = client.post(
        "/api/v1/quick/start",
        json={"lat": 0, "lon": 0, "jammers": ["cw:0:10:5:5"]},
    )
    assert response.status_code == 422


def test_job_params_accept_impairments() -> None:
    params = JobParams(rinex="/tmp/brdc.nav", start="2026-12-04T00:00:00Z", **IMPAIRMENTS)
    assert params.elev_cn0_model == "hemisphere"
    assert params.mask_sectors == ["330:30:40", "0:90:10"]
    assert params.multipath == "1.5:6:0.5"
    assert params.jammers == ["cw:0:10:0:5", "band:2000000:8:2.5:9"]

    patch = JobParamsPatch(jammers=["band:0:10:1:2"], multipath="2:3:0")
    assert patch.jammers == ["band:0:10:1:2"]
    assert patch.multipath == "2:3:0"


@pytest.mark.parametrize(
    ("field", "value"),
    [
        ("mask_sectors", ["0:361:5"]),
        ("multipath", "0:6:0"),
        ("jammers", ["cw:0:10:5:5"]),
        ("elev_cn0_model", "nequick"),
    ],
)
def test_job_params_reject_bad_impairments(field: str, value: object) -> None:
    with pytest.raises(ValidationError):
        JobParams(
            rinex="/tmp/brdc.nav", start="2026-12-04T00:00:00Z", **{field: value}
        )
    with pytest.raises(ValidationError):
        JobParamsPatch(**{field: value})


def test_job_create_impairment_returns_422() -> None:
    app = FastAPI()
    app.include_router(jobs_router)
    client = TestClient(app)
    response = client.post(
        "/api/v1/jobs",
        json={
            "rinex": "/tmp/brdc.nav",
            "start": "2026-12-04T00:00:00Z",
            "multipath": "0:6:0",
        },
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

FLAGS = ("--elev-cn0-model", "--mask-sector", "--multipath", "--jammer")


def _job_cmd(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, **overrides: object
) -> list[str]:
    monkeypatch.setattr(jobs, "job_dir", lambda job_id: tmp_path / "jobs" / job_id)
    return jobs._build_cmd({"id": "j_test", "params": {**BASE_PARAMS, **overrides}})


def _live_cmd(tmp_path: Path, **overrides: object) -> list[str]:
    plan = {"lat": 31.2, "lon": 121.4, "alt": 10.0}
    return quick._live_cmd(
        {**BASE_PARAMS, **overrides}, plan, tmp_path / "build", 0.0, False
    )


def test_job_default_impairments_emit_no_flags(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    cmd = _job_cmd(tmp_path, monkeypatch)
    for flag in FLAGS:
        assert flag not in cmd


def test_job_explicit_defaults_emit_no_flags(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    cmd = _job_cmd(
        tmp_path,
        monkeypatch,
        elev_cn0_model="off",
        mask_sectors=[],
        multipath=None,
        jammers=[],
    )
    for flag in FLAGS:
        assert flag not in cmd


def test_job_impairment_flags(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    cmd = _job_cmd(tmp_path, monkeypatch, **IMPAIRMENTS)
    assert cmd[cmd.index("--elev-cn0-model") + 1] == "hemisphere"
    assert [cmd[i + 1] for i, v in enumerate(cmd) if v == "--mask-sector"] == [
        "330:30:40",
        "0:90:10",
    ]
    assert cmd[cmd.index("--multipath") + 1] == "1.5:6:0.5"
    assert [cmd[i + 1] for i, v in enumerate(cmd) if v == "--jammer"] == [
        "cw:0:10:0:5",
        "band:2000000:8:2.5:9",
    ]


def test_live_default_impairments_emit_no_flags(tmp_path: Path) -> None:
    cmd = _live_cmd(tmp_path)
    for flag in FLAGS:
        assert flag not in cmd


def test_live_impairment_flags(tmp_path: Path) -> None:
    cmd = _live_cmd(tmp_path, **IMPAIRMENTS)
    assert cmd[cmd.index("--elev-cn0-model") + 1] == "hemisphere"
    assert [cmd[i + 1] for i, v in enumerate(cmd) if v == "--mask-sector"] == [
        "330:30:40",
        "0:90:10",
    ]
    assert cmd[cmd.index("--multipath") + 1] == "1.5:6:0.5"
    assert [cmd[i + 1] for i, v in enumerate(cmd) if v == "--jammer"] == [
        "cw:0:10:0:5",
        "band:2000000:8:2.5:9",
    ]
