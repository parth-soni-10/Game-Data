"""Wiring: config + detector + store + sync + tray + optional Qt dashboard."""

from __future__ import annotations

import argparse
import sys
import threading
import webbrowser
from pathlib import Path

from PyQt6.QtCore import QObject, pyqtSignal, pyqtSlot
from PyQt6.QtWidgets import QApplication

from . import __version__, autostart, procs, steam
from .config import AppPaths, Config, GameList
from .detector import ActiveSession, DetectionEngine
from .formatting import fmt_duration
from .logging_setup import setup_logging
from .cloudsync import CloudSync
from .store import SessionStore
from .sync import GitHubSync
from .tray import Tray


class Controller(QObject):
    """Owns the pieces and is the only place where threads meet Qt.

    Tray actions arrive on pystray's thread and only emit signals; the slots run
    on the Qt GUI thread, which is where dialogs and windows may be created.
    """

    open_dashboard = pyqtSignal()
    add_game_requested = pyqtSignal()
    sessions_changed = pyqtSignal()
    quit_requested = pyqtSignal()

    def __init__(self, paths: AppPaths, config: Config, games: GameList, store: SessionStore, log) -> None:
        super().__init__()
        self.paths = paths
        self.config = config
        self.games = games
        self.store = store
        self.log = log
        self._window = None
        self._shutdown = threading.Event()
        self._stop_ticker = threading.Event()

        self.engine = DetectionEngine(
            games_provider=self.games.normalized,
            state_path=paths.active_file,
            log=log,
            poll_seconds=float(config.get("poll_seconds", 5) or 5),
            grace_seconds=float(config.get("grace_seconds", 60) or 60),
            on_start=self._on_session_start,
            on_finish=self._on_session_finish,
            # Games opened from Steam (or from a folder in game_folders) need no
            # entry in games.json.
            steam_provider=self._auto_games,
        )
        self.sync = _make_sync(store, config, log, self.sessions_changed.emit, self._on_sync_status)
        self.tray = Tray(self)
        self._ticker = threading.Thread(target=self._ticker_loop, name="ticker", daemon=True)

        self.open_dashboard.connect(self._show_dashboard)
        self.add_game_requested.connect(self._show_add_game)
        self.sessions_changed.connect(self._refresh_dashboard)
        self.quit_requested.connect(self._quit)

    # --------------------------------------------------------------- lifecycle
    def start(self) -> None:
        try:
            self.tray.start()
            self.tray.refresh(force=True)
        except Exception:
            self.log.exception("tray could not start; tracking continues silently")
        self.engine.start()
        self.sync.start()
        self._ticker.start()

    def _ticker_loop(self) -> None:
        # Keeps the tray's live elapsed time ticking between 5 s process polls.
        while not self._stop_ticker.wait(1.0):
            try:
                self.tray.refresh()
            except Exception:
                self.log.debug("tray refresh failed", exc_info=True)

    def shutdown(self) -> None:
        if self._shutdown.is_set():
            return
        self._shutdown.set()
        self.log.info("shutting down")
        self._stop_ticker.set()
        try:
            # Closes open sessions at their last-seen time, not at 'now'.
            self.engine.stop(finalize=True)
        except Exception:
            self.log.exception("could not finalize sessions")
        try:
            self.sync.request_push()
            self.sync.flush(4.0)
            self.sync.stop()
        except Exception:
            self.log.exception("could not flush sync")
        try:
            self.tray.stop()
        except Exception:
            pass
        self.log.info("shutdown complete")

    # ------------------------------------------------------------- callbacks
    def _on_session_start(self, session: ActiveSession) -> None:
        self.tray.notify(f"{session.game} — session started")
        self.tray.refresh(force=True)

    def _on_session_finish(self, record: dict) -> None:
        try:
            self.store.add_session(record)
        except Exception:
            self.log.exception("could not save finished session; it stays in active state")
        self.sync.request_push()
        self.tray.notify(f"{record['game']} — {fmt_duration(record['duration'])} tracked")
        self.sessions_changed.emit()
        self.tray.refresh(force=True)

    def _on_sync_status(self) -> None:
        try:
            self.tray.refresh(force=True)
        except Exception:
            pass

    @pyqtSlot()
    def _refresh_dashboard(self) -> None:
        if self._window is not None:
            self._window.reload()

    # --------------------------------------------------------------- tray API
    def tray_open_dashboard(self) -> None:
        self.open_dashboard.emit()

    def tray_open_link(self) -> None:
        url = str(self.config.get("dashboard_url") or "").strip()
        if not url:
            self.tray.notify("Set dashboard_url in config.json to open your web dashboard.")
            return
        webbrowser.open(url)

    def tray_sync(self) -> None:
        self.sync.request_sync()
        self.tray.refresh(force=True)

    def tray_add_game(self) -> None:
        self.add_game_requested.emit()

    def tray_remove_game(self, process: str) -> None:
        if process.startswith("steam:"):
            # Auto-detected Steam games are ignored by appid, not by games.json.
            appid = process.split(":", 1)[1]
            ignored = [str(value) for value in (self.config.get("steam_ignored", []) or [])]
            if appid and appid not in ignored:
                ignored.append(appid)
                self.config.set("steam_ignored", ignored)
                self.log.info("steam detection disabled for appid %s", appid)
            self.tray.refresh(force=True)
            return
        if self.games.remove(process):
            self.tray.refresh(force=True)

    def tray_toggle_startup(self) -> None:
        if not autostart.supported():
            self.tray.notify("Start with Windows is only implemented for Windows.")
            return
        enabled = autostart.set_enabled(not autostart.is_enabled())
        self.tray.refresh(force=True)
        self.tray.notify("Game Hours will start with Windows" if enabled else "Start with Windows is off")

    def tray_toggle_notifications(self) -> None:
        enabled = not bool(self.config.get("notifications", True))
        self.config.set("notifications", enabled)
        self.tray.refresh(force=True)
        if enabled:
            self.tray.notify("Session notifications are on")

    def tray_quit(self) -> None:
        self.quit_requested.emit()

    # ---------------------------------------------------------------- Qt slots
    @pyqtSlot()
    def _show_dashboard(self) -> None:
        from .dashboard.window import DashboardWindow

        if self._window is None:
            self._window = DashboardWindow(self)
        self._window.reload()
        self._window.show()
        self._window.raise_()
        self._window.activateWindow()

    @pyqtSlot()
    def _show_add_game(self) -> None:
        from PyQt6.QtWidgets import QDialog

        from .dashboard.dialogs import AddGameDialog

        parent = self._window if self._window and self._window.isVisible() else None
        dialog = AddGameDialog(self.games, parent)
        if dialog.exec() == QDialog.DialogCode.Accepted:
            self.tray.refresh(force=True)

    @pyqtSlot()
    def _quit(self) -> None:
        self.shutdown()
        application = QApplication.instance()
        if application is not None:
            application.quit()

    # ------------------------------------------------------------------ games
    def _auto_games(self) -> list[steam.SteamGame]:
        """Games tracked by install folder: Steam games plus ``game_folders``.

        Everything the user removed from tracking is filtered out by appid.
        """
        ignored = {str(value) for value in (self.config.get("steam_ignored", []) or [])}
        found: list[steam.SteamGame] = []
        if bool(self.config.get("detect_steam", True)):
            try:
                found.extend(steam.games())
            except Exception:
                self.log.exception("could not read the Steam library")
        found.extend(steam.folder_games(self.config.get("game_folders", []) or []))
        games: list[steam.SteamGame] = []
        seen: set[str] = set()
        for game in found:
            if game.appid in ignored or game.prefix in seen:
                continue
            seen.add(game.prefix)
            games.append(game)
        return games

    def tracked_games(self) -> dict[str, str]:
        """Everything watched right now: games.json entries plus Steam games."""
        tracked = dict(self.games.normalized())
        for game in self._auto_games():
            tracked.setdefault(game.key, game.name)
        return tracked

    # -------------------------------------------------------------- dashboard
    def session_records(self) -> list[dict]:
        return self.store.load()

    def live_sessions(self) -> list[dict]:
        return self.engine.live()

    def sync_status(self) -> str:
        return self.sync.status

    def get_session(self, session_id: str) -> dict | None:
        return self.store.get(session_id)

    def edit_session(self, session_id: str, game: str, start_iso: str, end_iso: str) -> None:
        if self.store.update_session(session_id, game, start_iso, end_iso):
            self.sync.request_push()
            self.sessions_changed.emit()

    def delete_session(self, session_id: str) -> None:
        if self.store.delete_session(session_id):
            self.sync.request_push()
            self.sessions_changed.emit()


