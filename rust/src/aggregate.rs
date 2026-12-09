use std::collections::{HashMap, HashSet};

use chrono::{Datelike, NaiveDate, Timelike};

use crate::store::Session;
use crate::timeutil::{local_date, local_midnight, next_local_midnight, parse_iso, utcnow};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeriodKind {
    Weekly,
    Monthly,
    Yearly,
}

impl PeriodKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Weekly => "Weekly",
            Self::Monthly => "Monthly",
            Self::Yearly => "Yearly",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct GameTotal {
    pub game: String,
    pub seconds: i64,
    pub sessions: i64,
    pub avg_seconds: i64,
    pub percent: f64,
}

#[derive(Clone, Debug)]
pub struct Bucket {
    pub day: NaiveDate,
    pub label: String,
    pub seconds_by_game: HashMap<String, i64>,
}

#[derive(Clone, Debug, Default)]
pub struct PeriodData {
    pub kind: PeriodKind,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub label: String,
    pub buckets: Vec<Bucket>,
    pub games: Vec<GameTotal>,
    pub total_seconds: i64,
    pub avg_per_day: i64,
    pub longest_game: String,
    pub longest_seconds: i64,
    pub most_played: String,
    pub most_played_seconds: i64,
}

impl Default for PeriodKind {
    fn default() -> Self {
        Self::Weekly
    }
}

pub fn period_bounds(kind: PeriodKind, anchor: NaiveDate) -> (NaiveDate, NaiveDate) {
    match kind {
        PeriodKind::Weekly => {
            let start = anchor - chrono::Duration::days(anchor.weekday().num_days_from_monday() as i64);
            (start, start + chrono::Duration::days(6))
        }
        PeriodKind::Monthly => {
            let start = NaiveDate::from_ymd_opt(anchor.year(), anchor.month(), 1)
                .unwrap_or(anchor);
            let (next_year, next_month) = if anchor.month() == 12 {
                (anchor.year() + 1, 1)
            } else {
                (anchor.year(), anchor.month() + 1)
            };
            let end = NaiveDate::from_ymd_opt(next_year, next_month, 1)
                .and_then(|date| date.pred_opt())
                .unwrap_or(start);
            (start, end)
        }
        PeriodKind::Yearly => (
            NaiveDate::from_ymd_opt(anchor.year(), 1, 1).unwrap_or(anchor),
            NaiveDate::from_ymd_opt(anchor.year(), 12, 31).unwrap_or(anchor),
        ),
    }
}

pub fn shift_anchor(kind: PeriodKind, anchor: NaiveDate, delta: i64) -> NaiveDate {
    match kind {
        PeriodKind::Weekly => anchor + chrono::Duration::weeks(delta),
        PeriodKind::Monthly => {
            let month_index = anchor.year() * 12 + (anchor.month() as i32 - 1) + delta as i32;
            let year = month_index.div_euclid(12);
            let month = month_index.rem_euclid(12) as u32 + 1;
            NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(anchor)
        }
        PeriodKind::Yearly => NaiveDate::from_ymd_opt(anchor.year() + delta as i32, 1, 1)
            .unwrap_or(anchor),
    }
}

pub fn period_label(kind: PeriodKind, start: NaiveDate, end: NaiveDate) -> String {
    match kind {
        PeriodKind::Weekly => {
            if start.year() != end.year() {
                format!(
                    "{} {}, {} – {} {}, {}",
                    start.format("%b"), start.day(), start.year(),
                    end.format("%b"), end.day(), end.year()
                )
            } else if start.month() != end.month() {
                format!(
                    "{} {} – {} {}, {}",
                    start.format("%b"), start.day(), end.format("%b"), end.day(), end.year()
                )
            } else {
                format!(
                    "{} {} – {}, {}",
                    start.format("%b"), start.day(), end.day(), end.year()
                )
            }
        }
        PeriodKind::Monthly => start.format("%B %Y").to_string(),
        PeriodKind::Yearly => start.year().to_string(),
    }
}

pub fn bucket_label(kind: PeriodKind, day: NaiveDate) -> String {
    match kind {
        PeriodKind::Weekly => format!("{} {}", day.format("%a"), day.day()),
        PeriodKind::Monthly => day.day().to_string(),
        PeriodKind::Yearly => day.format("%b").to_string(),
    }
}

