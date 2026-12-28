//! Discoveries from real local history: returning to a game after months,
//! the comfort game and the favourite genre in recent play.

use std::collections::BTreeMap;

use chrono::{Duration, NaiveDate};

use crate::details::GameDetails;
use crate::store::Session;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Returning {
    pub game: String,
    pub gap_days: i64,
    pub returned_on: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Comfort {
    pub game: String,
    pub sessions: usize,
    pub hours: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GenreFavourite {
    pub genre: String,
    pub hours: f64,
    pub share_percent: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Discoveries {
    pub returning: Option<Returning>,
    pub comfort: Option<Comfort>,
    pub genre: Option<GenreFavourite>,
}

fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

fn session_date(session: &Session) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(session.start.get(0..10)?, "%Y-%m-%d").ok()
}

/// A game whose real sessions have a gap of at least `min_days` and then a
/// later session. Picks the most recently returned game.
pub fn returning_after_break(sessions: &[Session], min_days: i64) -> Option<Returning> {
    let mut by_game: BTreeMap<String, Vec<NaiveDate>> = BTreeMap::new();
    for session in sessions {
        if session.deleted || session.duration <= 0 {
            continue;
        }
        let game = key(&session.game);
        let Some(date) = session_date(session) else {
            continue;
        };
        if !game.is_empty() {
            by_game.entry(game).or_default().push(date);
        }
    }
    let mut best: Option<Returning> = None;
    for (game, mut dates) in by_game {
        dates.sort();
        dates.dedup();
        for pair in dates.windows(2) {
            let gap = (pair[1] - pair[0]).num_days();
            if gap < min_days {
                continue;
            }
            let candidate = Returning {
                game: game.clone(),
                gap_days: gap,
                returned_on: pair[1].format("%Y-%m-%d").to_string(),
            };
            let newer = best
                .as_ref()
                .map(|old| candidate.returned_on > old.returned_on)
                .unwrap_or(true);
            if newer {
                best = Some(candidate);
            }
        }
    }
    best
}

/// Game played in the most sessions, with at least three real sessions.
pub fn comfort_game(sessions: &[Session]) -> Option<Comfort> {
    let mut stats: BTreeMap<String, (usize, i64)> = BTreeMap::new();
    for session in sessions {
        if session.deleted || session.duration <= 0 {
            continue;
        }
        let game = key(&session.game);
        if game.is_empty() {
            continue;
        }
        let entry = stats.entry(game).or_insert((0, 0));
        entry.0 += 1;
        entry.1 += session.duration;
    }
    stats
        .into_iter()
        .filter(|(_, (count, _))| *count >= 3)
        .max_by(|a, b| {
            a.1 .0
                .cmp(&b.1 .0)
                .then_with(|| a.1 .1.cmp(&b.1 .1))
                .then_with(|| b.0.cmp(&a.0))
        })
        .map(|(game, (count, seconds))| Comfort {
            game,
            sessions: count,
            hours: seconds as f64 / 3600.0,
        })
}

/// Favourite genre in the last 90 days using real cached IGDB/Steam genres.
/// Missing details stay missing; no genre is guessed from a title.
pub fn favourite_genre(
    sessions: &[Session],
    details: &BTreeMap<String, GameDetails>,
    today: NaiveDate,
) -> Option<GenreFavourite> {
    let mut genres_by_game: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for game in details.values() {
        let name = key(&game.name);
        if !name.is_empty() && !game.genres.is_empty() {
            genres_by_game.insert(name, game.genres.clone());
        }
    }
    let start = today - Duration::days(89);
    let end = today + Duration::days(1);
    let mut genre_seconds: BTreeMap<String, i64> = BTreeMap::new();
    let mut attributed = 0i64;
    for session in sessions {
        if session.deleted || session.duration <= 0 {
            continue;
        }
        let Some(date) = session_date(session) else {
            continue;
        };
        if date < start || date >= end {
            continue;
        }
        let Some(genres) = genres_by_game.get(&key(&session.game)) else {
            continue;
        };
        attributed += session.duration;
        for genre in genres {
            let name = genre.trim();
            if !name.is_empty() {
                *genre_seconds.entry(name.to_string()).or_insert(0) += session.duration;
            }
        }
    }
    if attributed < 3600 {
        return None;
    }
    genre_seconds
        .into_iter()
        .filter(|(_, seconds)| *seconds >= 3600)
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
        .map(|(genre, seconds)| GenreFavourite {
            genre,
            hours: seconds as f64 / 3600.0,
            share_percent: ((seconds as f64 / attributed as f64) * 100.0).round() as u32,
        })
}

pub fn discoveries(
    sessions: &[Session],
    details: &BTreeMap<String, GameDetails>,
    today: NaiveDate,
) -> Discoveries {
    Discoveries {
        returning: returning_after_break(sessions, 60),
        comfort: comfort_game(sessions),
        genre: favourite_genre(sessions, details, today),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(game: &str, start: &str, duration: i64) -> Session {
        Session {
            game: game.into(),
            start: start.into(),
            duration,
            ..Session::default()
        }
    }

    fn details(name: &str, genres: &[&str]) -> GameDetails {
        GameDetails {
            name: name.into(),
            genres: genres.iter().map(|genre| genre.to_string()).collect(),
            ..GameDetails::default()
        }
    }

    #[test]
    fn discoveries_find_returning_comfort_and_recent_favourite_genre() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        let sessions = vec![
            session("Hades II", "2026-01-10T10:00:00Z", 3600),
            session("Hades II", "2026-12-10T10:00:00Z", 3600),
            session("Celeste", "2026-12-01T10:00:00Z", 3600),
            session("Celeste", "2026-12-02T10:00:00Z", 3600),
            session("Celeste", "2026-12-03T10:00:00Z", 3600),
            session("Outer Wilds", "2026-12-05T10:00:00Z", 7200),
        ];
        let mut cache = BTreeMap::new();
        cache.insert(
            "hades ii".into(),
            details("Hades II", &["Action", "Roguelike"]),
        );
        cache.insert(
            "celeste".into(),
            details("Celeste", &["Platformer", "Indie"]),
        );
        cache.insert(
            "outer wilds".into(),
            details("Outer Wilds", &["Adventure", "Indie"]),
        );
        let found = discoveries(&sessions, &cache, today);
        let returning = found.returning.expect("returning game");
        assert_eq!(returning.game, "hades ii");
        assert!(returning.gap_days >= 60);
        assert_eq!(returning.returned_on, "2026-12-10");
        let comfort = found.comfort.expect("comfort game");
        assert_eq!(comfort.game, "celeste");
        assert_eq!(comfort.sessions, 3);
        let genre = found.genre.expect("favourite genre");
        assert_eq!(genre.genre, "Indie");
        assert_eq!(
            genre.hours, 5.0,
            "Celeste 3 h + Outer Wilds 2 h share Indie"
        );
        assert!(genre.share_percent > 0);
    }

    #[test]
    fn discoveries_stay_empty_without_enough_real_data() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        let sessions = vec![session("No Genre", "2026-12-01T10:00:00Z", 3600)];
        let found = discoveries(&sessions, &BTreeMap::new(), today);
        assert!(found.returning.is_none());
        assert!(found.comfort.is_none());
        assert!(found.genre.is_none());
    }
}
