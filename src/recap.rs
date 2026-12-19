use std::collections::{BTreeMap, BTreeSet};

use chrono::Datelike;

use crate::aggregate::{PeriodData, PeriodKind};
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
    pub has_sessions: bool,
}

pub fn summarize(records: &[Session], period: &PeriodData, previous_total: i64) -> RecapSummary {
    let mut game_map: BTreeMap<String, i64> = BTreeMap::new();
    let mut finished_set: BTreeSet<String> = BTreeSet::new();
    let mut rating_sum = 0i64;
    let mut rated_count = 0usize;

    for record in records.iter().filter(|record| !record.deleted) {
        let seconds = record.duration.max(0);
        if seconds <= 0 {
            continue;
        }
        *game_map.entry(record.game.clone()).or_insert(0) += seconds;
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
        games,
    }
}

pub fn format_hours_big(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let hours = seconds / 3600;
    if hours > 0 {
        return format!("{hours}h");
    }
    let minutes = seconds / 60;
    if minutes > 0 {
        format!("{minutes}m")
    } else {
        format!("{seconds}s")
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
