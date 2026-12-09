"""Steam Store catalogue access — discovery without shipping a 200k-game DB.

Geecoz searches a huge catalogue. We get the same thing from Steam's public
endpoints: no API key, no account, and the cover art is the exact library
capsule the shelf already knows how to display.

Everything here is best-effort: a network failure returns an empty result and
the rest of the app keeps working offline.
"""

from __future__ import annotations

import re
from datetime import datetime
from functools import lru_cache
from typing import Any

import requests

USER_AGENT = "GameHours/1.0 (+steam-store)"
SEARCH_URL = "https://store.steampowered.com/api/storesearch/"
DETAILS_URL = "https://store.steampowered.com/api/appdetails"
STORE_PAGE = "https://store.steampowered.com/app/{appid}/"

_session = requests.Session()
_session.headers.update({"User-Agent": USER_AGENT, "Accept": "application/json"})


def cover_url(appid: str | int) -> str:
    """Vertical Steam library capsule, the cover the shelf uses."""
    appid = str(appid).strip()
    if not appid.isdigit():
        return ""
    return f"https://cdn.cloudflare.steamstatic.com/steam/apps/{appid}/library_600x900.jpg"


def header_url(appid: str | int) -> str:
    appid = str(appid).strip()
    if not appid.isdigit():
        return ""
    return f"https://cdn.cloudflare.steamstatic.com/steam/apps/{appid}/header.jpg"


def store_page(appid: str | int) -> str:
    return STORE_PAGE.format(appid=str(appid).strip())


def _price(item: dict) -> str:
    price = item.get("price") or {}
    if not isinstance(price, dict):
        return ""
    if price.get("final") in (None, 0) and not price.get("initial"):
        return "Free"
    if price.get("final_formatted"):
        return str(price["final_formatted"])
    if price.get("final") is not None:
        return f"{int(price['final']) / 100:.2f}"
    return ""


def search(term: str, limit: int = 24) -> list[dict[str, Any]]:
    """Search the Steam Store. Returns simple dicts ready for the Discover UI."""
    term = str(term).strip()
    if not term:
        return []
    try:
        response = _session.get(
            SEARCH_URL,
            params={"term": term, "cc": "us", "l": "en"},
            timeout=12,
        )
        response.raise_for_status()
        payload = response.json() or {}
    except Exception:
        return []
    results: list[dict[str, Any]] = []
    for item in payload.get("items") or []:
        if not isinstance(item, dict):
            continue
        appid = str(item.get("id") or "").strip()
        if not appid.isdigit():
            continue
        name = str(item.get("name") or "").strip()
        if not name:
            continue
        platforms = item.get("platforms") or {}
        results.append(
            {
                "appid": appid,
                "name": name,
                "price": _price(item),
                "cover": cover_url(appid),
                "tiny_image": str(item.get("tiny_image") or ""),
                "metascore": item.get("metascore") or "",
                "windows": bool(platforms.get("windows")),
                "platforms": platforms,
            }
        )
        if len(results) >= limit:
            break
    return results


def _clean_release(text: str) -> str:
    text = str(text or "").strip()
    if not text:
        return ""
    match = re.search(r"(\d{4})-(\d{1,2})-(\d{1,2})", text)
    if match:
        return f"{int(match.group(1)):04d}-{int(match.group(2)):02d}-{int(match.group(3)):02d}"
    for fmt in ("%d %b, %Y", "%d %B, %Y", "%b %d, %Y", "%B %d, %Y", "%d %b %Y", "%b %d %Y"):
        try:
            return datetime.strptime(text, fmt).date().isoformat()
        except ValueError:
            continue
    quarter = re.search(r"Q([1-4])\s*(\d{4})", text, re.I)
    if quarter:
        month = (int(quarter.group(1)) - 1) * 3 + 1
        return f"{int(quarter.group(2)):04d}-{month:02d}-01"
    match = re.search(r"(\d{4})", text)
    if match:
        return f"{int(match.group(1)):04d}-01-01"
    return ""


@lru_cache(maxsize=512)
def details(appid: str | int) -> dict[str, Any]:
    """Full app metadata (genres, release date, trailer, description)."""
    appid = str(appid).strip()
    if not appid.isdigit():
        return {}
    try:
        response = _session.get(
            DETAILS_URL,
            params={"appids": appid, "cc": "us", "l": "en"},
            timeout=12,
        )
        response.raise_for_status()
        payload = response.json() or {}
    except Exception:
        return {}
    entry = payload.get(appid) or {}
    if not isinstance(entry, dict) or not entry.get("success"):
        return {}
    data = entry.get("data") or {}
    if not isinstance(data, dict):
        return {}
    genres = [
        str(genre.get("description"))
        for genre in data.get("genres") or []
        if isinstance(genre, dict) and genre.get("description")
    ]
    movies = []
    for movie in data.get("movies") or []:
        if not isinstance(movie, dict):
            continue
        webm = (movie.get("webm") or {}).get("max") or (movie.get("webm") or {}).get("480")
        mp4 = (movie.get("mp4") or {}).get("max") or (movie.get("mp4") or {}).get("480")
        movies.append(
            {
                "name": str(movie.get("name") or "Trailer"),
                "thumbnail": str(movie.get("thumbnail") or ""),
                "webm": str(webm or ""),
                "mp4": str(mp4 or ""),
            }
        )
    platforms = data.get("platforms") or {}
    return {
        "appid": appid,
        "name": str(data.get("name") or ""),
        "description": str(data.get("short_description") or ""),
        "genres": genres,
        "year": _clean_release((data.get("release_date") or {}).get("date", ""))[:4] or "",
        "released": _clean_release((data.get("release_date") or {}).get("date", "")),
        "coming_soon": bool((data.get("release_date") or {}).get("coming_soon")),
        "cover": cover_url(appid),
        "header": str(data.get("header_image") or header_url(appid)),
        "movies": movies,
        "windows": bool(platforms.get("windows")),
        "mac": bool(platforms.get("mac")),
        "linux": bool(platforms.get("linux")),
        "developers": [str(item) for item in data.get("developers") or []],
        "publishers": [str(item) for item in data.get("publishers") or []],
        "store_page": store_page(appid),
    }


def lookup(name: str) -> dict[str, Any]:
    """Search by name and return the first hit's details (cover, genres, year)."""
    for hit in search(name, limit=8):
        info = details(hit["appid"])
        if info:
            return info
    return {}
