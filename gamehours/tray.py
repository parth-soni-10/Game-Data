"""The system tray icon and its menu.

pystray runs its own loop on a background thread; every action here must be
safe to call from that thread. Actions that touch Qt only emit signals on the
controller, which are delivered on the GUI thread.
"""

from __future__ import annotations

import threading

import pystray
from pystray import Menu, MenuItem

from . import autostart
from .formatting import fmt_duration
from .icons import create_image


class Tray:
    def __init__(self, controller) -> None:
        self.controller = controller
        self.icon = pystray.Icon(
            "gamehours",
            create_image(False),
            "Game Hours",
            Menu(lambda: self._items()),
        )
        self._last_state: tuple | None = None
        self._tracking = False
        self._thread: threading.Thread | None = None

    # ---------------------------------------------------------------- lifecycle
    def start(self) -> None:
        self._thread = threading.Thread(target=self.icon.run, name="tray", daemon=True)
        self._thread.start()

    def stop(self) -> None:
        try:
            self.icon.stop()
        except Exception:
            pass

    def notify(self, message: str, title: str = "Game Hours") -> None:
        if not self.controller.config.get("notifications", True):
            return
        try:
            if self.icon.visible:
                self.icon.notify(message, title)
        except Exception as exc:  # notifications are best-effort
            self.controller.log.debug("notification failed: %s", exc)

    # -------------------------------------------------------------------- menu
    def _items(self):
        controller = self.controller
        live = controller.live_sessions()
        items = []
        if live:
            for session in live:
                items.append(
                    MenuItem(
                        f"{session['game']}  ·  {fmt_duration(session['elapsed'], show_seconds=True)}",
                        None,
                        enabled=False,
                    )
                )
        else:
            items.append(MenuItem("No game running", None, enabled=False))

        items.extend(
            [
                Menu.SEPARATOR,
                MenuItem("Open dashboard", lambda *_: controller.tray_open_dashboard(), default=True),
                MenuItem("Open game shelf", lambda *_: controller.tray_open_library()),
                MenuItem("Open dashboard link", lambda *_: controller.tray_open_link()),
                Menu.SEPARATOR,
                MenuItem("Pick for me…", lambda *_: controller.tray_pick()),
                MenuItem("Log a session…", lambda *_: controller.tray_log_session()),
                MenuItem("This month wrapped…", lambda *_: controller.tray_wrapped()),
                MenuItem("Year in review…", lambda *_: controller.tray_year_recap()),
                Menu.SEPARATOR,
                MenuItem(
                    "Sync now",
                    lambda *_: controller.tray_sync(),
                    enabled=controller.sync.configured(),
                ),
                MenuItem(controller.sync.status, None, enabled=False),
                Menu.SEPARATOR,
                MenuItem("Add a game…", lambda *_: controller.tray_add_game()),
                MenuItem("Remove a game", Menu(lambda: self._remove_items())),
                Menu.SEPARATOR,
                MenuItem(
                    "Start with Windows",
                    lambda *_: controller.tray_toggle_startup(),
                    checked=lambda _item: autostart.is_enabled(),
                    enabled=autostart.supported(),
                ),
                MenuItem(
                    "Notifications",
                    lambda *_: controller.tray_toggle_notifications(),
                    checked=lambda _item: bool(controller.config.get("notifications", True)),
                ),
                Menu.SEPARATOR,
                MenuItem("Quit", lambda *_: controller.tray_quit()),
            ]
        )
        return items

    def _remove_items(self):
        # Includes auto-detected Steam games, so they can be removed as well.
        games = self.controller.tracked_games()
        if not games:
            return [MenuItem("No games tracked yet", None, enabled=False)]
        return [
            MenuItem(
                display,
                (lambda exe: (lambda *_: self.controller.tray_remove_game(exe)))(exe),
            )
            for exe, display in sorted(games.items(), key=lambda item: item[1].lower())
        ]

    # ------------------------------------------------------------------ refresh
    def refresh(self, force: bool = False) -> None:
        """Update title, icon and menu; called once a second by the controller."""
        live = self.controller.live_sessions()
        tracking = bool(live)
        state = tuple((session["exe"], session["elapsed"]) for session in live)
        if state == self._last_state and tracking == self._tracking and not force:
            return
        self._last_state = state
        try:
            if tracking != self._tracking:
                self._tracking = tracking
                self.icon.icon = create_image(tracking)
            if live:
                parts = [
                    f"{session['game']} {fmt_duration(session['elapsed'], show_seconds=True)}"
                    for session in live
                ]
                title = "Game Hours — " + ", ".join(parts)
            else:
                title = "Game Hours — idle"
            self.icon.title = title[:120]  # Windows tooltip limit
            if self.icon.visible:
                self.icon.update_menu()
        except Exception as exc:
            self.controller.log.debug("tray refresh failed: %s", exc)
