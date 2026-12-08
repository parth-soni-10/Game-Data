"""Qt dialogs: add a game, remove a game, edit one session."""

from __future__ import annotations

from pathlib import Path

from PyQt6.QtCore import QDateTime, Qt
from PyQt6.QtWidgets import (
    QAbstractItemView,
    QDateTimeEdit,
    QDialog,
    QDialogButtonBox,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QListWidgetItem,
    QMessageBox,
    QPushButton,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
)

from .. import procs
from ..config import GameList
from ..store import format_iso, parse_iso
from . import theme


class AddGameDialog(QDialog):
    """Pick a process that is running right now and give it a display name."""

    def __init__(self, games: GameList, parent=None) -> None:
        super().__init__(parent)
        self.games = games
        self._candidates = procs.candidates()
        # The display name follows the selected process until the user types in it.
        self._name_typed = False
        self.setWindowTitle("Add a game")
        self.resize(720, 560)
        self.setStyleSheet(theme.QSS)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(18, 18, 18, 18)
        layout.setSpacing(10)

        heading = QLabel("Add a game")
        heading.setStyleSheet("font-size: 17px; font-weight: 700;")
        layout.addWidget(heading)

        hint = QLabel(
            "Steam games are detected automatically — add a game here only if it is not from Steam. "
            "Pick its own .exe, not Epic or a launcher. System processes are hidden; "
            "start the game first so it appears here."
        )
        hint.setObjectName("subtitle")
        hint.setWordWrap(True)
        layout.addWidget(hint)

        self.search = QLineEdit()
        self.search.setPlaceholderText("Filter running processes…")
        self.search.textChanged.connect(self._populate)
        layout.addWidget(self.search)

        self.table = QTableWidget(0, 2)
        self.table.setHorizontalHeaderLabels(["PROCESS", "PATH"])
        self.table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
        self.table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
        self.table.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
        self.table.setShowGrid(False)
        self.table.verticalHeader().setVisible(False)
        self.table.horizontalHeader().setSectionResizeMode(0, self.table.horizontalHeader().ResizeMode.ResizeToContents)
        self.table.horizontalHeader().setSectionResizeMode(1, self.table.horizontalHeader().ResizeMode.Stretch)
        self.table.itemSelectionChanged.connect(self._selection_changed)
        layout.addWidget(self.table, 1)

        name_row = QHBoxLayout()
        name_row.setSpacing(8)
        name_label = QLabel("Display name")
        name_label.setObjectName("cardTitle")
        self.name_edit = QLineEdit()
        self.name_edit.setPlaceholderText("e.g. Valorant")
        self.name_edit.textEdited.connect(self._on_name_typed)
        name_row.addWidget(name_label)
        name_row.addWidget(self.name_edit, 1)
        layout.addLayout(name_row)

        buttons = QDialogButtonBox()
        add_button = buttons.addButton("Add game", QDialogButtonBox.ButtonRole.AcceptRole)
        buttons.addButton("Cancel", QDialogButtonBox.ButtonRole.RejectRole)
        add_button.clicked.connect(self._on_add)
        buttons.rejected.connect(self.reject)
        layout.addWidget(buttons)

        self._populate()

    def _populate(self) -> None:
        needle = self.search.text().strip().lower()
        matches = [candidate for candidate in self._candidates if needle in candidate.name.lower()]
        self.table.setRowCount(len(matches))
        for row, candidate in enumerate(matches):
            name_item = QTableWidgetItem(candidate.name)
            name_item.setData(Qt.ItemDataRole.UserRole, candidate.name)
            path_item = QTableWidgetItem(candidate.path or "—")
            path_item.setToolTip(candidate.path or "Path unavailable (protected process)")
            self.table.setItem(row, 0, name_item)
            self.table.setItem(row, 1, path_item)
        if matches:
            self.table.selectRow(0)

    def _on_name_typed(self, _text: str) -> None:
        self._name_typed = True

    def _selection_changed(self) -> None:
        row = self.table.currentRow()
        if row < 0:
            return
        item = self.table.item(row, 0)
        if item is None:
            return
        # Keep the name in step with the selection: picking cs2.exe after
        # another row used to leave that row's service name behind.
        if not self._name_typed:
            process = item.data(Qt.ItemDataRole.UserRole) or item.text()
            self.name_edit.setText(Path(process).stem)

    def _on_add(self) -> None:
        row = self.table.currentRow()
        if row < 0:
            QMessageBox.information(self, "Add a game", "Pick a running process first.")
            return
        item = self.table.item(row, 0)
        process = (item.data(Qt.ItemDataRole.UserRole) or item.text()) if item else ""
        display = self.name_edit.text().strip()
        try:
            self.games.add(process, display)
        except ValueError as exc:
            QMessageBox.warning(self, "Add a game", str(exc))
            return
        self.accept()


