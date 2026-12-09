"""Dialogs for the game shelf.

Kept separate from the main window so each piece is small enough to reason
about: one game editor, one manual logger, one Steam importer, one catalogue
search, one picker, two shareable cards and the list editor.
"""

from __future__ import annotations

import calendar
from datetime import datetime

from PyQt6.QtCore import QDateTime, QSize, Qt, QThread, QUrl, pyqtSignal
from PyQt6.QtGui import QColor, QDesktopServices, QIcon, QPixmap
from PyQt6.QtWidgets import (
    QAbstractItemView,
    QApplication,
    QCheckBox,
    QComboBox,
    QDateTimeEdit,
    QDialog,
    QDialogButtonBox,
    QFileDialog,
    QFormLayout,
    QFrame,
    QHBoxLayout,
    QHeaderView,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QMessageBox,
    QPlainTextEdit,
    QPushButton,
    QScrollArea,
    QSpinBox,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from .. import library, steam, steamstore
from ..store import format_iso
from . import theme
from .covers import CoverCache, placeholder

COVER_SIZE = QSize(128, 170)


def _heading(text: str) -> QLabel:
    label = QLabel(text)
    label.setStyleSheet("font-size: 18px; font-weight: 700;")
    return label


def _hint(text: str) -> QLabel:
    label = QLabel(text)
    label.setObjectName("subtitle")
    label.setWordWrap(True)
    return label


def _card() -> tuple[QFrame, QVBoxLayout]:
    frame = QFrame()
    frame.setObjectName("card")
    layout = QVBoxLayout(frame)
    layout.setContentsMargins(16, 14, 16, 14)
    layout.setSpacing(8)
    return frame, layout


def _template(name: str) -> QPixmap:
    return placeholder(name, QSize(64, 86))


# --------------------------------------------------------------- game editor
class GameEditDialog(QDialog):
    def __init__(self, game: dict | None = None, parent=None, default_status: str = "backlog") -> None:
        super().__init__(parent)
        self.game = dict(game or {})
        self._values: dict | None = None
        self.setWindowTitle("Edit game" if game else "Add a game")
        self.resize(680, 780)
        self.setStyleSheet(theme.QSS)

        outer = QVBoxLayout(self)
        outer.setContentsMargins(20, 18, 20, 18)
        outer.setSpacing(12)
        outer.addWidget(_heading("Edit game" if game else "Add a game"))
        outer.addWidget(
            _hint(
                "A status, a half-star rating and a verdict. Reviews can hide spoilers. "
                "Everything is optional except the name."
            )
        )

        scroll = QScrollArea()
        scroll.setWidgetResizable(True)
        scroll.setFrameShape(QFrame.Shape.NoFrame)
        body = QWidget()
        form = QFormLayout(body)
        form.setContentsMargins(2, 2, 12, 2)
        form.setSpacing(9)
        form.setLabelAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)

        self.name_edit = QLineEdit(str(self.game.get("name") or ""))
        self.name_edit.setPlaceholderText("e.g. Elden Ring")
        form.addRow("Name", self.name_edit)

        self.status_combo = QComboBox()
        for key, label in library.STATUSES:
            self.status_combo.addItem(label, key)
        status = str(self.game.get("status") or default_status)
        self._select_data(self.status_combo, status)
        form.addRow("Status", self.status_combo)

        self.rating_combo = QComboBox()
        for index, label in enumerate(
            ["Not rated", "½", "★", "★½", "★★", "★★½", "★★★", "★★★½", "★★★★", "★★★★½", "★★★★★"]
        ):
            self.rating_combo.addItem(label, index * 0.5)
        self.rating_combo.setCurrentIndex(int(library.normalize_rating(self.game.get("rating")) * 2))
        form.addRow("Rating", self.rating_combo)

        self.verdict_edit = QLineEdit(str(self.game.get("verdict") or ""))
        self.verdict_edit.setPlaceholderText("They cooked · Fine · Why does this exist")
        form.addRow("Verdict", self.verdict_edit)

        self.review_edit = QPlainTextEdit(str(self.game.get("review") or ""))
        self.review_edit.setPlaceholderText("Write like a critic. What worked, what did not, who should play it.")
        self.review_edit.setFixedHeight(96)
        form.addRow("Review", self.review_edit)

        self.spoiler_check = QCheckBox("This review contains spoilers")
        self.spoiler_check.setChecked(bool(self.game.get("review_spoiler")))
        form.addRow("", self.spoiler_check)

        self.favorite_check = QCheckBox("Favourite")
        self.favorite_check.setChecked(bool(self.game.get("favorite")))
        form.addRow("", self.favorite_check)

        self.platform_combo = QComboBox()
        self.platform_combo.setEditable(True)
        self.platform_combo.addItems(library.PLATFORMS)
        self.platform_combo.setCurrentText(str(self.game.get("platform") or "PC"))
        form.addRow("Platform", self.platform_combo)

        self.genres_edit = QLineEdit(", ".join(self.game.get("genres") or []))
        self.genres_edit.setPlaceholderText("RPG, Action")
        form.addRow("Genres", self.genres_edit)

        self.tags_edit = QLineEdit(", ".join(self.game.get("tags") or []))
        self.tags_edit.setPlaceholderText("soulslike, open world")
        form.addRow("Tags", self.tags_edit)

        self.moods_edit = QLineEdit(", ".join(self.game.get("mood_tags") or []))
        self.moods_edit.setPlaceholderText("focused, epic, spooky")
        form.addRow("Moods (for Pick for me)", self.moods_edit)

        self.pace_edit = QLineEdit(str(self.game.get("pace") or ""))
        self.pace_edit.setPlaceholderText("slow burn · steady · breakneck")
        form.addRow("Pace", self.pace_edit)

        self.effort_edit = QLineEdit(str(self.game.get("effort") or ""))
        self.effort_edit.setPlaceholderText("low effort · demanding · punishing")
        form.addRow("Effort", self.effort_edit)

        self.tone_edit = QLineEdit(str(self.game.get("tone") or ""))
        self.tone_edit.setPlaceholderText("cozy · melancholic · chaotic")
        form.addRow("Tone", self.tone_edit)

        self.focus_edit = QLineEdit(str(self.game.get("focus") or ""))
        self.focus_edit.setPlaceholderText("story · systems · reflexes")
        form.addRow("Focus", self.focus_edit)

        self.year_spin = QSpinBox()
        self.year_spin.setRange(0, 2200)
        self.year_spin.setSpecialValueText("Unknown")
        self.year_spin.setValue(int(self.game.get("year") or 0))
        form.addRow("Year", self.year_spin)

        self.released_edit = QLineEdit(str(self.game.get("released") or ""))
        self.released_edit.setPlaceholderText("YYYY-MM-DD (used for wishlist alerts)")
        form.addRow("Release date", self.released_edit)

        self.session_spin = QSpinBox()
        self.session_spin.setRange(0, 900)
        self.session_spin.setSpecialValueText("Unknown")
        self.session_spin.setSuffix(" min")
        self.session_spin.setValue(int(self.game.get("session_minutes") or 0))
        form.addRow("Typical session", self.session_spin)

        self.steam_edit = QLineEdit(str(self.game.get("steam_appid") or ""))
        self.steam_edit.setPlaceholderText("Steam App ID (optional)")
        form.addRow("Steam App ID", self.steam_edit)

        cover_row = QHBoxLayout()
        cover_row.setSpacing(6)
        self.cover_edit = QLineEdit(str(self.game.get("cover") or ""))
        self.cover_edit.setPlaceholderText("Image path or URL — blank uses the Steam cover")
        browse = QPushButton("Browse…")
        browse.clicked.connect(self._browse_cover)
        fetch = QPushButton("Fetch from Steam")
        fetch.clicked.connect(self._fetch_steam)
        cover_row.addWidget(self.cover_edit, 1)
        cover_row.addWidget(browse)
        cover_row.addWidget(fetch)
        form.addRow("Cover", cover_row)

        self.notes_edit = QPlainTextEdit(str(self.game.get("notes") or ""))
        self.notes_edit.setFixedHeight(64)
        self.notes_edit.setPlaceholderText("Private notes, progress, where you left off…")
        form.addRow("Notes", self.notes_edit)

        scroll.setWidget(body)
        outer.addWidget(scroll, 1)

        buttons = QDialogButtonBox()
        save = buttons.addButton("Save game", QDialogButtonBox.ButtonRole.AcceptRole)
        buttons.addButton("Cancel", QDialogButtonBox.ButtonRole.RejectRole)
        save.setObjectName("accent")
        save.clicked.connect(self._on_save)
        buttons.rejected.connect(self.reject)
        outer.addWidget(buttons)

    @staticmethod
    def _select_data(combo: QComboBox, value: str) -> None:
        index = combo.findData(value)
        combo.setCurrentIndex(index if index >= 0 else 0)

    def _browse_cover(self) -> None:
        path, _filter = QFileDialog.getOpenFileName(
            self, "Choose cover art", "", "Images (*.png *.jpg *.jpeg *.webp *.bmp)"
        )
        if path:
            self.cover_edit.setText(path)

    def _fetch_steam(self) -> None:
        appid = self.steam_edit.text().strip()
        name = self.name_edit.text().strip()
        if not (appid.isdigit() or name):
            QMessageBox.information(self, "Fetch from Steam", "Type a name or a Steam App ID first.")
            return
        QApplication.setOverrideCursor(Qt.CursorShape.WaitCursor)
        try:
            info = steamstore.details(appid) if appid.isdigit() else steamstore.lookup(name)
        finally:
            QApplication.restoreOverrideCursor()
        if not info:
            QMessageBox.warning(self, "Fetch from Steam", "Steam did not return a game for that.")
            return
        self.steam_edit.setText(str(info.get("appid") or appid))
        if info.get("name") and not self.name_edit.text().strip():
            self.name_edit.setText(str(info["name"]))
        if info.get("cover"):
            self.cover_edit.setText(str(info["cover"]))
        if info.get("genres") and not self.genres_edit.text().strip():
            self.genres_edit.setText(", ".join(info["genres"]))
        if info.get("year") and not self.year_spin.value():
            try:
                self.year_spin.setValue(int(str(info["year"])[:4]))
            except ValueError:
                pass
        if info.get("released") and not self.released_edit.text().strip():
            self.released_edit.setText(str(info["released"]))
        if info.get("description") and not self.notes_edit.toPlainText().strip():
            self.notes_edit.setPlainText(str(info["description"]))

    def _on_save(self) -> None:
        name = self.name_edit.text().strip()
        if not name:
            QMessageBox.warning(self, "Add a game", "The game needs a name.")
            return
        released_text = self.released_edit.text().strip()
        released = library.normalize_date(released_text)
        if released_text and not released:
            QMessageBox.warning(self, "Add a game", "Release date must be YYYY-MM-DD (or YYYY-MM).")
            return
        game = {
            "name": name,
            "status": self.status_combo.currentData() or "backlog",
            "rating": float(self.rating_combo.currentData() or 0),
            "verdict": self.verdict_edit.text().strip(),
            "review": self.review_edit.toPlainText(),
            "review_spoiler": self.spoiler_check.isChecked(),
            "favorite": self.favorite_check.isChecked(),
            "platform": self.platform_combo.currentText().strip() or "PC",
            "genres": self.genres_edit.text(),
            "tags": self.tags_edit.text(),
            "mood_tags": self.moods_edit.text(),
            "pace": self.pace_edit.text().strip(),
            "effort": self.effort_edit.text().strip(),
            "tone": self.tone_edit.text().strip(),
            "focus": self.focus_edit.text().strip(),
            "year": self.year_spin.value() or None,
            "released": released,
            "session_minutes": self.session_spin.value(),
            "steam_appid": self.steam_edit.text().strip(),
            "cover": self.cover_edit.text().strip(),
            "notes": self.notes_edit.toPlainText(),
        }
        if self.game.get("id"):
            game["id"] = self.game["id"]
            game["added"] = self.game.get("added")
            game["source"] = self.game.get("source") or "manual"
        else:
            game["source"] = "manual"
        self._values = game
        self.accept()

    def values(self) -> dict | None:
        return self._values


