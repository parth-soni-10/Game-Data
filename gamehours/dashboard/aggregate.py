"""Period maths for the dashboard.

Sessions that cross midnight are split at local midnight, so a 23:30–00:30
session contributes 30 minutes to each day (and the chart totals stay honest).

Only non-deleted sessions are used. Times are parsed as UTC and bucketed in the
computer's local timezone, because "a day" means the user's day.
"""

from __future__ import annotations

from collections import Counter, defaultdict
from dataclasses import dataclass, field
from datetime import date, datetime, time, timedelta
from typing import Iterable

from ..store import parse_iso, utcnow

DAY_SECONDS = 24 * 3600


@dataclass
class GameTotal:
    game: str
    seconds: int
    sessions: int
    avg_seconds: int
    percent: float


@dataclass
class Bucket:
    day: date
    label: str
    seconds_by_game: dict[str, int] = field(default_factory=dict)


@dataclass
class PeriodData:
    kind: str
    start: date
    end: date
    label: str
    buckets: list[Bucket]
    games: list[GameTotal]
    total_seconds: int
    avg_per_day: int
    longest_game: str
    longest_seconds: int
    most_played: str
    most_played_seconds: int


def local_tz():
    return datetime.now().astimezone().tzinfo


def period_bounds(kind: str, anchor: date) -> tuple[date, date]:
    if kind == "weekly":
        start = anchor - timedelta(days=anchor.weekday())  # Monday
        return start, start + timedelta(days=6)
    if kind == "monthly":
        start = anchor.replace(day=1)
        next_month = (start + timedelta(days=32)).replace(day=1)
        return start, next_month - timedelta(days=1)
    start = date(anchor.year, 1, 1)
    return start, date(anchor.year, 12, 31)


def shift_anchor(kind: str, anchor: date, delta: int) -> date:
    if kind == "weekly":
        return anchor + timedelta(weeks=delta)
    if kind == "monthly":
        month_index = anchor.year * 12 + (anchor.month - 1) + delta
        year, month = divmod(month_index, 12)
        return date(year, month + 1, 1)
    return date(anchor.year + delta, 1, 1)


def period_label(kind: str, start: date, end: date) -> str:
    if kind == "weekly":
        if start.year != end.year:
            return f"{start:%b} {start.day}, {start.year} – {end:%b} {end.day}, {end.year}"
        if start.month != end.month:
            return f"{start:%b} {start.day} – {end:%b} {end.day}, {end.year}"
        return f"{start:%b} {start.day} – {end.day}, {end.year}"
    if kind == "monthly":
        return f"{start:%B %Y}"
    return str(start.year)


def bucket_label(kind: str, day: date) -> str:
    if kind == "weekly":
        return f"{day:%a} {day.day}"
    if kind == "monthly":
        return str(day.day)
    return f"{day:%b}"


def _day_chunks(start_iso: str, end_iso: str, tz) -> list[tuple[date, int]]:
    """Split one session into (local date, seconds) pieces."""
    try:
        start = parse_iso(start_iso).astimezone(tz)
        end = parse_iso(end_iso).astimezone(tz)
    except (ValueError, TypeError, KeyError):
        return []
    if end <= start:
        return []
    chunks: list[tuple[date, int]] = []
    cursor = start
    for _ in range(800):  # safety valve for absurd timestamps
        next_midnight = datetime.combine(cursor.date() + timedelta(days=1), time.min, tzinfo=tz)
        segment_end = min(end, next_midnight)
        seconds = int((segment_end - cursor).total_seconds())
        if seconds > 0:
            chunks.append((cursor.date(), seconds))
        if segment_end >= end:
            break
        cursor = segment_end
    return chunks


def records_in_period(
    records: Iterable[dict], start: date, end: date, tz=None
) -> list[dict]:
    """Sessions overlapping the period, newest first (deleted rows excluded)."""
    tz = tz or local_tz()
    period_start = datetime.combine(start, time.min, tzinfo=tz)
    period_end = datetime.combine(end + timedelta(days=1), time.min, tzinfo=tz)
    found = []
    for record in records:
        if record.get("deleted"):
            continue
        try:
            rec_start = parse_iso(record["start"]).astimezone(tz)
            rec_end = parse_iso(record["end"]).astimezone(tz)
        except (ValueError, TypeError, KeyError):
            continue
        if rec_start < period_end and rec_end > period_start:
            found.append(record)
    found.sort(key=lambda record: record.get("start", ""), reverse=True)
    return found


def build_period(records: Iterable[dict], kind: str, anchor: date, now: datetime | None = None) -> PeriodData:
    tz = local_tz()
    start, end = period_bounds(kind, anchor)

    if kind == "yearly":
        # One bar per month, so 2026 gives 12 buckets rather than 365.
        months = [date(start.year, month, 1) for month in range(1, 13)]
        buckets = [Bucket(day=month, label=month.strftime("%b")) for month in months]
        month_index = {month.month: position for position, month in enumerate(months)}

        def locate(day: date) -> int | None:
            return month_index.get(day.month)
    else:
        days = [start + timedelta(days=offset) for offset in range((end - start).days + 1)]
        buckets = [Bucket(day=day, label=bucket_label(kind, day)) for day in days]
        day_index = {day: position for position, day in enumerate(days)}

        def locate(day: date) -> int | None:
            return day_index.get(day)

    per_bucket: list[dict[str, int]] = [defaultdict(int) for _ in buckets]

    game_seconds: Counter[str] = Counter()
    game_sessions: Counter[str] = Counter()
    longest_game = ""
    longest_seconds = 0
    total_seconds = 0

    for record in records:
        if record.get("deleted"):
            continue
        game = str(record.get("game") or "Unknown game")
        chunks = _day_chunks(record.get("start"), record.get("end"), tz)
        in_period = 0
        for day, seconds in chunks:
            position = locate(day)
            if position is None:
                continue
            per_bucket[position][game] += seconds
            in_period += seconds
        if in_period <= 0:
            continue
        game_seconds[game] += in_period
        game_sessions[game] += 1
        total_seconds += in_period
        # "Longest session" uses the real session length, not the clipped part.
        session_length = int(record.get("duration") or 0)
        if session_length > longest_seconds:
            longest_seconds = session_length
            longest_game = game

    for position, bucket in enumerate(buckets):
        bucket.seconds_by_game = dict(per_bucket[position])

    games = [
        GameTotal(
            game=game,
            seconds=seconds,
            sessions=game_sessions[game],
            avg_seconds=seconds // max(1, game_sessions[game]),
            percent=(seconds / total_seconds * 100) if total_seconds else 0.0,
        )
        for game, seconds in game_seconds.items()
    ]
    games.sort(key=lambda item: item.seconds, reverse=True)

    today = (now or utcnow()).astimezone(tz).date()
    if start > today:
        counted_days = max(1, len(days))
    else:
        counted_days = (min(today, end) - start).days + 1
    avg_per_day = total_seconds // max(1, counted_days)

    most_played = games[0].game if games else ""

    return PeriodData(
        kind=kind,
        start=start,
        end=end,
        label=period_label(kind, start, end),
        buckets=buckets,
        games=games,
        total_seconds=total_seconds,
        avg_per_day=avg_per_day,
        longest_game=longest_game,
        longest_seconds=longest_seconds,
        most_played=most_played,
        most_played_seconds=games[0].seconds if games else 0,
    )
