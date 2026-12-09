"""The dashboard window.

Opens from the tray, closes back to the tray (hiding, not quitting), and reads
the same sessions.json the sync writes. Reload happens on a session ending, on
a sync, and after local edits — all through controller.sessions_changed.
"""

from __future__ import annotations

from datetime import date

from PyQt6.QtCore import QTimer, Qt
from PyQt6.QtGui import QColor, QIcon, QImage, QPixmap
from PyQt6.QtWidgets import (
    QAbstractItemView,
    QButtonGroup,
    QDialog,
    QFrame,
    QHBoxLayout,
    QHeaderView,
    QLabel,
    QMainWindow,
    QMessageBox,
    QPushButton,
    QTableWidget,
    QTableWidgetItem,
    QVBoxLayout,
    QWidget,
)

from ..formatting import fmt_duration
from ..icons import create_image
from ..store import parse_iso
from . import theme
from .aggregate import build_period, records_in_period, shift_anchor
from .charts import GameTotalsChart, HoursChart
from .dialogs import SessionEditDialog

PERIODS = [("weekly", "Weekly"), ("monthly", "Monthly"), ("yearly", "Yearly")]


def _qicon(image) -> QIcon:
    image = image.convert("RGBA")
    data = image.tobytes("raw", "RGBA")
    qimage = QImage(data, image.width, image.height, QImage.Format.Format_RGBA8888).copy()
    return QIcon(QPixmap.fromImage(qimage))


def _table(columns: list[str]) -> QTableWidget:
    table = QTableWidget(0, len(columns))
    table.setHorizontalHeaderLabels(columns)
    table.setEditTriggers(QAbstractItemView.EditTrigger.NoEditTriggers)
    table.setSelectionBehavior(QAbstractItemView.SelectionBehavior.SelectRows)
    table.setSelectionMode(QAbstractItemView.SelectionMode.SingleSelection)
    table.setShowGrid(False)
    table.setWordWrap(False)
    table.verticalHeader().setVisible(False)
    table.horizontalHeader().setStretchLastSection(True)
    return table


class StatCard(QFrame):
    def __init__(self, label: str, parent=None) -> None:
        super().__init__(parent)
        self.setObjectName("card")
        layout = QVBoxLayout(self)
        layout.setContentsMargins(16, 12, 16, 12)
        layout.setSpacing(4)
        caption = QLabel(label.upper())
        caption.setObjectName("statLabel")
        self.value = QLabel("—")
        self.value.setObjectName("statValue")
        self.note = QLabel("")
        self.note.setObjectName("statNote")
        layout.addWidget(caption)
        layout.addWidget(self.value)
        layout.addWidget(self.note)

    def set(self, value: str, note: str = "", compact: bool = False) -> None:
        self.value.setText(value)
        self.value.setStyleSheet(f"font-size: {18 if compact else 24}px; font-weight: 700;")
        self.note.setText(note)
        self.value.setToolTip(value)


class LiveCard(QFrame):
    def __init__(self, parent=None) -> None:
        super().__init__(parent)
        self.setObjectName("card")
        layout = QVBoxLayout(self)
        layout.setContentsMargins(16, 12, 16, 12)
        layout.setSpacing(4)

        heading = QHBoxLayout()
        heading.setSpacing(6)
        self.dot = QLabel("●")
        self.dot.setObjectName("liveDot")
        caption = QLabel("CURRENTLY PLAYING")
        caption.setObjectName("statLabel")
        heading.addWidget(self.dot)
        heading.addWidget(caption)
        heading.addStretch(1)

        self.value = QLabel("Nothing running")
        self.value.setObjectName("statValue")
        self.value.setStyleSheet("font-size: 20px; font-weight: 700;")
        self.note = QLabel("Tracking resumes automatically")
        self.note.setObjectName("statNote")

        layout.addLayout(heading)
        layout.addWidget(self.value)
        layout.addWidget(self.note)

    def set_live(self, sessions: list[dict]) -> None:
        if not sessions:
            self.dot.setStyleSheet(f"color: {theme.MUTED};")
            self.value.setText("Nothing running")
            self.value.setStyleSheet(f"font-size: 20px; font-weight: 700; color: {theme.MUTED};")
            self.note.setText("Tracking resumes automatically")
            self.value.setToolTip("")
            return
        first = sessions[0]
        extra = len(sessions) - 1
        label = first["game"] + (f"  +{extra} more" if extra else "")
        self.dot.setStyleSheet(f"color: {theme.OK};")
        self.value.setStyleSheet("font-size: 20px; font-weight: 700;")
        self.value.setText(label)
        if extra:
            self.note.setText(f"{fmt_duration(first['elapsed'], show_seconds=True)} · " + ", ".join(
                session["game"] for session in sessions[1:]
            ))
        else:
            self.note.setText(f"{fmt_duration(first['elapsed'], show_seconds=True)} elapsed")
        self.value.setToolTip(", ".join(session["game"] for session in sessions))