# ------------------------------------------------------------- manual logging
class ManualSessionDialog(QDialog):
    """Log a session by hand — console games, a forgotten evening, a LAN night."""

    def __init__(self, game_names: list[str], parent=None, game: str = "", platform: str = "PC") -> None:
        super().__init__(parent)
        self._values: tuple[str, str, str, str] | None = None
        self.setWindowTitle("Log a session")
        self.resize(460, 320)
        self.setStyleSheet(theme.QSS)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(20, 18, 20, 18)
        layout.setSpacing(10)
        layout.addWidget(_heading("Log a session"))
        layout.addWidget(_hint("For console games or a night the tracker missed. It joins the same ledger and charts."))

        self.game_combo = QComboBox()
        self.game_combo.setEditable(True)
        self.game_combo.addItems(sorted({name for name in game_names if name}))
        self.game_combo.setCurrentText(game)
        layout.addWidget(QLabel("Game"))
        layout.addWidget(self.game_combo)

        self.platform_combo = QComboBox()
        self.platform_combo.addItems(library.PLATFORMS)
        self.platform_combo.setCurrentText(platform)
        layout.addWidget(QLabel("Platform"))
        layout.addWidget(self.platform_combo)

        now = QDateTime.currentDateTime()
        self.start_edit = QDateTimeEdit(now.addSecs(-3600))
        self.start_edit.setDisplayFormat("yyyy-MM-dd HH:mm")
        self.start_edit.setCalendarPopup(True)
        self.end_edit = QDateTimeEdit(now)
        self.end_edit.setDisplayFormat("yyyy-MM-dd HH:mm")
        self.end_edit.setCalendarPopup(True)
        layout.addWidget(QLabel("Started (local time)"))
        layout.addWidget(self.start_edit)
        layout.addWidget(QLabel("Ended (local time)"))
        layout.addWidget(self.end_edit)

        buttons = QDialogButtonBox()
        save = buttons.addButton("Save session", QDialogButtonBox.ButtonRole.AcceptRole)
        save.setObjectName("accent")
        buttons.addButton("Cancel", QDialogButtonBox.ButtonRole.RejectRole)
        save.clicked.connect(self._on_save)
        buttons.rejected.connect(self.reject)
        layout.addWidget(buttons)

    def _on_save(self) -> None:
        game = self.game_combo.currentText().strip()
        if not game:
            QMessageBox.warning(self, "Log a session", "Pick a game first.")
            return
        start = self.start_edit.dateTime().toPyDateTime().astimezone()
        end = self.end_edit.dateTime().toPyDateTime().astimezone()
        if end <= start:
            QMessageBox.warning(self, "Log a session", "The end time must be after the start time.")
            return
        self._values = (game, format_iso(start), format_iso(end), self.platform_combo.currentText())
        self.accept()

    def values(self) -> tuple[str, str, str, str] | None:
        return self._values


