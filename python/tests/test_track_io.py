"""Tests for GPX/KML/NMEA import and dual-RX KML export (stdlib only)."""

from __future__ import annotations

import xml.etree.ElementTree as ET

import pytest
import track_io

KML_NS = "http://www.opengis.net/kml/2.2"

GPX_TRK = """<?xml version="1.0" encoding="UTF-8"?>
<gpx version="1.1" creator="test" xmlns="http://www.topografix.com/GPX/1/1">
  <trk>
    <name>sample</name>
    <trkseg>
      <trkpt lat="31.2304" lon="121.4737"><ele>10.0</ele></trkpt>
      <trkpt lat="31.2314" lon="121.4747"><ele>12.5</ele></trkpt>
      <trkpt lat="31.2324" lon="121.4757"><ele>11.0</ele></trkpt>
    </trkseg>
  </trk>
</gpx>
"""

GPX_RTE = """<gpx version="1.1" xmlns="http://www.topografix.com/GPX/1/1">
  <rte>
    <rtept lat="1.0" lon="2.0"/>
    <rtept lat="1.001" lon="2.001"/>
  </rte>
</gpx>
"""

KML_LINE = """<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2">
  <Document>
    <Placemark>
      <name>line</name>
      <LineString>
        <coordinates>
          121.4737,31.2304,10.0 121.4747,31.2314,12.5
        </coordinates>
      </LineString>
    </Placemark>
  </Document>
</kml>
"""

KML_GX = """<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2"
     xmlns:gx="http://www.google.com/kml/ext/2.2">
  <Document>
    <Placemark>
      <gx:Track>
        <gx:coord>121.4737 31.2304 10.0</gx:coord>
        <gx:coord>121.4747 31.2314 12.5</gx:coord>
      </gx:Track>
    </Placemark>
  </Document>
</kml>
"""


def _nmea(body: str, *, bad_checksum: bool = False) -> str:
    checksum = 0
    for ch in body:
        checksum ^= ord(ch)
    if bad_checksum:
        checksum ^= 0xFF
    return f"${body}*{checksum:02X}"


def _gga(
    time: str,
    lat: str,
    ns: str,
    lon: str,
    ew: str,
    alt: str,
) -> str:
    return _nmea(f"GPGGA,{time},{lat},{ns},{lon},{ew},1,08,0.9,{alt},M,0.0,M,,")


def _rmc(time: str, lat: str, ns: str, lon: str, ew: str, status: str = "A") -> str:
    return _nmea(f"GPRMC,{time},{status},{lat},{ns},{lon},{ew},0.0,0.0,181226,,,A")


def test_parse_gpx_trkpt() -> None:
    doc = track_io.parse_track(GPX_TRK)
    assert doc["format"] == "gpx"
    assert doc["points"] == 3
    assert doc["alt_range"] == [10.0, 12.5]
    assert doc["start"] == {"lat": 31.2304, "lon": 121.4737, "alt": 10.0}
    assert doc["geometry"]["type"] == "LineString"
    assert doc["geometry"]["coordinates"][0] == [121.4737, 31.2304]
    assert len(doc["track"]) == 3
    assert doc["track"][1] == {"lat": 31.2314, "lon": 121.4747, "alt": 12.5}
    assert doc["distance_m"] > 100.0


def test_parse_gpx_falls_back_to_rtept() -> None:
    doc = track_io.parse_track(GPX_RTE)
    assert doc["format"] == "gpx"
    assert doc["points"] == 2
    assert doc["alt_range"] == [0.0, 0.0]
    assert doc["track"][0] == {"lat": 1.0, "lon": 2.0, "alt": 0.0}


def test_parse_kml_linestring() -> None:
    doc = track_io.parse_track(KML_LINE)
    assert doc["format"] == "kml"
    assert doc["points"] == 2
    assert doc["alt_range"] == [10.0, 12.5]
    assert doc["start"] == {"lat": 31.2304, "lon": 121.4737, "alt": 10.0}
    assert doc["geometry"]["coordinates"] == [[121.4737, 31.2304], [121.4747, 31.2314]]


