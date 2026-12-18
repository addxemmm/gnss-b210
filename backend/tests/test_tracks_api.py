"""Track import and dual-RX KML export API tests (NO_TX)."""

from __future__ import annotations

import xml.etree.ElementTree as ET

import pytest
from fastapi import FastAPI
from fastapi.testclient import TestClient

from app.api import tracks

KML_NS = "http://www.opengis.net/kml/2.2"

GPX_TRK = """<?xml version="1.0" encoding="UTF-8"?>
<gpx version="1.1" creator="test" xmlns="http://www.topografix.com/GPX/1/1">
  <trk><trkseg>
    <trkpt lat="31.2304" lon="121.4737"><ele>10.0</ele></trkpt>
    <trkpt lat="31.2314" lon="121.4747"><ele>12.5</ele></trkpt>
    <trkpt lat="31.2324" lon="121.4757"><ele>11.0</ele></trkpt>
  </trkseg></trk>
</gpx>
"""

KML_LINE = """<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2">
  <Document><Placemark><LineString>
    <coordinates>121.4737,31.2304,10.0 121.4747,31.2314,12.5</coordinates>
  </LineString></Placemark></Document>
</kml>
"""


def _nmea(body: str, *, bad_checksum: bool = False) -> str:
    checksum = 0
    for ch in body:
        checksum ^= ord(ch)
    if bad_checksum:
        checksum ^= 0xFF
    return f"${body}*{checksum:02X}"


def _gga(time: str, lat: str, ns: str, lon: str, ew: str, alt: str) -> str:
    return _nmea(f"GPGGA,{time},{lat},{ns},{lon},{ew},1,08,0.9,{alt},M,0.0,M,,")


def _rmc(time: str, lat: str, ns: str, lon: str, ew: str) -> str:
    return _nmea(f"GPRMC,{time},A,{lat},{ns},{lon},{ew},0.0,0.0,181226,,,A")


NMEA_TRACK = "\n".join(
    [
        _gga("120001.00", "3112.0000", "N", "12128.0000", "E", "10.5"),
        _rmc("120001.00", "3112.0000", "N", "12128.0000", "E"),
        _gga("120002.00", "3112.6000", "N", "12128.6000", "E", "20.0"),
        _rmc("120002.00", "3112.6000", "N", "12128.6000", "E"),
    ]
)


@pytest.fixture()
def client() -> TestClient:
    app = FastAPI()
    app.include_router(tracks.router)
    return TestClient(app)


def _dual_rx_doc() -> dict:
    return {
        "available": True,
        "generated_utc": "2026-12-04T12:00:00Z",
        "run_id": "dual_20261204_120000",
        "summary": {"underflows": 0, "source_stalls": 0},
        "tracks": {
            "truth": [
                {"lat": 31.2304, "lon": 121.4737, "alt": 10.0},
                {"lat": 31.2404, "lon": 121.4837, "alt": 11.0},
            ],
            "ub482": [
                {"lat": 31.2305, "lon": 121.4738},
                {"lat": 31.2405, "lon": 121.4838},
            ],
            "phone": [
                {"lat": 31.2306, "lon": 121.4739},
                {"lat": 31.2406, "lon": 121.4839},
            ],
        },
    }


@pytest.mark.parametrize(
    ("content", "fmt", "expected_format", "expected_points"),
    [
        (GPX_TRK, "auto", "gpx", 3),
        (KML_LINE, "auto", "kml", 2),
        (NMEA_TRACK, "auto", "nmea", 2),
        (GPX_TRK, "gpx", "gpx", 3),
        (KML_LINE, "kml", "kml", 2),
        (NMEA_TRACK, "nmea", "nmea", 2),
    ],
)
def test_import_track_formats(
    client: TestClient,
    content: str,
    fmt: str,
    expected_format: str,
    expected_points: int,
) -> None:
    response = client.post(
        "/api/v1/tracks/import", json={"content": content, "format": fmt}
    )
    assert response.status_code == 200
    doc = response.json()
    assert set(doc) == {
        "format",
        "points",
        "distance_m",
        "alt_range",
        "start",
        "geometry",
        "track",
    }
    assert doc["format"] == expected_format
    assert doc["points"] == expected_points
    assert doc["geometry"]["type"] == "LineString"
    assert len(doc["geometry"]["coordinates"]) == expected_points
    assert len(doc["track"]) == expected_points
    assert doc["distance_m"] > 0