# ------------------------------------------------------------ Steam importer
class SteamImportDialog(QDialog):
    def __init__(self, store: library.LibraryStore, parent=None) -> None:
        super().__init__(parent)
        self.store = store
        self._games: list[dict] = []
        self._rows: list[dict] = []
        self.setWindowTitle("Import Steam library")
        self.resize(780, 620)
        self.setStyleSheet(theme.QSS)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(20, 18, 20, 18)
        layout.setSpacing(10)
        layout.addWidget(_heading("Import Steam library"))
        layout.addWidget(
            _hint(
                "Installed Steam games and the playtime Steam already recorded. "
                "Games already on your shelf are left alone."
            )
        )

        self.table = QTableWidget(0, 4)
        self.table.setHorizontalHeaderLabels(["ADD", "GAME", "STEAM HOURS", "ON SHELF"])
        self.table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        self.table.setShowGrid(False)
        self.table.verticalHeader().setVisible(False)
        header = self.table.horizontalHeader()
        header.setSectionResizeMode(0, QHeaderView.ResizeMode.ResizeToContents)
        header.setSectionResizeMode(1, QHeaderView.ResizeMode.Stretch)
        header.setSectionResizeMode(2, QHeaderView.ResizeMode.ResizeToContents)
        header.setSectionResizeMode(3, QHeaderView.ResizeMode.ResizeToContents)
        layout.addWidget(self.table, 1)

        bottom = QHBoxLayout()
        bottom.setSpacing(8)
        select_all = QPushButton("Select all")
        select_all.clicked.connect(self._select_all)
        clear = QPushButton("Clear selection")
        clear.clicked.connect(self._clear_selection)
        self.status_combo = QComboBox()
        for key in ("backlog", "playing", "played", "wishlist"):
            self.status_combo.addItem(library.STATUS_LABELS[key], key)
        self.status_combo.setToolTip("Status for the imported games")
        self.count_label = QLabel("")
        self.count_label.setObjectName("subtitle")
        bottom.addWidget(select_all)
        bottom.addWidget(clear)
        bottom.addWidget(QLabel("Add as"))
        bottom.addWidget(self.status_combo)
        bottom.addStretch(1)
        bottom.addWidget(self.count_label)
        layout.addLayout(bottom)

        buttons = QDialogButtonBox()
        add = buttons.addButton("Import selected", QDialogButtonBox.ButtonRole.AcceptRole)
        add.setObjectName("accent")
        buttons.addButton("Cancel", QDialogButtonBox.ButtonRole.RejectRole)
        add.clicked.connect(self._on_import)
        buttons.rejected.connect(self.reject)
        layout.addWidget(buttons)

        self._loaded = False
        self._reload()

    def _reload(self) -> None:
        QApplication.setOverrideCursor(Qt.CursorShape.WaitCursor)
        try:
            installed = steam.games()
            playtimes = steam.read_playtime()
        except Exception:
            installed, playtimes = [], {}
        finally:
            QApplication.restoreOverrideCursor()

        existing_appids = {
            str(game.get("steam_appid")) for game in self.store.games() if game.get("steam_appid")
        }
        existing_names = {game["name"].casefold() for game in self.store.games()}
        rows = []
        for game in installed:
            playtime = playtimes.get(game.appid)
            on_shelf = game.appid in existing_appids or game.name.casefold() in existing_names
            rows.append(
                {
                    "name": game.name,
                    "appid": game.appid,
                    "minutes": playtime.minutes if playtime else 0,
                    "last_played": playtime.last_played if playtime else "",
                    "on_shelf": on_shelf,
                    "cover": steamstore.cover_url(game.appid),
                }
            )
        rows.sort(key=lambda row: (-row["minutes"], row["name"].casefold()))
        self._rows = rows
        self.table.setRowCount(len(rows))
        for index, row in enumerate(rows):
            check = QTableWidgetItem("")
            check.setFlags(
                Qt.ItemFlag.ItemIsEnabled | Qt.ItemFlag.ItemIsUserCheckable
                if not row["on_shelf"]
                else Qt.ItemFlag.NoItemFlags
            )
            check.setCheckState(
                Qt.CheckState.Unchecked if row["on_shelf"] else Qt.CheckState.Checked
            )
            check.setData(Qt.ItemDataRole.UserRole, index)
            self.table.setItem(index, 0, check)
            name_item = QTableWidgetItem(row["name"])
            if row["on_shelf"]:
                name_item.setForeground(QColor(theme.MUTED))
            self.table.setItem(index, 1, name_item)
            hours = f"{row['minutes'] / 60:.1f}h" if row["minutes"] else "—"
            hours_item = QTableWidgetItem(hours)
            hours_item.setTextAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
            self.table.setItem(index, 2, hours_item)
            shelf = QTableWidgetItem("already added" if row["on_shelf"] else "")
            shelf.setForeground(QColor(theme.MUTED))
            self.table.setItem(index, 3, shelf)
        self._loaded = True
        self._update_count()
        if not rows:
            QMessageBox.information(
                self,
                "Import Steam library",
                "No Steam games were found on this PC. Install Steam and a game, or add games with Add game.",
            )

    def _selected_rows(self) -> list[dict]:
        chosen = []
        for index in range(self.table.rowCount()):
            item = self.table.item(index, 0)
            if item is None or item.checkState() != Qt.CheckState.Checked:
                continue
            data_index = item.data(Qt.ItemDataRole.UserRole)
            if isinstance(data_index, int) and 0 <= data_index < len(self._rows):
                chosen.append(self._rows[data_index])
        return chosen

    def _update_count(self) -> None:
        self.count_label.setText(f"{len(self._selected_rows())} selected")

    def _select_all(self) -> None:
        for index in range(self.table.rowCount()):
            item = self.table.item(index, 0)
            if item is not None and item.flags() & Qt.ItemFlag.ItemIsUserCheckable:
                item.setCheckState(Qt.CheckState.Checked)
        self._update_count()

    def _clear_selection(self) -> None:
        for index in range(self.table.rowCount()):
            item = self.table.item(index, 0)
            if item is not None and item.flags() & Qt.ItemFlag.ItemIsUserCheckable:
                item.setCheckState(Qt.CheckState.Unchecked)
        self._update_count()

    def _on_import(self) -> None:
        selected = self._selected_rows()
        if not selected:
            self.accept()
            return
        status = self.status_combo.currentData() or "backlog"
        for row in selected:
            self.store.upsert(
                {
                    "name": row["name"],
                    "status": status,
                    "platform": "PC",
                    "steam_appid": row["appid"],
                    "steam_minutes": row["minutes"],
                    "cover": row["cover"],
                    "source": "steam",
                }
            )
        self.accept()


