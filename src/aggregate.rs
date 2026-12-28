use std::collections::HashMap;

use chrono::{Datelike, NaiveDate};

use crate::store::Session;
use crate::timeutil::{local_date, local_midnight, next_local_midnight, parse_iso};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PeriodKind {
    #[default]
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
pub struct PeriodData {
    pub kind: PeriodKind,
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub label: String,
    pub buckets: Vec<Bucket>,
    pub total_seconds: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bucket {
    pub day: NaiveDate,
    pub label: String,
    pub seconds: i64,
}

type Locate = Box<dyn Fn(NaiveDate) -> Option<usize>>;

pub fn period_bounds(kind: PeriodKind, anchor: NaiveDate) -> (NaiveDate, NaiveDate) {
    match kind {
        PeriodKind::Weekly => {
            let start =
                anchor - chrono::Duration::days(anchor.weekday().num_days_from_monday() as i64);
            (start, start + chrono::Duration::days(6))
        }
        PeriodKind::Monthly => {
            let start = NaiveDate::from_ymd_opt(anchor.year(), anchor.month(), 1).unwrap_or(anchor);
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
        PeriodKind::Yearly => {
            NaiveDate::from_ymd_opt(anchor.year() + delta as i32, 1, 1).unwrap_or(anchor)
        }
    }
}

pub fn period_label(kind: PeriodKind, start: NaiveDate, end: NaiveDate) -> String {
    match kind {
        PeriodKind::Weekly => {
            if start.year() != end.year() {
                format!(
                    "{} {}, {} – {} {}, {}",
                    start.format("%b"),
                    start.day(),
                    start.year(),
                    end.format("%b"),
                    end.day(),
                    end.year()
                )
            } else if start.month() != end.month() {
                format!(
                    "{} {} – {} {}, {}",
                    start.format("%b"),
                    start.day(),
                    end.format("%b"),
                    end.day(),
                    end.year()
                )
            } else {
                format!(
                    "{} {} – {}, {}",
                    start.format("%b"),
                    start.day(),
                    end.day(),
                    end.year()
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

fn day_chunks_between(
    start: chrono::DateTime<chrono::Utc>,
    end: chrono::DateTime<chrono::Utc>,
) -> Vec<(NaiveDate, i64)> {
    if end <= start {
        return Vec::new();
    }
    let mut cursor = start;
    let mut chunks = Vec::new();
    loop {
        let date = local_date(cursor);
        let next_midnight = match next_local_midnight(date) {
            Some(value) => value,
            None => break,
        };
        let segment_end = if end < next_midnight {
            end
        } else {
            next_midnight
        };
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

/// Play time per local day, using the recorded play segments when a pause
/// gap sits inside the session.
fn session_day_chunks(record: &Session) -> Vec<(NaiveDate, i64)> {
    if let Some(spans) = record.segment_spans() {
        let mut chunks = Vec::new();
        for (start, end) in spans {
            chunks.extend(day_chunks_between(start, end));
        }
        return chunks;
    }
    let Some(start) = parse_iso(&record.start) else {
        return Vec::new();
    };
    let Some(end) = parse_iso(&record.end) else {
        return Vec::new();
    };
    day_chunks_between(start, end)
}

/// Seconds of one session that fall inside the local date range, including the
/// segment gaps and midnight splits. Recap game totals use this so they match
/// the period total even when a session crosses a month or year boundary.
pub fn clipped_seconds(record: &Session, start: NaiveDate, end: NaiveDate) -> i64 {
    session_day_chunks(record)
        .into_iter()
        .filter(|(day, _)| *day >= start && *day <= end)
        .map(|(_, seconds)| seconds)
        .sum()
}

pub fn records_in_period(records: &[Session], start: NaiveDate, end: NaiveDate) -> Vec<Session> {
    let Some(period_start) = local_midnight(start) else {
        return Vec::new();
    };
    let Some(period_end) = next_local_midnight(end) else {
        return Vec::new();
    };
    let mut found = records
        .iter()
        .filter(|record| !record.deleted)
        .filter(|record| {
            if let Some(spans) = record.segment_spans() {
                return spans.iter().any(|(span_start, span_end)| {
                    *span_start < period_end && *span_end > period_start
                });
            }
            let Some(rec_start) = record.start_dt() else {
                return false;
            };
            let Some(rec_end) = record.end_dt() else {
                return false;
            };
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
    _now: Option<NaiveDate>,
) -> PeriodData {
    let (start, end) = period_bounds(kind, anchor);
    let (buckets, locate): (Vec<Bucket>, Locate) = match kind {
        PeriodKind::Yearly => {
            let months = (1..=12)
                .filter_map(|month| NaiveDate::from_ymd_opt(start.year(), month, 1))
                .collect::<Vec<_>>();
            let buckets = months
                .iter()
                .map(|day| Bucket {
                    day: *day,
                    label: day.format("%b").to_string(),
                    seconds: 0,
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
                    seconds: 0,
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
    let mut per_bucket = vec![0_i64; buckets.len()];
    let mut total_seconds = 0;
    for record in records {
        if record.deleted {
            continue;
        }
        for (day, seconds) in session_day_chunks(record) {
            if let Some(position) = locate(day) {
                per_bucket[position] += seconds;
                total_seconds += seconds;
            }
        }
    }
    for (bucket, seconds) in buckets.iter_mut().zip(per_bucket) {
        bucket.seconds = seconds;
    }
    PeriodData {
        kind,
        start,
        end,
        label: period_label(kind, start, end),
        buckets,
        total_seconds,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Session;
    use crate::timeutil::{format_iso, local_midnight, next_local_midnight};
    use serde_json::Map;

    fn session(
        start: chrono::DateTime<chrono::Utc>,
        end: chrono::DateTime<chrono::Utc>,
    ) -> Session {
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
        let first = period
            .buckets
            .iter()
            .find(|bucket| bucket.day == anchor)
            .expect("first day");
        let second = period
            .buckets
            .iter()
            .find(|bucket| bucket.day == anchor + chrono::Duration::days(1))
            .expect("second day");
        assert_eq!(first.seconds, 3600);
        assert_eq!(second.seconds, 3600);
    }

    #[test]
    fn month_and_year_bounds_are_correct() {
        let leap = chrono::NaiveDate::from_ymd_opt(2028, 2, 10).expect("date");
        let (start, end) = period_bounds(PeriodKind::Monthly, leap);
        assert_eq!(start.day(), 1);
        assert_eq!(end.day(), 29);
        let (year_start, year_end) = period_bounds(PeriodKind::Yearly, leap);
        assert_eq!(
            year_start,
            chrono::NaiveDate::from_ymd_opt(2028, 1, 1).expect("date")
        );
        assert_eq!(
            year_end,
            chrono::NaiveDate::from_ymd_opt(2028, 12, 31).expect("date")
        );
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

    #[test]
    fn a_session_longer_than_the_old_800_day_cap_is_not_cut() {
        let start = local_midnight(chrono::NaiveDate::from_ymd_opt(2024, 1, 1).expect("date"))
            .expect("midnight");
        let end = start + chrono::Duration::days(900);
        let chunks = day_chunks_between(start, end);
        assert!(chunks.len() > 800, "{}", chunks.len());
        let total: i64 = chunks.iter().map(|(_, seconds)| *seconds).sum();
        assert_eq!(total, (end - start).num_seconds());
    }

    #[test]
    fn records_in_period_checks_real_segment_spans_not_the_pause_gap() {
        let first = local_midnight(chrono::NaiveDate::from_ymd_opt(2026, 12, 1).expect("date"))
            .expect("midnight");
        let third = local_midnight(chrono::NaiveDate::from_ymd_opt(2026, 12, 3).expect("date"))
            .expect("midnight");
        let mut extra = Map::new();
        extra.insert(
            "segments".into(),
            serde_json::json!([
                {"start": format_iso(first + chrono::Duration::hours(10)), "end": format_iso(first + chrono::Duration::hours(11))},
                {"start": format_iso(third + chrono::Duration::hours(10)), "end": format_iso(third + chrono::Duration::hours(11))}
            ]),
        );
        let mut record = session(
            first + chrono::Duration::hours(10),
            third + chrono::Duration::hours(11),
        );
        record.extra = extra;
        let dec2 = chrono::NaiveDate::from_ymd_opt(2026, 12, 2).expect("date");
        assert!(
            records_in_period(&[record.clone()], dec2, dec2).is_empty(),
            "no play on 2 Dec"
        );
        assert_eq!(
            records_in_period(
                &[record.clone()],
                dec2 - chrono::Duration::days(1),
                dec2 - chrono::Duration::days(1)
            )
            .len(),
            1
        );
        assert_eq!(clipped_seconds(&record, dec2, dec2), 0);
        assert_eq!(
            clipped_seconds(
                &record,
                dec2 - chrono::Duration::days(1),
                dec2 - chrono::Duration::days(1)
            ),
            3600
        );
    }

    #[test]
    fn future_leap_year_counts_all_366_days() {
        let anchor = chrono::NaiveDate::from_ymd_opt(2028, 6, 1).expect("date");
        let year_start = chrono::NaiveDate::from_ymd_opt(2028, 1, 1).expect("date");
        let start = local_midnight(year_start).expect("midnight");
        let record = session(start, start + chrono::Duration::hours(366));
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 16).expect("today");
        let period = build_period(&[record], PeriodKind::Yearly, anchor, Some(today));
        assert_eq!(period.buckets.len(), 12);
        assert_eq!(period.total_seconds, 366 * 3600);
    }
}
