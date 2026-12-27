//! Plan queue and play-history order, saved in `play_order.json`.
//!
//! The plan queue is the ordered list of games to play next. The play-history
//! order is the saved manual order of games already played. Both are reordered
//! by dragging or with the up/down buttons; the order survives restarts.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::shared::Shared;
use crate::store::Session;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayOrder {
    pub plan: Vec<String>,
    pub history: Vec<String>,
}

fn order_file(root: &Path) -> PathBuf {
    root.join("play_order.json")
}

fn clean_name(name: &str) -> String {
    name.trim().chars().take(120).collect()
}

/// Move one item inside a list. Returns false when the move is a no-op.
pub fn move_item(list: &mut Vec<String>, from: usize, to: usize) -> bool {
    if from >= list.len() || to >= list.len() || from == to {
        return false;
    }
    let item = list.remove(from);
    list.insert(to, item);
    true
}

/// Add a game to the end of the plan queue. Duplicate titles (ignoring case)
/// are refused, and an empty title is refused. Returns true when added.
pub fn add_plan_item(order: &mut PlayOrder, name: &str) -> bool {
    let name = clean_name(name);
    if name.is_empty() {
        return false;
    }
    if order
        .plan
        .iter()
        .any(|item| item.eq_ignore_ascii_case(&name))
    {
        return false;
    }
    order.plan.push(name);
    true
}

/// Remove one game from the plan queue. Returns true when it was present.
#[allow(dead_code)]
pub fn remove_plan_item(order: &mut PlayOrder, name: &str) -> bool {
    let before = order.plan.len();
    order
        .plan
        .retain(|item| !item.eq_ignore_ascii_case(name.trim()));
    order.plan.len() != before
}

/// Distinct played game names, most played first (real sessions only).
pub fn played_games(sessions: &[Session]) -> Vec<String> {
    let mut totals: BTreeMap<String, (String, i64)> = BTreeMap::new();
    for session in sessions {
        if session.deleted {
            continue;
        }
        let name = session.game.trim();
        if name.is_empty() {
            continue;
        }
        let key = name.to_lowercase();
        let entry = totals.entry(key).or_insert_with(|| (name.to_string(), 0));
        entry.1 += session.duration.max(0);
    }
    let mut games: Vec<(String, i64)> = totals.into_values().collect();
    games.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
    });
    games.into_iter().map(|(name, _)| name).collect()
}

/// The play-history order: saved order first for games still present, then
/// any newly played games in their default most-played order.
pub fn ordered_history(order: &PlayOrder, played: &[String]) -> Vec<String> {
    let by_lower: BTreeMap<String, &String> = played
        .iter()
        .map(|name| (name.to_lowercase(), name))
        .collect();
    let mut out = Vec::with_capacity(played.len());
    let mut seen = std::collections::HashSet::new();
    for saved in &order.history {
        let key = saved.trim().to_lowercase();
        if let Some(name) = by_lower.get(&key) {
            if seen.insert(key) {
                out.push((*name).clone());
            }
        }
    }
    for name in played {
        if seen.insert(name.to_lowercase()) {
            out.push(name.clone());
        }
    }
    out
}

pub fn load_play_order(root: &Path) -> PlayOrder {
    fs::read_to_string(order_file(root))
        .ok()
        .and_then(|text| serde_json::from_str::<PlayOrder>(&text).ok())
        .map(|mut order| {
            order.plan.retain(|item| !item.trim().is_empty());
            order.history.retain(|item| !item.trim().is_empty());
            order
        })
        .unwrap_or_default()
}

pub fn save_play_order(root: &Path, order: &PlayOrder) -> Result<(), String> {
    let text = serde_json::to_string_pretty(order)
        .map_err(|err| format!("Could not save the play order: {err}"))?;
    crate::store::write_atomic(&order_file(root), &(text + "\n"))
        .map_err(|err| format!("Could not save the play order: {err}"))
}