def test_parse_kml_gx_track() -> None:
    doc = track_io.parse_track(KML_GX, "kml")
    assert doc["format"] == "kml"
    assert doc["points"] == 2
    assert doc["track"][1] == {"lat": 31.2314, "lon": 121.4747, "alt": 12.5}


def test_parse_nmea_gga_and_rmc_deduplicated() -> None:
    content = "\n".join(
        [
            _gga("120001.00", "3112.0000", "N", "12128.0000", "E", "10.5"),
            _rmc("120001.00", "3112.0000", "N", "12128.0000", "E"),
            _gga("120002.00", "3112.6000", "N", "12128.6000", "E", "20.0"),
            _rmc("120002.00", "3112.6000", "N", "12128.6000", "E"),
        ]
    )
    doc = track_io.parse_track(content)
    assert doc["format"] == "nmea"
    assert doc["points"] == 2
    assert doc["alt_range"] == [10.5, 20.0]
    assert doc["track"][0]["lat"] == pytest.approx(31.2)
    assert doc["track"][0]["lon"] == pytest.approx(121.4666667)
    assert doc["track"][0]["alt"] == 10.5
    assert doc["track"][1]["lat"] == pytest.approx(31.21)
    assert doc["start"]["alt"] == 10.5


def test_parse_nmea_rmc_first_then_gga_enriches_altitude() -> None:
    content = "\n".join(
        [
            _rmc("120001.00", "3112.0000", "N", "12128.0000", "E"),
            _gga("120001.00", "3112.0000", "N", "12128.0000", "E", "15.0"),
            _rmc("120002.00", "3112.6000", "N", "12128.6000", "E"),
            _gga("120002.00", "3112.6000", "N", "12128.6000", "E", "25.0"),
        ]
    )
    doc = track_io.parse_track(content, "nmea")
    assert doc["points"] == 2
    assert [p["alt"] for p in doc["track"]] == [15.0, 25.0]


def test_parse_nmea_southern_western_hemispheres_and_void_rmc() -> None:
    content = "\n".join(
        [
            _gga("120001.00", "3112.0000", "S", "12128.0000", "W", "5.0"),
            _rmc("120002.00", "3112.0000", "S", "12128.0000", "W", status="V"),
            _gga("120003.00", "3113.0000", "S", "12129.0000", "W", "6.0"),
        ]
    )
    doc = track_io.parse_track(content)
    assert doc["points"] == 2
    assert doc["track"][0]["lat"] < 0
    assert doc["track"][0]["lon"] < 0
    assert doc["track"][0]["lat"] == pytest.approx(-31.2)
    assert doc["track"][0]["lon"] == pytest.approx(-121.4666667)


def test_nmea_without_checksum_is_accepted() -> None:
    content = "$GPGGA,120001.00,3112.0000,N,12128.0000,E,1,08,0.9,10.5,M,0.0,M,,\n"
    content += "$GPGGA,120002.00,3112.6000,N,12128.6000,E,1,08,0.9,20.0,M,0.0,M,,\n"
    doc = track_io.parse_track(content, "nmea")
    assert doc["points"] == 2


def test_nmea_checksum_mismatch_raises() -> None:
    bad = _nmea(
        "GPGGA,120001.00,3112.0000,N,12128.0000,E,1,08,0.9,10.5,M,0.0,M,,",
        bad_checksum=True,
    )
    with pytest.raises(ValueError, match="checksum mismatch"):
        track_io.parse_track(bad, "nmea")


@pytest.mark.parametrize(
    ("content", "expected"),
    [
        (GPX_TRK, "gpx"),
        (KML_LINE, "kml"),
        (
            _gga("120001.00", "3112.0000", "N", "12128.0000", "E", "10.5")
            + "\n"
            + _gga("120002.00", "3112.6000", "N", "12128.6000", "E", "20.0"),
            "nmea",
        ),
    ],
)
def test_auto_detects_format(content: str, expected: str) -> None:
    assert track_io.detect_format(content) == expected
    assert track_io.parse_track(content, "auto")["format"] == expected


def test_explicit_format_is_honored() -> None:
    with pytest.raises(ValueError, match="at least 2 points"):
        track_io.parse_track(KML_LINE, "gpx")


