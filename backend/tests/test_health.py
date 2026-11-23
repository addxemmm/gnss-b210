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


def test_manual_route_plan() -> None:
    r = client.post(
        "/api/v1/routes/plan",
        json={
            "mode": "driving",
            "provider": "manual",
            "waypoints": [
                {"lat": 31.2304, "lon": 121.4737},
                {"lat": 31.2404, "lon": 121.4837},
            ],
        },
    )
    assert r.status_code == 200
    body = r.json()
    assert body["provider"] == "manual"
    assert body["geometry"]["type"] == "LineString"
    assert len(body["geometry"]["coordinates"]) == 2
    assert body["distance_m"] > 0
