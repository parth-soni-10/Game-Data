use std::collections::{BTreeMap, BTreeSet};

use chrono::Datelike;

use crate::aggregate::{clipped_seconds, PeriodData, PeriodKind};
use crate::store::Session;

/// Everything the recap screen shows for one period. All values come from
/// recorded sessions and the optional review fields; nothing is invented.
#[derive(Clone, Debug, Default)]
pub struct RecapSummary {
    pub total_seconds: i64,
    pub games_played: usize,
    pub finished: usize,
    pub average_rating: Option<f64>,
    pub change_percent: Option<i64>,
    pub previous_seconds: i64,
    pub previous_label: String,
    pub busiest: Option<(usize, i64)>,
    pub games: Vec<(String, i64)>,
    /// Distinct games with play time in each period bucket, in bucket order.
    /// Used for the Games played sparkline; never invented.
    pub games_buckets: Vec<i64>,
    pub has_sessions: bool,
}

pub fn summarize(records: &[Session], period: &PeriodData, previous_total: i64) -> RecapSummary {
    let mut game_map: BTreeMap<String, i64> = BTreeMap::new();
    let mut finished_set: BTreeSet<String> = BTreeSet::new();
    let mut bucket_games: Vec<BTreeSet<String>> = vec![BTreeSet::new(); period.buckets.len()];
    let mut rating_sum = 0i64;
    let mut rated_count = 0usize;

    for record in records.iter().filter(|record| !record.deleted) {
        let seconds = clipped_seconds(record, period.start, period.end).max(0);
        if seconds <= 0 {
            continue;
        }
        *game_map.entry(record.game.clone()).or_insert(0) += seconds;
        for (index, bucket) in period.buckets.iter().enumerate() {
            if bucket_games[index].contains(&record.game) {
                continue;
            }
            if clipped_seconds(record, bucket.day, bucket.day) > 0 {
                bucket_games[index].insert(record.game.clone());
            }
        }
        if record.is_finished() {
            finished_set.insert(record.game.clone());
        }
        if let Some(rating) = record.rating() {
            rating_sum += rating as i64;
            rated_count += 1;
        }
    }

    let mut games: Vec<(String, i64)> = game_map.into_iter().collect();
    games.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let total_seconds = period.total_seconds.max(0);

    let previous_label = match period.kind {
        PeriodKind::Weekly => "last week".to_string(),
        PeriodKind::Monthly => {
            let previous = period.start - chrono::Duration::days(1);
            previous.format("%B").to_string()
        }
        PeriodKind::Yearly => (period.start.year() - 1).to_string(),
    };
    let change_percent = if previous_total > 0 {
        Some(
            (((total_seconds - previous_total) as f64 / previous_total as f64) * 100.0).round()
                as i64,
        )
    } else {
        None
    };

    let mut busiest: Option<(usize, i64)> = None;
    for (index, bucket) in period.buckets.iter().enumerate() {
        if bucket.seconds > 0
            && busiest
                .map(|(_, seconds)| bucket.seconds > seconds)
                .unwrap_or(true)
        {
            busiest = Some((index, bucket.seconds));
        }
    }

    RecapSummary {
        total_seconds,
        games_played: games.len(),
        finished: finished_set.len(),
        average_rating: (rated_count > 0)
            .then(|| ((rating_sum as f64 / rated_count as f64) * 10.0).round() / 10.0),
        change_percent,
        previous_seconds: previous_total.max(0),
        previous_label,
        busiest,
        has_sessions: total_seconds > 0,
        games_buckets: bucket_games
            .iter()
            .map(|games| games.len() as i64)
            .collect(),
        games,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aggregate::build_period;
    use crate::timeutil::{local_date, utcnow};
    use serde_json::json;

    fn session(game: &str, seconds: i64, rating: Option<u8>, finished: bool) -> Session {
        let mut extra = serde_json::Map::new();
        if let Some(rating) = rating {
            extra.insert("rating".into(), json!(rating));
        }
        if finished {
            extra.insert("finished".into(), json!(true));
        }
        let day = local_date(utcnow()).format("%Y-%m-%d");
        Session {
            id: uuid::Uuid::new_v4().simple().to_string(),
            game: game.into(),
            start: format!("{day}T10:00:00Z"),
            end: format!("{day}T11:00:00Z"),
            duration: seconds,
            deleted: false,
            extra,
        }
    }

    #[test]
    fn empty_history_has_no_ratings() {
        let today = local_date(utcnow());
        let period = build_period(&[], PeriodKind::Monthly, today, None);
        let recap = summarize(&[], &period, 0);
        assert!(!recap.has_sessions);
        assert_eq!(recap.games_played, 0);
        assert_eq!(recap.average_rating, None);
        assert_eq!(recap.finished, 0);
    }

    #[test]
    fn game_totals_are_clipped_to_the_selected_period() {
        let anchor = chrono::NaiveDate::from_ymd_opt(2026, 12, 1).expect("date");
        let start = crate::timeutil::local_midnight(
            chrono::NaiveDate::from_ymd_opt(2026, 12, 31).expect("date"),
        )
        .expect("midnight")
            + chrono::Duration::hours(23);
        let end = start + chrono::Duration::hours(2);
        let record = Session {
            id: "cross-period".into(),
            game: "Cross Month".into(),
            start: crate::timeutil::format_iso(start),
            end: crate::timeutil::format_iso(end),
            duration: 7200,
            deleted: false,
            extra: serde_json::Map::new(),
        };
        let period = build_period(
            std::slice::from_ref(&record),
            PeriodKind::Monthly,
            anchor,
            None,
        );
        let recap = summarize(&[record], &period, 0);
        assert_eq!(period.total_seconds, 3600);
        assert_eq!(
            recap.games[0].1, 3600,
            "game total matches the December period total"
        );
        assert_eq!(recap.games_played, 1);
    }

    #[test]
    fn games_sparkline_counts_real_games_in_each_bucket() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 16).expect("date");
        let day_start = crate::timeutil::local_midnight(today).expect("midnight");
        let make = |game: &str, start: chrono::DateTime<chrono::Utc>| Session {
            id: uuid::Uuid::new_v4().simple().to_string(),
            game: game.into(),
            start: crate::timeutil::format_iso(start),
            end: crate::timeutil::format_iso(start + chrono::Duration::hours(1)),
            duration: 3600,
            deleted: false,
            extra: serde_json::Map::new(),
        };
        let records = vec![
            make("A", day_start + chrono::Duration::hours(10)),
            make("B", day_start + chrono::Duration::hours(11)),
            make(
                "A",
                day_start + chrono::Duration::days(1) + chrono::Duration::hours(10),
            ),
        ];
        let period = build_period(&records, PeriodKind::Weekly, today, None);
        let recap = summarize(&records, &period, 0);
        assert_eq!(
            recap.games_played, 2,
            "distinct games overall stay unchanged"
        );
        assert_eq!(recap.games_buckets.len(), period.buckets.len());
        let today_index = period
            .buckets
            .iter()
            .position(|bucket| bucket.day == today)
            .expect("today bucket");
        assert_eq!(recap.games_buckets[today_index], 2);
        assert_eq!(recap.games_buckets.iter().sum::<i64>(), 3);
        let empty_period = build_period(&[], PeriodKind::Monthly, today, None);
        let empty = summarize(&[], &empty_period, 0);
        assert_eq!(empty.games_buckets.len(), empty_period.buckets.len());
        assert!(empty.games_buckets.iter().all(|count| *count == 0));
    }

    #[test]
    fn ratings_and_finished_come_from_entries_only() {
        let today = local_date(utcnow());
        let period = build_period(&[], PeriodKind::Monthly, today, None);
        let records = vec![
            session("A", 7200, Some(5), true),
            session("B", 3600, Some(3), false),
            session("C", 1800, None, false),
        ];
        let recap = summarize(&records, &period, 0);
        assert_eq!(recap.games_played, 3);
        assert_eq!(recap.finished, 1);
        assert_eq!(recap.average_rating, Some(4.0));
        let expected = (period.start - chrono::Duration::days(1))
            .format("%B")
            .to_string();
        assert_eq!(recap.previous_label, expected);
    }
}
