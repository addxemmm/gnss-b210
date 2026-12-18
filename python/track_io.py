"""GPX / KML / NMEA track import and KML export utilities (stdlib only).

The module parses tracks from:

* GPX 1.1 (``<trkpt>`` preferred over ``<rtept>``)
* KML 2.2 (``<LineString><coordinates>`` and ``<gx:Track><gx:coord>``)
* NMEA 0183 (``$G?GGA`` / ``$G?RMC`` with ``*HH`` checksum verification)

and exports the dual-receiver comparison document from ``/api/v1/bench/dual-rx``
as a Google Earth KML 2.2 file with one coloured track per receiver.
"""

from __future__ import annotations

import math
import re
import xml.etree.ElementTree as ET
from typing import Any

EARTH_RADIUS_M = 6371008.8
TRACK_FORMATS = ("auto", "gpx", "kml", "nmea")
_KML_NS = "http://www.opengis.net/kml/2.2"
_GPX_NS = "http://www.topografix.com/GPX/1/1"

# KML colors are ABGR (aabbggrr).
DUAL_RX_STYLES: dict[str, tuple[str, str, int]] = {
    "truth": ("Truth", "#ff5ee422", 3),
    "ub482": ("UB482", "#ffff901e", 2),
    "phone": ("Xiaomi Mi 10 (GNSScope)", "#ff20b0ff", 2),
}


def _local_name(tag: str) -> str:
    if "}" in tag:
        return tag.rsplit("}", 1)[1]
    if ":" in tag:
        return tag.rsplit(":", 1)[1]
    return tag


def _finite_float(value: Any, field: str) -> float:
    if isinstance(value, bool):
        raise ValueError(f"{field} must be a number")
    try:
        number = float(value)
    except (TypeError, ValueError) as exc:
        raise ValueError(f"{field} must be a number") from exc
    if not math.isfinite(number):
        raise ValueError(f"{field} must be finite")
    return number


def _clean_zero(value: float) -> float:
    return 0.0 if value == 0 else value


def _make_point(lat: Any, lon: Any, alt: Any = 0.0, *, context: str) -> dict[str, float]:
    lat_f = _finite_float(lat, f"{context} latitude")
    lon_f = _finite_float(lon, f"{context} longitude")
    if not -90.0 <= lat_f <= 90.0:
        raise ValueError(f"{context} latitude out of range: {lat_f}")
    if not -180.0 <= lon_f <= 180.0:
        raise ValueError(f"{context} longitude out of range: {lon_f}")
    alt_f = 0.0 if alt is None or alt == "" else _finite_float(alt, f"{context} altitude")
    return {
        "lat": _clean_zero(round(lat_f, 7)),
        "lon": _clean_zero(round(lon_f, 7)),
        "alt": _clean_zero(round(alt_f, 3)),
    }


def _haversine_m(a: dict[str, float], b: dict[str, float]) -> float:
    lat1 = math.radians(a["lat"])
    lon1 = math.radians(a["lon"])
    lat2 = math.radians(b["lat"])
    lon2 = math.radians(b["lon"])
    dlat = lat2 - lat1
    dlon = lon2 - lon1
    h = (
        math.sin(dlat / 2.0) ** 2
        + math.cos(lat1) * math.cos(lat2) * math.sin(dlon / 2.0) ** 2
    )
    return 2.0 * EARTH_RADIUS_M * math.asin(min(1.0, math.sqrt(h)))


# --------------------------------------------------------------------------- #
# GPX
# --------------------------------------------------------------------------- #
def _parse_gpx(content: str) -> list[dict[str, float]]:
    try:
        root = ET.fromstring(content.lstrip("\ufeff").encode("utf-8"))
    except ET.ParseError as exc:
        raise ValueError(f"malformed GPX XML: {exc}") from exc

    for wanted in ("trkpt", "rtept"):
        points: list[dict[str, float]] = []
        for elem in root.iter():
            if _local_name(elem.tag) != wanted:
                continue
            lat = elem.get("lat")
            lon = elem.get("lon")
            if lat is None or lon is None:
                raise ValueError(f"GPX <{wanted}> is missing lat/lon")
            alt: Any = 0.0
            for child in elem:
                if _local_name(child.tag) == "ele":
                    text = (child.text or "").strip()
                    if text:
                        alt = text
                    break
            points.append(_make_point(lat, lon, alt, context=f"GPX <{wanted}>"))
        if points:
            return points
    return []