class DashboardWindow(QMainWindow):
    def __init__(self, controller) -> None:
        super().__init__()
        self.controller = controller
        self.kind = "weekly"
        self.anchor = date.today()
        self._colors: dict[str, str] = {}
        self._period = None

        self.setWindowTitle("Game Hours")
        self.setWindowIcon(_qicon(create_image(False, 64)))
        self.setStyleSheet(theme.QSS)
        self.resize(1280, 900)
        self.setMinimumSize(1020, 720)

        self._build()
        self.reload()

        self._live_timer = QTimer(self)
        self._live_timer.setInterval(1000)
        self._live_timer.timeout.connect(self._tick_live)
        self._live_timer.start()

    # ------------------------------------------------------------------- build
    def _build(self) -> None:
        root = QWidget()
        root.setObjectName("root")
        self.setCentralWidget(root)
        outer = QVBoxLayout(root)
        outer.setContentsMargins(22, 18, 22, 12)
        outer.setSpacing(14)

        # Header ---------------------------------------------------------------
        header = QHBoxLayout()
        header.setSpacing(10)
        title_column = QVBoxLayout()
        title_column.setSpacing(2)
        title = QLabel("Game Hours")
        title.setObjectName("title")
        subtitle = QLabel("Tracked automatically — nothing to start or stop")
        subtitle.setObjectName("subtitle")
        title_column.addWidget(title)
        title_column.addWidget(subtitle)
        header.addLayout(title_column)
        header.addStretch(1)

        self._period_group = QButtonGroup(self)
        self._period_group.setExclusive(True)
        self._period_buttons: dict[str, QPushButton] = {}
        for kind, label in PERIODS:
            button = QPushButton(label)
            button.setCheckable(True)
            button.setChecked(kind == self.kind)
            button.clicked.connect(lambda _checked=False, selected=kind: self._set_kind(selected))
            self._period_group.addButton(button)
            self._period_buttons[kind] = button
            header.addWidget(button)

        header.addSpacing(8)
        previous = QPushButton("‹")
        previous.setObjectName("nav")
        previous.setToolTip("Previous period")
        previous.clicked.connect(lambda: self._shift(-1))
        self.period_label = QLabel("")
        self.period_label.setObjectName("periodLabel")
        self.period_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.period_label.setMinimumWidth(220)
        following = QPushButton("›")
        following.setObjectName("nav")
        following.setToolTip("Next period")
        following.clicked.connect(lambda: self._shift(1))
        header.addWidget(previous)
        header.addWidget(self.period_label)
        header.addWidget(following)
        outer.addLayout(header)

        tools = QHBoxLayout()
        tools.setSpacing(8)
        shelf_button = QPushButton("Game shelf")
        shelf_button.setToolTip("Statuses, ratings, reviews, backlog and wishlist")
        shelf_button.clicked.connect(self.controller.tray_open_library)
        log_button = QPushButton("Log a session")
        log_button.setToolTip("Add a console game or a session the tracker missed")
        log_button.clicked.connect(self.controller.tray_log_session)
        year_button = QPushButton("Year in review")
        year_button.setToolTip("Your Spotify-style yearly recap")
        year_button.clicked.connect(self._open_year_recap)
        tools.addWidget(shelf_button)
        tools.addWidget(log_button)
        tools.addWidget(year_button)
        tools.addStretch(1)
        outer.addLayout(tools)

        # Stat cards -----------------------------------------------------------
        cards = QHBoxLayout()
        cards.setSpacing(12)
        self.stat_total = StatCard("Total hours")
        self.stat_avg = StatCard("Average per day")
        self.stat_longest = StatCard("Longest session")
        self.stat_most = StatCard("Most played")
        self.live_card = LiveCard()
        for card in (self.stat_total, self.stat_avg, self.stat_longest, self.stat_most, self.live_card):
            cards.addWidget(card, 1)
        outer.addLayout(cards)

        # Charts ---------------------------------------------------------------
        charts = QHBoxLayout()
        charts.setSpacing(12)
        self.hours_chart = HoursChart("Hours over time")
        self.games_chart = GameTotalsChart("Time per game")
        charts.addWidget(self.hours_chart, 3)
        charts.addWidget(self.games_chart, 2)
        outer.addLayout(charts, 1)

        # Bottom tables --------------------------------------------------------
        bottom = QHBoxLayout()
        bottom.setSpacing(12)
        games_card, games_layout = self._card("Per-game breakdown")
        self.games_table = _table(["GAME", "HOURS", "SESSIONS", "AVG SESSION", "% OF TOTAL"])
        self.games_table.horizontalHeader().setSectionResizeMode(
            0, QHeaderView.ResizeMode.Stretch
        )
        for column in range(1, 5):
            self.games_table.horizontalHeader().setSectionResizeMode(
                column, QHeaderView.ResizeMode.ResizeToContents
            )
        games_layout.addWidget(self.games_table)
        bottom.addWidget(games_card, 1)

        history_card, history_layout = self._card("Session history")
        self.history_table = _table(["STARTED", "GAME", "ENDED", "DURATION"])
        self.history_table.horizontalHeader().setSectionResizeMode(0, QHeaderView.ResizeMode.ResizeToContents)
        self.history_table.horizontalHeader().setSectionResizeMode(1, QHeaderView.ResizeMode.Stretch)
        self.history_table.horizontalHeader().setSectionResizeMode(2, QHeaderView.ResizeMode.ResizeToContents)
        self.history_table.horizontalHeader().setSectionResizeMode(3, QHeaderView.ResizeMode.ResizeToContents)
        self.history_table.itemSelectionChanged.connect(self._history_selection_changed)
        self.history_table.cellDoubleClicked.connect(lambda *_: self._edit_selected())
        history_layout.addWidget(self.history_table)

        actions = QHBoxLayout()
        actions.setSpacing(8)
        self.edit_button = QPushButton("Edit selected")
        self.edit_button.setEnabled(False)
        self.edit_button.clicked.connect(self._edit_selected)
        self.delete_button = QPushButton("Delete selected")
        self.delete_button.setObjectName("danger")
        self.delete_button.setEnabled(False)
        self.delete_button.clicked.connect(self._delete_selected)
        hint = QLabel("Double-click a row to edit")
        hint.setObjectName("subtitle")
        actions.addWidget(self.edit_button)
        actions.addWidget(self.delete_button)
        actions.addStretch(1)
        actions.addWidget(hint)
        history_layout.addLayout(actions)
        bottom.addWidget(history_card, 1)
        outer.addLayout(bottom, 1)

        self.footer = QLabel("")
        self.footer.setObjectName("subtitle")
        outer.addWidget(self.footer)

    def _card(self, title: str):
        frame = QFrame()
        frame.setObjectName("card")
        layout = QVBoxLayout(frame)
        layout.setContentsMargins(16, 12, 16, 12)
        layout.setSpacing(8)
        heading = QLabel(title.upper())
        heading.setObjectName("cardTitle")
        layout.addWidget(heading)
        return frame, layout

    # ------------------------------------------------------------------ reload
    def reload(self) -> None:
        records = self.controller.session_records()
        self._colors = theme.game_colors(
            record.get("game", "") for record in records if not record.get("deleted")
        )
        period = build_period(records, self.kind, self.anchor)
        self._period = period
        self.period_label.setText(period.label)
        self.hours_chart.plot(period, self._colors)
        self.games_chart.plot(period, self._colors)
        self._fill_stats(period)
        self._fill_games(period)
        self._fill_history(records, period)
        self.footer.setText(self.controller.sync_status())
        self._tick_live()

    def _fill_stats(self, period) -> None:
        hours = period.total_seconds / 3600
        self.stat_total.set(fmt_duration(period.total_seconds), f"{hours:.1f} hours in this period")
        self.stat_avg.set(fmt_duration(period.avg_per_day), "per day in this period")
        self.stat_longest.set(
            fmt_duration(period.longest_seconds) if period.longest_seconds else "—",
            period.longest_game or "No sessions yet",
        )
        self.stat_most.set(
            period.most_played or "—",
            fmt_duration(period.most_played_seconds) if period.most_played else "No sessions yet",
            compact=True,
        )

    def _fill_games(self, period) -> None:
        self.games_table.setRowCount(len(period.games))
        for row, game in enumerate(period.games):
            cells = [
                f"●  {game.game}",
                fmt_duration(game.seconds),
                str(game.sessions),
                fmt_duration(game.avg_seconds),
                f"{game.percent:.0f}%",
            ]
            for column, text in enumerate(cells):
                item = QTableWidgetItem(text)
                if column == 0:
                    item.setForeground(QColor(self._colors.get(game.game, theme.ACCENT)))
                else:
                    item.setTextAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
                self.games_table.setItem(row, column, item)

    def _fill_history(self, records, period) -> None:
        sessions = records_in_period(records, period.start, period.end)[:300]
        self.history_table.clearSelection()
        self.history_table.setRowCount(len(sessions))
        for row, record in enumerate(sessions):
            start_local = parse_iso(record["start"]).astimezone()
            end_local = parse_iso(record["end"]).astimezone()
            started = f"{start_local:%Y-%m-%d %H:%M}"
            if end_local.date() == start_local.date():
                ended = f"{end_local:%H:%M}"
            else:
                ended = f"{end_local:%m-%d %H:%M}"
            cells = [started, record["game"], ended, fmt_duration(record["duration"])]
            for column, text in enumerate(cells):
                item = QTableWidgetItem(text)
                if column == 3:
                    item.setTextAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
                if column == 0:
                    item.setData(Qt.ItemDataRole.UserRole, record["id"])
                self.history_table.setItem(row, column, item)
        self.edit_button.setEnabled(False)
        self.delete_button.setEnabled(False)

    # ------------------------------------------------------------------ actions
    def _set_kind(self, kind: str) -> None:
        button = self._period_buttons.get(kind)
        if button is not None:
            button.setChecked(True)
        if kind == self.kind:
            return
        self.kind = kind
        self.reload()

    def _shift(self, delta: int) -> None:
        self.anchor = shift_anchor(self.kind, self.anchor, delta)
        self.reload()

    def _tick_live(self) -> None:
        self.live_card.set_live(self.controller.live_sessions())
        status = self.controller.sync_status()
        if status != self.footer.text():
            self.footer.setText(status)

    def _history_selection_changed(self) -> None:
        has_selection = self.history_table.currentRow() >= 0
        self.edit_button.setEnabled(has_selection)
        self.delete_button.setEnabled(has_selection)

    def _selected_session(self) -> dict | None:
        row = self.history_table.currentRow()
        if row < 0:
            return None
        item = self.history_table.item(row, 0)
        if item is None:
            return None
        session_id = item.data(Qt.ItemDataRole.UserRole)
        return self.controller.get_session(session_id) if session_id else None

    def _edit_selected(self) -> None:
        record = self._selected_session()
        if not record:
            return
        dialog = SessionEditDialog(record, self)
        if dialog.exec() == QDialog.DialogCode.Accepted and dialog.values():
            game, start_iso, end_iso = dialog.values()
            self.controller.edit_session(record["id"], game, start_iso, end_iso)

    def _delete_selected(self) -> None:
        record = self._selected_session()
        if not record:
            return
        answer = QMessageBox.question(
            self,
            "Delete session",
            f"Delete the {record['game']} session from {record['start']}?\n\n"
            "It is marked deleted (not removed) so the next sync does not bring it back.",
        )
        if answer == QMessageBox.StandardButton.Yes:
            self.controller.delete_session(record["id"])

    # ------------------------------------------------------------------ window
    def _open_year_recap(self) -> None:
        from .library_dialogs import WrappedDialog

        WrappedDialog(self.controller, self, mode="year").exec()

    def showEvent(self, event) -> None:
        super().showEvent(event)
        self.reload()

    def closeEvent(self, event) -> None:
        # Close to tray: tracking never stops because a window closed.
        event.ignore()
        self.hide()
