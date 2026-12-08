"""sessions.json — the ledger shared with the web dashboard.

Rules that keep both writers safe:
* merging is a union by ``id``; nothing local is dropped because a remote copy
  does not know about it yet (and vice versa);
* a tombstone (``"deleted": true``) always wins over a live copy, so deletions
  stick and are not resurrected by the next sync;
* fields this app does not understand are preserved verbatim;
* every write goes through a temp file and ``os.replace`` so a crash mid-save
  cannot truncate the ledger.
"""

from __future__ import annotations

import json
import os
import shutil
import threading
import uuid
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterable

Record = dict[str, Any]


def utcnow() -> datetime:
    return datetime.now(timezone.utc)


def parse_iso(value: str) -> datetime:
    """Parse ISO 8601, accepting both ``Z`` and ``+00:00``."""
    text = str(value).strip()
    if text.endswith("Z") or text.endswith("z"):
        text = text[:-1] + "+00:00"
    moment = datetime.fromisoformat(text)
    if moment.tzinfo is None:  # a timestamp without a zone is taken as UTC
        moment = moment.replace(tzinfo=timezone.utc)
    return moment.astimezone(timezone.utc)


def format_iso(moment: datetime) -> str:
    return moment.astimezone(timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")


def normalize(raw: Any) -> Record:
    """Validate one record and recompute ``duration`` from start/end."""
    if not isinstance(raw, dict):
        raise ValueError("session must be an object")
    record: Record = dict(raw)  # keep unknown fields the web dashboard added
    if record.get("id") in (None, ""):
        record["id"] = uuid.uuid4().hex
    record["id"] = str(record["id"])
    record["game"] = str(record.get("game") or "Unknown game")
    start = parse_iso(record["start"])
    end = parse_iso(record["end"])
    if end < start:  # tolerate a clock skew rather than dropping the session
        start, end = end, start
    record["start"] = format_iso(start)
    record["end"] = format_iso(end)
    record["duration"] = max(0, int((end - start).total_seconds()))
    if record.get("deleted"):
        record["deleted"] = True
    else:
        record.pop("deleted", None)
    return record


def _end_key(record: Record) -> str:
    try:
        return str(parse_iso(record["end"]).timestamp())
    except Exception:
        return ""


def _preferred(current: Record, incoming: Record) -> Record:
    """Tombstones beat live copies; otherwise the later end wins."""
    if bool(current.get("deleted")) != bool(incoming.get("deleted")):
        return incoming if incoming.get("deleted") else current
    if _end_key(incoming) >= _end_key(current):
        return incoming
    return current


def _canonical(records: Iterable[Record]) -> str | None:
    """Stable text used to decide whether a push would change anything."""
    try:
        normalized = sorted((normalize(r) for r in records), key=lambda r: r["id"])
    except Exception:
        return None  # malformed input: never claim "identical"
    return json.dumps(normalized, sort_keys=True, ensure_ascii=False)


class SessionStore:
    def __init__(self, path: Path, log=None) -> None:
        self.path = path
        self.log = log
        self._lock = threading.RLock()

    # ------------------------------------------------------------------ reads
    def load(self) -> list[Record]:
        with self._lock:
            return self._load_unlocked()

    def _load_unlocked(self) -> list[Record]:
        if not self.path.exists():
            return []
        try:
            data = json.loads(self.path.read_text(encoding="utf-8"))
        except (OSError, ValueError) as exc:
            # Keep the broken file for the user; never overwrite it blind.
            backup = self.path.with_name(f"sessions.corrupt-{int(utcnow().timestamp())}.json")
            try:
                shutil.copy2(self.path, backup)
            except OSError:
                backup = None
            if self.log:
                self.log.error("sessions.json unreadable (%s); backed up to %s", exc, backup)
            return []
        if isinstance(data, dict):  # tolerate an envelope, but do not rewrite it
            data = data.get("sessions", [])
        if not isinstance(data, list):
            if self.log:
                self.log.error("sessions.json is not a list; ignoring it this run")
            return []
        records: list[Record] = []
        for raw in data:
            try:
                records.append(normalize(raw))
            except Exception as exc:
                if self.log:
                    self.log.warning("skipping malformed session %r: %s", raw, exc)
        return records

    def get(self, session_id: str) -> Record | None:
        for record in self.load():
            if record["id"] == session_id:
                return record
        return None

    # ----------------------------------------------------------------- writes
    def _save_unlocked(self, records: list[Record]) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        ordered = sorted(records, key=lambda r: (r.get("start", ""), r["id"]))
        payload = json.dumps(ordered, indent=2, ensure_ascii=False) + "\n"
        tmp = self.path.with_name(self.path.name + ".tmp")
        with open(tmp, "w", encoding="utf-8", newline="\n") as handle:
            handle.write(payload)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(tmp, self.path)

    def add_session(self, record: Record) -> Record:
        """Insert or update one session (used when a session finishes)."""
        clean = normalize(record)
        with self._lock:
            records = self._load_unlocked()
            by_id = {r["id"]: r for r in records}
            current = by_id.get(clean["id"])
            by_id[clean["id"]] = clean if current is None else _preferred(current, clean)
            self._save_unlocked(list(by_id.values()))
        return clean

    def update_session(
        self, session_id: str, game: str | None = None, start_iso: str | None = None, end_iso: str | None = None
    ) -> bool:
        with self._lock:
            records = self._load_unlocked()
            for index, record in enumerate(records):
                if record["id"] != session_id:
                    continue
                updated = dict(record)
                if game is not None:
                    updated["game"] = game
                if start_iso is not None:
                    updated["start"] = start_iso
                if end_iso is not None:
                    updated["end"] = end_iso
                record = normalize(updated)
                if record.get("deleted"):  # editing a deleted row is meaningless
                    record.pop("deleted", None)
                records[index] = record
                self._save_unlocked(records)
                return True
        return False

    def delete_session(self, session_id: str) -> bool:
        """Mark deleted (tombstone) instead of removing: the dashboard needs it."""
        with self._lock:
            records = self._load_unlocked()
            for index, record in enumerate(records):
                if record["id"] == session_id:
                    record = dict(record)
                    record["deleted"] = True
                    records[index] = record
                    self._save_unlocked(records)
                    return True
        return False

    # ------------------------------------------------------------------ merge
    def merge(self, incoming: Iterable[Record] | None) -> bool:
        """Union remote records into the local file. Returns True if anything changed."""
        with self._lock:
            records = self._load_unlocked()
            by_id = {r["id"]: r for r in records}
            changed = False
            for raw in incoming or []:
                try:
                    clean = normalize(raw)
                except Exception as exc:
                    if self.log:
                        self.log.warning("ignoring malformed remote session %r: %s", raw, exc)
                    continue
                current = by_id.get(clean["id"])
                if current is None:
                    by_id[clean["id"]] = clean
                    changed = True
                    continue
                winner = _preferred(current, clean)
                if winner != current:
                    by_id[clean["id"]] = winner
                    changed = True
            if changed:
                self._save_unlocked(list(by_id.values()))
            return changed

    def canonical(self) -> str | None:
        return _canonical(self.load())