# -------------------------------------------------------------- store search
class _SearchWorker(QThread):
    ready = pyqtSignal(object)

    def __init__(self, term: str, parent=None) -> None:
        super().__init__(parent)
        self.term = term

    def run(self) -> None:
        try:
            self.ready.emit(steamstore.search(self.term))
        except Exception:
            self.ready.emit([])


class DiscoverDialog(QDialog):
    def __init__(self, store: library.LibraryStore, cache: CoverCache, parent=None) -> None:
        super().__init__(parent)
        self.store = store
        self.cache = cache
        self._hits: list[dict] = []
        self._worker: _SearchWorker | None = None
        self.added: list[str] = []
        self.setWindowTitle("Discover games")
        self.resize(860, 700)
        self.setStyleSheet(theme.QSS)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(20, 18, 20, 18)
        layout.setSpacing(10)
        layout.addWidget(_heading("Discover games"))
        layout.addWidget(_hint("Search the Steam Store catalogue. Add a game straight to your backlog or wishlist."))

        search_row = QHBoxLayout()
        search_row.setSpacing(8)
        self.search = QLineEdit()
        self.search.setPlaceholderText("Search 100,000+ games…")
        self.search.returnPressed.connect(self._search)
        button = QPushButton("Search")
        button.setObjectName("accent")
        button.clicked.connect(self._search)
        search_row.addWidget(self.search, 1)
        search_row.addWidget(button)
        layout.addLayout(search_row)

        self.status_label = QLabel("Type a name and press Enter.")
        self.status_label.setObjectName("subtitle")
        layout.addWidget(self.status_label)

        self.results = QListWidget()
        self.results.setViewMode(QListWidget.ViewMode.IconMode)
        self.results.setResizeMode(QListWidget.ResizeMode.Adjust)
        self.results.setMovement(QListWidget.Movement.Static)
        self.results.setIconSize(QSize(96, 128))
        self.results.setGridSize(QSize(150, 210))
        self.results.setSpacing(6)
        self.results.setWordWrap(True)
        self.results.itemDoubleClicked.connect(lambda *_: self._add("backlog"))
        layout.addWidget(self.results, 1)

        bottom = QHBoxLayout()
        bottom.setSpacing(8)
        backlog = QPushButton("Add to backlog")
        backlog.setObjectName("accent")
        backlog.clicked.connect(lambda: self._add("backlog"))
        wishlist = QPushButton("Add to wishlist")
        wishlist.clicked.connect(lambda: self._add("wishlist"))
        open_page = QPushButton("Open Steam page")
        open_page.clicked.connect(self._open_page)
        trailer = QPushButton("Watch trailer")
        trailer.clicked.connect(self._watch_trailer)
        self.added_label = QLabel("")
        self.added_label.setObjectName("subtitle")
        bottom.addWidget(backlog)
        bottom.addWidget(wishlist)
        bottom.addWidget(open_page)
        bottom.addWidget(trailer)
        bottom.addStretch(1)
        bottom.addWidget(self.added_label)
        layout.addLayout(bottom)

        close = QDialogButtonBox(QDialogButtonBox.StandardButton.Close)
        close.rejected.connect(self.reject)
        layout.addWidget(close)
        self.cache.loaded.connect(self._cover_loaded)

    def _search(self) -> None:
        term = self.search.text().strip()
        if not term:
            return
        if self._worker is not None and self._worker.isRunning():
            return
        self.status_label.setText("Searching Steam…")
        self.results.clear()
        self._worker = _SearchWorker(term, self)
        self._worker.ready.connect(self._show_results)
        self._worker.start()

    def _show_results(self, hits) -> None:
        self._hits = list(hits or [])
        self.status_label.setText(
            f"{len(self._hits)} result(s)" if self._hits else "No results (or Steam is unreachable)."
        )
        for hit in self._hits:
            item = QListWidgetItem(hit["name"])
            item.setData(Qt.ItemDataRole.UserRole, hit["appid"])
            item.setToolTip(
                f"{hit['name']}\nApp ID {hit['appid']}\n{hit.get('price') or 'Price unknown'}"
            )
            item.setIcon(QIcon(self.cache.pixmap(hit.get("cover", ""), hit["name"], QSize(96, 128))))
            self.results.addItem(item)
        if self._hits:
            self.results.setCurrentRow(0)

    def _cover_loaded(self, url: str) -> None:
        for index in range(self.results.count()):
            item = self.results.item(index)
            if item is None:
                continue
            appid = item.data(Qt.ItemDataRole.UserRole)
            if appid and steamstore.cover_url(appid) == url:
                item.setIcon(self.cache.pixmap(url, item.text(), QSize(96, 128)))

    def _current_hit(self) -> dict | None:
        item = self.results.currentItem()
        if item is None:
            return None
        appid = str(item.data(Qt.ItemDataRole.UserRole) or "")
        return next((hit for hit in self._hits if hit["appid"] == appid), None)

    def _add(self, status: str) -> None:
        hit = self._current_hit()
        if hit is None:
            QMessageBox.information(self, "Discover", "Pick a game first.")
            return
        QApplication.setOverrideCursor(Qt.CursorShape.WaitCursor)
        try:
            info = steamstore.details(hit["appid"])
        finally:
            QApplication.restoreOverrideCursor()
        payload = {
            "name": (info.get("name") if info else "") or hit["name"],
            "status": status,
            "platform": "PC",
            "steam_appid": hit["appid"],
            "cover": (info.get("cover") if info else "") or hit.get("cover", ""),
            "genres": ", ".join(info.get("genres") or []) if info else "",
            "year": info.get("year") if info else "",
            "released": info.get("released") if info else "",
            "notes": info.get("description") if info else "",
            "source": "steam",
        }
        record = self.store.upsert(payload)
        self.added.append(record["id"])
        self.added_label.setText(f"Added {len(self.added)} game(s)")
        self.status_label.setText(f"{hit['name']} added to {library.STATUS_LABELS.get(status, status)}.")

    def _open_page(self) -> None:
        hit = self._current_hit()
        if hit is not None:
            QDesktopServices.openUrl(QUrl(steamstore.store_page(hit["appid"])))

    def closeEvent(self, event) -> None:
        worker = self._worker
        if worker is not None and worker.isRunning():
            # A QThread must not be destroyed while it is still running.
            if not worker.wait(14000):
                worker.terminate()
                worker.wait(2000)
        event.accept()

    def _watch_trailer(self) -> None:
        hit = self._current_hit()
        if hit is None:
            QMessageBox.information(self, "Discover", "Pick a game first.")
            return
        QApplication.setOverrideCursor(Qt.CursorShape.WaitCursor)
        try:
            info = steamstore.details(hit["appid"])
        finally:
            QApplication.restoreOverrideCursor()
        for movie in (info or {}).get("movies") or []:
            url = movie.get("mp4") or movie.get("webm")
            if url:
                QDesktopServices.openUrl(QUrl(url))
                return
        QDesktopServices.openUrl(QUrl(steamstore.store_page(hit["appid"])))


