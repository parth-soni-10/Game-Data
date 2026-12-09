"""Shareable cards: the month wrapped and the player profile.

Geecoz ends every month with a story you can share. This does the same with the
hours the desktop app actually measured, rendered with Pillow so it works
offline and produces a crisp PNG instead of a screenshot.

Nothing here imports Qt: the dialogs call these functions and show the image.
"""

from __future__ import annotations

import calendar
from collections import Counter
from datetime import date, datetime, timedelta
from pathlib import Path
from typing import Any, Iterable

from PIL import Image, ImageDraw, ImageFont

from . import library
from .formatting import fmt_duration
from .store import parse_iso

Record = dict[str, Any]

WIDTH, HEIGHT = 1080, 1350
PROFILE_SIZE = (1080, 1080)
BG_TOP = (18, 12, 40)
BG_BOTTOM = (5, 3, 15)
PANEL = (24, 18, 48)
PANEL_SOFT = (32, 25, 60)
TEXT = (255, 255, 255)
MUTED = (156, 163, 175)
ACCENT = (167, 139, 250)
ACCENT_STRONG = (109, 74, 255)
OK = (74, 222, 128)
WARN = (251, 191, 36)
PINK = (244, 114, 182)

_FONT_CANDIDATES = (
    r"C:\Windows\Fonts\seguisb.ttf",
    r"C:\Windows\Fonts\segoeuib.ttf",
    r"C:\Windows\Fonts\arialbd.ttf",
    r"C:\Windows\Fonts\arial.ttf",
    "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
)
_REGULAR_CANDIDATES = (
    r"C:\Windows\Fonts\segoeui.ttf",
    r"C:\Windows\Fonts\arial.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
)


def _font(size: int, bold: bool = False) -> ImageFont.FreeTypeFont:
    candidates = _FONT_CANDIDATES if bold else _REGULAR_CANDIDATES
    for path in candidates:
        if Path(path).exists():
            try:
                return ImageFont.truetype(path, size)
            except OSError:
                continue
    try:
        return ImageFont.load_default(size=size)  # Pillow ≥ 10
    except Exception:
        return ImageFont.load_default()


def _gradient(width: int, height: int) -> Image.Image:
    image = Image.new("RGB", (width, height), BG_TOP)
    draw = ImageDraw.Draw(image)
    for y in range(height):
        ratio = y / max(1, height - 1)
        colour = tuple(
            int(top + (bottom - top) * ratio) for top, bottom in zip(BG_TOP, BG_BOTTOM)
        )
        draw.line([(0, y), (width, y)], fill=colour)
    return image


