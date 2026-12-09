"""The game shelf — a Geecoz-style diary layered on top of tracked sessions.

Tracking answers *how long* you played. The shelf answers everything else:
what you own, what you are playing, what is waiting in the backlog, what you
thought of it, and which game to play tonight.

Everything lives in ``library.json`` next to ``sessions.json``:

.. code-block:: json

    {
      "version": 1,
      "games": [
        {
          "id": "…", "name": "Elden Ring", "status": "completed",
          "rating": 4.5, "verdict": "They cooked", "review": "…",
          "review_spoiler": false, "platform": "PC",
          "genres": ["RPG"], "tags": ["soulslike"], "year": 2022,
          "steam_appid": "1245620", "steam_minutes": 6120,
          "favorite": false, "session_minutes": 90, "mood_tags": ["focused"],
          "released": "2022-02-25", "cover": "", "notes": "",
          "added": "…", "updated": "…"
        }
      ],
      "lists": [
        {"id": "…", "name": "Best of 2025", "ranked": true,
         "entries": [{"game_id": "…", "note": ""}], "updated": "…"}
      ]
    }

The format is deliberately forgiving: unknown fields are preserved, ratings are
snapped to half-stars, and a plain list (the pre-shelf export) is still read.
"""

from __future__ import annotations

import json
import os
import random
import re
import threading
import uuid
from collections import Counter
from datetime import date, datetime
from pathlib import Path
from typing import Any, Iterable

from .store import format_iso, parse_iso, utcnow

Record = dict[str, Any]

# Eight statuses, because "played" is not the whole story.
STATUSES: list[tuple[str, str]] = [
    ("playing", "Playing"),
    ("played", "Played"),
    ("completed", "Completed"),
    ("shelved", "Shelved"),
    ("dropped", "Dropped"),
    ("retired", "Retired"),
    ("backlog", "Backlog"),
    ("wishlist", "Wishlist"),
]
STATUS_LABELS = dict(STATUSES)
STATUS_ORDER = {key: index for index, (key, _label) in enumerate(STATUSES)}
STATUS_ALIASES = {
    "in progress": "playing",
    "currently playing": "playing",
    "done": "completed",
    "finished": "completed",
    "beaten": "completed",
    "paused": "shelved",
    "on hold": "shelved",
    "abandoned": "dropped",
    "quit": "dropped",
    "want to play": "backlog",
    "owned": "backlog",
    "up next": "backlog",
    "wish": "wishlist",
}

PLATFORMS = ["PC", "PlayStation", "Xbox", "Nintendo Switch", "Retro", "Mobile", "Other"]

# What "Pick for me" calls a mood, and the words it looks for on a game.
MOODS: dict[str, list[str]] = {
    "anything": [],
    "focused": ["focused", "focus", "strategy", "puzzle", "tactical", "soulslike", "roguelike", "sim"],
    "relaxed": ["relaxed", "cozy", "chill", "farming", "life sim", "puzzle", "sandbox", "casual"],
    "story": ["story", "narrative", "rpg", "adventure", "cinematic", "walking sim", "visual novel"],
    "challenge": ["challenge", "difficult", "soulslike", "roguelike", "competitive", "hardcore", "action"],
    "social": ["social", "co-op", "coop", "multiplayer", "party", "mmo", "competitive"],
    "spooky": ["horror", "spooky", "survival horror", "atmospheric", "dark"],
    "short": ["short", "indie", "bite-sized", "arcade", "puzzle"],
}

MOOD_LABELS = {
    "anything": "Anything",
    "focused": "Focused",
    "relaxed": "Relaxed",
    "story": "Story night",
    "challenge": "Challenge me",
    "social": "Social",
    "spooky": "Something spooky",
    "short": "Short & sweet",
}

BADGES: list[tuple[str, str, str]] = [
    ("collector", "Collector", "10 games on the shelf"),
    ("curator", "Curator", "25 games on the shelf"),
    ("critic", "Critic", "10 reviews written"),
    ("completionist", "Completionist", "10 games completed"),
    ("marathon", "Marathon", "A 4-hour session"),
    ("explorer", "Explorer", "3 platforms tracked"),
    ("tastemaker", "Tastemaker", "5 games rated 4.5+"),
    ("centurion", "Centurion", "100 tracked hours"),
]

