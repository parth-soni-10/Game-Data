//! Unplayed audit: library games with no recorded play time and no local
//! tracked sessions, the hours waiting for games with real Plan or cached
//! HowLongToBeat lengths, and the money sitting in them where a real price was
//! entered. No store price or missing length is invented.

use std::collections::{BTreeMap, BTreeSet};

use crate::extras::{is_finished_status, Extras};
use crate::imports::StoreGame;
use crate::lengths::{lookup_length, GameLength};
use crate::store::Session;

#[derive(Clone, Debug, PartialEq)]
pub struct UnplayedGame {
    pub name: String,
    pub appid: String,
    pub price: Option<f64>,
    pub known_hours: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnplayedAudit {
    pub games: Vec<UnplayedGame>,
    pub money: f64,
    pub priced_games: usize,
    pub unpriced_games: usize,
    pub known_hours: f64,
    pub hours_known_games: usize,
    pub hours_unknown_games: usize,
    pub note: String,
}

fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Real hours waiting for one game: Plan expected hours for an unfinished
/// backlog row first, then the cached HowLongToBeat time for the chosen style.
/// Finished, dropped or unknown games have no waiting hours.
pub fn waiting_hours_for(
    game: &str,
    extras: &Extras,
    lengths: &BTreeMap<String, GameLength>,
) -> Option<f64> {
    let game_key = key(game);
    if game_key.is_empty() {
        return None;
    }
    let plan = extras.backlog.get(&game_key);
    if plan.is_some_and(|entry| is_finished_status(&entry.status) || entry.status == "dropped") {
        return None;
    }
    if let Some(entry) = plan {
        if entry.expected_hours.is_finite() && entry.expected_hours > 0.0 {
            return Some(entry.expected_hours.min(10_000.0));
        }
    }
    let length = lookup_length(lengths, game)?;
    let style = extras.length_style(&game_key);
    let seconds = style.seconds(length)?;
    (seconds > 0).then_some(seconds as f64 / 3600.0)
}

/// Audit cached local library rows with no recorded play time and no local
/// tracked time. Money uses only positive prices the user entered; hours use
/// only real Plan expected hours or cached HowLongToBeat lengths.
pub fn audit(
    imported: &[StoreGame],
    sessions: &[Session],
    prices: &BTreeMap<String, f64>,
    extras: &Extras,
    lengths: &BTreeMap<String, GameLength>,
) -> UnplayedAudit {
    let mut played = BTreeSet::new();
    for session in sessions {
        if !session.deleted && session.duration > 0 {
            let name = key(&session.game);
            if !name.is_empty() {
                played.insert(name);
            }
        }
    }
    let mut seen = BTreeSet::new();
    let mut games = Vec::new();
    let mut money = 0.0f64;
    let mut priced = 0usize;
    let mut unpriced = 0usize;
    let mut known_hours = 0.0f64;
    let mut hours_known = 0usize;
    let mut hours_unknown = 0usize;
    for game in imported {
        let name = key(&game.name);
        if name.is_empty() || !seen.insert(name.clone()) {
            continue;
        }
        if game.hours.unwrap_or(0.0) > 0.0 || played.contains(&name) {
            continue;
        }
        let price = prices
            .get(&name)
            .copied()
            .and_then(crate::extras::parse_price_value);
        if let Some(value) = price {
            money += value;
            priced += 1;
        } else {
            unpriced += 1;
        }
        let waiting = waiting_hours_for(&game.name, extras, lengths);
        if let Some(hours) = waiting {
            known_hours += hours;
            hours_known += 1;
        } else {
            hours_unknown += 1;
        }
        games.push(UnplayedGame {
            name: game.name.trim().to_string(),
            appid: game.appid.clone(),
            price,
            known_hours: waiting,
        });
    }
    games.sort_by(|a, b| {
        b.price
            .unwrap_or(0.0)
            .total_cmp(&a.price.unwrap_or(0.0))
            .then_with(|| {
                b.known_hours
                    .unwrap_or(0.0)
                    .total_cmp(&a.known_hours.unwrap_or(0.0))
            })
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let money = (money * 100.0).round() / 100.0;
    let note = if imported.is_empty() {
        "No cached owned-games library yet. Owned-games import was removed; audit uses only existing cached library rows and local sessions. Store prices are not checked; money uses only prices you entered. Hours use Plan expected hours or cached HowLongToBeat times; missing hours stay unknown.".to_string()
    } else {
        format!(
            "From the cached Steam public library and local sessions: {} game(s) with no recorded play time; {} priced, {} without a price; {:.1} h known across {} game(s), {} without known hours. Store prices are not checked; money uses only prices you entered. Hours use Plan expected hours or cached HowLongToBeat times.",
            games.len(),
            priced,
            unpriced,
            known_hours,
            hours_known,
            hours_unknown
        )
    };
    UnplayedAudit {
        games,
        money,
        priced_games: priced,
        unpriced_games: unpriced,
        known_hours,
        hours_known_games: hours_known,
        hours_unknown_games: hours_unknown,
        note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lengths::LengthStyle;

    fn game(appid: &str, name: &str, hours: Option<f64>) -> StoreGame {
        StoreGame {
            appid: appid.into(),
            name: name.into(),
            hours,
            hours_last_two_weeks: None,
        }
    }

    fn length(name: &str, main: i64, extra: Option<i64>) -> GameLength {
        GameLength {
            game: name.into(),
            hltb_id: Some(1),
            main_seconds: Some(main),
            extra_seconds: extra,
            completionist_seconds: None,
            main_count: Some(10),
            extra_count: None,
            completionist_count: None,
            source: "HowLongToBeat".into(),
            fetched_at: "2026-12-31".into(),
        }
    }

    #[test]
    fn unplayed_audit_finds_zero_hour_library_games_with_hours_and_money() {
        let imported = vec![
            game("1", "Hades II", Some(12.0)),
            game("2", "Celeste", None),
            game("3", "Portal 2", Some(0.0)),
            game("4", "Already Tracked", None),
            game("5", "Mystery", None),
        ];
        let mut prices = BTreeMap::new();
        prices.insert("celeste".into(), 20.0);
        prices.insert("portal 2".into(), 10.0);
        prices.insert("mystery".into(), 0.0);
        let session = Session {
            game: "Already Tracked".into(),
            duration: 3600,
            ..Session::default()
        };
        let mut extras = Extras::default();
        extras.add_backlog(
            "Celeste",
            8.0,
            chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
        );
        let mut lengths = BTreeMap::new();
        lengths.insert("portal 2".into(), length("Portal 2", 3600, None));
        let audit = audit(&imported, &[session], &prices, &extras, &lengths);
        assert_eq!(
            audit
                .games
                .iter()
                .map(|row| row.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Celeste", "Portal 2", "Mystery"]
        );
        assert_eq!(audit.money, 30.0);
        assert_eq!(audit.priced_games, 2);
        assert_eq!(audit.unpriced_games, 1);
        assert_eq!(audit.known_hours, 9.0);
        assert_eq!(audit.hours_known_games, 2);
        assert_eq!(audit.hours_unknown_games, 1);
        assert_eq!(audit.games[0].known_hours, Some(8.0));
        assert_eq!(audit.games[1].known_hours, Some(1.0));
        assert_eq!(audit.games[2].known_hours, None);
        assert_eq!(audit.games[2].price, None);
        assert!(audit.note.contains("Store prices are not checked"));
        assert!(audit.note.contains("HowLongToBeat"));
    }

    #[test]
    fn waiting_hours_prefers_plan_and_uses_the_chosen_real_length_style() {
        let mut extras = Extras::default();
        extras.set_backlog_hours("Plan Game", 6.5);
        extras.set_length_style("Styled Game", LengthStyle::MainPlusExtras.key());
        extras.set_backlog_status(
            "Finished Game",
            "finished",
            chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
        );
        let mut lengths = BTreeMap::new();
        lengths.insert("plan game".into(), length("Plan Game", 3600, None));
        lengths.insert(
            "styled game".into(),
            length("Styled Game", 3600, Some(175351)),
        );
        lengths.insert("finished game".into(), length("Finished Game", 3600, None));
        assert_eq!(waiting_hours_for("Plan Game", &extras, &lengths), Some(6.5));
        let styled = waiting_hours_for("Styled Game", &extras, &lengths).expect("styled length");
        assert!(styled > 48.0, "{styled}");
        assert_eq!(waiting_hours_for("Finished Game", &extras, &lengths), None);
        assert_eq!(waiting_hours_for("Unknown Game", &extras, &lengths), None);
        assert_eq!(waiting_hours_for("  ", &extras, &lengths), None);
    }

    #[test]
    fn unplayed_audit_never_invents_prices_or_hours() {
        let empty = audit(
            &[],
            &[],
            &BTreeMap::new(),
            &Extras::default(),
            &BTreeMap::new(),
        );
        assert!(empty.games.is_empty());
        assert_eq!(empty.money, 0.0);
        assert_eq!(empty.known_hours, 0.0);
        assert!(empty.note.contains("No cached owned-games library"));
        let imported = vec![game("9", "Mystery", None)];
        let mut prices = BTreeMap::new();
        prices.insert("mystery".into(), f64::NAN);
        let one = audit(
            &imported,
            &[],
            &prices,
            &Extras::default(),
            &BTreeMap::new(),
        );
        assert_eq!(one.games.len(), 1);
        assert_eq!(one.games[0].appid, "9");
        assert_eq!(one.games[0].price, None);
        assert_eq!(one.games[0].known_hours, None);
        assert_eq!(one.money, 0.0);
        assert_eq!(one.priced_games, 0);
        assert_eq!(one.unpriced_games, 1);
        assert_eq!(one.hours_unknown_games, 1);
    }
}
