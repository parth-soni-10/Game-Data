//! Missed-hours reconcile: real gaps between saved sessions (6 hours to
//! 7 days) where the app was closed or the PC was off. The user can add the
//! real hours as a manual past session, ignore the gap for good, or dismiss it.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::shared::Shared;
use crate::store::Session;
use crate::timeutil::format_iso;

/// A gap shorter than this is normal time between play sessions.
pub const MIN_GAP_SECONDS: i64 = 6 * 3600;
/// A gap longer than this is not useful to reconcile.
pub const MAX_GAP_SECONDS: i64 = 7 * 24 * 3600;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissedGap {
    pub id: String,
    pub start: String,
    pub end: String,
    pub seconds: i64,
    pub before_game: String,
    pub after_game: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedRange {
    pub start: String,
    pub end: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReconcileDecisions {
    pub ignored: Vec<String>,
    pub dismissed: Vec<String>,
    pub added: Vec<String>,
    /// Intervals already reconciled, so adding a shorter session inside a gap
    /// never turns the rest of that same gap into a new prompt.
    #[serde(default)]
    pub resolved: Vec<ResolvedRange>,
}

pub enum ReconcileAction {
    Add { game: String, seconds: i64 },
    Ignore,
    Dismiss,
}

fn decisions_file(root: &Path) -> PathBuf {
    root.join("reconcile.json")
}

pub fn load_decisions(root: &Path) -> ReconcileDecisions {
    fs::read_to_string(decisions_file(root))
        .ok()
        .and_then(|text| serde_json::from_str::<ReconcileDecisions>(&text).ok())
        .unwrap_or_default()
}

fn save_decisions(root: &Path, decisions: &ReconcileDecisions) -> Result<(), String> {
    let text = serde_json::to_string_pretty(decisions)
        .map_err(|err| format!("Could not save missed-hours decisions: {err}"))?;
    crate::store::write_atomic(&decisions_file(root), &(text + "\n"))
        .map_err(|err| format!("Could not save missed-hours decisions: {err}"))
}

fn gap_id(start: &str, end: &str) -> String {
    format!("{start}|{end}")
}

/// Every real gap between consecutive saved sessions, oldest first.
pub fn detect_gaps(sessions: &[Session]) -> Vec<MissedGap> {
    let mut spans: Vec<(DateTime<Utc>, DateTime<Utc>, &Session)> = sessions
        .iter()
        .filter(|session| !session.deleted)
        .filter_map(|session| Some((session.start_dt()?, session.end_dt()?, session)))
        .collect();
    spans.sort_by_key(|(start, _, _)| *start);
    let mut gaps = Vec::new();
    // (end, end iso, game) of the session that reaches furthest so far.
    let mut last: Option<(DateTime<Utc>, String, String)> = None;
    for (start, end, session) in spans {
        if let Some((last_end, last_iso, last_game)) = &last {
            if start > *last_end {
                let seconds = (start - *last_end).num_seconds();
                if (MIN_GAP_SECONDS..=MAX_GAP_SECONDS).contains(&seconds) {
                    let start_iso = last_iso.clone();
                    let end_iso = format_iso(start);
                    gaps.push(MissedGap {
                        id: gap_id(&start_iso, &end_iso),
                        start: start_iso,
                        end: end_iso,
                        seconds,
                        before_game: last_game.clone(),
                        after_game: session.game.clone(),
                    });
                }
            }
        }
        let replace = last
            .as_ref()
            .map(|(last_end, _, _)| end > *last_end)
            .unwrap_or(true);
        if replace {
            last = Some((end, format_iso(end), session.game.clone()));
        }
    }
    gaps
}

/// Gaps still waiting for a decision.
pub fn pending_gaps(sessions: &[Session], decisions: &ReconcileDecisions) -> Vec<MissedGap> {
    detect_gaps(sessions)
        .into_iter()
        .filter(|gap| {
            !decisions.ignored.contains(&gap.id)
                && !decisions.dismissed.contains(&gap.id)
                && !decisions.added.contains(&gap.id)
                && !decisions
                    .resolved
                    .iter()
                    .any(|range| gap.start >= range.start && gap.end <= range.end)
        })
        .collect()
}

fn push_unique(list: &mut Vec<String>, id: &str) {
    if !list.iter().any(|item| item == id) {
        list.push(id.to_string());
    }
}

impl Shared {
    pub fn reconcile_decisions(&self) -> ReconcileDecisions {
        load_decisions(&self.paths.root)
    }

    /// Every real gap between saved sessions, including ones already handled.
    pub fn all_missed_gaps(&self) -> Vec<MissedGap> {
        detect_gaps(&self.included_sessions())
    }

    /// Gaps the user has not resolved yet.
    pub fn pending_missed_gaps(&self) -> Vec<MissedGap> {
        let decisions = load_decisions(&self.paths.root);
        pending_gaps(&self.included_sessions(), &decisions)
    }

    /// Resolve one gap: add the real hours as a manual past session, ignore it
    /// for good, or dismiss it. A gap that no longer exists is refused.
    pub fn resolve_missed_gap(&self, id: &str, action: ReconcileAction) -> Result<String, String> {
        let gap = self
            .all_missed_gaps()
            .into_iter()
            .find(|gap| gap.id == id)
            .ok_or_else(|| "This gap is no longer between saved sessions.".to_string())?;
        let mut decisions = load_decisions(&self.paths.root);
        let message = match action {
            ReconcileAction::Add { game, seconds } => {
                let game = game.trim();
                if game.is_empty() {
                    return Err("Enter the game name for the missed hours.".into());
                }
                if seconds < 60 {
                    return Err("Enter at least 1 minute.".into());
                }
                if seconds > gap.seconds {
                    return Err(format!(
                        "That is longer than the gap ({} maximum).",
                        crate::format::fmt_duration(gap.seconds, false)
                    ));
                }
                self.add_past_session(game, &gap.start, seconds)?;
                push_unique(&mut decisions.added, id);
                format!(
                    "Added {} to {} as a past session.",
                    crate::format::fmt_duration(seconds, false),
                    game
                )
            }
            ReconcileAction::Ignore => {
                push_unique(&mut decisions.ignored, id);
                "Gap ignored for good.".into()
            }
            ReconcileAction::Dismiss => {
                push_unique(&mut decisions.dismissed, id);
                "Gap dismissed.".into()
            }
        };
        if !decisions
            .resolved
            .iter()
            .any(|range| range.start == gap.start && range.end == gap.end)
        {
            decisions.resolved.push(ResolvedRange {
                start: gap.start.clone(),
                end: gap.end.clone(),
            });
        }
        save_decisions(&self.paths.root, &decisions)?;
        self.bump();
        Ok(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{AppPaths, Config, GameList};
    use crate::store::SessionStore;
    use crate::timeutil::parse_iso;
    use serde_json::{Map, Value};
    use std::sync::Arc;

    fn session(id: &str, game: &str, start: &str, end: &str) -> Session {
        Session {
            id: id.into(),
            game: game.into(),
            start: start.into(),
            end: end.into(),
            duration: (parse_iso(end).unwrap() - parse_iso(start).unwrap()).num_seconds(),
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
    fn detects_day_gaps_and_ignores_short_or_huge_ones() {
        let sessions = vec![
            session(
                "a",
                "Hades II",
                "2026-12-20T10:00:00Z",
                "2026-12-20T11:00:00Z",
            ),
            // 2 hour gap: too short to ask about.
            session(
                "b",
                "Celeste",
                "2026-12-20T13:00:00Z",
                "2026-12-20T14:00:00Z",
            ),
            // 1 day gap: detected.
            session(
                "c",
                "Portal",
                "2026-12-21T14:00:00Z",
                "2026-12-21T15:00:00Z",
            ),
            // 10 day gap: beyond the 7 day limit.
            session(
                "d",
                "Hollow Knight",
                "2026-12-31T15:00:00Z",
                "2026-12-31T16:00:00Z",
            ),
        ];
        let gaps = detect_gaps(&sessions);
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0].before_game, "Celeste");
        assert_eq!(gaps[0].after_game, "Portal");
        assert_eq!(gaps[0].start, "2026-12-20T14:00:00Z");
        assert_eq!(gaps[0].end, "2026-12-21T14:00:00Z");
        assert_eq!(gaps[0].seconds, 24 * 3600);
    }

    #[test]
    fn overlapping_sessions_do_not_create_fake_gaps() {
        let sessions = vec![
            session(
                "a",
                "Game A",
                "2026-12-20T10:00:00Z",
                "2026-12-20T18:00:00Z",
            ),
            session(
                "b",
                "Game B",
                "2026-12-20T12:00:00Z",
                "2026-12-20T13:00:00Z",
            ),
            session(
                "c",
                "Game C",
                "2026-12-20T19:00:00Z",
                "2026-12-20T20:00:00Z",
            ),
        ];
        let gaps = detect_gaps(&sessions);
        assert!(gaps.is_empty(), "1 hour gap after an overlap is not asked");
    }

    #[test]
    fn decisions_hide_gaps_until_resolved() {
        let sessions = vec![
            session(
                "a",
                "Hades II",
                "2026-12-20T10:00:00Z",
                "2026-12-20T11:00:00Z",
            ),
            session(
                "b",
                "Celeste",
                "2026-12-21T11:00:00Z",
                "2026-12-21T12:00:00Z",
            ),
        ];
        let gaps = detect_gaps(&sessions);
        assert_eq!(gaps.len(), 1);
        let mut decisions = ReconcileDecisions::default();
        decisions.ignored.push(gaps[0].id.clone());
        assert!(pending_gaps(&sessions, &decisions).is_empty());
    }

    #[test]
    fn resolving_gap_adds_real_past_session_and_saves_decisions() {
        let root = std::env::temp_dir().join(format!("gh-reconcile-{}", uuid::Uuid::new_v4()));
        let shared = shared_at(&root);
        shared.sessions.add_session(session(
            "a",
            "Hades II",
            "2026-12-20T10:00:00Z",
            "2026-12-20T11:00:00Z",
        ));
        shared.sessions.add_session(session(
            "b",
            "Celeste",
            "2026-12-21T11:00:00Z",
            "2026-12-21T12:00:00Z",
        ));
        let gaps = shared.pending_missed_gaps();
        assert_eq!(gaps.len(), 1);
        let gap = gaps[0].clone();
        // More hours than the gap allows is refused without changes.
        assert!(shared
            .resolve_missed_gap(
                &gap.id,
                ReconcileAction::Add {
                    game: "Celeste".into(),
                    seconds: gap.seconds + 60,
                }
            )
            .is_err());
        assert!(shared
            .resolve_missed_gap(
                &gap.id,
                ReconcileAction::Add {
                    game: "  ".into(),
                    seconds: 3600,
                }
            )
            .is_err());
        assert_eq!(shared.pending_missed_gaps().len(), 1);

        let message = shared
            .resolve_missed_gap(
                &gap.id,
                ReconcileAction::Add {
                    game: "Celeste".into(),
                    seconds: 5400,
                },
            )
            .expect("resolve");
        assert!(message.contains("Added"));
        assert!(shared.pending_missed_gaps().is_empty());
        let records = shared.sessions.records();
        assert_eq!(records.len(), 3);
        let added = records
            .iter()
            .find(|record| record.id != "a" && record.id != "b")
            .expect("added session");
        assert_eq!(added.game, "Celeste");
        assert_eq!(added.start, gap.start);
        assert_eq!(added.duration, 5400);
        assert!(shared.reconcile_decisions().added.contains(&gap.id));

        // Persistence across a fresh read.
        let decisions = load_decisions(&root);
        assert!(decisions.added.contains(&gap.id));
        // A missing gap id is refused.
        assert!(shared
            .resolve_missed_gap("missing|gap", ReconcileAction::Ignore)
            .is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn ignore_and_dismiss_are_saved_separately() {
        let root = std::env::temp_dir().join(format!("gh-reconcile-ig-{}", uuid::Uuid::new_v4()));
        let shared = shared_at(&root);
        shared.sessions.add_session(session(
            "a",
            "Game A",
            "2026-12-01T10:00:00Z",
            "2026-12-01T11:00:00Z",
        ));
        shared.sessions.add_session(session(
            "b",
            "Game B",
            "2026-12-02T11:00:00Z",
            "2026-12-02T12:00:00Z",
        ));
        shared.sessions.add_session(session(
            "c",
            "Game C",
            "2026-12-03T12:00:00Z",
            "2026-12-03T13:00:00Z",
        ));
        let gaps = shared.pending_missed_gaps();
        assert_eq!(gaps.len(), 2);
        shared
            .resolve_missed_gap(&gaps[0].id, ReconcileAction::Ignore)
            .expect("ignore");
        shared
            .resolve_missed_gap(&gaps[1].id, ReconcileAction::Dismiss)
            .expect("dismiss");
        let decisions = shared.reconcile_decisions();
        assert_eq!(decisions.ignored, vec![gaps[0].id.clone()]);
        assert_eq!(decisions.dismissed, vec![gaps[1].id.clone()]);
        assert!(shared.pending_missed_gaps().is_empty());
        // Dismissing does not add a session or delete history.
        assert_eq!(shared.sessions.records().len(), 3);
        let json: Value =
            serde_json::from_str(&fs::read_to_string(root.join("reconcile.json")).expect("file"))
                .expect("json");
        assert!(json.get("ignored").is_some());
        let _ = fs::remove_dir_all(root);
    }
}