_PLAIN_LIST = re.compile(r"[,;\n]")
_DATE_RE = re.compile(r"^(\d{4})(?:-(\d{2})(?:-(\d{2}))?)?$")


# ---------------------------------------------------------------- normalizers
def _text(value: Any) -> str:
    return str(value).strip() if value is not None else ""


def _flag(value: Any) -> bool:
    if isinstance(value, bool):
        return value
    return str(value).strip().lower() in {"1", "true", "yes", "y", "on"}


def as_list(value: Any) -> list[str]:
    """A comma/semicolon/newline separated string or a real list → clean list."""
    if value is None:
        return []
    if isinstance(value, str):
        parts = _PLAIN_LIST.split(value)
    elif isinstance(value, (list, tuple, set)):
        parts = [str(part) for part in value]
    else:
        parts = [str(value)]
    seen: set[str] = set()
    result: list[str] = []
    for part in parts:
        item = part.strip()
        if item and item.casefold() not in seen:
            seen.add(item.casefold())
            result.append(item)
    return result


def normalize_rating(value: Any) -> float:
    """0 (unrated) or a half-star between 0.5 and 5."""
    try:
        number = float(value)
    except (TypeError, ValueError):
        return 0.0
    number = max(0.0, min(5.0, number))
    return round(number * 2) / 2


def normalize_status(value: Any) -> str:
    text = _text(value).lower()
    text = STATUS_ALIASES.get(text, text)
    return text if text in STATUS_LABELS else "backlog"


def normalize_platform(value: Any) -> str:
    text = _text(value)
    if not text:
        return "PC"
    for platform in PLATFORMS:
        if platform.casefold() == text.casefold():
            return platform
    return text


def normalize_date(value: Any) -> str:
    """``YYYY`` / ``YYYY-MM`` / ``YYYY-MM-DD`` → an ISO date string, or ``""``."""
    text = _text(value)
    if not text:
        return ""
    match = _DATE_RE.match(text)
    if not match:
        try:
            return parse_iso(text).date().isoformat()
        except Exception:
            return ""
    year = int(match.group(1))
    month = int(match.group(2) or 1)
    day = int(match.group(3) or 1)
    try:
        return date(year, month, day).isoformat()
    except ValueError:
        return ""


def normalize_game(raw: Any) -> Record:
    """Validate one shelf entry. Extra fields written by another client survive."""
    if not isinstance(raw, dict):
        raise ValueError("game must be an object")
    record: Record = dict(raw)
    name = _text(record.get("name") or record.get("game"))
    if not name:
        raise ValueError("game name is required")
    record["id"] = _text(record.get("id")) or uuid.uuid4().hex
    record["name"] = name
    record["status"] = normalize_status(record.get("status"))
    record["rating"] = normalize_rating(record.get("rating"))
    record["verdict"] = _text(record.get("verdict"))
    record["review"] = str(record.get("review") or "")
    record["review_spoiler"] = _flag(record.get("review_spoiler") or record.get("spoiler"))
    record["platform"] = normalize_platform(record.get("platform"))
    record["genres"] = as_list(record.get("genres") or record.get("genre"))
    record["tags"] = as_list(record.get("tags"))
    record["mood_tags"] = as_list(record.get("mood_tags") or record.get("moods"))
    record["year"] = _year(record.get("year"))
    record["released"] = normalize_date(record.get("released") or record.get("release_date"))
    record["steam_appid"] = _text(record.get("steam_appid"))
    record["steam_minutes"] = max(0, _int(record.get("steam_minutes"), 0))
    record["favorite"] = _flag(record.get("favorite"))
    record["session_minutes"] = max(0, _int(record.get("session_minutes"), 0))
    record["cover"] = _text(record.get("cover"))
    record["notes"] = str(record.get("notes") or "")
    record["source"] = _text(record.get("source")) or "manual"
    record["pace"] = _text(record.get("pace"))
    record["effort"] = _text(record.get("effort"))
    record["tone"] = _text(record.get("tone"))
    record["focus"] = _text(record.get("focus"))
    record["added"] = _text(record.get("added")) or format_iso(utcnow())
    record["updated"] = _text(record.get("updated")) or format_iso(utcnow())
    if record.get("deleted"):
        record["deleted"] = True
    else:
        record.pop("deleted", None)
    return record