# -------------------------------------------------------------------- picker
class PickDialog(QDialog):
    TIME_CHOICES = [
        ("Any amount of time", 0),
        ("15 minutes", 15),
        ("30 minutes", 30),
        ("1 hour", 60),
        ("2 hours", 120),
        ("3 hours", 180),
        ("The whole evening", 300),
    ]

    def __init__(self, controller, parent=None) -> None:
        super().__init__(parent)
        self.controller = controller
        self._current: dict | None = None
        self._cover_url = ""
        self.cache = controller.cover_cache
        self.setWindowTitle("Pick for me")
        self.resize(720, 480)
        self.setStyleSheet(theme.QSS)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(20, 18, 20, 18)
        layout.setSpacing(12)
        layout.addWidget(_heading("Pick for me"))
        layout.addWidget(
            _hint("Tell it your mood and how long you have. One pick from your own backlog, not another list to scroll.")
        )

        controls = QHBoxLayout()
        controls.setSpacing(10)
        self.mood_combo = QComboBox()
        for key, label in library.MOOD_LABELS.items():
            self.mood_combo.addItem(label, key)
        self.time_combo = QComboBox()
        for label, minutes in self.TIME_CHOICES:
            self.time_combo.addItem(label, minutes)
        controls.addWidget(QLabel("Mood"))
        controls.addWidget(self.mood_combo, 1)
        controls.addWidget(QLabel("Time"))
        controls.addWidget(self.time_combo, 1)
        pick = QPushButton("Pick a game")
        pick.setObjectName("accent")
        pick.clicked.connect(self._pick)
        controls.addWidget(pick)
        layout.addLayout(controls)

        frame, frame_layout = _card()
        result = QHBoxLayout()
        result.setSpacing(16)
        self.cover = QLabel()
        self.cover.setFixedSize(COVER_SIZE)
        self.cover.setPixmap(placeholder("?", COVER_SIZE))
        result.addWidget(self.cover)
        text = QVBoxLayout()
        text.setSpacing(4)
        self.name_label = QLabel("Nothing picked yet")
        self.name_label.setStyleSheet("font-size: 22px; font-weight: 700;")
        self.meta_label = QLabel("Press Pick a game")
        self.meta_label.setObjectName("subtitle")
        self.reason_label = QLabel("")
        self.reason_label.setWordWrap(True)
        self.reason_label.setStyleSheet(f"color: {theme.ACCENT}; font-size: 12px;")
        text.addWidget(self.name_label)
        text.addWidget(self.meta_label)
        text.addWidget(self.reason_label)
        text.addStretch(1)
        actions = QHBoxLayout()
        self.start_button = QPushButton("Mark as playing")
        self.start_button.setEnabled(False)
        self.start_button.clicked.connect(self._start_playing)
        again = QPushButton("Pick again")
        again.clicked.connect(self._pick)
        actions.addWidget(self.start_button)
        actions.addWidget(again)
        actions.addStretch(1)
        text.addLayout(actions)
        result.addLayout(text, 1)
        frame_layout.addLayout(result)
        layout.addWidget(frame, 1)

        buttons = QDialogButtonBox(QDialogButtonBox.StandardButton.Close)
        buttons.rejected.connect(self.reject)
        layout.addWidget(buttons)
        self.cache.loaded.connect(self._cover_loaded)

    def _pick(self) -> None:
        mood = self.mood_combo.currentData() or "anything"
        minutes = int(self.time_combo.currentData() or 0)
        game, reason = library.pick_game(
            self.controller.library.games(), self.controller.session_records(), mood, minutes
        )
        self._current = game
        self.start_button.setEnabled(game is not None)
        if game is None:
            self.name_label.setText("Nothing to pick")
            self.meta_label.setText("")
            self.reason_label.setText(reason)
            self.cover.setPixmap(placeholder("?", COVER_SIZE))
            return
        self.name_label.setText(game["name"])
        meta = [library.STATUS_LABELS.get(game.get("status", "backlog"), "")]
        if game.get("genres"):
            meta.append(", ".join(game["genres"][:3]))
        if game.get("year"):
            meta.append(str(game["year"]))
        if game.get("platform"):
            meta.append(str(game["platform"]))
        self.meta_label.setText(" · ".join(part for part in meta if part))
        self.reason_label.setText(reason)
        self._cover_url = self._cover_for(game)
        self.cover.setPixmap(self.cache.pixmap(self._cover_url, game["name"], COVER_SIZE))

    def _cover_for(self, game: dict) -> str:
        cover = str(game.get("cover") or "")
        if cover:
            return cover
        appid = str(game.get("steam_appid") or "")
        return steamstore.cover_url(appid) if appid else ""

    def _cover_loaded(self, url: str) -> None:
        if self._current is not None and url == self._cover_url:
            self.cover.setPixmap(self.cache.pixmap(url, self._current["name"], COVER_SIZE))

    def _start_playing(self) -> None:
        if self._current is None:
            return
        self.controller.save_library_game({**self._current, "status": "playing"})
        self.name_label.setText(self._current["name"])
        self.reason_label.setText("Marked as playing. Launch it and the hours start by themselves.")


