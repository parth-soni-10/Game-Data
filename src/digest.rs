//! Weekly digest in the app: real hours, top game, streak and one insight
//! from the last seven days of tracked sessions.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Duration, NaiveDate};

use crate::store::Session;

#[derive(Clone, Debug, PartialEq)]
pub struct WeeklyDigest {
    pub start: String,
    pub end: String,
    pub seconds: i64,
    pub sessions: usize,
    pub days_played: usize,
    pub top_game: Option<(String, i64)>,
    pub streak_days: usize,
    pub insight: String,
}

fn session_date(session: &Session) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(session.start.get(0..10)?, "%Y-%m-%d").ok()
}

/// Build the last-7-day digest from real sessions. The streak counts real
/// consecutive played days ending today or yesterday.
pub fn weekly_digest(sessions: &[Session], today: NaiveDate) -> WeeklyDigest {
    let start = today - Duration::days(6);
    let mut seconds = 0i64;
    let mut count = 0usize;
    let mut days = BTreeSet::new();
    let mut by_game: BTreeMap<String, i64> = BTreeMap::new();
    let mut all_days = BTreeSet::new();
    for session in sessions {
        if session.deleted || session.duration <= 0 {
            continue;
        }
        let Some(date) = session_date(session) else {
            continue;
        };
        all_days.insert(date);
        if date < start || date > today {
            continue;
        }
        seconds += session.duration;
        count += 1;
        days.insert(date);
        *by_game.entry(session.game.trim().to_string()).or_insert(0) += session.duration;
    }
    let top_game = by_game
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)))
        .map(|(game, seconds)| (game.clone(), *seconds));
    let mut cursor = if all_days.contains(&today) {
        today
    } else {
        today - Duration::days(1)
    };
    let mut streak_days = 0usize;
    while all_days.contains(&cursor) {
        streak_days += 1;
        cursor -= Duration::days(1);
    }
    let insight = if seconds <= 0 {
        "No tracked sessions in the last 7 days yet.".to_string()
    } else if let Some((game, game_seconds)) = &top_game {
        let share = ((*game_seconds as f64 / seconds as f64) * 100.0).round() as u32;
        if share >= 60 {
            format!("{game} took {share}% of your tracked week.")
        } else if days.len() >= 4 {
            format!("You played on {} days this week.", days.len())
        } else {
            format!(
                "You played {} session{} across {} game{} this week.",
                count,
                if count == 1 { "" } else { "s" },
                by_game.len(),
                if by_game.len() == 1 { "" } else { "s" }
            )
        }
    } else {
        "No tracked sessions in the last 7 days yet.".to_string()
    };
    WeeklyDigest {
        start: start.format("%Y-%m-%d").to_string(),
        end: today.format("%Y-%m-%d").to_string(),
        seconds,
        sessions: count,
        days_played: days.len(),
        top_game,
        streak_days,
        insight,
    }
}

/// Plain real lines for the weekly digest card in the app.
pub fn summary_lines(digest: &WeeklyDigest) -> Vec<String> {
    let range = format!("{} to {}", digest.start, digest.end);
    let mut lines = vec![format!(
        "{} in {} session{} on {} day{} ({})",
        crate::format::fmt_duration(digest.seconds, false),
        digest.sessions,
        if digest.sessions == 1 { "" } else { "s" },
        digest.days_played,
        if digest.days_played == 1 { "" } else { "s" },
        range
    )];
    match &digest.top_game {
        Some((game, seconds)) => {
            lines.push(format!(
                "Top game: {game} ({})",
                crate::format::fmt_duration(*seconds, false)
            ));
        }
        None => lines.push("Top game: none yet".into()),
    }
    lines.push(format!(
        "Current streak: {} day{}",
        digest.streak_days,
        if digest.streak_days == 1 { "" } else { "s" }
    ));
    lines.push(digest.insight.clone());
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(game: &str, date: &str, duration: i64) -> Session {
        Session {
            game: game.into(),
            start: format!("{date}T10:00:00Z"),
            duration,
            ..Session::default()
        }
    }

    #[test]
    fn weekly_digest_uses_only_the_last_seven_real_days_and_counts_streak() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        let sessions = vec![
            session("Hades II", "2026-12-20T10:00:00Z", 99999), // outside the 7 days (starts 21st)
            session("Hades II", "2026-12-21", 3600),
            session("Hades II", "2026-12-25", 3600),
            session("Celeste", "2026-12-26", 1800),
            session("Celeste", "2026-12-27", 1800),
        ];
        let digest = weekly_digest(&sessions, today);
        assert_eq!(digest.start, "2026-12-21");
        assert_eq!(digest.end, "2026-12-27");
        assert_eq!(digest.seconds, 3600 + 3600 + 1800 + 1800);
        assert_eq!(digest.sessions, 4);
        assert_eq!(digest.days_played, 4);
        assert_eq!(digest.top_game.as_ref().unwrap().0, "Hades II");
        assert_eq!(digest.streak_days, 3, "25, 26 and 27 Dec");
        assert!(
            digest.insight.contains("Hades II took"),
            "{}",
            digest.insight
        );
    }

    #[test]
    fn weekly_digest_stays_honest_when_empty() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        let digest = weekly_digest(&[], today);
        assert_eq!(digest.seconds, 0);
        assert_eq!(digest.streak_days, 0);
        assert!(digest.top_game.is_none());
        assert_eq!(
            digest.insight,
            "No tracked sessions in the last 7 days yet."
        );
    }
    #[test]
    fn digest_summary_lines_show_real_hours_top_game_streak_and_insight() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        let sessions = vec![
            session("Hades II", "2026-12-26", 3600),
            session("Hades II", "2026-12-27", 1800),
        ];
        let lines = summary_lines(&weekly_digest(&sessions, today));
        assert_eq!(lines.len(), 4);
        assert!(lines[0].contains("1h 30m in 2 sessions on 2 days"));
        assert!(lines[1].contains("Hades II (1h 30m)"));
        assert!(lines[2].contains("2 days"));
        assert!(lines[3].contains("Hades II took 100%"));
        let empty = summary_lines(&weekly_digest(&[], today));
        assert!(empty[1].contains("none yet"));
    }
}