def _int(value: Any, default: int = 0) -> int:
    try:
        return int(float(value))
    except (TypeError, ValueError):
        return default


def _year(value: Any) -> int | None:
    number = _int(value, 0)
    return number if 1900 <= number <= 2200 else None


def normalize_list(raw: Any) -> Record:
    if not isinstance(raw, dict):
        raise ValueError("list must be an object")
    record: Record = dict(raw)
    record["id"] = _text(record.get("id")) or uuid.uuid4().hex
    record["name"] = _text(record.get("name")) or "Untitled list"
    record["ranked"] = _flag(record.get("ranked"))
    entries: list[dict] = []
    seen: set[str] = set()
    for item in record.get("entries") or []:
        if isinstance(item, str):
            item = {"game_id": item, "note": ""}
        if not isinstance(item, dict):
            continue
        game_id = _text(item.get("game_id") or item.get("id"))
        if not game_id or game_id in seen:
            continue
        seen.add(game_id)
        entries.append({"game_id": game_id, "note": str(item.get("note") or "")})
    record["entries"] = entries
    record["updated"] = _text(record.get("updated")) or format_iso(utcnow())
    if record.get("deleted"):
        record["deleted"] = True
    else:
        record.pop("deleted", None)
    return record


# --------------------------------------------------------------------- store
class LibraryStore:
    """``library.json``: a shelf of games plus user-made lists."""

    def __init__(self, path: Path, log=None) -> None:
        self.path = path
        self.log = log
        self._lock = threading.RLock()

    # ------------------------------------------------------------------ reads
    def _read_unlocked(self) -> Record:
        empty = {"version": 1, "games": [], "lists": []}
        if not self.path.exists():
            return empty
        try:
            data = json.loads(self.path.read_text(encoding="utf-8"))
        except (OSError, ValueError) as exc:
            if self.log:
                self.log.error("library.json unreadable (%s); starting empty", exc)
            return empty
        if isinstance(data, list):  # a pre-shelf library export
            data = {"games": data}
        if not isinstance(data, dict):
            return empty
        result = {
            "version": 1,
            "games": [],
            "lists": [],
        }
        for raw in data.get("games") or []:
            try:
                result["games"].append(normalize_game(raw))
            except Exception as exc:
                if self.log:
                    self.log.warning("skipping malformed shelf entry %r: %s", raw, exc)
        for raw in data.get("lists") or []:
            try:
                result["lists"].append(normalize_list(raw))
            except Exception as exc:
                if self.log:
                    self.log.warning("skipping malformed list %r: %s", raw, exc)
        return result

    def payload(self) -> Record:
        """The full document, tombstones included (used by sync and export)."""
        with self._lock:
            return self._read_unlocked()

    def games(self, include_deleted: bool = False) -> list[Record]:
        data = self.payload()
        return [game for game in data["games"] if include_deleted or not game.get("deleted")]

    def lists(self, include_deleted: bool = False) -> list[Record]:
        data = self.payload()
        return [item for item in data["lists"] if include_deleted or not item.get("deleted")]

    def get(self, game_id: str) -> Record | None:
        for game in self.games(include_deleted=True):
            if game["id"] == game_id:
                return game if not game.get("deleted") else None
        return None

    def find(self, name: str) -> Record | None:
        needle = _text(name).casefold()
        if not needle:
            return None
        for game in self.games():
            if game["name"].casefold() == needle:
                return game
        return None

    def get_list(self, list_id: str) -> Record | None:
        for item in self.lists(include_deleted=True):
            if item["id"] == list_id:
                return item if not item.get("deleted") else None
        return None

    # ----------------------------------------------------------------- writes
    def _write_unlocked(self, data: Record) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        ordered = {
            "version": 1,
            "games": sorted(data.get("games") or [], key=lambda game: (game.get("name", "").casefold(), game["id"])),
            "lists": sorted(data.get("lists") or [], key=lambda item: (item.get("name", "").casefold(), item["id"])),
        }
        payload = json.dumps(ordered, indent=2, ensure_ascii=False) + "\n"
        tmp = self.path.with_name(self.path.name + ".tmp")
        with open(tmp, "w", encoding="utf-8", newline="\n") as handle:
            handle.write(payload)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(tmp, self.path)

    def upsert(self, raw: Record) -> Record:
        """Insert or update one game. ``id``/exact name matches are updated."""
        supplied_id = _text(raw.get("id")) if isinstance(raw, dict) else ""
        clean = normalize_game(raw)
        with self._lock:
            data = self._read_unlocked()
            existing: Record | None = None
            for game in data["games"]:
                if supplied_id and game["id"] == supplied_id:
                    existing = game
                    break
                if not supplied_id and game["name"].casefold() == clean["name"].casefold() and (
                    game.get("platform") or "PC"
                ).casefold() == (clean.get("platform") or "PC").casefold():
                    existing = game
                    break
            if existing is not None:
                clean["id"] = existing["id"]
                clean["added"] = existing.get("added") or clean["added"]
                clean["updated"] = format_iso(utcnow())
                data["games"] = [game for game in data["games"] if game["id"] != clean["id"]]
            else:
                clean["updated"] = format_iso(utcnow())
                data["games"] = [game for game in data["games"] if game["id"] != clean["id"]]
            data["games"].append(clean)
            self._write_unlocked(data)
        return clean

    def ensure_game(self, name: str, status: str = "backlog", source: str = "auto", **extra) -> Record:
        """Create a game if it is not on the shelf yet; never overwrite a status."""
        name = _text(name)
        if not name:
            raise ValueError("game name is required")
        with self._lock:
            existing = self.find(name)
            if existing is not None:
                if status == "playing" and existing.get("status") in ("backlog", "wishlist"):
                    existing = dict(existing)
                    existing["status"] = "playing"
                    existing["updated"] = format_iso(utcnow())
                    self.upsert(existing)
                return existing
            # A game removed from the shelf is a tombstone. Do not silently
            # resurrect it just because it ran again; an explicit Add game can.
            for game in self.games(include_deleted=True):
                if game.get("deleted") and game["name"].casefold() == name.casefold():
                    return game
        return self.upsert({"name": name, "status": status, "source": source, **extra})

    def update(self, game_id: str, **fields) -> Record | None:
        game = self.get(game_id)
        if game is None:
            return None
        game = dict(game)
        game.update(fields)
        return self.upsert(game)

    def set_status(self, game_id: str, status: str) -> Record | None:
        return self.update(game_id, status=normalize_status(status))

    def rate(self, game_id: str, rating: float) -> Record | None:
        return self.update(game_id, rating=normalize_rating(rating))

    def remove_game(self, game_id: str) -> bool:
        """Tombstone a game (so a sync cannot bring it back) and drop it from lists."""
        with self._lock:
            data = self._read_unlocked()
            found = False
            for game in data["games"]:
                if game["id"] == game_id and not game.get("deleted"):
                    game["deleted"] = True
                    game["updated"] = format_iso(utcnow())
                    found = True
            if not found:
                return False
            for item in data["lists"]:
                item["entries"] = [entry for entry in item["entries"] if entry.get("game_id") != game_id]
                item["updated"] = format_iso(utcnow())
            self._write_unlocked(data)
        return True

    # ------------------------------------------------------------------- lists
    def save_list(self, raw: Record) -> Record:
        clean = normalize_list(raw)
        with self._lock:
            data = self._read_unlocked()
            existing = next((item for item in data["lists"] if item["id"] == clean["id"]), None)
            if existing is not None:
                clean["id"] = existing["id"]
            clean["updated"] = format_iso(utcnow())
            data["lists"] = [item for item in data["lists"] if item["id"] != clean["id"]]
            data["lists"].append(clean)
            self._write_unlocked(data)
        return clean

    def remove_list(self, list_id: str) -> bool:
        with self._lock:
            data = self._read_unlocked()
            for item in data["lists"]:
                if item["id"] == list_id and not item.get("deleted"):
                    item["deleted"] = True
                    item["updated"] = format_iso(utcnow())
                    self._write_unlocked(data)
                    return True
        return False

    def add_to_list(self, list_id: str, game_id: str, note: str = "") -> bool:
        with self._lock:
            data = self._read_unlocked()
            for item in data["lists"]:
                if item["id"] != list_id or item.get("deleted"):
                    continue
                if any(entry.get("game_id") == game_id for entry in item["entries"]):
                    return False
                item["entries"].append({"game_id": game_id, "note": note})
                item["updated"] = format_iso(utcnow())
                self._write_unlocked(data)
                return True
        return False

    # ------------------------------------------------------------------- merge
    def merge(self, remote: Any) -> bool:
        """Union a remote document in. Newer ``updated`` wins; tombstones stick."""
        if isinstance(remote, list):
            remote = {"games": remote, "lists": []}
        if not isinstance(remote, dict):
            return False
        with self._lock:
            local = self._read_unlocked()
            changed = False
            for key, normalizer in (("games", normalize_game), ("lists", normalize_list)):
                by_id = {item["id"]: item for item in local[key]}
                for raw in remote.get(key) or []:
                    try:
                        incoming = normalizer(raw)
                    except Exception as exc:
                        if self.log:
                            self.log.warning("ignoring malformed remote %s %r: %s", key, raw, exc)
                        continue
                    current = by_id.get(incoming["id"])
                    if current is None:
                        by_id[incoming["id"]] = incoming
                        changed = True
                        continue
                    winner = _newer(current, incoming)
                    if winner != current:
                        by_id[incoming["id"]] = winner
                        changed = True
                local[key] = list(by_id.values())
            if changed:
                self._write_unlocked(local)
            return changed

    def canonical(self) -> str | None:
        try:
            data = self.payload()
            cleaned = {
                "games": sorted((normalize_game(game) for game in data["games"]), key=lambda game: game["id"]),
                "lists": sorted((normalize_list(item) for item in data["lists"]), key=lambda item: item["id"]),
            }
            return json.dumps(cleaned, sort_keys=True, ensure_ascii=False)
        except Exception:
            return None


