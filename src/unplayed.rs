//! Unplayed audit: library games with no recorded play time and no local
//! tracked sessions. Hours only: no prices or money figures.

use std::collections::BTreeSet;

use crate::imports::StoreGame;
use crate::store::Session;

#[derive(Clone, Debug, PartialEq)]
pub struct UnplayedGame {
    pub name: String,
    pub appid: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnplayedAudit {
    pub games: Vec<UnplayedGame>,
    pub note: String,
}

fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Audit cached local library rows with no recorded play time and no local
/// tracked time. Never invents games or play time.
pub fn audit(imported: &[StoreGame], sessions: &[Session]) -> UnplayedAudit {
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
    for game in imported {
        let name = key(&game.name);
        if name.is_empty() || !seen.insert(name.clone()) {
            continue;
        }
        if game.hours.unwrap_or(0.0) > 0.0 || played.contains(&name) {
            continue;
        }
        games.push(UnplayedGame {
            name: game.name.trim().to_string(),
            appid: game.appid.clone(),
        });
    }
    games.sort_by_key(|game| game.name.to_lowercase());
    let note = if imported.is_empty() {
        "No cached owned-games library yet. Owned-games import was removed; audit uses only existing cached library rows and local sessions.".to_string()
    } else {
        format!(
            "From the cached Steam public library and local sessions: {} game(s) with no recorded play time.",
            games.len()
        )
    };
    UnplayedAudit { games, note }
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
        let session = Session {
            game: "Already Tracked".into(),
            duration: 3600,
            ..Session::default()
        };
        let audit = audit(&imported, &[session]);
        assert_eq!(
            audit
                .games
                .iter()
                .map(|row| row.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Celeste", "Portal 2"]
        );
        assert!(!audit.note.contains("money"));
    }

    #[test]
    fn unplayed_audit_never_invents_games_or_playtime() {
        let empty = audit(&[], &[]);
        assert!(empty.games.is_empty());
        assert!(empty.note.contains("No cached owned-games library"));
        let imported = vec![game("9", "Mystery", None)];
        let one = audit(&imported, &[]);
        assert_eq!(one.games.len(), 1);
        assert_eq!(one.games[0].appid, "9");
    }
}