fn day_chunks(start_iso: &str, end_iso: &str) -> Vec<(NaiveDate, i64)> {
    let Some(start) = parse_iso(start_iso) else { return Vec::new() };
    let Some(end) = parse_iso(end_iso) else { return Vec::new() };
    if end <= start {
        return Vec::new();
    }
    let mut cursor = start;
    let mut chunks = Vec::new();
    for _ in 0..800 {
        let date = local_date(cursor);
        let next_midnight = match next_local_midnight(date) {
            Some(value) => value,
            None => break,
        };
        let segment_end = if end < next_midnight { end } else { next_midnight };
        let seconds = (segment_end - cursor).num_seconds();
        if seconds > 0 {
            chunks.push((date, seconds));
        }
        if segment_end >= end {
            break;
        }
        cursor = segment_end;
    }
    chunks
}

pub fn records_in_period(records: &[Session], start: NaiveDate, end: NaiveDate) -> Vec<Session> {
    let Some(period_start) = local_midnight(start) else { return Vec::new() };
    let Some(period_end) = next_local_midnight(end) else { return Vec::new() };
    let mut found = records
        .iter()
        .filter(|record| !record.deleted)
        .filter(|record| {
            let Some(rec_start) = record.start_dt() else { return false };
            let Some(rec_end) = record.end_dt() else { return false };
            rec_start < period_end && rec_end > period_start
        })
        .cloned()
        .collect::<Vec<_>>();
    found.sort_by(|a, b| b.start.cmp(&a.start));
    found
}

pub fn build_period(
    records: &[Session],
    kind: PeriodKind,
    anchor: NaiveDate,
    now: Option<NaiveDate>,
) -> PeriodData {
    let (start, end) = period_bounds(kind, anchor);
    let (buckets, locate): (Vec<Bucket>, Box<dyn Fn(NaiveDate) -> Option<usize>>) = match kind {
        PeriodKind::Yearly => {
            let months = (1..=12)
                .filter_map(|month| NaiveDate::from_ymd_opt(start.year(), month, 1))
                .collect::<Vec<_>>();
            let buckets = months
                .iter()
                .map(|day| Bucket {
                    day: *day,
                    label: day.format("%b").to_string(),
                    seconds_by_game: HashMap::new(),
                })
                .collect::<Vec<_>>();
            let index = months
                .iter()
                .enumerate()
                .map(|(position, day)| (day.month(), position))
                .collect::<HashMap<_, _>>();
            let locate = Box::new(move |day: NaiveDate| index.get(&day.month()).copied());
            (buckets, locate)
        }
        _ => {
            let mut days = Vec::new();
            let mut cursor = start;
            while cursor <= end {
                days.push(cursor);
                cursor += chrono::Duration::days(1);
            }
            let buckets = days
                .iter()
                .map(|day| Bucket {
                    day: *day,
                    label: bucket_label(kind, *day),
                    seconds_by_game: HashMap::new(),
                })
                .collect::<Vec<_>>();
            let index = days
                .iter()
                .enumerate()
                .map(|(position, day)| (*day, position))
                .collect::<HashMap<_, _>>();
            let locate = Box::new(move |day: NaiveDate| index.get(&day).copied());
            (buckets, locate)
        }
    };
    let mut buckets = buckets;
    let mut per_bucket: Vec<HashMap<String, i64>> = vec![HashMap::new(); buckets.len()];
    let mut game_seconds: HashMap<String, i64> = HashMap::new();
    let mut game_sessions: HashMap<String, i64> = HashMap::new();
    let mut longest_game = String::new();
    let mut longest_seconds = 0;
    let mut total_seconds = 0;
    for record in records {
        if record.deleted {
            continue;
        }
        let game = if record.game.trim().is_empty() {
            "Unknown game".to_string()
        } else {
            record.game.clone()
        };
        let chunks = day_chunks(&record.start, &record.end);
        let mut in_period = 0;
        for (day, seconds) in chunks {
            if let Some(position) = locate(day) {
                *per_bucket[position].entry(game.clone()).or_insert(0) += seconds;
                in_period += seconds;
            }
        }
        if in_period <= 0 {
            continue;
        }
        *game_seconds.entry(game.clone()).or_insert(0) += in_period;
        *game_sessions.entry(game.clone()).or_insert(0) += 1;
        total_seconds += in_period;
        if record.duration > longest_seconds {
            longest_seconds = record.duration;
            longest_game = game;
        }
    }
    for (bucket, values) in buckets.iter_mut().zip(per_bucket.into_iter()) {
        bucket.seconds_by_game = values;
    }
    let mut games = game_seconds
        .into_iter()
        .map(|(game, seconds)| {
            let sessions = game_sessions.get(&game).copied().unwrap_or(1);
            GameTotal {
                game,
                seconds,
                sessions,
                avg_seconds: seconds / sessions.max(1),
                percent: if total_seconds > 0 {
                    seconds as f64 / total_seconds as f64 * 100.0
                } else {
                    0.0
                },
            }
        })
        .collect::<Vec<_>>();
    games.sort_by(|a, b| b.seconds.cmp(&a.seconds).then_with(|| a.game.cmp(&b.game)));
    let today = now.unwrap_or_else(|| local_date(utcnow()));
    let counted_days = if start > today {
        match kind {
            PeriodKind::Yearly => 365,
            _ => (end - start).num_days() + 1,
        }
    } else {
        (today.min(end) - start).num_days() + 1
    }
    .max(1);
    let avg_per_day = total_seconds / counted_days;
    let most_played = games.first().map(|game| game.game.clone()).unwrap_or_default();
    let most_played_seconds = games.first().map(|game| game.seconds).unwrap_or(0);
    PeriodData {
        kind,
        start,
        end,
        label: period_label(kind, start, end),
        buckets,
        games,
        total_seconds,
        avg_per_day,
        longest_game,
        longest_seconds,
        most_played,
        most_played_seconds,
    }
}

