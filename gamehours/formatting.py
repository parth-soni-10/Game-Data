"""Small duration formatters shared by the tray, notifications and dashboard."""

from __future__ import annotations


def fmt_duration(seconds: int | float, show_seconds: bool = False) -> str:
    seconds = max(0, int(seconds))
    hours, remainder = divmod(seconds, 3600)
    minutes, secs = divmod(remainder, 60)
    if hours:
        text = f"{hours}h {minutes:02d}m"
    elif minutes:
        text = f"{minutes}m"
    else:
        text = f"{secs}s"
    if show_seconds and hours:
        text += f" {secs:02d}s"
    elif show_seconds and minutes:
        text += f" {secs:02d}s"
    return text


def fmt_hours_short(seconds: int | float) -> str:
    """``3.4h`` — for chart annotations where space is tight."""
    return f"{max(0.0, seconds / 3600):.1f}h"