# --------------------------------------------------------------------------- #
# KML
# --------------------------------------------------------------------------- #
def _parse_kml(content: str) -> list[dict[str, float]]:
    try:
        root = ET.fromstring(content.lstrip("\ufeff").encode("utf-8"))
    except ET.ParseError as exc:
        raise ValueError(f"malformed KML XML: {exc}") from exc

    # LineString coordinates are the primary track geometry; Point placemarks
    # (track start/end markers in exported files) are ignored.
    points: list[dict[str, float]] = []
    for elem in root.iter():
        if _local_name(elem.tag) != "LineString":
            continue
        for child in elem.iter():
            if _local_name(child.tag) != "coordinates":
                continue
            text = (child.text or "").strip()
            for token in text.split():
                parts = token.split(",")
                if len(parts) < 2:
                    raise ValueError(f"malformed KML coordinate '{token}'")
                alt: Any = parts[2] if len(parts) > 2 and parts[2] != "" else 0.0
                points.append(
                    _make_point(parts[1], parts[0], alt, context="KML coordinate")
                )
    if points:
        return points

    for elem in root.iter():
        if _local_name(elem.tag) != "coord":
            continue
        text = (elem.text or "").strip()
        if not text:
            continue
        parts = text.split()
        if len(parts) < 2:
            raise ValueError(f"malformed KML gx:coord '{text}'")
        alt = parts[2] if len(parts) > 2 and parts[2] != "" else 0.0
        points.append(_make_point(parts[1], parts[0], alt, context="KML gx:coord"))
    return points


# --------------------------------------------------------------------------- #
# NMEA
# --------------------------------------------------------------------------- #
def _nmea_checksum(body: str) -> str:
    value = 0
    for ch in body:
        value ^= ord(ch)
    return f"{value:02X}"


def _parse_nmea_coord(raw: str, hemi: str, *, is_lat: bool, context: str) -> float:
    if not raw:
        raise ValueError(f"{context}: empty coordinate")
    if not hemi:
        raise ValueError(f"{context}: missing hemisphere")
    try:
        value = float(raw)
    except ValueError as exc:
        raise ValueError(f"{context}: invalid coordinate '{raw}'") from exc
    if not math.isfinite(value) or value < 0:
        raise ValueError(f"{context}: invalid coordinate '{raw}'")
    deg = int(value) // 100
    minutes = value - deg * 100
    if minutes < 0 or minutes >= 60:
        raise ValueError(f"{context}: invalid minutes in '{raw}'")
    decimal = deg + minutes / 60.0
    if is_lat:
        if hemi not in ("N", "S") or deg > 90:
            raise ValueError(f"{context}: invalid latitude '{raw}{hemi}'")
        return -decimal if hemi == "S" else decimal
    if hemi not in ("E", "W") or deg > 180:
        raise ValueError(f"{context}: invalid longitude '{raw}{hemi}'")
    return -decimal if hemi == "W" else decimal


