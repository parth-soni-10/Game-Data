//! Completion log: real dates games were beaten and games one or two
//! achievements away from 100% using cached Steam achievement progress.

use std::collections::BTreeMap;

use crate::achievements::AchievementCache;
use crate::extras::Extras;
use crate::store::Session;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionEntry {
    pub game: String,
    pub date: String,
    pub source: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NearComplete {
    pub game: String,
    pub unlocked: usize,
    pub total: usize,
    pub remaining: usize,
}

fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Build the dated completion log from backlog `finished_on` dates and
/// sessions marked finished. Newest date first, one entry per game.
pub fn completion_log(extras: &Extras, sessions: &[Session]) -> Vec<CompletionEntry> {
    let mut by_game: BTreeMap<String, CompletionEntry> = BTreeMap::new();
    for (key, entry) in &extras.backlog {
        if entry.status != "finished" {
            continue;
        }
        let Some(date) = entry
            .finished_on
            .as_deref()
            .filter(|date| !date.trim().is_empty())
        else {
            continue;
        };
        by_game.insert(
            key.clone(),
            CompletionEntry {
                game: key.clone(),
                date: date.trim().to_string(),
                source: "Plan",
            },
        );
    }
    for session in sessions {
        if session.deleted || !session.is_finished() {
            continue;
        }
        let game = key(&session.game);
        let date = session
            .start
            .get(0..10)
            .filter(|date| date.len() == 10)
            .unwrap_or("");
        if game.is_empty() || date.is_empty() || by_game.contains_key(&game) {
            continue;
        }
        by_game.insert(
            game.clone(),
            CompletionEntry {
                game,
                date: date.to_string(),
                source: "Session",
            },
        );
    }
    let mut rows: Vec<CompletionEntry> = by_game.into_values().collect();
    rows.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.game.cmp(&b.game)));
    rows
}

/// Cached games with exactly one or two achievements left before 100%.
pub fn near_complete(cache: &AchievementCache) -> Vec<NearComplete> {
    let mut rows = Vec::new();
    for progress in cache.values() {
        if progress.total == 0 || progress.unlocked > progress.total {
            continue;
        }
        let remaining = progress.total - progress.unlocked;
        if (1..=2).contains(&remaining) {
            rows.push(NearComplete {
                game: progress.game.trim().to_string(),
                unlocked: progress.unlocked,
                total: progress.total,
                remaining,
            });
        }
    }
    rows.sort_by(|a, b| {
        a.remaining
            .cmp(&b.remaining)
            .then_with(|| a.game.to_lowercase().cmp(&b.game.to_lowercase()))
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::achievements::{Achievement, AchievementProgress};
    use crate::extras::Backlog;

    fn session(game: &str, start: &str, finished: bool) -> Session {
        let mut extra = serde_json::Map::new();
        if finished {
            extra.insert("finished".into(), serde_json::Value::Bool(true));
        }
        Session {
            game: game.into(),
            start: start.into(),
            duration: 3600,
            extra,
            ..Session::default()
        }
    }

    fn progress(appid: &str, game: &str, unlocked: usize, total: usize) -> AchievementProgress {
        AchievementProgress {
            appid: appid.into(),
            game: game.into(),
            source: "Steam Web API".into(),
            fetched_at: "2026-12-27".into(),
            unlocked,
            total,
            achievements: Vec::<Achievement>::new(),
        }
    }

    #[test]
    fn completion_log_lists_real_dates_once_per_game() {
        let mut extras = Extras::default();
        extras.backlog.insert(
            "hades ii".into(),
            Backlog {
                status: "finished".into(),
                expected_hours: 20.0,
                finished_on: Some("2026-11-02".into()),
                added_on: None,
            },
        );
        extras.backlog.insert(
            "dropped".into(),
            Backlog {
                status: "dropped".into(),
                finished_on: Some("2026-10-01".into()),
                ..Backlog::default()
            },
        );
        let sessions = vec![
            session("Celeste", "2026-12-15T10:00:00Z", true),
            session("Portal 2", "2026-12-20T10:00:00Z", false),
            session("Hades II", "2026-12-01T10:00:00Z", true),
        ];
        let log = completion_log(&extras, &sessions);
        assert_eq!(log.len(), 2, "{log:?}");
        assert_eq!(log[0].game, "celeste");
        assert_eq!(log[0].date, "2026-12-15");
        assert_eq!(log[0].source, "Session");
        assert_eq!(log[1].game, "hades ii");
        assert_eq!(log[1].date, "2026-11-02");
        assert_eq!(log[1].source, "Plan");
    }

    #[test]
    fn near_complete_finds_only_games_one_or_two_achievements_away() {
        let mut cache = AchievementCache::new();
        cache.insert("1".into(), progress("1", "Almost One", 9, 10));
        cache.insert("2".into(), progress("2", "Almost Two", 8, 10));
        cache.insert("3".into(), progress("3", "Done", 10, 10));
        cache.insert("4".into(), progress("4", "Far", 2, 10));
        let rows = near_complete(&cache);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].game, "Almost One");
        assert_eq!(rows[0].remaining, 1);
        assert_eq!(rows[1].game, "Almost Two");
        assert_eq!(rows[1].remaining, 2);
        assert!(near_complete(&AchievementCache::new()).is_empty());
    }
}