impl Shared {
    pub fn play_order(&self) -> PlayOrder {
        load_play_order(&self.paths.root)
    }

    pub fn save_play_order(&self, order: &PlayOrder) -> Result<(), String> {
        save_play_order(&self.paths.root, order)?;
        self.bump();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppPaths, Config, GameList};
    use crate::store::SessionStore;
    use serde_json::Map;
    use std::sync::Arc;

    fn session(id: &str, game: &str, duration: i64) -> Session {
        Session {
            id: id.into(),
            game: game.into(),
            start: "2026-12-20T10:00:00Z".into(),
            end: "2026-12-20T11:00:00Z".into(),
            duration,
            deleted: false,
            extra: Map::new(),
        }
    }

    fn shared_at(root: &Path) -> Arc<Shared> {
        fs::create_dir_all(root).expect("temp dir");
        Shared::new(
            AppPaths {
                root: root.to_path_buf(),
            },
            Config::default(),
            GameList::load(root.join("games.json")),
            SessionStore::load(root.join("sessions.json")),
        )
    }

    #[test]
    fn moving_items_reorders_and_ignores_bad_indices() {
        let mut list = vec!["A".to_string(), "B".to_string(), "C".to_string()];
        assert!(move_item(&mut list, 2, 0));
        assert_eq!(list, ["C", "A", "B"]);
        assert!(move_item(&mut list, 0, 2));
        assert_eq!(list, ["A", "B", "C"]);
        assert!(!move_item(&mut list, 1, 1));
        assert!(!move_item(&mut list, 9, 0));
        assert!(!move_item(&mut list, 0, 9));
    }

    #[test]
    fn plan_queue_adds_removes_and_refuses_duplicates() {
        let mut order = PlayOrder::default();
        assert!(add_plan_item(&mut order, "  Hades II  "));
        assert!(add_plan_item(&mut order, "Celeste"));
        assert!(!add_plan_item(&mut order, "hades ii"));
        assert!(!add_plan_item(&mut order, "   "));
        assert_eq!(order.plan, ["Hades II", "Celeste"]);
        assert!(remove_plan_item(&mut order, "hades ii"));
        assert!(!remove_plan_item(&mut order, "Hades II"));
        assert_eq!(order.plan, ["Celeste"]);
    }

    #[test]
    fn played_games_skip_deleted_and_sort_by_real_time() {
        let mut deleted = session("d", "Old Game", 99999);
        deleted.deleted = true;
        let played = played_games(&[
            session("a", "Celeste", 3600),
            session("b", "Hades II", 7200),
            session("c", "Celeste", 1800),
            deleted,
        ]);
        assert_eq!(played, ["Hades II", "Celeste"]);
    }

    #[test]
    fn saved_history_order_comes_first_and_new_games_are_appended() {
        let played = vec![
            "Hades II".to_string(),
            "Celeste".to_string(),
            "Portal".to_string(),
        ];
        let order = PlayOrder {
            plan: vec![],
            history: vec!["Portal".into(), "Removed Game".into(), "hades ii".into()],
        };
        assert_eq!(
            ordered_history(&order, &played),
            ["Portal", "Hades II", "Celeste"]
        );
    }

    #[test]
    fn play_order_saves_to_the_data_file_and_reloads() {
        let root = std::env::temp_dir().join(format!("gh-playorder-{}", uuid::Uuid::new_v4()));
        let shared = shared_at(&root);
        assert_eq!(shared.play_order(), PlayOrder::default());
        let order = PlayOrder {
            plan: vec!["Celeste".into(), "Hades II".into()],
            history: vec!["Hades II".into(), "Celeste".into()],
        };
        shared.save_play_order(&order).expect("save");
        assert_eq!(shared.play_order(), order);
        assert!(root.join("play_order.json").exists());
        let _ = fs::remove_dir_all(root);
    }
}
