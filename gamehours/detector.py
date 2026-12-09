"""Process watching and the session lifecycle.

The rules, in one place:

* a game is "running" while any process with its exe name exists (several
  instances of the same exe are one game, one session);
* Steam games are also matched by install folder, so a game opened from Steam is
  tracked without being listed in games.json first;
* after the last sighting the session stays open for ``grace_seconds`` (60), so
  a crash + relaunch or a launcher restart inside that window is *one* session;
* a session always ends at the last moment the process was actually seen, never
  at the moment the app noticed — that is what makes shutdowns and app crashes
  record the right end time;
* open sessions are mirrored to ``active_sessions.json`` every poll. On the next
  start they are resumed if recent, or closed at their last-seen time if not.
"""

from __future__ import annotations

import json
import os
import threading
import time
import uuid
from dataclasses import dataclass
from datetime import datetime, timedelta
from pathlib import Path
from typing import Callable

from . import procs
from .steam import SteamGame
from .store import format_iso, parse_iso, utcnow


@dataclass
class ActiveSession:
    session_id: str
    game: str
    exe: str
    start: datetime
    last_seen: datetime

    def elapsed(self, now: datetime | None = None) -> int:
        return max(0, int(((now or utcnow()) - self.start).total_seconds()))

    def to_dict(self) -> dict:
        return {
            "id": self.session_id,
            "game": self.game,
            "exe": self.exe,
            "start": format_iso(self.start),
            "last_seen": format_iso(self.last_seen),
        }

    @classmethod
    def from_dict(cls, raw: dict) -> "ActiveSession | None":
        try:
            return cls(
                session_id=str(raw["id"]),
                game=str(raw["game"]),
                exe=str(raw["exe"]),
                start=parse_iso(raw["start"]),
                last_seen=parse_iso(raw["last_seen"]),
            )
        except Exception:
            return None


