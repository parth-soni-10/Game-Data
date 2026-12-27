//! Unplayed audit: library games with no recorded play time and no local
//! tracked sessions, plus the money sitting in them where a real price was
//! entered. No store price is invented.

use std::collections::{BTreeMap, BTreeSet};

use crate::imports::StoreGame;
use crate::store::Session;

#[derive(Clone, Debug, PartialEq)]
pub struct UnplayedGame {
    pub name: String,
    pub appid: String,
    pub price: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnplayedAudit {
    pub games: Vec<UnplayedGame>,
    pub money: f64,
    pub priced: usize,
    pub unpriced: usize,
    pub note: String,
}

fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Audit cached imported library games with no recorded play time and no
/// local tracked time. Money uses only positive prices the user entered.
pub fn audit(
    imported: &[StoreGame],
    sessions: &[Session],
    prices: &BTreeMap<String, f64>,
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
            .filter(|value| value.is_finite() && *value > 0.0);
        if let Some(value) = price {
            money += value;
            priced += 1;
        } else {
            unpriced += 1;
        }
        games.push(UnplayedGame {
            name: game.name.trim().to_string(),
            appid: game.appid.clone(),
            price,
        });
    }
    games.sort_by(|a, b| {
        b.price
            .unwrap_or(0.0)
            .partial_cmp(&a.price.unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let note = if imported.is_empty() {
        "No cached owned-games library yet. Owned-games import was removed; audit uses only existing cached library rows and local sessions. Store prices are not checked; money uses only prices you entered.".to_string()
    } else {
        format!(
            "From the cached Steam public library and local sessions: {} game(s) with no recorded play time; {} priced, {} without a price. Store prices are not checked; money uses only prices you entered.",
            games.len(),
            priced,
            unpriced
        )
    };
    UnplayedAudit {
        games,
        money,
        priced,
        unpriced,
        note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(appid: &str, name: &str, hours: Option<f64>) -> StoreGame {
        StoreGame {
            appid: appid.into(),
            name: name.into(),
            hours,
            hours_last_two_weeks: None,
        }
    }

    #[test]
    fn unplayed_audit_finds_zero_hour_library_games_without_local_sessions() {
        let imported = vec![
            game("1", "Hades II", Some(12.0)),
            game("2", "Celeste", None),
            game("3", "Portal 2", Some(0.0)),
            game("4", "Already Tracked", None),
        ];
        let mut prices = BTreeMap::new();
        prices.insert("celeste".into(), 20.0);
        prices.insert("portal 2".into(), 10.0);
        let session = Session {
            game: "Already Tracked".into(),
            duration: 3600,
            ..Session::default()
        };
        let audit = audit(&imported, &[session], &prices);
        assert_eq!(
            audit
                .games
                .iter()
                .map(|row| row.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Celeste", "Portal 2"]
        );
        assert_eq!(audit.money, 30.0);
        assert_eq!(audit.priced, 2);
        assert_eq!(audit.unpriced, 0);
        assert!(audit.note.contains("Store prices are not checked"));
    }

    #[test]
    fn unplayed_audit_never_invents_prices_or_games() {
        let empty = audit(&[], &[], &BTreeMap::new());
        assert!(empty.games.is_empty());
        assert_eq!(empty.money, 0.0);
        assert!(empty.note.contains("No cached owned-games library"));
        let imported = vec![game("9", "Mystery", None)];
        let one = audit(&imported, &[], &BTreeMap::new());
        assert_eq!(one.money, 0.0);
        assert_eq!(one.priced, 0);
        assert_eq!(one.unpriced, 1);
    }
}
