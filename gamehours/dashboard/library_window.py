"""The game shelf window.

A Geecoz-style collection view: cover grid, eight shelves, favourites, custom
lists, search and the actions that make the shelf useful — rate, review, log a
session, import Steam, discover games, pick one for tonight, or make a card.
"""

from __future__ import annotations

import json
from pathlib import Path

from PyQt6.QtCore import QSize, Qt, QUrl, pyqtSlot
from PyQt6.QtGui import QColor, QDesktopServices, QIcon, QImage, QPixmap
from PyQt6.QtWidgets import (
    QApplication,
    QCheckBox,
    QComboBox,
    QDialog,
    QFileDialog,
    QFrame,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QMainWindow,
    QMenu,
    QMessageBox,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from .. import library, steamstore
from ..formatting import fmt_duration
from ..icons import create_image
from . import theme
from .library_dialogs import (
    DiscoverDialog,
    GameEditDialog,
    ListDialog,
    ManualSessionDialog,
    PickDialog,
    ProfileDialog,
    SteamImportDialog,
    WrappedDialog,
)

COVER = QSize(128, 170)


def _qicon(image) -> QIcon:
    image = image.convert("RGBA")
    data = image.tobytes("raw", "RGBA")
    qimage = QImage(data, image.width, image.height, QImage.Format.Format_RGBA8888).copy()
    return QIcon(QPixmap.fromImage(qimage))

SORTS = [
    ("status", "Status"),
    ("name", "Name"),
    ("updated", "Recently updated"),
    ("rating", "Rating"),
    ("hours", "Hours tracked"),
    ("released", "Release date"),
]


class LibraryWindow(QMainWindow):
    def __init__(self, controller) -> None:
        super().__init__()
        self.controller = controller
        self.store = controller.library
        self.cache = controller.cover_cache
        self._status: str | None = None
        self._list_id: str | None = None
        self._favorites = False
        self._query = ""
        self._items_by_url: dict[str, list[QListWidgetItem]] = {}

        self.setWindowTitle("Game Shelf")
        self.setWindowIcon(_qicon(create_image(False, 64)))
        self.setStyleSheet(theme.QSS)
        self.resize(1320, 900)
        self.setMinimumSize(1120, 720)

        self._build()
        self.reload()
        self.controller.sessions_changed.connect(self._external_change)
        self.cache.loaded.connect(self._cover_loaded)

    # ------------------------------------------------------------------- build
    def _build(self) -> None:
        root = QWidget()
        root.setObjectName("root")
        self.setCentralWidget(root)
        outer = QVBoxLayout(root)
        outer.setContentsMargins(22, 18, 22, 12)
        outer.setSpacing(12)

        header = QHBoxLayout()
        header.setSpacing(8)
        titles = QVBoxLayout()
        titles.setSpacing(2)
        title = QLabel("Game Shelf")
        title.setObjectName("title")
        subtitle = QLabel("Every game you play, every verdict — tracked in the background")
        subtitle.setObjectName("subtitle")
        titles.addWidget(title)
        titles.addWidget(subtitle)
        header.addLayout(titles)
        header.addStretch(1)

        self.search = QLineEdit()
        self.search.setPlaceholderText("Search your shelf…")
        self.search.setFixedWidth(210)
        self.search.textChanged.connect(self._on_search)
        header.addWidget(self.search)

        pick = QPushButton("Pick for me")
        pick.setObjectName("accent")
        pick.clicked.connect(self._pick)
        header.addWidget(pick)
        outer.addLayout(header)

        actions_bar = QHBoxLayout()
        actions_bar.setSpacing(8)
        add = QPushButton("Add game")
        add.clicked.connect(self._add_game)
        steam_button = QPushButton("Import Steam")
        steam_button.clicked.connect(self._import_steam)
        discover = QPushButton("Discover")
        discover.clicked.connect(self._discover)
        wrapped = QPushButton("Month wrapped")
        wrapped.setToolTip("This month's shareable recap")
        wrapped.clicked.connect(self._wrapped)
        year = QPushButton("Year in review")
        year.setToolTip("Your Spotify-style yearly recap")
        year.clicked.connect(self._year_recap)
        card = QPushButton("Player card")
        card.clicked.connect(self._profile)
        export_button = QPushButton("Export")
        export_button.setToolTip("Save the shelf as a portable JSON file")
        export_button.clicked.connect(self._export)
        import_button = QPushButton("Import")
        import_button.setToolTip("Merge a shelf file exported from Game Hours")
        import_button.clicked.connect(self._import)
        for button in (add, steam_button, discover, wrapped, year, card, export_button, import_button):
            actions_bar.addWidget(button)
        actions_bar.addStretch(1)
        outer.addLayout(actions_bar)

        body = QHBoxLayout()
        body.setSpacing(12)

        # ---------------------------------------------------------- sidebar
        sidebar = QFrame()
        sidebar.setObjectName("card")
        sidebar.setFixedWidth(238)
        side = QVBoxLayout(sidebar)
        side.setContentsMargins(12, 12, 12, 12)
        side.setSpacing(6)

        shelves_label = QLabel("SHELVES")
        shelves_label.setObjectName("cardTitle")
        side.addWidget(shelves_label)
        self.shelf_list = QListWidget()
        self.shelf_list.setFrameShape(QFrame.Shape.NoFrame)
        self.shelf_list.itemSelectionChanged.connect(self._shelf_selected)
        side.addWidget(self.shelf_list, 3)

        lists_label = QLabel("MY LISTS")
        lists_label.setObjectName("cardTitle")
        side.addWidget(lists_label)
        self.list_list = QListWidget()
        self.list_list.setFrameShape(QFrame.Shape.NoFrame)
        self.list_list.itemSelectionChanged.connect(self._list_selected)
        self.list_list.itemDoubleClicked.connect(lambda *_: self._edit_list())
        side.addWidget(self.list_list, 2)

        list_actions = QHBoxLayout()
        list_actions.setSpacing(4)
        new_list = QPushButton("New")
        new_list.clicked.connect(self._new_list)
        edit_list = QPushButton("Edit")
        edit_list.clicked.connect(self._edit_list)
        delete_list = QPushButton("Delete")
        delete_list.setObjectName("danger")
        delete_list.clicked.connect(self._delete_list)
        for button in (new_list, edit_list, delete_list):
            button.setStyleSheet("padding: 4px 8px;")
            list_actions.addWidget(button)
        side.addLayout(list_actions)
        body.addWidget(sidebar)

        # ------------------------------------------------------------- shelf
        shelf_card = QFrame()
        shelf_card.setObjectName("card")
        shelf_layout = QVBoxLayout(shelf_card)
        shelf_layout.setContentsMargins(14, 12, 14, 12)
        shelf_layout.setSpacing(8)

        controls = QHBoxLayout()
        controls.setSpacing(8)
        self.favorites_check = QCheckBox("Favourites only")
        self.favorites_check.stateChanged.connect(self._on_favorites)
        self.sort_combo = QComboBox()
        for key, label in SORTS:
            self.sort_combo.addItem(label, key)
        self.sort_combo.setToolTip("Sort the shelf")
        self.sort_combo.currentIndexChanged.connect(lambda *_: self.reload())
        self.count_label = QLabel("")
        self.count_label.setObjectName("subtitle")
        controls.addWidget(QLabel("Sort"))
        controls.addWidget(self.sort_combo)
        controls.addWidget(self.favorites_check)
        controls.addStretch(1)
        controls.addWidget(self.count_label)
        shelf_layout.addLayout(controls)

        self.grid = QListWidget()
        self.grid.setViewMode(QListWidget.ViewMode.IconMode)
        self.grid.setResizeMode(QListWidget.ResizeMode.Adjust)
        self.grid.setMovement(QListWidget.Movement.Static)
        self.grid.setIconSize(COVER)
        self.grid.setGridSize(QSize(176, 250))
        self.grid.setSpacing(4)
        self.grid.setWordWrap(True)
        self.grid.setUniformItemSizes(False)
        self.grid.setFrameShape(QFrame.Shape.NoFrame)
        self.grid.itemSelectionChanged.connect(self._selection_changed)
        self.grid.itemDoubleClicked.connect(lambda *_: self._edit_selected())
        self.grid.setContextMenuPolicy(Qt.ContextMenuPolicy.CustomContextMenu)
        self.grid.customContextMenuRequested.connect(self._context_menu)
        shelf_layout.addWidget(self.grid, 1)

        self.detail = QLabel("Select a game to see its verdict and notes.")
        self.detail.setObjectName("subtitle")
        self.detail.setWordWrap(True)
        self.detail.setMinimumHeight(34)
        shelf_layout.addWidget(self.detail)

        actions = QHBoxLayout()
        actions.setSpacing(8)
        self.edit_button = QPushButton("Edit / rate")
        self.edit_button.setEnabled(False)
        self.edit_button.clicked.connect(self._edit_selected)
        self.log_button = QPushButton("Log a session")
        self.log_button.setEnabled(False)
        self.log_button.clicked.connect(self._log_selected)
        self.status_combo = QComboBox()
        for key, label in library.STATUSES:
            self.status_combo.addItem(label, key)
        self.status_combo.setEnabled(False)
        apply_status = QPushButton("Set status")
        apply_status.clicked.connect(self._apply_status)
        self.remove_button = QPushButton("Remove")
        self.remove_button.setObjectName("danger")
        self.remove_button.setEnabled(False)
        self.remove_button.clicked.connect(self._remove_selected)
        actions.addWidget(self.edit_button)
        actions.addWidget(self.log_button)
        actions.addSpacing(8)
        actions.addWidget(self.status_combo)
        actions.addWidget(apply_status)
        actions.addStretch(1)
        actions.addWidget(self.remove_button)
        shelf_layout.addLayout(actions)
        body.addWidget(shelf_card, 1)
        outer.addLayout(body, 1)

        self.footer = QLabel("")
        self.footer.setObjectName("subtitle")
        outer.addWidget(self.footer)

    # ------------------------------------------------------------------ reload
    @pyqtSlot()
    def _external_change(self) -> None:
        self.reload()

    def reload(self) -> None:
        self._reload_shelves()
        self._reload_lists()
        self._populate()
        self._reload_footer()

    def _reload_shelves(self) -> None:
        games = self.store.games()
        counts = {key: 0 for key, _label in library.STATUSES}
        favorites = 0
        for game in games:
            counts[game.get("status", "backlog")] = counts.get(game.get("status", "backlog"), 0) + 1
            if game.get("favorite"):
                favorites += 1
        current = self._status
        self.shelf_list.blockSignals(True)
        self.shelf_list.clear()
        all_item = QListWidgetItem(f"All games   {len(games)}")
        all_item.setData(Qt.ItemDataRole.UserRole, ("all", None))
        self.shelf_list.addItem(all_item)
        for key, label in library.STATUSES:
            item = QListWidgetItem(f"{label}   {counts.get(key, 0)}")
            item.setData(Qt.ItemDataRole.UserRole, ("status", key))
            self.shelf_list.addItem(item)
        fav_item = QListWidgetItem(f"★ Favourites   {favorites}")
        fav_item.setData(Qt.ItemDataRole.UserRole, ("favorites", None))
        self.shelf_list.addItem(fav_item)
        self.shelf_list.blockSignals(False)
        self.shelf_list.blockSignals(True)
        if self._list_id is None:
            desired = ("favorites", None) if self._favorites else ("status", current) if current else ("all", None)
            for row in range(self.shelf_list.count()):
                if self.shelf_list.item(row).data(Qt.ItemDataRole.UserRole) == desired:
                    self.shelf_list.setCurrentRow(row)
                    break
            else:
                self.shelf_list.setCurrentRow(0)
        self.shelf_list.blockSignals(False)

    def _reload_lists(self) -> None:
        current = self._list_id
        self.list_list.blockSignals(True)
        self.list_list.clear()
        for item in self.store.lists():
            entry = QListWidgetItem(f"{item['name']}   {len(item['entries'])}")
            entry.setData(Qt.ItemDataRole.UserRole, item["id"])
            entry.setToolTip("Ranked list" if item.get("ranked") else "Unranked list")
            self.list_list.addItem(entry)
            if item["id"] == current:
                self.list_list.setCurrentItem(entry)
        self.list_list.blockSignals(False)

    def _filtered(self) -> list[dict]:
        games = self.store.games()
        tracked = library.tracked_stats(self.controller.session_records())
        if self._list_id:
            record = self.store.get_list(self._list_id)
            allowed = {entry.get("game_id") for entry in (record or {}).get("entries", [])}
            games = [game for game in games if game["id"] in allowed]
        if self._status:
            games = [game for game in games if game.get("status") == self._status]
        if self._favorites:
            games = [game for game in games if game.get("favorite")]
        query = self._query.casefold()
        if query:
            games = [
                game
                for game in games
                if query in game["name"].casefold()
                or query in " ".join(game.get("genres") or []).casefold()
                or query in " ".join(game.get("tags") or []).casefold()
                or query in str(game.get("verdict") or "").casefold()
                or query in str(game.get("review") or "").casefold()
            ]
        sort = self.sort_combo.currentData() or "status"
        if sort == "name":
            games.sort(key=lambda game: game["name"].casefold())
        elif sort == "updated":
            games.sort(key=lambda game: game.get("updated", ""), reverse=True)
        elif sort == "rating":
            games.sort(key=lambda game: (-float(game.get("rating") or 0), game["name"].casefold()))
        elif sort == "hours":
            games.sort(
                key=lambda game: -(tracked.get(game["name"], {}).get("seconds", 0)),
            )
        elif sort == "released":
            games.sort(key=lambda game: game.get("released", ""), reverse=True)
        else:
            games.sort(
                key=lambda game: (
                    library.STATUS_ORDER.get(game.get("status", "backlog"), 99),
                    game["name"].casefold(),
                )
            )
        return [(game, tracked.get(game["name"], {})) for game in games]

    def _populate(self) -> None:
        selected = self._selected_id()
        self._items_by_url.clear()
        self.grid.clear()
        rows = self._filtered()
        running = {session["game"].casefold() for session in self.controller.live_sessions()}
        for game, stats in rows:
            name = game["name"]
            status = library.STATUS_LABELS.get(game.get("status", "backlog"), "Backlog")
            running_now = name.casefold() in running
            label = "● Playing now" if running_now else status
            rating = library.rating_stars(float(game.get("rating") or 0))
            hours = fmt_duration(stats.get("seconds", 0)) if stats.get("seconds") else "no hours yet"
            star = "★ " if game.get("favorite") else ""
            item = QListWidgetItem(f"{star}{name}\n{label} · {rating if game.get('rating') else 'unrated'}\n{hours}")
            item.setData(Qt.ItemDataRole.UserRole, game["id"])
            item.setSizeHint(QSize(170, 242))
            cover_url = self._cover_url(game)
            item.setData(Qt.ItemDataRole.UserRole + 1, cover_url)
            item.setIcon(QIcon(self.cache.pixmap(cover_url, name, COVER)))
            item.setToolTip(self._tooltip(game, stats))
            if running_now:
                item.setForeground(QColor(theme.OK))
            if cover_url.startswith("http"):
                self._items_by_url.setdefault(cover_url, []).append(item)
            self.grid.addItem(item)
            if selected == game["id"]:
                self.grid.setCurrentItem(item)
        count = len(rows)
        self.count_label.setText(
            f"{count} game{'s' if count != 1 else ''}"
            + (f" · {fmt_duration(sum(stats.get('seconds', 0) for _game, stats in rows))} tracked" if rows else "")
        )

    def _reload_footer(self) -> None:
        stats = library.shelf_stats(self.store.games(), self.controller.session_records())
        self.footer.setText(
            f"Shelf: {stats['total']} games · {stats['completed']} completed · "
            f"{stats['reviewed']} reviews · {stats['favorites']} favourites · "
            f"level {stats['level']} · {fmt_duration(stats['total_tracked_seconds'])} tracked"
        )

    def _tooltip(self, game: dict, stats: dict) -> str:
        lines = [game["name"]]
        meta = []
        if game.get("platform"):
            meta.append(str(game["platform"]))
        if game.get("year"):
            meta.append(str(game["year"]))
        if game.get("genres"):
            meta.append(", ".join(game["genres"][:3]))
        if meta:
            lines.append(" · ".join(meta))
        feel = []
        for key, label in (("pace", "Pace"), ("effort", "Effort"), ("tone", "Tone"), ("focus", "Focus")):
            if game.get(key):
                feel.append(f"{label}: {game[key]}")
        if feel:
            lines.append(" · ".join(feel))
        if game.get("verdict"):
            lines.append(f"“{game['verdict']}”")
        if stats.get("seconds"):
            lines.append(f"{fmt_duration(stats['seconds'])} tracked over {stats.get('sessions', 0)} sessions")
        if game.get("review"):
            review = str(game["review"]).strip().replace("\n", " ")
            lines.append(("⚠ Spoilers: " if game.get("review_spoiler") else "") + review[:240])
        return "\n".join(lines)

    def _cover_url(self, game: dict) -> str:
        cover = str(game.get("cover") or "")
        if cover:
            return cover
        appid = str(game.get("steam_appid") or "")
        return steamstore.cover_url(appid) if appid else ""

    def _cover_loaded(self, url: str) -> None:
        for item in self._items_by_url.get(url, []):
            item.setIcon(QIcon(self.cache.pixmap(url, item.text().splitlines()[0].lstrip("★ "), COVER)))

    # --------------------------------------------------------------- selection
    def _selected_id(self) -> str | None:
        item = self.grid.currentItem()
        return item.data(Qt.ItemDataRole.UserRole) if item is not None else None

    def _selected_game(self) -> dict | None:
        game_id = self._selected_id()
        return self.store.get(game_id) if game_id else None

    def _selection_changed(self) -> None:
        game = self._selected_game()
        enabled = game is not None
        for button in (self.edit_button, self.log_button, self.remove_button):
            button.setEnabled(enabled)
        self.status_combo.setEnabled(enabled)
        if game is None:
            self.detail.setText("Select a game to see its verdict and notes.")
            return
        if game.get("status"):
            index = self.status_combo.findData(game["status"])
            if index >= 0:
                self.status_combo.setCurrentIndex(index)
        stats = library.tracked_stats(self.controller.session_records()).get(game["name"], {})
        bits = [
            library.STATUS_LABELS.get(game.get("status", "backlog"), "Backlog"),
            library.rating_stars(float(game.get("rating") or 0)) if game.get("rating") else "unrated",
        ]
        if game.get("genres"):
            bits.append(", ".join(game["genres"][:3]))
        if game.get("platform"):
            bits.append(str(game["platform"]))
        if stats.get("seconds"):
            bits.append(f"{fmt_duration(stats['seconds'])} tracked")
        if game.get("steam_minutes"):
            bits.append(f"{game['steam_minutes'] / 60:.1f}h on Steam")
        self.detail.setText("  ·  ".join(bits))

    def _shelf_selected(self) -> None:
        item = self.shelf_list.currentItem()
        if item is None:
            return
        kind, value = item.data(Qt.ItemDataRole.UserRole)
        if self._list_id is not None:
            self._list_id = None
            self.list_list.blockSignals(True)
            self.list_list.clearSelection()
            self.list_list.setCurrentItem(None)
            self.list_list.blockSignals(False)
        if kind == "all":
            self._status = None
            self._favorites = False
        elif kind == "favorites":
            self._status = None
            self._favorites = True
        else:
            self._status = value
            self._favorites = False
        self.favorites_check.blockSignals(True)
        self.favorites_check.setChecked(self._favorites)
        self.favorites_check.blockSignals(False)
        self.reload()

    def _list_selected(self) -> None:
        item = self.list_list.currentItem()
        if item is None:
            return
        self._list_id = item.data(Qt.ItemDataRole.UserRole)
        self._status = None
        self._favorites = False
        self.shelf_list.blockSignals(True)
        self.shelf_list.clearSelection()
        self.shelf_list.setCurrentItem(None)
        self.shelf_list.blockSignals(False)
        self.favorites_check.blockSignals(True)
        self.favorites_check.setChecked(False)
        self.favorites_check.blockSignals(False)
        self.reload()

    def _on_search(self, text: str) -> None:
        self._query = text.strip()
        self._populate()

    def _on_favorites(self, _state: int) -> None:
        self._favorites = self.favorites_check.isChecked()
        if self._favorites:
            self._status = None
            self.shelf_list.blockSignals(True)
            for row in range(self.shelf_list.count()):
                if self.shelf_list.item(row).data(Qt.ItemDataRole.UserRole) == ("favorites", None):
                    self.shelf_list.setCurrentRow(row)
            self.shelf_list.blockSignals(False)
        self._populate()

    # ----------------------------------------------------------------- actions
    def _add_game(self) -> None:
        dialog = GameEditDialog(None, self)
        if dialog.exec() == QDialog.DialogCode.Accepted and dialog.values():
            self.controller.save_library_game(dialog.values())
            self.reload()

    def _edit_selected(self) -> None:
        game = self._selected_game()
        if game is None:
            return
        dialog = GameEditDialog(game, self)
        if dialog.exec() == QDialog.DialogCode.Accepted and dialog.values():
            self.controller.save_library_game(dialog.values())
            self.reload()

    def _apply_status(self) -> None:
        game = self._selected_game()
        if game is None:
            return
        status = self.status_combo.currentData()
        if status:
            self.controller.save_library_game({**game, "status": status})
            self.reload()

    def _remove_selected(self) -> None:
        game = self._selected_game()
        if game is None:
            return
        answer = QMessageBox.question(
            self,
            "Remove from shelf",
            f"Remove {game['name']} from the shelf?\n\nTracked sessions are kept. "
            "A tombstone stops the next sync from bringing it back.",
        )
        if answer == QMessageBox.StandardButton.Yes:
            self.controller.remove_library_game(game["id"])
            self.reload()

    def _log_selected(self) -> None:
        game = self._selected_game()
        if game is None:
            return
        names = [item["name"] for item in self.store.games()]
        dialog = ManualSessionDialog(names, self, game=game["name"], platform=str(game.get("platform") or "PC"))
        if dialog.exec() == QDialog.DialogCode.Accepted and dialog.values():
            self.controller.add_manual_session(*dialog.values())
            self.reload()

    def _import_steam(self) -> None:
        dialog = SteamImportDialog(self.store, self)
        if dialog.exec() == QDialog.DialogCode.Accepted:
            self.controller.library_touched()
            self.reload()

    def _discover(self) -> None:
        dialog = DiscoverDialog(self.store, self.cache, self)
        dialog.exec()
        if dialog.added:
            self.controller.library_touched()
        self.reload()

    def _pick(self) -> None:
        dialog = PickDialog(self.controller, self)
        dialog.exec()
        self.reload()

    def _wrapped(self) -> None:
        WrappedDialog(self.controller, self).exec()

    def _year_recap(self) -> None:
        WrappedDialog(self.controller, self, mode="year").exec()

    def _profile(self) -> None:
        ProfileDialog(self.controller, self).exec()

    # ------------------------------------------------------- export / import
    def _export(self) -> None:
        default = self.controller.paths.exports_dir / "game-shelf.json"
        path, _filter = QFileDialog.getSaveFileName(
            self, "Export shelf", str(default), "JSON (*.json)"
        )
        if not path:
            return
        try:
            payload = self.store.payload()
            with open(path, "w", encoding="utf-8", newline="\n") as handle:
                json.dump(payload, handle, indent=2, ensure_ascii=False)
                handle.write("\n")
        except OSError as exc:
            QMessageBox.warning(self, "Export shelf", str(exc))
            return
        self.footer.setText(f"Shelf exported to {path}")

    def _import(self) -> None:
        path, _filter = QFileDialog.getOpenFileName(
            self, "Import shelf", "", "JSON (*.json)"
        )
        if not path:
            return
        try:
            data = json.loads(Path(path).read_text(encoding="utf-8"))
        except (OSError, ValueError) as exc:
            QMessageBox.warning(self, "Import shelf", f"Could not read that file:\n{exc}")
            return
        if isinstance(data, list):
            data = {"games": data, "lists": []}
        if not isinstance(data, dict) or not isinstance(data.get("games", []), list):
            QMessageBox.warning(self, "Import shelf", "That file is not a Game Hours shelf export.")
            return
        changed = self.store.merge(data)
        self.controller.library_touched()
        self.reload()
        QMessageBox.information(
            self,
            "Import shelf",
            "Shelf imported." if changed else "Nothing new — the shelf already had those games.",
        )

    # ------------------------------------------------------------------- lists
    def _selected_list(self) -> dict | None:
        item = self.list_list.currentItem()
        if item is None:
            return None
        return self.store.get_list(item.data(Qt.ItemDataRole.UserRole))

    def _new_list(self) -> None:
        dialog = ListDialog(self.store, None, self)
        if dialog.exec() == QDialog.DialogCode.Accepted and dialog.saved():
            self.controller.library_touched()
            self._list_id = dialog.saved()["id"]
            self.reload()

    def _edit_list(self) -> None:
        record = self._selected_list()
        if record is None:
            return
        dialog = ListDialog(self.store, record, self)
        if dialog.exec() == QDialog.DialogCode.Accepted:
            self.controller.library_touched()
            self.reload()

    def _delete_list(self) -> None:
        record = self._selected_list()
        if record is None:
            return
        answer = QMessageBox.question(self, "Delete list", f"Delete the list “{record['name']}”?")
        if answer == QMessageBox.StandardButton.Yes:
            self.store.remove_list(record["id"])
            self._list_id = None
            self.controller.library_touched()
            self.reload()

    def _add_to_list(self, list_id: str) -> None:
        game = self._selected_game()
        if game is None:
            return
        if self.store.add_to_list(list_id, game["id"]):
            self.controller.library_touched()
            self.footer.setText(f"Added {game['name']} to the list.")
            self.reload()

    # ------------------------------------------------------------- context menu
    def _context_menu(self, position) -> None:
        item = self.grid.itemAt(position)
        if item is None:
            return
        self.grid.setCurrentItem(item)
        game = self._selected_game()
        if game is None:
            return
        menu = QMenu(self)
        status_menu = menu.addMenu("Set status")
        for key, label in library.STATUSES:
            action = status_menu.addAction(label)
            action.setCheckable(True)
            action.setChecked(game.get("status") == key)
            action.triggered.connect(lambda _checked=False, status=key: self._set_status(status))
        menu.addSeparator()
        menu.addAction("Edit / rate…", self._edit_selected)
        menu.addAction("Log a session…", self._log_selected)
        menu.addAction("Copy recommendation", self._copy_recommendation)
        lists = self.store.lists()
        if lists:
            list_menu = menu.addMenu("Add to list")
            for record in lists:
                list_menu.addAction(
                    record["name"],
                    lambda _checked=False, list_id=record["id"]: self._add_to_list(list_id),
                )
        appid = str(game.get("steam_appid") or "")
        if appid.isdigit():
            menu.addAction("Open Steam page", self._open_steam_page)
        menu.addSeparator()
        menu.addAction("Remove from shelf", self._remove_selected)
        menu.exec(self.grid.mapToGlobal(position))

    def _open_steam_page(self) -> None:
        game = self._selected_game()
        if not game:
            return
        appid = str(game.get("steam_appid") or "")
        if appid.isdigit():
            QDesktopServices.openUrl(QUrl(steamstore.store_page(appid)))

    def _copy_recommendation(self) -> None:
        """A shareable recommendation, the local version of "send to a friend"."""
        game = self._selected_game()
        if not game:
            return
        stars = library.rating_stars(float(game.get("rating") or 0)) or "unrated"
        lines = [f"{game['name']} — {stars} on my Game Hours shelf"]
        if game.get("verdict"):
            lines.append(f"Verdict: {game['verdict']}")
        if game.get("review") and not game.get("review_spoiler"):
            lines.append(str(game["review"]).strip()[:600])
        if game.get("steam_appid"):
            lines.append(steamstore.store_page(game["steam_appid"]))
        QApplication.clipboard().setText("\n".join(lines))
        self.footer.setText("Recommendation copied — paste it anywhere.")

    def _set_status(self, status: str) -> None:
        game = self._selected_game()
        if game is None:
            return
        self.controller.save_library_game({**game, "status": status})
        self.reload()

    # ------------------------------------------------------------------ window
    def showEvent(self, event) -> None:
        super().showEvent(event)
        self.reload()

    def closeEvent(self, event) -> None:
        event.ignore()
        self.hide()
