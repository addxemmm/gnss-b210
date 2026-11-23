from fastapi.testclient import TestClient

from app.main import app

client = TestClient(app)


def test_version() -> None:
    r = client.get("/api/v1/version")
    assert r.status_code == 200
    assert r.json()["name"] == "gnss-b210"


def test_health_shape() -> None:
    r = client.get("/api/v1/health")
    assert r.status_code == 200
    body = r.json()
    assert "fpga" in body
    assert "device" in body
    assert "checks" in body
