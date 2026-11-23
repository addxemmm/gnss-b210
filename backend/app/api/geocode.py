from __future__ import annotations

import json
import urllib.parse
import urllib.request

from fastapi import APIRouter, Query

router = APIRouter(prefix="/api/v1", tags=["geocode"])


@router.get("/geocode")
def geocode(q: str = Query(min_length=2, max_length=120), limit: int = 6) -> dict:
    """Forward geocoding via Nominatim (free, low-rate, needs a UA)."""
    limit = max(1, min(limit, 10))
    url = (
        "https://nominatim.openstreetmap.org/search?"
        + urllib.parse.urlencode(
            {"format": "jsonv2", "limit": limit, "q": q, "addressdetails": 0}
        )
    )
    request = urllib.request.Request(
        url,
        headers={
            "User-Agent": "gnss-b210-local/0.1 (personal local simulator)",
            "Accept": "application/json",
        },
    )
    try:
        with urllib.request.urlopen(request, timeout=10) as response:
            raw = json.loads(response.read().decode("utf-8", errors="replace"))
    except Exception as exc:  # network / rate limit
        return {"items": [], "error": str(exc)}
    items = [
        {
            "name": item.get("display_name", ""),
            "lat": float(item["lat"]),
            "lon": float(item["lon"]),
            "type": item.get("type", ""),
        }
        for item in raw
        if item.get("lat") and item.get("lon")
    ]
    return {"items": items}