# ------------------------------------------------------------- wrapped/profile
class WrappedDialog(QDialog):
    """Month wrapped or the Spotify-style year in review, depending on ``mode``."""

    def __init__(self, controller, parent=None, mode: str = "month") -> None:
        super().__init__(parent)
        self.controller = controller
        self.mode = "year" if mode == "year" else "month"
        self._image = None
        self._summary = ""
        self.setWindowTitle("Year in review" if self.mode == "year" else "Month wrapped")
        self.resize(640, 920 if self.mode == "year" else 900)
        self.setStyleSheet(theme.QSS)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(18, 16, 18, 16)
        layout.setSpacing(10)
        head = QHBoxLayout()
        head.addWidget(_heading("Year in review" if self.mode == "year" else "Month wrapped"))
        head.addStretch(1)
        self.period_combo = QComboBox()
        now = datetime.now()
        if self.mode == "year":
            for year in range(now.year, now.year - 6, -1):
                self.period_combo.addItem(str(year), ("year", year))
        else:
            for offset in range(0, 24):
                year = now.year
                month = now.month - offset
                while month <= 0:
                    month += 12
                    year -= 1
                self.period_combo.addItem(f"{calendar.month_name[month]} {year}", ("month", year, month))
        self.period_combo.currentIndexChanged.connect(self._refresh)
        head.addWidget(self.period_combo)
        layout.addLayout(head)
        if self.mode == "year":
            hint = (
                "Your whole year as a Spotify-style recap: top game, month-by-month hours, "
                "streaks and your gaming personality. Nothing leaves this PC unless you share it."
            )
        else:
            hint = "Your tracked month as a shareable card. Nothing leaves this PC unless you save or copy it."
        layout.addWidget(_hint(hint))

        self.preview = QLabel()
        self.preview.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.preview.setMinimumSize(520, 620)
        layout.addWidget(self.preview, 1)

        self.summary = QLabel("")
        self.summary.setObjectName("subtitle")
        self.summary.setWordWrap(True)
        layout.addWidget(self.summary)

        buttons = QHBoxLayout()
        save = QPushButton("Save card…")
        save.setObjectName("accent")
        save.clicked.connect(self._save)
        copy = QPushButton("Copy summary")
        copy.clicked.connect(self._copy)
        close = QPushButton("Close")
        close.clicked.connect(self.accept)
        buttons.addWidget(save)
        buttons.addWidget(copy)
        buttons.addStretch(1)
        buttons.addWidget(close)
        layout.addLayout(buttons)

        self._refresh()

    def _refresh(self) -> None:
        data = self.period_combo.currentData()
        if not data:
            return
        try:
            from .. import cards

            if data[0] == "year":
                year = int(data[1])
                stats = self.controller.year_stats(year)
                self._summary = cards.year_summary(stats)
                self._image = cards.render_year_wrapped(stats)
            else:
                _mode, year, month = data
                stats = self.controller.wrapped_stats(int(year), int(month))
                self._summary = cards.wrapped_summary(stats)
                self._image = cards.render_wrapped(stats)
        except Exception as exc:
            self._image = None
            self.summary.setText(f"Could not render the card: {exc}")
            return
        import io

        buffer = io.BytesIO()
        self._image.save(buffer, format="PNG")
        pixmap = QPixmap()
        pixmap.loadFromData(buffer.getvalue())
        if not pixmap.isNull():
            self.preview.setPixmap(
                pixmap.scaled(520, 650, Qt.AspectRatioMode.KeepAspectRatio, Qt.TransformationMode.SmoothTransformation)
            )
        self.summary.setText(self._summary.replace("\n", "  ·  "))

    def _save(self) -> None:
        if self._image is None:
            return
        data = self.period_combo.currentData()
        if data and data[0] == "year":
            default = self.controller.paths.exports_dir / f"GameHours-Year-In-Review-{data[1]}.png"
        else:
            _mode, year, month = data
            default = self.controller.paths.exports_dir / f"GameHours-Wrapped-{year}-{month:02d}.png"
        path, _filter = QFileDialog.getSaveFileName(self, "Save card", str(default), "PNG image (*.png)")
        if not path:
            return
        try:
            self._image.save(path, format="PNG")
        except Exception as exc:
            QMessageBox.warning(self, "Save card", str(exc))
            return
        QMessageBox.information(self, "Saved", f"Card saved to\n{path}")

    def _copy(self) -> None:
        QApplication.clipboard().setText(self._summary)
        self.summary.setText("Summary copied to the clipboard.")