def _parse_nmea(content: str) -> list[dict[str, float]]:
    points: list[dict[str, float]] = []
    last_time: str | None = None
    last_kind: str | None = None

    for lineno, raw_line in enumerate(content.splitlines(), 1):
        line = raw_line.strip()
        if not line.startswith("$"):
            continue
        body, sep, checksum = line[1:].partition("*")
        if sep:
            checksum = checksum.strip()
            if len(checksum) < 2:
                raise ValueError(f"NMEA line {lineno}: truncated checksum")
            expected = _nmea_checksum(body)
            if checksum[:2].upper() != expected:
                raise ValueError(
                    f"NMEA line {lineno}: checksum mismatch "
                    f"(expected *{expected}, got *{checksum[:2]})"
                )
        fields = body.split(",")
        sentence = fields[0].strip().upper()
        if len(sentence) != 5 or not sentence.startswith("G"):
            continue
        kind = sentence[2:]
        if kind == "GGA":
            if len(fields) < 10:
                raise ValueError(f"NMEA line {lineno}: malformed GGA sentence")
            time_text = fields[1].strip()
            raw_lat = fields[2].strip()
            raw_lon = fields[4].strip()
            if not raw_lat or not raw_lon:
                continue
            lat = _parse_nmea_coord(
                raw_lat,
                fields[3].strip().upper(),
                is_lat=True,
                context=f"NMEA line {lineno} GGA",
            )
            lon = _parse_nmea_coord(
                raw_lon,
                fields[5].strip().upper(),
                is_lat=False,
                context=f"NMEA line {lineno} GGA",
            )
            alt_text = fields[9].strip()
            alt = (
                _finite_float(alt_text, f"NMEA line {lineno} altitude")
                if alt_text
                else 0.0
            )
            if time_text and time_text == last_time and last_kind == "RMC" and points:
                if alt_text:
                    points[-1]["alt"] = _clean_zero(round(alt, 3))
                continue
            points.append(_make_point(lat, lon, alt, context=f"NMEA line {lineno}"))
            last_time = time_text or None
            last_kind = "GGA"
        elif kind == "RMC":
            if len(fields) < 10:
                raise ValueError(f"NMEA line {lineno}: malformed RMC sentence")
            time_text = fields[1].strip()
            status = fields[2].strip().upper()
            if status == "V":
                continue
            if status not in ("A", ""):
                raise ValueError(
                    f"NMEA line {lineno}: invalid RMC status '{fields[2]}'"
                )
            raw_lat = fields[3].strip()
            raw_lon = fields[5].strip()
            if not raw_lat or not raw_lon:
                continue
            lat = _parse_nmea_coord(
                raw_lat,
                fields[4].strip().upper(),
                is_lat=True,
                context=f"NMEA line {lineno} RMC",
            )
            lon = _parse_nmea_coord(
                raw_lon,
                fields[6].strip().upper(),
                is_lat=False,
                context=f"NMEA line {lineno} RMC",
            )
            if time_text and time_text == last_time and last_kind == "GGA":
                continue
            points.append(_make_point(lat, lon, 0.0, context=f"NMEA line {lineno}"))
            last_time = time_text or None
            last_kind = "RMC"
    return points


# --------------------------------------------------------------------------- #
# Public parse API
# --------------------------------------------------------------------------- #
def detect_format(content: str) -> str:
    """Return ``gpx``, ``kml`` or ``nmea`` for *content*, or raise ValueError."""
    if not isinstance(content, str):
        raise ValueError("track content must be a string")
    stripped = content.lstrip("\ufeff \t\r\n")
    if not stripped:
        raise ValueError("track content is empty")
    if stripped.startswith("$") or re.search(r"(?m)^\s*\$G[A-Z0-9]{3}(?:GGA|RMC),", stripped):
        return "nmea"
    if stripped.startswith("<"):
        try:
            root = ET.fromstring(stripped.lstrip("\ufeff").encode("utf-8"))
        except ET.ParseError as exc:
            raise ValueError(f"malformed XML track: {exc}") from exc
        root_name = _local_name(root.tag).lower()
        if root_name == "kml":
            return "kml"
        if root_name == "gpx":
            return "gpx"
        names = {_local_name(elem.tag) for elem in root.iter()}
        if names & {"trkpt", "rtept"}:
            return "gpx"
        if names & {"coordinates", "coord"}:
            return "kml"
        raise ValueError("unrecognized XML track format (expected GPX or KML)")
    if re.search(r"(?m)^\s*\$", stripped):
        return "nmea"
    raise ValueError("unable to detect track format; expected GPX, KML or NMEA")


def parse_track(content: str, fmt: str = "auto") -> dict[str, Any]:
    """Parse a GPX/KML/NMEA track into the shared import response shape."""
    if not isinstance(content, str):
        raise ValueError("track content must be a string")
    format_name = (fmt or "auto").strip().lower()
    if format_name not in TRACK_FORMATS:
        raise ValueError(
            f"unsupported format '{fmt}'; expected one of: "
            + ", ".join(TRACK_FORMATS)
        )
    detected = detect_format(content) if format_name == "auto" else format_name

    if detected == "gpx":
        points = _parse_gpx(content)
    elif detected == "kml":
        points = _parse_kml(content)
    else:
        points = _parse_nmea(content)

    if len(points) < 2:
        raise ValueError(
            f"{detected.upper()} track requires at least 2 points (got {len(points)})"
        )

    distance = sum(
        _haversine_m(a, b) for a, b in zip(points, points[1:], strict=False)
    )
    alts = [point["alt"] for point in points]
    return {
        "format": detected,
        "points": len(points),
        "distance_m": round(distance, 2),
        "alt_range": [round(min(alts), 3), round(max(alts), 3)],
        "start": dict(points[0]),
        "geometry": {
            "type": "LineString",
            "coordinates": [[point["lon"], point["lat"]] for point in points],
        },
        "track": points,
    }


