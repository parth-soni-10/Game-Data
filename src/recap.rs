use std::collections::{BTreeMap, BTreeSet};

use chrono::Datelike;

use crate::aggregate::{PeriodData, PeriodKind};
use crate::store::Session;

/// The five moods a session can carry. Order is used for ties and the radar.
pub const MOODS: [&str; 5] = ["funny", "scary", "cozy", "tense", "emotional"];

/// Everything the recap screen shows for one period. All values come from
/// recorded sessions and the optional review fields; nothing is invented.
#[derive(Clone, Debug, Default)]
pub struct RecapSummary {
    pub total_seconds: i64,
    pub games_played: usize,
    pub finished: usize,
    pub average_rating: Option<f64>,
    pub rated_count: usize,
    pub mood_percent: [u8; 5],
    pub tagged_sessions: usize,
    pub change_percent: Option<i64>,
    pub previous_seconds: i64,
    pub previous_label: String,
    pub busiest: Option<(usize, i64)>,
    pub games: Vec<(String, i64)>,
    pub five_star: Vec<String>,
    pub has_sessions: bool,
    pub mood_headline: String,
}

fn clean_moods(record: &Session) -> Vec<String> {
    let mut out = Vec::new();
    for mood in record.moods() {
        let key = mood.trim().to_lowercase();
        if MOODS.contains(&key.as_str()) && !out.iter().any(|item| item == &key) {
            out.push(key);
        }
    }
    out
}

pub fn summarize(records: &[Session], period: &PeriodData, previous_total: i64) -> RecapSummary {
    let mut game_map: BTreeMap<String, i64> = BTreeMap::new();
    let mut finished_set: BTreeSet<String> = BTreeSet::new();
    let mut five_star_set: BTreeSet<String> = BTreeSet::new();
    let mut mood_counts = [0usize; 5];
    let mut tagged_sessions = 0usize;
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
            if rating == 5 {
                five_star_set.insert(record.game.clone());
            }
        }
        let moods = clean_moods(record);
        if !moods.is_empty() {
            tagged_sessions += 1;
            for mood in moods {
                if let Some(index) = MOODS.iter().position(|item| *item == mood) {
                    mood_counts[index] += 1;
                }
            }
        }
    }

    let mut games: Vec<(String, i64)> = game_map.into_iter().collect();
    games.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let total_seconds = period.total_seconds.max(0);

    let mood_percent = std::array::from_fn(|index| {
        if tagged_sessions == 0 {
            0
        } else {
            ((mood_counts[index] as f64 / tagged_sessions as f64) * 100.0).round() as u8
        }
    });

    let mut ranked: Vec<(usize, usize)> = (0..MOODS.len())
        .filter(|index| mood_counts[*index] > 0)
        .map(|index| (index, mood_counts[index]))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| MOODS[a.0].cmp(MOODS[b.0])));

    let period_word = match period.kind {
        PeriodKind::Weekly => "week".to_string(),
        PeriodKind::Monthly => period.start.format("%B").to_string(),
        PeriodKind::Yearly => period.start.year().to_string(),
    };
    let mood_headline = if ranked.is_empty() {
        let what = match period.kind {
            PeriodKind::Weekly => "week".to_string(),
            PeriodKind::Monthly => period.start.format("%B").to_string(),
            PeriodKind::Yearly => "year".to_string(),
        };
        format!("No mood tags for this {what} yet.")
    } else {
        let first = MOODS[ranked[0].0];
        let article = if first.starts_with(['a', 'e', 'i', 'o', 'u']) {
            "An"
        } else {
            "A"
        };
        let names = ranked
            .iter()
            .take(2)
            .map(|(index, _)| MOODS[*index])
            .collect::<Vec<_>>()
            .join(", ");
        format!("{article} {names} {period_word}.")
    };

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
        rated_count,
        mood_percent,
        tagged_sessions,
        change_percent,
        previous_seconds: previous_total.max(0),
        previous_label,
        busiest,
        five_star: games
            .iter()
            .filter(|(name, _)| five_star_set.contains(name))
            .map(|(name, _)| name.clone())
            .collect(),
        has_sessions: total_seconds > 0,
        games,
        mood_headline,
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

    fn session(
        game: &str,
        seconds: i64,
        rating: Option<u8>,
        moods: &[&str],
        finished: bool,
    ) -> Session {
        let mut extra = serde_json::Map::new();
        if let Some(rating) = rating {
            extra.insert("rating".into(), json!(rating));
        }
        if finished {
            extra.insert("finished".into(), json!(true));
        }
        if !moods.is_empty() {
            extra.insert("moods".into(), json!(moods));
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
    fn empty_history_has_no_ratings_or_moods() {
        let today = local_date(utcnow());
        let period = build_period(&[], PeriodKind::Monthly, today, None);
        let recap = summarize(&[], &period, 0);
        assert!(!recap.has_sessions);
        assert_eq!(recap.games_played, 0);
        assert_eq!(recap.average_rating, None);
        assert_eq!(recap.finished, 0);
        assert_eq!(recap.tagged_sessions, 0);
        assert!(recap.mood_headline.starts_with("No mood tags"));
        assert!(recap.five_star.is_empty());
    }

    #[test]
    fn ratings_finished_and_moods_come_from_entries_only() {
        let today = local_date(utcnow());
        let period = build_period(&[], PeriodKind::Monthly, today, None);
        let records = vec![
            session("A", 7200, Some(5), &["scary", "tense"], true),
            session("B", 3600, Some(3), &["scary", "funny"], false),
            session("C", 1800, None, &[], false),
        ];
        let recap = summarize(&records, &period, 0);
        assert_eq!(recap.games_played, 3);
        assert_eq!(recap.finished, 1);
        assert_eq!(recap.average_rating, Some(4.0));
        assert_eq!(recap.rated_count, 2);
        assert_eq!(recap.tagged_sessions, 2);
        assert_eq!(recap.mood_percent, [50, 100, 0, 50, 0]);
        assert_eq!(recap.five_star, vec!["A".to_string()]);
        let expected = (period.start - chrono::Duration::days(1))
            .format("%B")
            .to_string();
        assert_eq!(recap.previous_label, expected);
    }
}
