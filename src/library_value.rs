//! Library value and cost per hour from prices the user entered.
//!
//! There is no automatic store price source in the repository, so no price is
//! invented or fetched. Only real positive prices in `config.game_prices` and
//! real tracked session hours are used; unpriced games are counted honestly.

use std::collections::{BTreeMap, BTreeSet};

use crate::store::Session;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LibraryValue {
    pub priced_games: usize,
    pub unpriced_games: usize,
    pub total_value: f64,
    pub priced_hours: f64,
    pub cost_per_hour: Option<f64>,
    pub note: String,
}

fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Summarize library value from real library names, tracked sessions and
/// user-entered prices. Only finite positive prices count.
pub fn summarize(
    prices: &BTreeMap<String, f64>,
    library_games: &[String],
    sessions: &[Session],
) -> LibraryValue {
    let mut names = BTreeSet::new();
    for name in library_games {
        let name = key(name);
        if !name.is_empty() {
            names.insert(name);
        }
    }
    for name in prices.keys() {
        let name = key(name);
        if !name.is_empty() {
            names.insert(name);
        }
    }
    for session in sessions {
        if !session.deleted && session.duration > 0 {
            let name = key(&session.game);
            if !name.is_empty() {
                names.insert(name);
            }
        }
    }
    let price_of = |name: &str| -> Option<f64> {
        prices
            .get(name)
            .copied()
            .filter(|value| value.is_finite() && *value > 0.0)
    };
    let mut priced_games = 0usize;
    let mut unpriced_games = 0usize;
    let mut total_value = 0.0f64;
    for name in &names {
        if let Some(price) = price_of(name) {
            priced_games += 1;
            total_value += price;
        } else {
            unpriced_games += 1;
        }
    }
    let priced_hours = sessions
        .iter()
        .filter(|session| !session.deleted && session.duration > 0)
        .filter(|session| price_of(&key(&session.game)).is_some())
        .map(|session| session.duration as f64)
        .sum::<f64>()
        / 3600.0;
    let cost_per_hour = if priced_games > 0 && priced_hours > 0.0 {
        Some(total_value / priced_hours)
    } else {
        None
    };
    let note = if priced_games == 0 {
        "No prices entered yet. Add a price in Settings > Cost per hour to see library value. No store price source is checked.".to_string()
    } else {
        format!(
            "Store prices are not checked: no automatic price source is connected. Total uses only the {} price(s) you entered; {} library game(s) have no price yet.",
            priced_games, unpriced_games
        )
    };
    LibraryValue {
        priced_games,
        unpriced_games,
        total_value,
        priced_hours,
        cost_per_hour,
        note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(game: &str, seconds: i64) -> Session {
        Session {
            id: format!("id-{game}"),
            game: game.into(),
            start: "2026-12-01T10:00:00Z".into(),
            end: "2026-12-01T11:00:00Z".into(),
            duration: seconds,
            ..Session::default()
        }
    }

    #[test]
    fn library_value_uses_only_real_entered_prices_and_tracked_hours() {
        let mut prices = BTreeMap::new();
        prices.insert("hades ii".into(), 25.0);
        prices.insert("celeste".into(), 0.0);
        let summary = summarize(
            &prices,
            &["Hades II".into(), "Celeste".into(), "Portal 2".into()],
            &[session("Hades II", 3600 * 5), session("Portal 2", 3600)],
        );
        assert_eq!(summary.priced_games, 1);
        assert_eq!(summary.unpriced_games, 2);
        assert_eq!(summary.total_value, 25.0);
        assert_eq!(summary.priced_hours, 5.0);
        assert_eq!(summary.cost_per_hour, Some(5.0));
        assert!(summary.note.contains("Store prices are not checked"));
        assert!(summary.note.contains("2 library game(s) have no price"));
    }

    #[test]
    fn no_prices_stays_empty_and_never_invents_value() {
        let summary = summarize(&BTreeMap::new(), &["Hades II".into()], &[]);
        assert_eq!(summary.total_value, 0.0);
        assert_eq!(summary.priced_games, 0);
        assert_eq!(summary.unpriced_games, 1);
        assert_eq!(summary.cost_per_hour, None);
        assert!(summary.note.contains("No prices entered yet"));
    }
}