@pytest.mark.parametrize(
    ("content", "fmt", "match"),
    [
        ("", "auto", "empty"),
        ("   \n\t", "auto", "empty"),
        ("<gpx><trkpt lat=", "gpx", "malformed GPX"),
        ("<kml><Document>", "kml", "malformed KML"),
        (
            (
                '<gpx version="1.1"><trk><trkseg>'
                '<trkpt lat="1" lon="2"/></trkseg></trk></gpx>'
            ),
            "gpx",
            "at least 2 points",
        ),
        (
            (
                '<gpx version="1.1"><trk><trkseg>'
                '<trkpt lat="91" lon="2"/><trkpt lat="1" lon="2"/>'
                "</trkseg></trk></gpx>"
            ),
            "gpx",
            "out of range",
        ),
        ("<kml><Document/></kml>", "kml", "at least 2 points"),
        ("not a track", "auto", "unable to detect"),
        (GPX_TRK, "json", "unsupported format"),
    ],
)
def test_malformed_inputs_raise_clear_value_error(
    content: str, fmt: str, match: str
) -> None:
    with pytest.raises(ValueError, match=match):
        track_io.parse_track(content, fmt)


def test_export_and_reparse_gpx_and_kml_round_trip() -> None:
    doc = track_io.parse_track(GPX_TRK)
    gpx = track_io.export_gpx(doc, name="roundtrip")
    reparsed = track_io.parse_track(gpx, "gpx")
    assert reparsed["points"] == 3
    assert reparsed["track"] == doc["track"]

    kml = track_io.export_kml(doc, name="roundtrip")
    reparsed_kml = track_io.parse_track(kml, "kml")
    assert reparsed_kml["points"] == 3
    assert reparsed_kml["track"] == doc["track"]


def _dual_rx_doc() -> dict:
    return {
        "available": True,
        "generated_utc": "2026-12-04T12:00:00Z",
        "run_id": "dual_20261204_120000",
        "summary": {"underflows": 0},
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


def test_export_dual_rx_kml_contains_colored_tracks_and_markers() -> None:
    kml = track_io.export_dual_rx_kml(_dual_rx_doc())
    assert kml.startswith('<?xml version="1.0" encoding="UTF-8"?>')
    root = ET.fromstring(kml)
    assert root.tag == f"{{{KML_NS}}}kml"
    ns = {"k": KML_NS}
    lines = root.findall(".//k:LineString", ns)
    points = root.findall(".//k:Point", ns)
    colors = {el.text for el in root.findall(".//k:LineStyle/k:color", ns)}
    assert len(lines) == 3
    assert len(points) == 6
    assert colors == {"#ff5ee422", "#ffff901e", "#ff20b0ff"}
    names = {el.text for el in root.findall(".//k:Placemark/k:name", ns)}
    assert "Truth start" in names
    assert "Truth end" in names
    assert "UB482 start" in names
    assert "Xiaomi Mi 10 (GNSScope) end" in names
    first_coords = lines[0].find("k:coordinates", ns).text.strip()
    assert first_coords.startswith("121.4737000,31.2304000,10.000")


def test_export_dual_rx_kml_skips_empty_receivers() -> None:
    doc = _dual_rx_doc()
    doc["tracks"]["ub482"] = []
    doc["tracks"]["phone"] = []
    kml = track_io.export_dual_rx_kml(doc)
    root = ET.fromstring(kml)
    ns = {"k": KML_NS}
    assert len(root.findall(".//k:LineString", ns)) == 1
    assert len(root.findall(".//k:Point", ns)) == 2


def test_export_dual_rx_kml_rejects_unavailable_or_empty() -> None:
    with pytest.raises(ValueError, match="not available"):
        track_io.export_dual_rx_kml({"available": False})
    with pytest.raises(ValueError, match="no tracks"):
        track_io.export_dual_rx_kml({"available": True, "tracks": None})
    empty = {
        "available": True,
        "tracks": {"truth": [], "ub482": [], "phone": []},
    }
    with pytest.raises(ValueError, match="no track points"):
        track_io.export_dual_rx_kml(empty)