def test_import_gpx_details(client: TestClient) -> None:
    response = client.post("/api/v1/tracks/import", json={"content": GPX_TRK})
    assert response.status_code == 200
    doc = response.json()
    assert doc["alt_range"] == [10.0, 12.5]
    assert doc["start"] == {"lat": 31.2304, "lon": 121.4737, "alt": 10.0}
    assert doc["geometry"]["coordinates"][0] == [121.4737, 31.2304]


def test_import_nmea_details(client: TestClient) -> None:
    response = client.post("/api/v1/tracks/import", json={"content": NMEA_TRACK})
    assert response.status_code == 200
    doc = response.json()
    assert doc["points"] == 2
    assert doc["alt_range"] == [10.5, 20.0]
    assert doc["track"][0]["lat"] == pytest.approx(31.2)
    assert doc["track"][0]["lon"] == pytest.approx(121.4666667)


@pytest.mark.parametrize(
    "payload",
    [
        {"content": ""},
        {"content": "   \n"},
        {"content": "not a track"},
        {"content": "<gpx><trkpt lat='1'"},
        {
            "content": (
                '<gpx version="1.1"><trk><trkseg>'
                '<trkpt lat="1" lon="2"/></trkseg></trk></gpx>'
            )
        },
        {
            "content": _nmea(
                "GPGGA,120001.00,3112.0000,N,12128.0000,E,1,08,0.9,10.5,M,0.0,M,,",
                bad_checksum=True,
            )
        },
        {"content": GPX_TRK, "format": "json"},
    ],
)
def test_import_invalid_returns_422(client: TestClient, payload: dict) -> None:
    response = client.post("/api/v1/tracks/import", json=payload)
    assert response.status_code == 422


def test_import_oversized_returns_413(client: TestClient) -> None:
    content = "x" * (tracks.MAX_TRACK_BYTES + 1)
    response = client.post("/api/v1/tracks/import", json={"content": content})
    assert response.status_code == 413
    assert "2 MB" in response.json()["detail"]


def test_dual_rx_kml_download(client: TestClient, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(tracks.bench, "dual_rx", _dual_rx_doc)
    response = client.get("/api/v1/tracks/dual-rx.kml")
    assert response.status_code == 200
    assert response.headers["content-type"].startswith(
        "application/vnd.google-earth.kml+xml"
    )
    assert (
        response.headers["content-disposition"]
        == 'attachment; filename="dual_rx_tracks.kml"'
    )
    root = ET.fromstring(response.text)
    assert root.tag == f"{{{KML_NS}}}kml"
    ns = {"k": KML_NS}
    assert len(root.findall(".//k:LineString", ns)) == 3
    assert len(root.findall(".//k:Point", ns)) == 6
    colors = {el.text for el in root.findall(".//k:LineStyle/k:color", ns)}
    assert colors == {"#ff5ee422", "#ffff901e", "#ff20b0ff"}
    assert "dual_20261204_120000" in response.text


def test_dual_rx_kml_skips_empty_receivers(
    client: TestClient, monkeypatch: pytest.MonkeyPatch
) -> None:
    doc = _dual_rx_doc()
    doc["tracks"]["ub482"] = []
    doc["tracks"]["phone"] = []
    monkeypatch.setattr(tracks.bench, "dual_rx", lambda: doc)
    response = client.get("/api/v1/tracks/dual-rx.kml")
    assert response.status_code == 200
    root = ET.fromstring(response.text)
    ns = {"k": KML_NS}
    assert len(root.findall(".//k:LineString", ns)) == 1
    assert len(root.findall(".//k:Point", ns)) == 2


@pytest.mark.parametrize(
    "doc",
    [
        {
            "available": False,
            "generated_utc": None,
            "run_id": None,
            "summary": None,
            "tracks": None,
        },
        {
            "available": True,
            "run_id": "dual_empty",
            "tracks": {"truth": [], "ub482": [], "phone": []},
        },
        {"available": True, "run_id": "dual_none", "tracks": None},
    ],
)
def test_dual_rx_kml_returns_404_when_unavailable(
    client: TestClient, monkeypatch: pytest.MonkeyPatch, doc: dict
) -> None:
    monkeypatch.setattr(tracks.bench, "dual_rx", lambda: doc)
    response = client.get("/api/v1/tracks/dual-rx.kml")
    assert response.status_code == 404