# --------------------------------------------------------------------------- #
# Export API
# --------------------------------------------------------------------------- #
def _coerce_points(doc_or_points: Any) -> list[dict[str, float]]:
    if isinstance(doc_or_points, dict):
        raw = doc_or_points.get("track")
        if raw is None:
            geometry = doc_or_points.get("geometry")
            if isinstance(geometry, dict):
                coords = geometry.get("coordinates") or []
                points = []
                for coord in coords:
                    if not isinstance(coord, (list, tuple)) or len(coord) < 2:
                        raise ValueError("geometry coordinate must be [lon, lat]")
                    alt = coord[2] if len(coord) > 2 else 0.0
                    points.append(_make_point(coord[1], coord[0], alt, context="track"))
                return points
        doc_or_points = raw
    if not isinstance(doc_or_points, (list, tuple)):
        raise ValueError("track must be a list of points or a track document")
    points = []
    for idx, row in enumerate(doc_or_points):
        if not isinstance(row, dict):
            raise ValueError(f"track point {idx} must be an object")
        points.append(
            _make_point(row.get("lat"), row.get("lon"), row.get("alt", 0.0), context=f"track point {idx}")
        )
    return points


def _coord_text(point: dict[str, float]) -> str:
    return f"{point['lon']:.7f},{point['lat']:.7f},{point['alt']:.3f}"


def export_gpx(doc_or_points: Any, name: str = "track") -> str:
    """Serialize a track document or point list as GPX 1.1."""
    points = _coerce_points(doc_or_points)
    if not points:
        raise ValueError("track has no points")
    root = ET.Element("gpx", {"version": "1.1", "creator": "gnss-b210", "xmlns": _GPX_NS})
    trk = ET.SubElement(root, "trk")
    ET.SubElement(trk, "name").text = str(name)
    trkseg = ET.SubElement(trk, "trkseg")
    for point in points:
        el = ET.SubElement(
            trkseg,
            "trkpt",
            {"lat": f"{point['lat']:.7f}", "lon": f"{point['lon']:.7f}"},
        )
        ET.SubElement(el, "ele").text = f"{point['alt']:.3f}"
    ET.indent(root, space="  ")
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        + ET.tostring(root, encoding="unicode")
        + "\n"
    )


def _kml_style(parent: ET.Element, style_id: str, color: str, width: int) -> None:
    style = ET.SubElement(parent, "Style", {"id": style_id})
    line = ET.SubElement(style, "LineStyle")
    ET.SubElement(line, "color").text = color
    ET.SubElement(line, "width").text = str(width)
    icon = ET.SubElement(style, "IconStyle")
    ET.SubElement(icon, "color").text = color
    ET.SubElement(icon, "scale").text = "0.9"


def _kml_placemark_point(
    parent: ET.Element,
    name: str,
    point: dict[str, float],
    style_url: str,
    description: str | None = None,
) -> None:
    placemark = ET.SubElement(parent, "Placemark")
    ET.SubElement(placemark, "name").text = name
    if description:
        ET.SubElement(placemark, "description").text = description
    ET.SubElement(placemark, "styleUrl").text = style_url
    point_el = ET.SubElement(placemark, "Point")
    ET.SubElement(point_el, "coordinates").text = _coord_text(point)