def _glow(image: Image.Image, centre: tuple[int, int], radius: int, colour: tuple[int, int, int]) -> None:
    overlay = Image.new("RGBA", image.size, (0, 0, 0, 0))
    draw = ImageDraw.Draw(overlay)
    for step in range(radius, 0, -max(1, radius // 24)):
        alpha = max(0, int(26 * (1 - step / radius)))
        draw.ellipse(
            [centre[0] - step, centre[1] - step, centre[0] + step, centre[1] + step],
            fill=(*colour, alpha),
        )
    image.alpha_composite(overlay)


def _wrap(draw: ImageDraw.ImageDraw, text: str, font, max_width: int) -> list[str]:
    words = str(text).split()
    lines: list[str] = []
    current = ""
    for word in words:
        candidate = f"{current} {word}".strip()
        if draw.textlength(candidate, font=font) <= max_width or not current:
            current = candidate
        else:
            lines.append(current)
            current = word
    if current:
        lines.append(current)
    return lines


def _tile(draw, box, label: str, value: str, accent=ACCENT) -> None:
    x0, y0, x1, y1 = box
    draw.rounded_rectangle(box, radius=24, fill=PANEL)
    draw.rounded_rectangle([x0, y0, x0 + 8, y1], radius=4, fill=accent)
    draw.text((x0 + 30, y0 + 24), label.upper(), font=_font(19, True), fill=MUTED)
    draw.text((x0 + 30, y0 + 52), value, font=_font(42, True), fill=TEXT)


# ------------------------------------------------------------------- wrapped
def build_wrapped(records: Iterable[Record], games: Iterable[Record], year: int, month: int) -> Record:
    """Everything the recap card needs for one calendar month."""
    records = list(records)
    month_sessions = library.month_records(records, year, month)
    start, end = library.month_bounds(year, month)
    tz = datetime.now().astimezone().tzinfo
    start_dt = datetime.combine(start, datetime.min.time(), tzinfo=tz)
    end_dt = datetime.combine(end, datetime.min.time(), tzinfo=tz)

    per_game: Counter[str] = Counter()
    per_day: Counter[date] = Counter()
    longest = ("", 0)
    sessions = 0
    total = 0
    for record in month_sessions:
        name = str(record.get("game") or "Unknown game")
        try:
            rec_start = parse_iso(record["start"]).astimezone(tz)
            rec_end = parse_iso(record["end"]).astimezone(tz)
        except Exception:
            continue
        clipped_start = max(rec_start, start_dt)
        clipped_end = min(rec_end, end_dt)
        seconds = max(0, int((clipped_end - clipped_start).total_seconds()))
        if seconds <= 0:
            continue
        sessions += 1
        total += seconds
        per_game[name] += seconds
        cursor = clipped_start
        while cursor < clipped_end:
            day = cursor.date()
            next_midnight = datetime.combine(day + timedelta(days=1), datetime.min.time(), tzinfo=tz)
            segment_end = min(clipped_end, next_midnight)
            per_day[day] += max(0, int((segment_end - cursor).total_seconds()))
            cursor = segment_end
        duration = max(0, int(record.get("duration") or seconds))
        if duration >= longest[1]:
            longest = (name, duration)

    top = per_game.most_common(6)
    active_days = len(per_day)
    best_day = per_day.most_common(1)[0] if per_day else (None, 0)
    days_in_month = calendar.monthrange(year, month)[1]
    shelf = library.shelf_stats(games, records)
    return {
        "year": year,
        "month": month,
        "label": f"{calendar.month_name[month]} {year}",
        "total_seconds": total,
        "sessions": sessions,
        "unique_games": len(per_game),
        "top": top,
        "top_game": top[0][0] if top else "",
        "top_seconds": top[0][1] if top else 0,
        "longest_game": longest[0],
        "longest_seconds": longest[1],
        "active_days": active_days,
        "days_in_month": days_in_month,
        "best_day": best_day[0].isoformat() if best_day[0] else "",
        "best_day_seconds": best_day[1],
        "avg_per_active_day": total // max(1, active_days),
        "avg_per_day": total // max(1, days_in_month),
        "shelf": shelf,
    }


def wrapped_summary(stats: Record) -> str:
    hours = stats["total_seconds"] / 3600
    lines = [
        f"Game Hours · {stats['label']} wrapped",
        f"{hours:.1f} hours across {stats['sessions']} sessions and {stats['unique_games']} games.",
    ]
    if stats["top_game"]:
        lines.append(f"Most played: {stats['top_game']} ({fmt_duration(stats['top_seconds'])}).")
    if stats["longest_seconds"]:
        lines.append(
            f"Longest session: {stats['longest_game']} ({fmt_duration(stats['longest_seconds'])})."
        )
    lines.append(f"Active days: {stats['active_days']}/{stats['days_in_month']}.")
    if stats["best_day"]:
        lines.append(f"Biggest day: {stats['best_day']} ({fmt_duration(stats['best_day_seconds'])}).")
    return "\n".join(lines)


def render_wrapped(stats: Record) -> Image.Image:
    image = _gradient(WIDTH, HEIGHT).convert("RGBA")
    _glow(image, (860, 180), 360, ACCENT_STRONG)
    _glow(image, (120, 1200), 300, PINK)
    draw = ImageDraw.Draw(image)

    draw.text((72, 70), "GAME HOURS  ·  MONTHLY WRAPPED", font=_font(22, True), fill=ACCENT)
    draw.text((72, 112), stats["label"], font=_font(78, True), fill=TEXT)
    hours = stats["total_seconds"] / 3600
    headline = f"{hours:.1f} hours" if hours >= 0.1 else "No tracked time"
    draw.text((72, 214), headline, font=_font(54, True), fill=TEXT)
    subtitle = (
        f"across {stats['sessions']} sessions and {stats['unique_games']} games"
        if stats["sessions"]
        else "Add a session and the month starts writing itself"
    )
    draw.text((72, 282), subtitle, font=_font(27), fill=MUTED)

    # top game hero
    draw.rounded_rectangle([72, 352, WIDTH - 72, 610], radius=34, fill=PANEL)
    draw.text((108, 384), "MOST PLAYED", font=_font(20, True), fill=ACCENT)
    top_name = stats["top_game"] or "—"
    top_lines = _wrap(draw, top_name, _font(48, True), WIDTH - 260)
    y = 424
    for line in top_lines[:2]:
        draw.text((108, y), line, font=_font(48, True), fill=TEXT)
        y += 58
    draw.text(
        (108, 552),
        fmt_duration(stats["top_seconds"]) if stats["top_seconds"] else "Nothing tracked yet",
        font=_font(28), fill=OK,
    )
    draw.ellipse([WIDTH - 236, 404, WIDTH - 108, 532], fill=(109, 74, 255, 190))
    draw.text((WIDTH - 190, 438), "★", font=_font(56, True), fill=TEXT)

    # four tiles
    gap = 20
    left = 72
    width = (WIDTH - 144 - gap) // 2
    boxes = [
        (left, 646, left + width, 800),
        (left + width + gap, 646, WIDTH - 72, 800),
        (left, 820, left + width, 974),
        (left + width + gap, 820, WIDTH - 72, 974),
    ]
    _tile(draw, boxes[0], "Active days", f"{stats['active_days']}/{stats['days_in_month']}", OK)
    _tile(draw, boxes[1], "Longest session", fmt_duration(stats["longest_seconds"]) or "—", WARN)
    _tile(draw, boxes[2], "Avg / active day", fmt_duration(stats["avg_per_active_day"]) or "—", ACCENT)
    _tile(draw, boxes[3], "Games played", str(stats["unique_games"]), PINK)

    # top games bars
    draw.text((72, 1012), "WHERE THE TIME WENT", font=_font(20, True), fill=MUTED)
    rows = stats["top"][:5]
    if not rows:
        draw.text((72, 1052), "No sessions yet — launch anything and it is tracked automatically.", font=_font(28), fill=MUTED)
    else:
        max_seconds = max(seconds for _name, seconds in rows) or 1
        bar_left, bar_right = 390, WIDTH - 190
        y = 1052
        for name, seconds in rows:
            draw.text((72, y + 2), name[:32], font=_font(24, True), fill=TEXT)
            fraction = seconds / max_seconds
            draw.rounded_rectangle([bar_left, y + 6, bar_right, y + 30], radius=12, fill=PANEL_SOFT)
            draw.rounded_rectangle(
                [bar_left, y + 6, bar_left + max(14, int((bar_right - bar_left) * fraction)), y + 30],
                radius=12,
                fill=ACCENT,
            )
            draw.text((bar_right + 18, y), fmt_duration(seconds), font=_font(21, True), fill=MUTED)
            y += 46

    draw.text((72, HEIGHT - 54), "Tracked automatically by Game Hours", font=_font(20), fill=MUTED)
    draw.text((WIDTH - 220, HEIGHT - 54), "NO BUTTONS. JUST HOURS.", font=_font(18, True), fill=ACCENT)
    return image.convert("RGB")


# --------------------------------------------------------------------- year
def build_year_wrapped(records: Iterable[Record], games: Iterable[Record], year: int) -> Record:
    """A Spotify-Wrapped-style year: totals, monthly bars, top games, personality."""
    records = list(records)
    games = list(games)
    tz = datetime.now().astimezone().tzinfo
    start = date(year, 1, 1)
    end = date(year + 1, 1, 1)
    start_dt = datetime.combine(start, datetime.min.time(), tzinfo=tz)
    end_dt = datetime.combine(end, datetime.min.time(), tzinfo=tz)

    per_game: Counter[str] = Counter()
    per_month: Counter[int] = Counter()
    per_day: Counter[date] = Counter()
    part_of_day: Counter[str] = Counter()
    sessions = 0
    total = 0
    longest = ("", 0)
    year_sessions = _year_sessions(records, start_dt, end_dt)

    for record in year_sessions:
        name = str(record.get("game") or "Unknown game")
        try:
            rec_start = parse_iso(record["start"]).astimezone(tz)
            rec_end = parse_iso(record["end"]).astimezone(tz)
        except Exception:
            continue
        clipped_start = max(rec_start, start_dt)
        clipped_end = min(rec_end, end_dt)
        seconds = max(0, int((clipped_end - clipped_start).total_seconds()))
        if seconds <= 0:
            continue
        sessions += 1
        total += seconds
        per_game[name] += seconds
        per_month[clipped_start.month] += seconds
        cursor = clipped_start
        while cursor < clipped_end:
            day = cursor.date()
            next_midnight = datetime.combine(day + timedelta(days=1), datetime.min.time(), tzinfo=tz)
            segment_end = min(clipped_end, next_midnight)
            per_day[day] += max(0, int((segment_end - cursor).total_seconds()))
            hour_start = cursor
            while hour_start < segment_end:
                hour_end = min(hour_start + timedelta(hours=1), segment_end)
                hours = (hour_end - hour_start).total_seconds()
                hour = hour_start.hour
                if 5 <= hour < 12:
                    part_of_day["morning"] += hours
                elif 12 <= hour < 18:
                    part_of_day["afternoon"] += hours
                elif 18 <= hour < 22:
                    part_of_day["evening"] += hours
                else:
                    part_of_day["night"] += hours
                hour_start = hour_end
            cursor = segment_end
        duration = max(0, int(record.get("duration") or seconds))
        if duration >= longest[1]:
            longest = (name, duration)

    top = per_game.most_common(6)
    days = sorted(per_day)
    longest_streak = 0
    current_streak = 0
    previous: date | None = None
    for day in days:
        if previous is not None and day == previous + timedelta(days=1):
            current_streak += 1
        else:
            current_streak = 1
        longest_streak = max(longest_streak, current_streak)
        previous = day
    weekend = sum(seconds for day, seconds in per_day.items() if day.weekday() >= 5)
    today = date.today()
    elapsed_days = 366 if calendar.isleap(year) else 365
    if year == today.year:
        elapsed_days = (today - start).days + 1
    elapsed_days = max(1, elapsed_days)

    game_genres = {game["name"]: game.get("genres") or [] for game in games}
    game_platforms = {game["name"]: game.get("platform") or "PC" for game in games}
    per_genre: Counter[str] = Counter()
    per_platform: Counter[str] = Counter()
    for name, seconds in per_game.items():
        for genre in game_genres.get(name, []) or ["Unsorted"]:
            per_genre[genre] += seconds
        per_platform[game_platforms.get(name, "PC")] += seconds

    shelf = library.shelf_stats(games, records)
    top_share = (top[0][1] / total) if total and top else 0
    night_share = (part_of_day["night"] / total) if total else 0
    weekend_share = (weekend / total) if total else 0
    personality = _personality(
        top_share=top_share,
        night_share=night_share,
        weekend_share=weekend_share,
        longest_seconds=longest[1],
        genres=len(per_genre),
        games=len(per_game),
        active_days=len(per_day),
        shelf=shelf,
    )
    return {
        "year": year,
        "label": str(year),
        "total_seconds": total,
        "sessions": sessions,
        "unique_games": len(per_game),
        "top": top,
        "top_game": top[0][0] if top else "",
        "top_seconds": top[0][1] if top else 0,
        "longest_game": longest[0],
        "longest_seconds": longest[1],
        "active_days": len(per_day),
        "elapsed_days": elapsed_days,
        "longest_streak": longest_streak,
        "avg_per_active_day": total // max(1, len(per_day)),
        "avg_per_day": total // elapsed_days,
        "per_month": [per_month.get(month, 0) for month in range(1, 13)],
        "best_month": max(range(1, 13), key=lambda month: per_month.get(month, 0)) if per_month else 0,
        "best_month_seconds": max(per_month.values()) if per_month else 0,
        "per_genre": per_genre.most_common(6),
        "per_platform": per_platform.most_common(),
        "part_of_day": dict(part_of_day),
        "personality": personality,
        "shelf": shelf,
        "completion_rate": shelf["completion_rate"],
        "level": shelf["level"],
        "badges": shelf["badges"],
        "top_rated": shelf["top_rated"][:3],
    }


def _year_sessions(records: Iterable[Record], start: datetime, end: datetime) -> list[Record]:
    """Sessions overlapping [start, end), clipped to the year boundary."""
    found = []
    for record in records:
        if record.get("deleted"):
            continue
        try:
            rec_start = parse_iso(record["start"]).astimezone(start.tzinfo)
            rec_end = parse_iso(record["end"]).astimezone(start.tzinfo)
        except Exception:
            continue
        if rec_start < end and rec_end > start:
            found.append(record)
    return found


def _personality(
    top_share: float,
    night_share: float,
    weekend_share: float,
    longest_seconds: int,
    genres: int,
    games: int,
    active_days: int,
    shelf: Record,
) -> tuple[str, str]:
    """One sentence that sounds like Spotify's personality read, from real data."""
    if top_share >= 0.55 and games:
        return (
            "The One-Game Devotee",
            "You found your game and gave it your year. Loyalty looks good on you.",
        )
    if night_share >= 0.35:
        return (
            "The Night Owl",
            "The rest of the world sleeps; you queue for one more run.",
        )
    if shelf.get("completion_rate", 0) >= 55 and shelf.get("completed", 0) >= 3:
        return (
            "The Completionist",
            "Credits are not the end for you — they are the whole point.",
        )
    if weekend_share >= 0.45:
        return (
            "The Weekend Warrior",
            "Monday to Friday is recovery. Saturday is where the story happens.",
        )
    if genres >= 5:
        return (
            "The Genre Nomad",
            "No comfort zone, just a passport. One day roguelikes, the next RPGs.",
        )
    if longest_seconds >= 4 * 3600:
        return (
            "The Marathoner",
            "Four-hour sessions are a warm-up. You do not check the clock, you check the map.",
        )
    if active_days >= 120:
        return (
            "The Daily Regular",
            "You showed up more days than not. Consistency is a superpower.",
        )
    if games >= 12:
        return (
            "The Backlog Explorer",
            "So many worlds, so little loading-screen time. You kept sampling the buffet.",
        )
    return (
        "The Free Player",
        "No pattern, no pressure. You played what felt right, and that is the whole point.",
    )


def year_summary(stats: Record) -> str:
    hours = stats["total_seconds"] / 3600
    lines = [
        f"Game Hours · {stats['label']} in review",
        f"{hours:.1f} hours · {stats['sessions']} sessions · {stats['unique_games']} games",
    ]
    if stats["top_game"]:
        lines.append(f"Top game: {stats['top_game']} ({fmt_duration(stats['top_seconds'])}).")
    if stats["longest_seconds"]:
        lines.append(f"Longest session: {stats['longest_game']} ({fmt_duration(stats['longest_seconds'])}).")
    lines.append(
        f"Active {stats['active_days']} days · best streak {stats['longest_streak']} days · "
        f"{stats['personality'][0]}"
    )
    return "\n".join(lines)


def render_year_wrapped(stats: Record) -> Image.Image:
    width, height = 1080, 1920
    image = _gradient(width, height).convert("RGBA")
    _glow(image, (880, 240), 420, ACCENT_STRONG)
    _glow(image, (100, 1280), 360, PINK)
    _glow(image, (900, 1750), 320, OK)
    draw = ImageDraw.Draw(image)

    draw.text((64, 60), f"GAME HOURS  ·  {stats['label']} IN REVIEW", font=_font(22, True), fill=ACCENT)
    hours = stats["total_seconds"] / 3600
    draw.text((64, 112), f"{hours:.1f}", font=_font(150, True), fill=TEXT)
    draw.text((76, 286), "HOURS PLAYED", font=_font(26, True), fill=MUTED)
    draw.text(
        (64, 330),
        f"{stats['sessions']} sessions · {stats['unique_games']} games · {stats['active_days']} days",
        font=_font(28),
        fill=MUTED,
    )

    # Top game hero ---------------------------------------------------------
    draw.rounded_rectangle([64, 400, width - 64, 640], radius=34, fill=PANEL)
    draw.text((100, 430), "YOUR #1 GAME", font=_font(20, True), fill=ACCENT)
    name = stats["top_game"] or "Nothing tracked"
    for index, line in enumerate(_wrap(draw, name, _font(54, True), width - 250)[:2]):
        draw.text((100, 470 + index * 62), line, font=_font(54, True), fill=TEXT)
    draw.text(
        (100, 584),
        fmt_duration(stats["top_seconds"]) if stats["top_seconds"] else "Launch a game and the year starts.",
        font=_font(28),
        fill=OK,
    )
    draw.ellipse([width - 224, 452, width - 96, 580], fill=(109, 74, 255, 200))
    draw.text((width - 184, 482), "★", font=_font(54, True), fill=TEXT)

    # Tiles ----------------------------------------------------------------
    gap = 18
    tile_w = (width - 128 - gap) // 2
    tiles = [
        ("Sessions", str(stats["sessions"]), ACCENT),
        ("Longest session", fmt_duration(stats["longest_seconds"]) or "—", WARN),
        ("Best streak", f"{stats['longest_streak']} days", OK),
        ("Best month", calendar.month_name[stats["best_month"]] if stats["best_month"] else "—", PINK),
    ]
    for index, (label, value, accent) in enumerate(tiles):
        column, row = index % 2, index // 2
        x0 = 64 + column * (tile_w + gap)
        y0 = 674 + row * 146
        _tile(draw, (x0, y0, x0 + tile_w, y0 + 128), label, value, accent)

    # Monthly bars ----------------------------------------------------------
    draw.text((64, 996), "YOUR YEAR, MONTH BY MONTH", font=_font(20, True), fill=MUTED)
    months = ["J", "F", "M", "A", "M", "J", "J", "A", "S", "O", "N", "D"]
    values = stats["per_month"]
    peak = max(values) or 1
    chart_left, chart_right = 86, width - 70
    chart_top, chart_bottom = 1040, 1236
    bar_width = (chart_right - chart_left) // 12
    for index, seconds in enumerate(values):
        x0 = chart_left + index * bar_width + 6
        x1 = chart_left + (index + 1) * bar_width - 6
        bar_height = int((chart_bottom - chart_top) * (seconds / peak))
        color = ACCENT if index + 1 == stats["best_month"] else ACCENT_STRONG
        draw.rounded_rectangle([x0, chart_bottom - bar_height, x1, chart_bottom], radius=8, fill=color)
        draw.text((x0 + (x1 - x0) // 2 - 7, chart_bottom + 12), months[index], font=_font(17), fill=MUTED)
    if stats["best_month"]:
        draw.text(
            (64, 1286),
            f"Best month: {calendar.month_name[stats['best_month']]} ({fmt_duration(stats['best_month_seconds'])})",
            font=_font(24, True),
            fill=TEXT,
        )

    # Personality -----------------------------------------------------------
    label, blurb = stats["personality"]
    draw.rounded_rectangle([64, 1346, width - 64, 1526], radius=30, fill=PANEL)
    draw.text((100, 1376), "YOUR GAMING PERSONALITY", font=_font(20, True), fill=ACCENT)
    draw.text((100, 1412), label, font=_font(44, True), fill=TEXT)
    for index, line in enumerate(_wrap(draw, blurb, _font(24), width - 240)[:2]):
        draw.text((100, 1470 + index * 30), line, font=_font(24), fill=MUTED)

    # Top games -------------------------------------------------------------
    draw.text((64, 1566), "TOP GAMES", font=_font(20, True), fill=MUTED)
    rows = stats["top"][:4]
    y = 1606
    for rank, (name, seconds) in enumerate(rows, start=1):
        draw.text((72, y), f"{rank:02d}", font=_font(26, True), fill=ACCENT)
        draw.text((148, y), str(name)[:36], font=_font(27, True), fill=TEXT)
        draw.text((width - 260, y), fmt_duration(seconds), font=_font(24, True), fill=MUTED)
        y += 52
    if not rows:
        draw.text((64, 1606), "No sessions yet — next year has a clean page.", font=_font(26), fill=MUTED)

    # Genres / footer -------------------------------------------------------
    genre_text = ", ".join(genre for genre, _seconds in stats["per_genre"][:4]) or "Every genre"
    platform_text = ", ".join(platform for platform, _seconds in stats["per_platform"][:4]) or "PC"
    draw.text((64, height - 120), platform_text, font=_font(22, True), fill=PINK)
    draw.text((64, height - 86), genre_text, font=_font(22, True), fill=ACCENT)
    draw.text((64, height - 52), f"Level {stats['level']} · {stats['completion_rate']:.0f}% completion · Game Hours", font=_font(20), fill=MUTED)
    return image.convert("RGB")


# ------------------------------------------------------------------- profile
def build_profile(records: Iterable[Record], games: Iterable[Record]) -> Record:
    records = list(records)
    games = list(games)
    stats = library.shelf_stats(games, records)
    badges = library.badge_labels(stats["badges"])
    locked = [
        (key, label, rule)
        for key, label, rule in library.all_badges()
        if key not in stats["badges"]
    ]
    return {
        **stats,
        "earned_badges": badges,
        "locked_badges": locked,
        "top_rated": stats["top_rated"][:4],
        "most_played": stats["most_played"][:4],
    }


def profile_summary(stats: Record) -> str:
    lines = [
        f"Game Hours · Level {stats['level']} player card",
        f"{stats['total']} games on the shelf · {stats['reviewed']} reviews · {stats['completed']} completed",
        f"{fmt_duration(stats['total_tracked_seconds'])} tracked · {stats['favorites']} favourites",
    ]
    if stats["earned_badges"]:
        lines.append("Badges: " + ", ".join(label for _key, label, _rule in stats["earned_badges"]))
    return "\n".join(lines)


def render_profile(stats: Record, player: str = "PLAYER ONE") -> Image.Image:
    width, height = PROFILE_SIZE
    image = _gradient(width, height).convert("RGBA")
    _glow(image, (860, 220), 340, ACCENT_STRONG)
    _glow(image, (140, 900), 280, OK)
    draw = ImageDraw.Draw(image)

    draw.text((64, 58), "GAME HOURS  ·  PLAYER CARD", font=_font(20, True), fill=ACCENT)
    draw.text((64, 96), player, font=_font(64, True), fill=TEXT)
    draw.text((64, 172), "Every hour measured automatically", font=_font(24), fill=MUTED)

    # level badge
    draw.rounded_rectangle([width - 300, 66, width - 64, 252], radius=30, fill=PANEL)
    draw.text((width - 258, 84), "LEVEL", font=_font(19, True), fill=MUTED)
    draw.text((width - 258, 110), str(stats["level"]), font=_font(82, True), fill=TEXT)
    progress = 1 - (stats["xp_to_next"] / 250)
    draw.rounded_rectangle([width - 258, 212, width - 100, 226], radius=7, fill=PANEL_SOFT)
    draw.rounded_rectangle(
        [width - 258, 212, width - 258 + max(10, int(158 * progress)), 226], radius=7, fill=ACCENT
    )

    gap = 18
    card_w = (width - 128 - gap) // 2
    tiles = [
        ("Hours tracked", fmt_duration(stats["total_tracked_seconds"]), ACCENT),
        ("Games on shelf", str(stats["total"]), OK),
        ("Completed", str(stats["completed"]), WARN),
        ("Reviews written", str(stats["reviewed"]), PINK),
    ]
    for index, (label, value, accent) in enumerate(tiles):
        column, row = index % 2, index // 2
        x0 = 64 + column * (card_w + gap)
        y0 = 270 + row * 146
        _tile(draw, (x0, y0, x0 + card_w, y0 + 128), label, value, accent)

    # badges
    draw.text((64, 590), "BADGES", font=_font(20, True), fill=MUTED)
    x, y = 64, 626
    for _key, label, _rule in stats["earned_badges"]:
        text_width = int(draw.textlength(label, font=_font(21, True)))
        pill_w = text_width + 46
        if x + pill_w > width - 64:
            x, y = 64, y + 52
        draw.rounded_rectangle([x, y, x + pill_w, y + 38], radius=19, fill=(109, 74, 255, 210))
        draw.text((x + 23, y + 8), label, font=_font(21, True), fill=TEXT)
        x += pill_w + 10
    if not stats["earned_badges"]:
        draw.text((64, 626), "Your first badge is one review away.", font=_font(24), fill=MUTED)
    x, y = 64, y + 52
    for _key, label, _rule in stats["locked_badges"][:5]:
        text_width = int(draw.textlength(label, font=_font(19)))
        pill_w = text_width + 38
        if x + pill_w > width - 64:
            x, y = 64, y + 44
        draw.rounded_rectangle([x, y, x + pill_w, y + 32], radius=16, outline=(90, 80, 120), width=2)
        draw.text((x + 19, y + 6), label, font=_font(19), fill=MUTED)
        x += pill_w + 10

    # top rated
    draw.text((64, y + 64), "TOP OF THE SHELF", font=_font(20, True), fill=MUTED)
    y += 102
    rows = stats["top_rated"] or [
        {"name": name, "rating": 0, "platform": "PC"}
        for name, _entry in stats["most_played"][:4]
    ]
    if not rows:
        draw.text((64, y), "Rate a game and it shows up here.", font=_font(26), fill=MUTED)
    for game in rows[:4]:
        name = str(game.get("name") or "")[:38]
        draw.text((64, y), name, font=_font(27, True), fill=TEXT)
        rating = float(game.get("rating") or 0)
        draw.text((width - 290, y), library.rating_stars(rating) if rating else "unrated", font=_font(26, True), fill=WARN)
        y += 46

    draw.text((64, height - 54), "Every verdict, every hour, kept in order.", font=_font(20), fill=MUTED)
    draw.text((width - 210, height - 54), "GAME HOURS", font=_font(20, True), fill=ACCENT)
    return image.convert("RGB")


def save_card(image: Image.Image, path: Path) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(path, format="PNG")
    return path