class RemoveGameDialog(QDialog):
    def __init__(self, games: GameList, parent=None) -> None:
        super().__init__(parent)
        self.games = games
        self.setWindowTitle("Remove a game")
        self.resize(480, 420)
        self.setStyleSheet(theme.QSS)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(18, 18, 18, 18)
        layout.setSpacing(10)
        heading = QLabel("Remove a game")
        heading.setStyleSheet("font-size: 17px; font-weight: 700;")
        layout.addWidget(heading)
        hint = QLabel("Removing a game stops tracking it. Past sessions are kept.")
        hint.setObjectName("subtitle")
        hint.setWordWrap(True)
        layout.addWidget(hint)

        self.list = QListWidget()
        layout.addWidget(self.list, 1)

        buttons = QHBoxLayout()
        self.remove_button = QPushButton("Remove selected")
        self.remove_button.setObjectName("danger")
        self.remove_button.clicked.connect(self._remove_selected)
        close_button = QPushButton("Close")
        close_button.clicked.connect(self.accept)
        buttons.addWidget(self.remove_button)
        buttons.addStretch(1)
        buttons.addWidget(close_button)
        layout.addLayout(buttons)

        self._reload()

    def _reload(self) -> None:
        self.list.clear()
        items = sorted(self.games.items().items(), key=lambda item: item[1].lower())
        for process, display in items:
            entry = QListWidgetItem(f"{display}   ({process})")
            entry.setData(Qt.ItemDataRole.UserRole, process)
            self.list.addItem(entry)
        self.remove_button.setEnabled(bool(items))
        if not items:
            placeholder = QListWidgetItem("No games tracked yet")
            placeholder.setFlags(Qt.ItemFlag.NoItemFlags)
            self.list.addItem(placeholder)

    def _remove_selected(self) -> None:
        item = self.list.currentItem()
        if item is None:
            return
        process = item.data(Qt.ItemDataRole.UserRole)
        if process:
            self.games.remove(process)
        self._reload()


class SessionEditDialog(QDialog):
    """Edit one session. Times are shown in local time, stored as UTC."""

    def __init__(self, record: dict, parent=None) -> None:
        super().__init__(parent)
        self._values: tuple[str, str, str] | None = None
        self.setWindowTitle("Edit session")
        self.resize(440, 250)
        self.setStyleSheet(theme.QSS)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(18, 18, 18, 18)
        layout.setSpacing(10)
        heading = QLabel("Edit session")
        heading.setStyleSheet("font-size: 17px; font-weight: 700;")
        layout.addWidget(heading)

        self.game_edit = QLineEdit(str(record.get("game", "")))
        layout.addWidget(QLabel("Game"))
        layout.addWidget(self.game_edit)

        layout.addWidget(QLabel("Started (local time)"))
        self.start_edit = self._make_editor(record.get("start"))
        layout.addWidget(self.start_edit)

        layout.addWidget(QLabel("Ended (local time)"))
        self.end_edit = self._make_editor(record.get("end"))
        layout.addWidget(self.end_edit)

        buttons = QDialogButtonBox()
        save_button = buttons.addButton("Save", QDialogButtonBox.ButtonRole.AcceptRole)
        buttons.addButton("Cancel", QDialogButtonBox.ButtonRole.RejectRole)
        save_button.clicked.connect(self._on_save)
        buttons.rejected.connect(self.reject)
        layout.addWidget(buttons)

    @staticmethod
    def _make_editor(value) -> QDateTimeEdit:
        editor = QDateTimeEdit()
        editor.setDisplayFormat("yyyy-MM-dd HH:mm:ss")
        editor.setCalendarPopup(True)
        try:
            moment = parse_iso(value).astimezone()
            editor.setDateTime(QDateTime.fromSecsSinceEpoch(int(moment.timestamp())))
        except Exception:
            editor.setDateTime(QDateTime.currentDateTime())
        return editor

    def _on_save(self) -> None:
        game = self.game_edit.text().strip()
        if not game:
            QMessageBox.warning(self, "Edit session", "The game name cannot be empty.")
            return
        # QDateTime gives naive local time; astimezone() attaches the local zone.
        start = self.start_edit.dateTime().toPyDateTime().astimezone()
        end = self.end_edit.dateTime().toPyDateTime().astimezone()
        if end <= start:
            QMessageBox.warning(self, "Edit session", "The end time must be after the start time.")
            return
        self._values = (game, format_iso(start), format_iso(end))
        self.accept()

    def values(self) -> tuple[str, str, str] | None:
        return self._values