class DetectionEngine:
    def __init__(
        self,
        games_provider: Callable[[], dict[str, str]],
        state_path: Path,
        log,
        poll_seconds: float = 5,
        grace_seconds: float = 60,
        on_start: Callable[[ActiveSession], None] | None = None,
        on_finish: Callable[[dict], None] | None = None,
        steam_provider: Callable[[], list[SteamGame]] | None = None,
        auto_provider: Callable[[], list] | None = None,
    ) -> None:
        self.games_provider = games_provider
        self.state_path = state_path
        self.log = log
        self.poll_seconds = poll_seconds
        self.grace_seconds = grace_seconds
        self.on_start = on_start
        self.on_finish = on_finish
        # Universal detection: any process that looks like a game (Steam, Epic,
        # GOG, a repack, a crack, an emulator) also gets a session. Its provider
        # is polled every tick and keeps recently-seen games around so the grace
        # window can merge a crash + relaunch into one session.
        self.auto_provider = auto_provider
        # Installed Steam games, rescanned every few minutes (libraries rarely
        # change, and the scan touches every appmanifest on every drive).
        self.steam_provider = steam_provider
        self._steam_cache: list[SteamGame] = []
        self._steam_loaded_at = float("-inf")
        self._steam_lock = threading.Lock()
        self.steam_refresh_seconds = 300.0

        self._active: dict[str, ActiveSession] = {}
        self._lock = threading.RLock()
        self._stop = threading.Event()
        self._thread: threading.Thread | None = None

    # ---------------------------------------------------------------- lifecycle
    def start(self) -> None:
        self._recover()
        self._thread = threading.Thread(target=self._run, name="detector", daemon=True)
        self._thread.start()

    def stop(self, finalize: bool = True) -> None:
        """Stop polling; with ``finalize`` close every open session at last-seen."""
        self._stop.set()
        if self._thread and self._thread.is_alive():
            self._thread.join(timeout=self.poll_seconds + 3)
        if not finalize:
            return
        with self._lock:
            open_sessions = list(self._active.values())
            self._active.clear()
        for session in open_sessions:
            self._finish(session)
        self._save_state()

    def _run(self) -> None:
        while not self._stop.is_set():
            started = time.monotonic()
            try:
                self.tick()
            except Exception:
                self.log.exception("detection poll failed")
            spent = time.monotonic() - started
            self._stop.wait(max(0.2, self.poll_seconds - spent))

    # --------------------------------------------------------------- testable
    def tick(
        self,
        snapshot: dict[str, set[int]] | None = None,
        paths: list[str] | None = None,
        now: datetime | None = None,
    ) -> None:
        """One poll. ``snapshot``/``paths``/``now`` are injectable for deterministic tests."""
        if snapshot is None or paths is None:
            names, exe_paths = procs.scan()
            snapshot = names if snapshot is None else snapshot
            paths = exe_paths if paths is None else paths
        now = now or utcnow()

        # games.json first: an explicit entry always wins over Steam detection.
        manual = {key.lower(): display for key, display in (self.games_provider() or {}).items()}
        steam_games = self._steam_games()
        auto_games = self._auto_games()
        known: dict[str, str] = dict(manual)
        for game in steam_games:
            known.setdefault(game.key, game.name)
        for game in auto_games:
            known.setdefault(game.key, game.name)

        running: set[str] = {exe for exe in manual if exe in snapshot}
        manual_running = set(running)
        lowered_paths = [path.lower() for path in paths]
        steam_prefixes: list[str] = []
        for game in steam_games:
            inside = [path for path in lowered_paths if path.startswith(game.prefix)]
            if not inside:
                continue
            # Already tracked by exe name (added by hand before this existed):
            # do not open a second session for the same game.
            if all(Path(path).name in manual_running for path in inside):
                continue
            running.add(game.key)
            steam_prefixes.append(game.prefix)

        # Universal detection. Skip a candidate when a manual entry or a Steam
        # game already covers it, and skip two candidates with the same name, so
        # one launch never becomes two sessions.
        running_names = {manual[key].casefold() for key in manual_running}
        running_names.update(known[key].casefold() for key in running)
        auto_names: set[str] = set()
        for game in auto_games:
            try:
                game_path = str(game.exe_path).lower()
                game_name = str(game.name)
            except Exception:
                continue
            if game_path not in lowered_paths:
                continue
            if Path(game_path).name in manual_running:
                continue
            if any(game_path.startswith(prefix) for prefix in steam_prefixes):
                continue
            if game_name.casefold() in running_names or game_name.casefold() in auto_names:
                continue
            auto_names.add(game_name.casefold())
            running.add(game.key)

        started: list[ActiveSession] = []
        finished: list[ActiveSession] = []
        grace = timedelta(seconds=self.grace_seconds)

        with self._lock:
            for key, display in known.items():
                current = self._active.get(key)
                if key in running:
                    if current is None:
                        current = ActiveSession(uuid.uuid4().hex, display, key, now, now)
                        self._active[key] = current
                        started.append(current)
                    else:
                        # Keep the original start; only the last sighting moves.
                        current.last_seen = now
                        current.game = display
                elif current is not None and now - current.last_seen > grace:
                    finished.append(self._active.pop(key))

            # A game removed from games.json, or a Steam game now ignored, closes now.
            for key in list(self._active):
                if key not in known:
                    finished.append(self._active.pop(key))

            self._save_state()

        for session in started:
            self.log.info(
                "session started: %s (%s) at %s", session.game, session.exe, format_iso(session.start)
            )
            if self.on_start:
                self.on_start(session)

        for session in finished:
            # ``stop()`` only sees what is still in _active, so reported here.
            self._finish(session)

        matched = sorted(known[key] for key in running)
        self.log.debug("poll: %s matching game(s), %s open session(s)", matched or "no", len(self._active))

    # ------------------------------------------------------------------ pieces
    def _steam_games(self) -> list[SteamGame]:
        """Cached Steam library scan; refreshed at most every few minutes."""
        if self.steam_provider is None:
            return []
        now = time.monotonic()
        with self._steam_lock:
            if now - self._steam_loaded_at >= self.steam_refresh_seconds:
                try:
                    self._steam_cache = list(self.steam_provider() or [])
                except Exception:
                    self.log.exception("Steam library scan failed; keeping the previous list")
                self._steam_loaded_at = now
            return list(self._steam_cache)

    def _auto_games(self) -> list:
        """Every candidate game from the universal heuristic scanner."""
        if self.auto_provider is None:
            return []
        try:
            return list(self.auto_provider() or [])
        except Exception:
            self.log.exception("universal game scan failed; continuing with known games")
            return []

    def _finish(self, session: ActiveSession) -> None:
        end = max(session.last_seen, session.start)
        record = {
            "id": session.session_id,
            "game": session.game,
            "start": format_iso(session.start),
            "end": format_iso(end),
            "duration": max(0, int((end - session.start).total_seconds())),
        }
        self.log.info(
            "session finished: %s, %s -> %s (%ss)",
            record["game"],
            record["start"],
            record["end"],
            record["duration"],
        )
        if self.on_finish:
            self.on_finish(record)

    def _recover(self) -> None:
        """Close or resume sessions left open by a crash / shutdown."""
        raw = self._read_state()
        if not raw:
            return
        now = utcnow()
        grace = timedelta(seconds=self.grace_seconds)
        finished: list[ActiveSession] = []
        with self._lock:
            for item in raw:
                session = ActiveSession.from_dict(item)
                if session is None:
                    continue
                if now - session.last_seen <= grace:
                    self._active[session.exe.lower()] = session
                    self.log.info("resumed open session for %s from %s", session.game, format_iso(session.start))
                else:
                    finished.append(session)
        for session in finished:
            # Ends where the game was last seen, not when we restarted.
            self._finish(session)
        self._save_state()

    def _read_state(self) -> list[dict]:
        if not self.state_path.exists():
            return []
        try:
            data = json.loads(self.state_path.read_text(encoding="utf-8"))
        except (OSError, ValueError) as exc:
            self.log.warning("could not read %s: %s", self.state_path, exc)
            return []
        return data if isinstance(data, list) else []

    def _save_state(self) -> None:
        """Mirror the open sessions; called with the lock held."""
        try:
            self.state_path.parent.mkdir(parents=True, exist_ok=True)
            sessions = [session.to_dict() for session in self._active.values()]
            if not sessions:
                if self.state_path.exists():
                    self.state_path.unlink()
                return
            tmp = self.state_path.with_name(self.state_path.name + ".tmp")
            tmp.write_text(json.dumps(sessions, indent=2) + "\n", encoding="utf-8")
            os.replace(tmp, self.state_path)
        except OSError as exc:
            self.log.warning("could not write active session state: %s", exc)

    # -------------------------------------------------------------- live view
    def live(self) -> list[dict]:
        now = utcnow()
        with self._lock:
            sessions = sorted(self._active.values(), key=lambda s: s.game.lower())
            return [
                {
                    "id": session.session_id,
                    "game": session.game,
                    "exe": session.exe,
                    "start": format_iso(session.start),
                    "last_seen": format_iso(session.last_seen),
                    "elapsed": session.elapsed(now),
                }
                for session in sessions
            ]