pub fn game_colors(records: &[Session]) -> HashMap<String, egui::Color32> {
    const PALETTE: [egui::Color32; 10] = [
        egui::Color32::from_rgb(167, 139, 250),
        egui::Color32::from_rgb(74, 222, 128),
        egui::Color32::from_rgb(251, 191, 36),
        egui::Color32::from_rgb(244, 114, 182),
        egui::Color32::from_rgb(96, 165, 250),
        egui::Color32::from_rgb(251, 146, 60),
        egui::Color32::from_rgb(52, 211, 153),
        egui::Color32::from_rgb(192, 132, 252),
        egui::Color32::from_rgb(248, 113, 113),
        egui::Color32::from_rgb(34, 211, 238),
    ];
    let names = records
        .iter()
        .filter(|record| !record.deleted)
        .map(|record| record.game.clone())
        .collect::<HashSet<_>>();
    let mut names = names.into_iter().collect::<Vec<_>>();
    names.sort();
    names
        .into_iter()
        .enumerate()
        .map(|(index, name)| (name, PALETTE[index % PALETTE.len()]))
        .collect()
}

pub fn sessions_in_local_range(records: &[Session], start: NaiveDate, end: NaiveDate) -> Vec<Session> {
    records_in_period(records, start, end)
}

pub fn hour_of_local(dt: chrono::DateTime<chrono::Utc>) -> u32 {
    dt.with_timezone(&chrono::Local).hour()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Session;
    use crate::timeutil::{format_iso, local_midnight, next_local_midnight};
    use serde_json::Map;

    fn session(start: chrono::DateTime<chrono::Utc>, end: chrono::DateTime<chrono::Utc>) -> Session {
        Session {
            id: uuid::Uuid::new_v4().simple().to_string(),
            game: "Test Game".into(),
            start: format_iso(start),
            end: format_iso(end),
            duration: (end - start).num_seconds(),
            deleted: false,
            extra: Map::new(),
        }
    }

    #[test]
    fn splits_a_session_at_local_midnight() {
        let anchor = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).expect("date");
        let start = local_midnight(anchor).expect("midnight") + chrono::Duration::hours(23);
        let end = next_local_midnight(anchor).expect("next midnight") + chrono::Duration::hours(1);
        let record = session(start, end);
        let period = build_period(&[record], PeriodKind::Weekly, anchor, Some(anchor));
        assert_eq!(period.total_seconds, 7200);
        let first = period.buckets.iter().find(|bucket| bucket.day == anchor).expect("first day");
        let second = period.buckets.iter().find(|bucket| bucket.day == anchor + chrono::Duration::days(1)).expect("second day");
        assert_eq!(first.seconds_by_game.values().sum::<i64>(), 3600);
        assert_eq!(second.seconds_by_game.values().sum::<i64>(), 3600);
    }

    #[test]
    fn bucket_shapes_match_the_period() {
        let anchor = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).expect("date");
        let monthly = build_period(&[], PeriodKind::Monthly, anchor, Some(anchor));
        let yearly = build_period(&[], PeriodKind::Yearly, anchor, Some(anchor));
        assert_eq!(monthly.buckets.len(), 31);
        assert_eq!(yearly.buckets.len(), 12);
        assert_eq!(yearly.label, "2026");
    }
}