def _newer(current: Record, incoming: Record) -> Record:
    """A tombstone beats a live copy; otherwise the newer ``updated`` wins."""
    if bool(current.get("deleted")) != bool(incoming.get("deleted")):
        return incoming if incoming.get("deleted") else current
    try:
        if parse_iso(incoming.get("updated", "")) >= parse_iso(current.get("updated", "")):
            return incoming
    except Exception:
        pass
    return current


# ------------------------------------------------------------------ live data
def tracked_stats(records: Iterable[Record]) -> dict[str, Record]:
    """Per-game totals from sessions: seconds, sessions, last played, avg."""
    totals: dict[str, Record] = {}
    for record in records:
        if record.get("deleted"):
            continue
        game = _text(record.get("game")) or "Unknown game"
        seconds = max(0, _int(record.get("duration"), 0))
        entry = totals.setdefault(game, {"seconds": 0, "sessions": 0, "last_played": ""})
        entry["seconds"] += seconds
        entry["sessions"] += 1
        start = _text(record.get("start"))
        if start > entry["last_played"]:
            entry["last_played"] = start
    for entry in totals.values():
        entry["avg_seconds"] = entry["seconds"] // max(1, entry["sessions"])
    return totals


def shelf_stats(
    games: Iterable[Record],
    records: Iterable[Record],
    live_names: Iterable[str] | None = None,
) -> Record:
    """Counts, ratings, completion, badges and the numbers on the profile card."""
    games = [game for game in games if not game.get("deleted")]
    records = list(records)
    tracked = tracked_stats(records)
    live = {name.casefold() for name in (live_names or [])}
    by_status = Counter(game.get("status", "backlog") for game in games)
    rated = [game for game in games if float(game.get("rating") or 0) > 0]
    favorites = [game for game in games if game.get("favorite")]
    reviewed = [game for game in games if str(game.get("review") or "").strip()]
    platforms = Counter(game.get("platform") or "PC" for game in games)
    genres = Counter(genre for game in games for genre in game.get("genres") or [])
    total_tracked = sum(entry["seconds"] for entry in tracked.values())
    longest_session = 0
    for record in records:
        if record.get("deleted"):
            continue
        duration = max(0, _int(record.get("duration"), 0))
        if duration > longest_session:
            longest_session = duration

    finished = by_status.get("completed", 0)
    ended = finished + by_status.get("played", 0) + by_status.get("shelved", 0) + by_status.get(
        "dropped", 0
    ) + by_status.get("retired", 0)
    completion_rate = (finished / ended * 100) if ended else 0.0
    top_rated = sorted(rated, key=lambda game: (-float(game["rating"]), game["name"].casefold()))[:5]
    most_played = sorted(
        tracked.items(), key=lambda pair: pair[1]["seconds"], reverse=True
    )[:5]

    stats: Record = {
        "total": len(games),
        "by_status": dict(by_status),
        "rated": len(rated),
        "average_rating": (sum(float(game["rating"]) for game in rated) / len(rated)) if rated else 0.0,
        "favorites": len(favorites),
        "reviewed": len(reviewed),
        "completion_rate": completion_rate,
        "completed": finished,
        "platforms": dict(platforms),
        "genres": dict(genres.most_common(8)),
        "total_tracked_seconds": total_tracked,
        "longest_session": longest_session,
        "most_played": most_played,
        "top_rated": top_rated,
        "live": sorted(live),
        "badges": [],
        "level": 1,
        "xp": 0,
        "xp_to_next": 100,
    }
    stats["badges"] = [key for key, _label, _rule in BADGES if _earned(key, stats)]
    xp = (
        len(games) * 10
        + len(reviewed) * 20
        + finished * 30
        + int(total_tracked // 3600) * 2
        + len(rated) * 5
    )
    stats["xp"] = xp
    stats["level"] = 1 + xp // 250
    stats["xp_to_next"] = 250 - (xp % 250)
    return stats


def _earned(key: str, stats: Record) -> bool:
    if key == "collector":
        return stats["total"] >= 10
    if key == "curator":
        return stats["total"] >= 25
    if key == "critic":
        return stats["reviewed"] >= 10
    if key == "completionist":
        return stats["completed"] >= 10
    if key == "marathon":
        return stats["longest_session"] >= 4 * 3600
    if key == "explorer":
        return len(stats["platforms"]) >= 3
    if key == "tastemaker":
        return sum(1 for game in stats["top_rated"] if float(game.get("rating") or 0) >= 4.5) >= 5
    if key == "centurion":
        return stats["total_tracked_seconds"] >= 100 * 3600
    return False


def badge_labels(keys: Iterable[str]) -> list[tuple[str, str, str]]:
    wanted = set(keys)
    return [(key, label, rule) for key, label, rule in BADGES if key in wanted]


def all_badges() -> list[tuple[str, str, str]]:
    return list(BADGES)


# ------------------------------------------------------------- pick for me
def _game_text(game: Record) -> str:
    parts = [
        game.get("name", ""),
        " ".join(game.get("genres") or []),
        " ".join(game.get("tags") or []),
        " ".join(game.get("mood_tags") or []),
        game.get("pace", ""),
        game.get("effort", ""),
        game.get("tone", ""),
        game.get("focus", ""),
    ]
    return " ".join(parts).casefold()


def pick_game(
    games: Iterable[Record],
    records: Iterable[Record],
    mood: str = "anything",
    minutes: int = 0,
    rng: random.Random | None = None,
) -> tuple[Record | None, str]:
    """Choose one owned game from the backlog (falling back to playing/shelved).

    Returns ``(game, reason)``. A small weighted random among the best few keeps
    pressing the button interesting, the way Geecoz's picker does.
    """
    rng = rng or random.Random()
    games = [game for game in games if not game.get("deleted")]
    tracked = tracked_stats(records)
    mood_words = MOODS.get(mood, [])
    primary = [game for game in games if game.get("status") == "backlog"]
    if not primary:
        primary = [game for game in games if game.get("status") in ("playing", "shelved", "played")]
    if not primary:
        primary = [game for game in games if game.get("status") not in ("wishlist", "dropped", "retired")]
    if not primary:
        return None, "Add a game to your backlog first — the shelf has nothing to pick from."

    scored: list[tuple[float, Record, list[str]]] = []
    for game in primary:
        score = 1.0
        reasons: list[str] = []
        if game.get("favorite"):
            score += 3.0
            reasons.append("a favourite")
        rating = float(game.get("rating") or 0)
        if rating:
            score += rating * 0.5
            if rating >= 4.5:
                reasons.append(f"you rated it {rating:g}★")
        text = _game_text(game)
        matches = [word for word in mood_words if word in text]
        if matches:
            score += 2.0 + min(1.0, 0.25 * len(matches))
            reasons.append(f"fits a {MOOD_LABELS.get(mood, mood).lower()} mood")
        typical = _int(game.get("session_minutes"), 0)
        if not typical:
            stats = tracked.get(game.get("name", ""))
            typical = (_int(stats.get("avg_seconds"), 0) // 60) if stats else 0
        if minutes and typical:
            if typical <= minutes:
                score += 2.0
                reasons.append(f"fits {typical} minutes")
            else:
                score -= min(3.0, (typical - minutes) / 30)
        if game.get("status") == "playing":
            score += 0.8
            reasons.append("already in progress")
        stats = tracked.get(game.get("name", ""))
        last = _text((stats or {}).get("last_played"))
        if last:
            try:
                days = (utcnow() - parse_iso(last)).days
                if days >= 14:
                    score += 0.8
                    reasons.append(f"untouched for {days} days")
            except Exception:
                pass
        if game.get("session_minutes"):
            reasons.append(f"~{game['session_minutes']}m sessions")
        score += rng.random() * 0.6
        scored.append((score, game, reasons))

    scored.sort(key=lambda triple: triple[0], reverse=True)
    pool = scored[: min(3, len(scored))]
    score, game, reasons = rng.choice(pool)
    if game.get("status") == "backlog":
        reasons.insert(0, "picked from your backlog")
    reason = " · ".join(dict.fromkeys(reasons)) or "it was next on the shelf"
    return game, reason


def rating_stars(rating: float) -> str:
    """``3.5`` → ``★★★½`` for the shelf rows."""
    rating = normalize_rating(rating)
    full = int(rating)
    half = 1 if rating - full >= 0.5 else 0
    empty = 5 - full - half
    return "★" * full + ("½" if half else "") + "☆" * empty


# -------------------------------------------------------------- month recap
def month_bounds(year: int, month: int) -> tuple[date, date]:
    start = date(year, month, 1)
    end = date(year + (month == 12), 1 if month == 12 else month + 1, 1)
    return start, end


def month_records(records: Iterable[Record], year: int, month: int) -> list[Record]:
    start, end = month_bounds(year, month)
    start_dt = datetime.combine(start, datetime.min.time(), tzinfo=datetime.now().astimezone().tzinfo)
    end_dt = datetime.combine(end, datetime.min.time(), tzinfo=datetime.now().astimezone().tzinfo)
    found: list[Record] = []
    for record in records:
        if record.get("deleted"):
            continue
        try:
            rec_start = parse_iso(record["start"]).astimezone()
            rec_end = parse_iso(record["end"]).astimezone()
        except Exception:
            continue
        if rec_start < end_dt and rec_end > start_dt:
            found.append(record)
    return found