def _make_sync(store: SessionStore, config: Config, log, on_change, on_status):
    """GitHub or Cloudflare backend, whichever ``sync_mode`` asks for."""
    mode = str(config.get("sync_mode", "github") or "github").strip().lower()
    cls = CloudSync if mode == "cloud" else GitHubSync
    return cls(store, config, log, on_change=on_change, on_status=on_status)


def _say(log, text: str) -> None:
    log.info("probe: %s", text)
    if sys.stdout is not None:  # a windowed .exe has no stdout
        try:
            print(text)
        except Exception:
            pass


def _probe(paths: AppPaths, config: Config, games: GameList, store: SessionStore, log) -> None:
    running, exe_paths = procs.scan()
    steam_games = steam.games()
    records = store.load()
    live_records = [record for record in records if not record.get("deleted")]
    gh = config.github
    github_ready = bool(gh.get("username") and gh.get("repo") and gh.get("token"))
    _say(log, f"app dir: {paths.root}")
    _say(log, f"log file: {paths.log_file}")
    _say(log, f"config: {paths.config_file}")
    _say(log, f"games tracked: {len(games.normalized())}")
    _say(log, f"processes visible: {sum(len(pids) for pids in running.values())}")
    matches = sorted(exe for exe in games.normalized() if exe in running)
    _say(log, f"tracked games running now: {', '.join(matches) or 'none'}")
    _say(log, f"steam: {len(steam_games)} installed game(s) auto-detected")
    if steam_games:
        _say(log, "steam games: " + ", ".join(game.name for game in steam_games))
    extra_folders = [str(value) for value in (config.get("game_folders", []) or [])]
    if extra_folders:
        _say(log, f"game folders: {len(extra_folders)} configured")
        for folder in extra_folders:
            _say(log, f"  {folder} ({'found' if Path(folder).is_dir() else 'MISSING'})")
    lowered = [path.lower() for path in exe_paths]
    steam_running = [game.name for game in steam_games if any(path.startswith(game.prefix) for path in lowered)]
    _say(log, f"steam games running now: {', '.join(steam_running) or 'none'}")
    _say(log, f"sessions: {len(live_records)} live / {len(records)} total (tombstones included)")
    cloud = config.get("cloud", {}) or {}
    cloud_ready = bool(cloud.get("api_url") and cloud.get("token"))
    _say(log, f"sync mode: {config.get('sync_mode', 'github')}")
    _say(log, f"github sync: {'configured' if github_ready else 'not configured'}")
    _say(log, f"cloud sync: {'configured' if cloud_ready else 'not configured'}")
    if cloud_ready:
        _say(log, f"cloud api: {cloud.get('api_url')}")
    try:
        # Importing the dashboard proves PyQt6, matplotlib and their bundled data
        # exist in a packaged build, without opening a window.
        from .dashboard import window as _dashboard_window  # noqa: F401

        _say(log, "dashboard modules: ok")
    except Exception as exc:
        _say(log, f"dashboard modules: FAILED ({exc})")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(prog="GameHours", description="Automatic gaming hours tracker")
    parser.add_argument(
        "--probe",
        action="store_true",
        help="print diagnostics (paths, games, matching processes) and exit",
    )
    args = parser.parse_args(argv)

    paths = AppPaths.default()
    paths.root.mkdir(parents=True, exist_ok=True)
    log = setup_logging(paths)
    log.info("GameHours %s starting (root=%s)", __version__, paths.root)

    config = Config(paths.config_file, log)
    games = GameList(paths.games_file, log)
    store = SessionStore(paths.sessions_file, log)

    if args.probe:
        _probe(paths, config, games, store, log)
        return 0

    application = QApplication([sys.argv[0]])
    application.setApplicationName("GameHours")
    application.setQuitOnLastWindowClosed(False)  # closing the dashboard keeps tracking

    controller = Controller(paths, config, games, store, log)
    controller.start()
    application.aboutToQuit.connect(controller.shutdown)
    try:
        return application.exec()
    finally:
        controller.shutdown()