def controller_summary(stats) -> str:
    from .. import cards

    return cards.wrapped_summary(stats)


class ProfileDialog(QDialog):
    def __init__(self, controller, parent=None) -> None:
        super().__init__(parent)
        self.controller = controller
        self._image = None
        self._summary = ""
        self.setWindowTitle("Player card")
        self.resize(640, 820)
        self.setStyleSheet(theme.QSS)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(18, 16, 18, 16)
        layout.setSpacing(10)
        layout.addWidget(_heading("Player card"))
        layout.addWidget(_hint("Your shelf, hours, taste and badges on one card. Built from your library and tracked sessions."))

        self.preview = QLabel()
        self.preview.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.preview.setMinimumSize(520, 520)
        layout.addWidget(self.preview, 1)

        self.summary = QLabel("")
        self.summary.setObjectName("subtitle")
        self.summary.setWordWrap(True)
        layout.addWidget(self.summary)

        buttons = QHBoxLayout()
        save = QPushButton("Save card…")
        save.setObjectName("accent")
        save.clicked.connect(self._save)
        copy = QPushButton("Copy summary")
        copy.clicked.connect(self._copy)
        close = QPushButton("Close")
        close.clicked.connect(self.accept)
        buttons.addWidget(save)
        buttons.addWidget(copy)
        buttons.addStretch(1)
        buttons.addWidget(close)
        layout.addLayout(buttons)

        self._refresh()

    def _refresh(self) -> None:
        stats = self.controller.profile_stats()
        self._summary = controller_profile_summary(stats)
        try:
            from .. import cards

            self._image = cards.render_profile(stats)
        except Exception as exc:
            self._image = None
            self.summary.setText(f"Could not render the card: {exc}")
            return
        import io

        buffer = io.BytesIO()
        self._image.save(buffer, format="PNG")
        pixmap = QPixmap()
        pixmap.loadFromData(buffer.getvalue())
        if not pixmap.isNull():
            self.preview.setPixmap(
                pixmap.scaled(520, 520, Qt.AspectRatioMode.KeepAspectRatio, Qt.TransformationMode.SmoothTransformation)
            )
        self.summary.setText(self._summary.replace("\n", "  ·  "))

    def _save(self) -> None:
        if self._image is None:
            return
        default = self.controller.paths.exports_dir / "GameHours-Player-Card.png"
        path, _filter = QFileDialog.getSaveFileName(self, "Save player card", str(default), "PNG image (*.png)")
        if not path:
            return
        try:
            self._image.save(path, format="PNG")
        except Exception as exc:
            QMessageBox.warning(self, "Save card", str(exc))
            return
        QMessageBox.information(self, "Saved", f"Card saved to\n{path}")

    def _copy(self) -> None:
        QApplication.clipboard().setText(self._summary)
        self.summary.setText("Summary copied to the clipboard.")


def controller_profile_summary(stats) -> str:
    from .. import cards

    return cards.profile_summary(stats)


