"""Filesystem layout, ``config.json`` and ``games.json``.

Everything this app owns lives next to the executable (or next to this package
when run from source), so the app is portable and the log/config are easy to
find.  Set ``GAMEHOURS_HOME`` to point it somewhere else (used by the tests).
"""

from __future__ import annotations

import copy
import json
import os
import sys
import threading
from dataclasses import dataclass
from pathlib import Path
from typing import Any

DEFAULT_CONFIG: dict[str, Any] = {
    "github": {
        "username": "",
        "repo": "",
        "branch": "main",
        "path": "sessions.json",
        "library_path": "library.json",
        "token": "",
        # Only useful for GitHub Enterprise; leave as GitHub's public API.
        "api_url": "https://api.github.com",
    },
    # "github" writes sessions.json to a GitHub repo, "cloud" posts it to the
    # Cloudflare Pages dashboard API (see cloud.* below).
    "sync_mode": "github",
    "cloud": {
        "api_url": "",
        "token": "",
    },
    "dashboard_url": "",
    "notifications": True,
    # Detection cadence and the crash/relaunch grace window, both in seconds.
    "poll_seconds": 5,
    "grace_seconds": 60,
    # Universal detection: any process that looks like a game is tracked, even
    # if Steam has never heard of it (repacks, cracks, emulators, other stores).
    "detect_all_games": True,
    # Names/paths the universal scanner should never treat as a game. Filled in
    # by "Remove a game" in the tray.
    "ignored_processes": [],
    "ignored_paths": [],
    # Games opened from Steam are tracked automatically by install folder.
    "detect_steam": True,
    # Games seen for the first time join the shelf automatically.
    "auto_add_games": True,
    # Wishlist games whose release date is within a week trigger a notification.
    "wishlist_alerts": True,
    # Install folders of games that Steam did not install (other launchers,
    # repacks). Any .exe running inside one is that game.
    "game_folders": [],
    # Steam appids the user removed from tracking (filled in by the tray menu).
    "steam_ignored": [],
}


def app_dir() -> Path:
    """Directory holding config.json / sessions.json / logs."""
    override = os.environ.get("GAMEHOURS_HOME")
    if override:
        return Path(override).expanduser().resolve()
    if getattr(sys, "frozen", False):  # PyInstaller one-file: use the exe's folder
        return Path(sys.executable).resolve().parent
    return Path(__file__).resolve().parent.parent


@dataclass(frozen=True)
class AppPaths:
    """All paths the app reads or writes."""

    root: Path

    @classmethod
    def default(cls) -> "AppPaths":
        return cls(app_dir())

    @property
    def config_file(self) -> Path:
        return self.root / "config.json"

    @property
    def games_file(self) -> Path:
        return self.root / "games.json"

    @property
    def sessions_file(self) -> Path:
        return self.root / "sessions.json"

    @property
    def library_file(self) -> Path:
        return self.root / "library.json"

    @property
    def covers_dir(self) -> Path:
        return self.root / "covers"

    @property
    def exports_dir(self) -> Path:
        return self.root / "exports"

    @property
    def active_file(self) -> Path:
        # Not the shared ledger: the sessions that are still running, mirrored
        # every poll so a hard kill / shutdown can be recovered.
        return self.root / "active_sessions.json"

    @property
    def log_dir(self) -> Path:
        return self.root / "logs"

    @property
    def log_file(self) -> Path:
        return self.log_dir / "gamehours.log"


def _deep_merge(base: dict, override: dict) -> dict:
    """Defaults + the user's file, one level of nested dicts deep."""
    merged = copy.deepcopy(base)
    for key, value in (override or {}).items():
        if isinstance(value, dict) and isinstance(merged.get(key), dict):
            merged[key] = _deep_merge(merged[key], value)
        else:
            merged[key] = value
    return merged


class Config:
    """Thread-safe wrapper around config.json.

    Missing or new keys fall back to DEFAULT_CONFIG, so upgrading the app never
    breaks an existing config file.
    """

    def __init__(self, path: Path, log=None) -> None:
        self.path = path
        self.log = log
        self._lock = threading.RLock()
        self.data: dict[str, Any] = self._load()

    def _load(self) -> dict[str, Any]:
        if not self.path.exists():
            data = copy.deepcopy(DEFAULT_CONFIG)
            self._write(data)
            if self.log:
                self.log.info("created default config at %s", self.path)
            return data
        try:
            raw = json.loads(self.path.read_text(encoding="utf-8"))
            if not isinstance(raw, dict):
                raise ValueError("config.json must contain a JSON object")
            return _deep_merge(DEFAULT_CONFIG, raw)
        except (OSError, ValueError) as exc:
            if self.log:
                self.log.error("could not read %s (%s); using defaults", self.path, exc)
            return copy.deepcopy(DEFAULT_CONFIG)

    def _write(self, data: dict[str, Any]) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        tmp = self.path.with_suffix(".json.tmp")
        tmp.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        os.replace(tmp, self.path)

    def get(self, key: str, default: Any = None) -> Any:
        with self._lock:
            return self.data.get(key, default)

    def set(self, key: str, value: Any) -> None:
        with self._lock:
            self.data[key] = value
            self._write(self.data)

    @property
    def github(self) -> dict[str, str]:
        with self._lock:
            return dict(self.data.get("github") or {})


class GameList:
    """games.json: ``{"process.exe": "Display Name"}``.

    Process names are matched case-insensitively, but the key you typed is what
    gets written back to the file.
    """

    def __init__(self, path: Path, log=None) -> None:
        self.path = path
        self.log = log
        self._lock = threading.RLock()
        self._games: dict[str, str] = self._load()

    def _load(self) -> dict[str, str]:
        if not self.path.exists():
            self._save({})
            return {}
        try:
            raw = json.loads(self.path.read_text(encoding="utf-8"))
            if not isinstance(raw, dict):
                raise ValueError("games.json must contain a JSON object")
        except (OSError, ValueError) as exc:
            if self.log:
                self.log.error("could not read %s (%s); starting empty", self.path, exc)
            return {}
        games: dict[str, str] = {}
        for process, display in raw.items():
            if isinstance(process, str) and process.strip():
                name = display.strip() if isinstance(display, str) and display.strip() else process
                games[process.strip()] = name
        return games

    def _save(self, games: dict[str, str]) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        tmp = self.path.with_suffix(".json.tmp")
        tmp.write_text(json.dumps(games, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        os.replace(tmp, self.path)

    def items(self) -> dict[str, str]:
        with self._lock:
            return dict(self._games)

    def normalized(self) -> dict[str, str]:
        """``{"valorant.exe": "Valorant"}`` — lower-case keys for matching."""
        with self._lock:
            return {process.lower(): display for process, display in self._games.items()}

    def add(self, process: str, display: str) -> None:
        process = process.strip()
        display = display.strip() or Path(process).stem or process
        if not process:
            raise ValueError("process name is required")
        with self._lock:
            # Replace an existing entry case-insensitively instead of duplicating it.
            for existing in list(self._games):
                if existing.lower() == process.lower():
                    del self._games[existing]
            self._games[process] = display
            self._save(self._games)
        if self.log:
            self.log.info("tracking added: %s -> %s", process, display)

    def remove(self, process: str) -> bool:
        with self._lock:
            target = None
            for existing in self._games:
                if existing.lower() == process.lower():
                    target = existing
                    break
            if target is None:
                return False
            del self._games[target]
            self._save(self._games)
        if self.log:
            self.log.info("tracking removed: %s", process)
        return True
