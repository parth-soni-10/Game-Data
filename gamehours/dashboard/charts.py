"""matplotlib charts embedded in the Qt window.

A native Qt canvas (FigureCanvasQTAgg) rather than a web view: no QtWebEngine,
no bundled browser, and the charts inherit the dashboard's dark palette
directly. matplotlib draws stacked bars and horizontal bars without extra work.
"""

from __future__ import annotations

import matplotlib

matplotlib.use("QtAgg")

from matplotlib.backends.backend_qtagg import FigureCanvasQTAgg  # noqa: E402
from matplotlib.figure import Figure  # noqa: E402
from matplotlib.ticker import MaxNLocator  # noqa: E402
from PyQt6.QtWidgets import QFrame, QLabel, QVBoxLayout  # noqa: E402

from ..formatting import fmt_hours_short  # noqa: E402
from . import theme  # noqa: E402
from .aggregate import PeriodData  # noqa: E402


def _style_axes(ax, grid_axis: str = "y") -> None:
    ax.set_facecolor(theme.PANEL)
    for spine in ax.spines.values():
        spine.set_visible(False)
    ax.tick_params(colors=theme.MUTED, labelsize=8, length=0)
    ax.grid(axis=grid_axis, color=(1, 1, 1, 0.07), linewidth=0.8)
    ax.set_axisbelow(True)


class ChartCard(QFrame):
    """Card frame with a title and a matplotlib canvas."""

    left_margin = 0.09

    def __init__(self, title: str, parent=None) -> None:
        super().__init__(parent)
        self.setObjectName("card")
        layout = QVBoxLayout(self)
        layout.setContentsMargins(16, 14, 16, 12)
        layout.setSpacing(6)
        heading = QLabel(title.upper())
        heading.setObjectName("cardTitle")
        layout.addWidget(heading)

        self.fig = Figure(figsize=(5.0, 2.7), dpi=100, facecolor=theme.PANEL)
        self.canvas = FigureCanvasQTAgg(self.fig)
        self.canvas.setMinimumHeight(230)
        self.canvas.setStyleSheet("background: transparent;")
        layout.addWidget(self.canvas, 1)

    # ------------------------------------------------------------------ helpers
    def _axes(self, left: float, bottom: float, top: float = 0.84):
        self.fig.clear()
        ax = self.fig.add_subplot(111)
        self.fig.subplots_adjust(left=left, right=0.97, top=top, bottom=bottom)
        return ax

    def _empty(self, ax, text: str) -> None:
        ax.set_axis_off()
        ax.text(
            0.5,
            0.5,
            text,
            ha="center",
            va="center",
            color=theme.MUTED,
            fontsize=10,
            transform=ax.transAxes,
        )
        self.canvas.draw_idle()


class HoursChart(ChartCard):
    """Stacked bars: days for weekly/monthly, months for yearly."""

    def plot(self, period: PeriodData, colors: dict[str, str]) -> None:
        ax = self._axes(left=0.08, bottom=0.16)
        _style_axes(ax)
        if not period.total_seconds:
            self._empty(ax, "No sessions in this period")
            return

        count = len(period.buckets)
        positions = list(range(count))
        bottoms = [0.0] * count
        game_names = [game.game for game in period.games if game.seconds > 0]
        for game in game_names:
            values = [bucket.seconds_by_game.get(game, 0) / 3600 for bucket in period.buckets]
            ax.bar(
                positions,
                values,
                bottom=bottoms,
                width=0.72,
                color=colors.get(game, theme.ACCENT),
                label=game,
                linewidth=0,
            )
            bottoms = [bottom + value for bottom, value in zip(bottoms, values)]

        labels = [bucket.label for bucket in period.buckets]
        if count > 16:  # monthly: every other day keeps the axis readable
            labels = [label if position % 2 == 0 else "" for position, label in enumerate(labels)]
        ax.set_xticks(positions)
        ax.set_xticklabels(labels)
        ax.yaxis.set_major_locator(MaxNLocator(nbins=5))
        ax.set_ylabel("hours", color=theme.MUTED, fontsize=8, labelpad=2)

        handles, legend_labels = ax.get_legend_handles_labels()
        if handles:
            self.fig.legend(
                handles,
                legend_labels,
                loc="upper right",
                ncol=min(4, max(1, len(handles))),
                fontsize=7,
                frameon=False,
                labelcolor=theme.MUTED,
                handlelength=1.0,
                columnspacing=1.2,
                handletextpad=0.4,
            )
        self.canvas.draw_idle()


class GameTotalsChart(ChartCard):
    """Horizontal bars: time per game (clearer than a pie with many small slices)."""

    def plot(self, period: PeriodData, colors: dict[str, str]) -> None:
        ax = self._axes(left=0.34, bottom=0.16, top=0.97)
        _style_axes(ax, grid_axis="x")
        rows = [game for game in period.games if game.seconds > 0]
        if not rows:
            self._empty(ax, "Nothing tracked yet")
            return
        rows = sorted(rows, key=lambda game: game.seconds)
        names = [game.game for game in rows]
        hours = [game.seconds / 3600 for game in rows]
        positions = list(range(len(rows)))
        ax.barh(
            positions,
            hours,
            height=0.6,
            color=[colors.get(name, theme.ACCENT) for name in names],
            linewidth=0,
        )
        ax.set_yticks(positions)
        ax.set_yticklabels(names, fontsize=8, color="#e5e7eb")
        ax.xaxis.set_major_locator(MaxNLocator(nbins=4))
        ax.set_xlabel("hours", color=theme.MUTED, fontsize=8, labelpad=2)
        for position, value in zip(positions, hours):
            ax.text(
                value,
                position,
                f" {fmt_hours_short(value * 3600)}",
                va="center",
                ha="left",
                color=theme.MUTED,
                fontsize=7,
            )
        ax.margins(x=0.18)
        self.canvas.draw_idle()
