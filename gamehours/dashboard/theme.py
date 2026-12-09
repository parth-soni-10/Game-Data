"""Dashboard theme — the same palette as the web dashboard."""

from __future__ import annotations

BG = "#05030f"
PANEL = "#0d0a1c"
PANEL_SOFT = "#151129"
TEXT = "#ffffff"
MUTED = "#9ca3af"
LINE = "rgba(255,255,255,0.08)"
ACCENT = "#a78bfa"
ACCENT_STRONG = "#6d4aff"
OK = "#4ade80"
WARN = "#fbbf24"
BAD = "#f87171"

# Stable colours per game: sorted order, so a game keeps its colour across periods.
PALETTE = [
    "#a78bfa",
    "#4ade80",
    "#fbbf24",
    "#f472b6",
    "#60a5fa",
    "#fb923c",
    "#34d399",
    "#c084fc",
    "#f87171",
    "#22d3ee",
]


def game_colors(names) -> dict[str, str]:
    ordered = sorted({name for name in names if name})
    return {name: PALETTE[index % len(PALETTE)] for index, name in enumerate(ordered)}


QSS = f"""
QMainWindow, QWidget#root {{ background: {BG}; }}
QWidget {{ color: {TEXT}; font-family: "Segoe UI", "Inter", sans-serif; font-size: 12px; }}
QFrame#card {{ background: {PANEL}; border: 1px solid {LINE}; border-radius: 16px; }}
QLabel#title {{ font-size: 24px; font-weight: 700; color: {TEXT}; }}
QLabel#subtitle {{ color: {MUTED}; font-size: 11px; }}
QLabel#cardTitle {{ color: {MUTED}; font-size: 10px; font-weight: 600; letter-spacing: 1px; }}
QLabel#statLabel {{ color: {MUTED}; font-size: 10px; font-weight: 600; letter-spacing: 1px; }}
QLabel#statValue {{ color: {TEXT}; font-size: 24px; font-weight: 700; }}
QLabel#statNote {{ color: {MUTED}; font-size: 11px; }}
QLabel#periodLabel {{ color: {TEXT}; font-size: 13px; font-weight: 600; }}
QLabel#liveDot {{ color: {MUTED}; font-size: 16px; }}
QPushButton {{
    background: rgba(255,255,255,0.05);
    border: 1px solid {LINE};
    border-radius: 10px;
    padding: 6px 12px;
    color: #e5e7eb;
}}
QPushButton:hover {{ background: rgba(255,255,255,0.11); }}
QPushButton:disabled {{ color: rgba(255,255,255,0.25); border-color: rgba(255,255,255,0.05); }}
QPushButton:checked {{
    background: rgba(109,74,255,0.35);
    border-color: {ACCENT};
    color: {TEXT};
}}
QPushButton#nav {{ padding: 4px 10px; font-size: 15px; }}
QPushButton#accent {{
    background: {ACCENT_STRONG};
    border-color: {ACCENT};
    color: #ffffff;
    font-weight: 600;
}}
QPushButton#accent:hover {{ background: #7c5cff; }}
QPushButton#danger:hover {{ background: rgba(248,113,113,0.20); border-color: {BAD}; }}
QLineEdit, QPlainTextEdit, QComboBox, QSpinBox, QDateTimeEdit, QListWidget, QTableWidget {{
    background: {PANEL_SOFT};
    border: 1px solid {LINE};
    border-radius: 9px;
    padding: 5px 8px;
    color: {TEXT};
    selection-background-color: {ACCENT_STRONG};
    selection-color: #ffffff;
}}
QPlainTextEdit {{ padding: 8px; }}
QComboBox QAbstractItemView {{
    background: {PANEL_SOFT};
    border: 1px solid {LINE};
    color: {TEXT};
    selection-background-color: {ACCENT_STRONG};
}}
QCheckBox {{ color: #e5e7eb; spacing: 6px; }}
QMenu {{
    background: {PANEL_SOFT};
    border: 1px solid {LINE};
    color: {TEXT};
    padding: 4px;
}}
QMenu::item {{ padding: 6px 18px; border-radius: 6px; }}
QMenu::item:selected {{ background: {ACCENT_STRONG}; }}
QMenu::separator {{ height: 1px; background: {LINE}; margin: 4px 8px; }}
QScrollArea {{ border: none; background: transparent; }}
QLineEdit:focus, QDateTimeEdit:focus, QPlainTextEdit:focus {{ border-color: {ACCENT}; }}
QTableWidget, QTableWidget QTableCornerButton::section, QHeaderView {{ background: transparent; border: none; }}
QTableWidget::item {{ padding: 4px 6px; border: none; }}
QTableWidget::item:selected {{ background: rgba(109,74,255,0.30); }}
QHeaderView::section {{
    background-color: {PANEL};
    color: {MUTED};
    border: none;
    border-bottom: 1px solid {LINE};
    padding: 6px;
    font-size: 10px;
    font-weight: 600;
    letter-spacing: 0.5px;
}}
QScrollBar:vertical {{ background: transparent; width: 10px; margin: 2px; }}
QScrollBar::handle:vertical {{ background: rgba(255,255,255,0.15); border-radius: 5px; min-height: 24px; }}
QScrollBar::add-line, QScrollBar::sub-line {{ height: 0; }}
QScrollBar::add-page, QScrollBar::sub-page {{ background: transparent; }}
QScrollBar:horizontal {{ background: transparent; height: 10px; }}
QScrollBar::handle:horizontal {{ background: rgba(255,255,255,0.15); border-radius: 5px; min-width: 24px; }}
QMessageBox {{ background: {PANEL}; }}
QDialog {{ background: {BG}; }}
QToolTip {{ background: {PANEL_SOFT}; color: {TEXT}; border: 1px solid {LINE}; padding: 4px; }}
"""