# ----------------------------------------------------------------- list editor
class ListDialog(QDialog):
    def __init__(self, store: library.LibraryStore, record: dict | None = None, parent=None) -> None:
        super().__init__(parent)
        self.store = store
        self.record = dict(record or {})
        self._saved: dict | None = None
        self.setWindowTitle("Edit list" if record else "New list")
        self.resize(640, 560)
        self.setStyleSheet(theme.QSS)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(20, 18, 20, 18)
        layout.setSpacing(10)
        layout.addWidget(_heading("Edit list" if record else "New list"))
        layout.addWidget(_hint("A ranked shelf with a note on every entry. Private to you."))

        top = QHBoxLayout()
        self.name_edit = QLineEdit(str(self.record.get("name") or ""))
        self.name_edit.setPlaceholderText("Best of 2026")
        self.ranked_check = QCheckBox("Ranked")
        self.ranked_check.setChecked(bool(self.record.get("ranked")))
        top.addWidget(QLabel("Name"))
        top.addWidget(self.name_edit, 1)
        top.addWidget(self.ranked_check)
        layout.addLayout(top)

        self.table = QTableWidget(0, 2)
        self.table.setHorizontalHeaderLabels(["GAME", "NOTE"])
        self.table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        self.table.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        self.table.setShowGrid(False)
        self.table.verticalHeader().setVisible(False)
        self.table.horizontalHeader().setSectionResizeMode(0, QHeaderView.ResizeMode.Stretch)
        self.table.horizontalHeader().setSectionResizeMode(1, QHeaderView.ResizeMode.Stretch)
        self.table.setEditTriggers(
            QAbstractItemView.EditTrigger.DoubleClicked | QAbstractItemView.EditTrigger.EditKeyPressed
        )
        layout.addWidget(self.table, 1)

        add_row = QHBoxLayout()
        self.game_combo = QComboBox()
        self.game_combo.setEditable(True)
        add_row.addWidget(self.game_combo, 1)
        add = QPushButton("Add")
        add.clicked.connect(self._add_game)
        add_row.addWidget(add)
        layout.addLayout(add_row)

        moves = QHBoxLayout()
        up = QPushButton("Move up")
        up.clicked.connect(lambda: self._move(-1))
        down = QPushButton("Move down")
        down.clicked.connect(lambda: self._move(1))
        remove = QPushButton("Remove")
        remove.setObjectName("danger")
        remove.clicked.connect(self._remove_entry)
        moves.addWidget(up)
        moves.addWidget(down)
        moves.addWidget(remove)
        moves.addStretch(1)
        layout.addLayout(moves)

        buttons = QDialogButtonBox()
        save = buttons.addButton("Save list", QDialogButtonBox.ButtonRole.AcceptRole)
        save.setObjectName("accent")
        buttons.addButton("Cancel", QDialogButtonBox.ButtonRole.RejectRole)
        save.clicked.connect(self._on_save)
        buttons.rejected.connect(self.reject)
        layout.addWidget(buttons)

        self._games = {game["id"]: game for game in self.store.games()}
        self._fill_rows()
        self._populate_combo()

    def _populate_combo(self) -> None:
        added = {
            self.table.item(row, 0).data(Qt.ItemDataRole.UserRole)
            for row in range(self.table.rowCount())
            if self.table.item(row, 0) is not None
        }
        self.game_combo.clear()
        for game in sorted(self._games.values(), key=lambda item: item["name"].casefold()):
            if game["id"] in added:
                continue
            self.game_combo.addItem(game["name"], game["id"])

    def _fill_rows(self) -> None:
        entries = self.record.get("entries") or []
        self.table.setRowCount(0)
        for entry in entries:
            game = self._games.get(entry.get("game_id"))
            if game is None:
                continue
            row = self.table.rowCount()
            self.table.insertRow(row)
            name_item = QTableWidgetItem(game["name"])
            name_item.setData(Qt.ItemDataRole.UserRole, game["id"])
            name_item.setFlags(Qt.ItemFlag.ItemIsEnabled | Qt.ItemFlag.ItemIsSelectable)
            note_item = QTableWidgetItem(str(entry.get("note") or ""))
            self.table.setItem(row, 0, name_item)
            self.table.setItem(row, 1, note_item)

    def _add_game(self) -> None:
        game_id = self.game_combo.currentData()
        text = self.game_combo.currentText().strip()
        if game_id is None and text:
            match = next((game for game in self._games.values() if game["name"].casefold() == text.casefold()), None)
            game_id = match["id"] if match else None
        if not game_id or game_id not in self._games:
            QMessageBox.information(self, "Add to list", "Pick a game from your shelf.")
            return
        row = self.table.rowCount()
        self.table.insertRow(row)
        name_item = QTableWidgetItem(self._games[game_id]["name"])
        name_item.setData(Qt.ItemDataRole.UserRole, game_id)
        name_item.setFlags(Qt.ItemFlag.ItemIsEnabled | Qt.ItemFlag.ItemIsSelectable)
        self.table.setItem(row, 0, name_item)
        self.table.setItem(row, 1, QTableWidgetItem(""))
        self.table.selectRow(row)
        self._populate_combo()

    def _remove_entry(self) -> None:
        row = self.table.currentRow()
        if row >= 0:
            self.table.removeRow(row)
            self._populate_combo()

    def _move(self, delta: int) -> None:
        row = self.table.currentRow()
        target = row + delta
        if row < 0 or target < 0 or target >= self.table.rowCount():
            return
        name_item = self.table.takeItem(row, 0)
        note_item = self.table.takeItem(row, 1)
        self.table.removeRow(row)
        self.table.insertRow(target)
        self.table.setItem(target, 0, name_item)
        self.table.setItem(target, 1, note_item)
        self.table.selectRow(target)

    def _on_save(self) -> None:
        name = self.name_edit.text().strip()
        if not name:
            QMessageBox.warning(self, "Save list", "Give the list a name.")
            return
        entries = []
        for row in range(self.table.rowCount()):
            item = self.table.item(row, 0)
            if item is None:
                continue
            note_item = self.table.item(row, 1)
            entries.append(
                {
                    "game_id": item.data(Qt.ItemDataRole.UserRole),
                    "note": note_item.text() if note_item else "",
                }
            )
        payload = {
            "id": self.record.get("id"),
            "name": name,
            "ranked": self.ranked_check.isChecked(),
            "entries": entries,
        }
        self._saved = self.store.save_list(payload)
        self.accept()

    def saved(self) -> dict | None:
        return self._saved