def export_kml(doc_or_points: Any, name: str = "track") -> str:
    """Serialize a single track as a KML 2.2 LineString document."""
    points = _coerce_points(doc_or_points)
    if not points:
        raise ValueError("track has no points")
    root = ET.Element("kml", {"xmlns": _KML_NS})
    doc = ET.SubElement(root, "Document")
    ET.SubElement(doc, "name").text = str(name)
    _kml_style(doc, "track_style", "#ff5ee422", 3)
    placemark = ET.SubElement(doc, "Placemark")
    ET.SubElement(placemark, "name").text = str(name)
    ET.SubElement(placemark, "styleUrl").text = "#track_style"
    line = ET.SubElement(placemark, "LineString")
    ET.SubElement(line, "tessellate").text = "1"
    ET.SubElement(line, "altitudeMode").text = "clampToGround"
    ET.SubElement(line, "coordinates").text = " ".join(_coord_text(p) for p in points)
    _kml_placemark_point(doc, f"{name} start", points[0], "#track_style")
    if len(points) > 1:
        _kml_placemark_point(doc, f"{name} end", points[-1], "#track_style")
    ET.indent(root, space="  ")
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        + ET.tostring(root, encoding="unicode")
        + "\n"
    )


def _dual_rx_points(rows: Any) -> list[dict[str, float]]:
    if not isinstance(rows, list):
        return []
    points: list[dict[str, float]] = []
    for row in rows:
        if not isinstance(row, dict):
            continue
        try:
            lat = _finite_float(row.get("lat"), "lat")
            lon = _finite_float(row.get("lon"), "lon")
            alt = _finite_float(row.get("alt", 0.0) or 0.0, "alt")
        except ValueError:
            continue
        if not (-90.0 <= lat <= 90.0 and -180.0 <= lon <= 180.0):
            continue
        points.append(
            {
                "lat": _clean_zero(round(lat, 7)),
                "lon": _clean_zero(round(lon, 7)),
                "alt": _clean_zero(round(alt, 3)),
            }
        )
    return points


def export_dual_rx_kml(dual_rx_doc: dict[str, Any]) -> str:
    """Export a ``/api/v1/bench/dual-rx`` document as multi-track KML 2.2."""
    if not isinstance(dual_rx_doc, dict):
        raise ValueError("dual_rx_doc must be an object")
    if dual_rx_doc.get("available") is False:
        raise ValueError("dual-RX data is not available")
    tracks_raw = dual_rx_doc.get("tracks")
    if not isinstance(tracks_raw, dict):
        raise ValueError("dual-RX document has no tracks")

    tracks: dict[str, list[dict[str, float]]] = {
        key: _dual_rx_points(tracks_raw.get(key)) for key in DUAL_RX_STYLES
    }
    if not any(tracks.values()):
        raise ValueError("dual-RX document contains no track points")

    run_id = dual_rx_doc.get("run_id")
    generated = dual_rx_doc.get("generated_utc")
    root = ET.Element("kml", {"xmlns": _KML_NS})
    document = ET.SubElement(root, "Document")
    title = "GNSS Dual-RX Tracks"
    if run_id:
        title = f"{title} ({run_id})"
    ET.SubElement(document, "name").text = title
    summary_parts = []
    if generated:
        summary_parts.append(f"generated_utc: {generated}")
    counts = ", ".join(
        f"{key}={len(points)}" for key, points in tracks.items() if points
    )
    if counts:
        summary_parts.append(f"points: {counts}")
    ET.SubElement(document, "description").text = "; ".join(summary_parts)
    ET.SubElement(document, "open").text = "1"

    for key, (label, color, width) in DUAL_RX_STYLES.items():
        _kml_style(document, f"{key}_style", color, width)

    for key, (label, _color, _width) in DUAL_RX_STYLES.items():
        points = tracks[key]
        if not points:
            continue
        style_url = f"#{key}_style"
        if len(points) >= 2:
            placemark = ET.SubElement(document, "Placemark")
            ET.SubElement(placemark, "name").text = label
            ET.SubElement(placemark, "styleUrl").text = style_url
            line = ET.SubElement(placemark, "LineString")
            ET.SubElement(line, "tessellate").text = "1"
            ET.SubElement(line, "altitudeMode").text = "clampToGround"
            ET.SubElement(line, "coordinates").text = " ".join(
                _coord_text(point) for point in points
            )
        _kml_placemark_point(
            document,
            f"{label} start",
            points[0],
            style_url,
            description=f"{points[0]['lat']:.7f}, {points[0]['lon']:.7f}",
        )
        _kml_placemark_point(
            document,
            f"{label} end",
            points[-1],
            style_url,
            description=f"{points[-1]['lat']:.7f}, {points[-1]['lon']:.7f}",
        )

    ET.indent(root, space="  ")
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        + ET.tostring(root, encoding="unicode")
        + "\n"
    )
