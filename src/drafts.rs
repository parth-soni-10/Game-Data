//! Session note drafting from real local session data.
//!
//! Drafts are created only from the saved session and prior sessions on this
//! PC: game, length, start time and recent history. Nothing is invented and
//! nothing is saved until the user edits or accepts the draft. Drafting is off
//! by default. When enabled with no endpoint it runs fully offline; an optional
//! OpenAI-compatible endpoint is only called when the user fills it in, and any
//! failure falls back to the offline draft.

use std::time::Duration;

use chrono::Timelike;
use serde_json::json;

use crate::config::Config;
use crate::format::fmt_duration;
use crate::store::Session;
use crate::timeutil::{local_naive, parse_iso};

/// Real values taken from the session and the history before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionFacts {
    pub game: String,
    pub duration_seconds: i64,
    pub started_local: String,
    pub time_of_day: &'static str,
    pub earlier_same_game: usize,
    pub earlier_same_game_seconds: i64,
    pub last_played_same_game: Option<String>,
    pub recent_other_games: Vec<String>,
}

fn time_of_day(hour: u32) -> &'static str {
    match hour {
        5..=11 => "morning",
        12..=16 => "afternoon",
        17..=21 => "evening",
        _ => "night",
    }
}

/// Collect only facts that exist in the session and earlier saved sessions.
/// `history` is expected to be the full local ledger; deleted entries, the
/// session itself and anything that starts after it are ignored.
pub fn facts_for(session: &Session, history: &[Session]) -> SessionFacts {
    let start = parse_iso(&session.start);
    let local = start.map(local_naive);
    let started_local = local
        .map(|when| when.format("%b %d, %Y at %H:%M").to_string())
        .unwrap_or_else(|| session.start.clone());
    let recent_cutoff = start.map(|value| value - chrono::Duration::days(7));

    let earlier: Vec<&Session> = history
        .iter()
        .filter(|item| !item.deleted && item.id != session.id && item.duration > 0)
        .filter(|item| match (parse_iso(&item.start), start) {
            (Some(other), Some(current)) => other < current,
            _ => false,
        })
        .collect();

    let same_game: Vec<&Session> = earlier
        .iter()
        .copied()
        .filter(|item| item.game.trim().eq_ignore_ascii_case(session.game.trim()))
        .collect();
    let earlier_same_game = same_game.len();
    let earlier_same_game_seconds = same_game.iter().map(|item| item.duration.max(0)).sum();
    let last_played_same_game = same_game
        .iter()
        .filter_map(|item| parse_iso(&item.start))
        .max()
        .map(|value| local_naive(value).format("%Y-%m-%d").to_string());

    let mut recent_other_games: Vec<String> = Vec::new();
    let mut recent_games_sorted = earlier.clone();
    recent_games_sorted.sort_by(|a, b| b.start.cmp(&a.start));
    for item in recent_games_sorted {
        if item.game.trim().eq_ignore_ascii_case(session.game.trim()) {
            continue;
        }
        let Some(other) = parse_iso(&item.start) else {
            continue;
        };
        if let Some(cutoff) = recent_cutoff {
            if other < cutoff {
                continue;
            }
        }
        let name = item.game.trim().to_string();
        if name.is_empty()
            || recent_other_games
                .iter()
                .any(|known| known.eq_ignore_ascii_case(&name))
        {
            continue;
        }
        recent_other_games.push(name);
        if recent_other_games.len() >= 3 {
            break;
        }
    }

    SessionFacts {
        game: session.game.trim().to_string(),
        duration_seconds: session.duration.max(0),
        started_local,
        time_of_day: local.map(|when| time_of_day(when.hour())).unwrap_or("day"),
        earlier_same_game,
        earlier_same_game_seconds,
        last_played_same_game,
        recent_other_games,
    }
}

/// Deterministic offline draft. Every value comes from `facts`.
pub fn local_draft(facts: &SessionFacts) -> String {
    let mut parts = vec![format!(
        "Played {} for {} in the {} (started {}).",
        facts.game,
        fmt_duration(facts.duration_seconds, false),
        facts.time_of_day,
        facts.started_local
    )];
    if facts.earlier_same_game > 0 {
        let mut history = format!(
            "{} earlier recorded {} for this game, {} in total",
            facts.earlier_same_game,
            if facts.earlier_same_game == 1 {
                "session"
            } else {
                "sessions"
            },
            fmt_duration(facts.earlier_same_game_seconds, false)
        );
        if let Some(date) = &facts.last_played_same_game {
            history.push_str(&format!("; last played {date}"));
        }
        history.push('.');
        parts.push(history);
    }
    if !facts.recent_other_games.is_empty() {
        parts.push(format!(
            "Other games tracked in the 7 days before this session: {}.",
            facts.recent_other_games.join(", ")
        ));
    }
    parts.join(" ")
}

/// The chat-completions request body. Kept separate so it is testable without
/// any network call.
pub fn request_body(facts: &SessionFacts, model: &str) -> serde_json::Value {
    json!({
        "model": if model.trim().is_empty() { "local" } else { model.trim() },
        "temperature": 0.2,
        "messages": [
            {
                "role": "system",
                "content": "Write one short session note for a playtime tracker. Use ONLY the facts in the JSON. Do not invent memories, feelings, events, people, progress or opinions. Plain text, at most 60 words, no markdown."
            },
            {
                "role": "user",
                "content": json!({
                    "game": facts.game,
                    "durationSeconds": facts.duration_seconds,
                    "duration": fmt_duration(facts.duration_seconds, false),
                    "startedLocal": facts.started_local,
                    "timeOfDay": facts.time_of_day,
                    "earlierSessionsSameGame": facts.earlier_same_game,
                    "earlierSecondsSameGame": facts.earlier_same_game_seconds,
                    "lastPlayedSameGame": facts.last_played_same_game,
                    "otherGamesInPrevious7Days": facts.recent_other_games,
                }).to_string()
            }
        ]
    })
}

fn clean_remote_text(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .filter(|ch| !ch.is_control() || *ch == '\n' || *ch == '\t')
        .collect();
    let single_line = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    single_line.chars().take(500).collect()
}

fn remote_draft(
    facts: &SessionFacts,
    endpoint: &str,
    model: &str,
    key: &str,
) -> Result<String, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("GameHours/", env!("CARGO_PKG_VERSION")))
        .build();
    let mut request = agent
        .post(endpoint.trim())
        .set("Content-Type", "application/json")
        .set("Accept", "application/json");
    if !key.trim().is_empty() {
        request = request.set("Authorization", &format!("Bearer {}", key.trim()));
    }
    let response = request
        .send_json(request_body(facts, model))
        .map_err(|err| format!("draft endpoint failed: {err}"))?;
    let value: serde_json::Value = response
        .into_json()
        .map_err(|err| format!("draft response was unreadable: {err}"))?;
    let text = value
        .pointer("/choices/0/message/content")
        .and_then(|item| item.as_str())
        .unwrap_or_default();
    let text = clean_remote_text(text);
    if text.is_empty() {
        return Err("draft endpoint returned no text".into());
    }
    Ok(text)
}

/// Produce a draft only when the user opted in. The optional endpoint is used
/// only when configured; otherwise, or on any failure, the offline draft from
/// the same real facts is returned. Returns None while drafting is off.
pub fn draft_for(session: &Session, history: &[Session], config: &Config) -> Option<String> {
    if !config.note_drafts_enabled {
        return None;
    }
    let facts = facts_for(session, history);
    let endpoint = config.note_draft_endpoint.trim();
    if !endpoint.is_empty() && endpoint.starts_with("https://") {
        if let Ok(text) = remote_draft(
            &facts,
            endpoint,
            &config.note_draft_model,
            &config.note_draft_key,
        ) {
            return Some(text);
        }
    }
    Some(local_draft(&facts))
}

/// Convenience for the Sessions page: the draft for one saved session id.
pub fn draft_for_id(history: &[Session], id: &str, config: &Config) -> Option<String> {
    let session = history.iter().find(|item| item.id == id)?;
    draft_for(session, history, config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Map;

    fn session(id: &str, game: &str, start: &str, end: &str, duration: i64) -> Session {
        Session {
            id: id.into(),
            game: game.into(),
            start: start.into(),
            end: end.into(),
            duration,
            deleted: false,
            extra: Map::new(),
        }
    }

    fn sample_history() -> Vec<Session> {
        vec![
            session(
                "old1",
                "Hades II",
                "2026-12-20T18:00:00Z",
                "2026-12-20T19:00:00Z",
                3600,
            ),
            session(
                "old2",
                "Hades II",
                "2026-12-24T06:00:00Z",
                "2026-12-24T06:30:00Z",
                1800,
            ),
            session(
                "other",
                "Celeste",
                "2026-12-25T12:00:00Z",
                "2026-12-25T13:00:00Z",
                3600,
            ),
            session(
                "future",
                "Hades II",
                "2026-12-28T18:00:00Z",
                "2026-12-28T19:00:00Z",
                3600,
            ),
            Session {
                id: "gone".into(),
                game: "Hades II".into(),
                deleted: true,
                ..session(
                    "gone",
                    "Hades II",
                    "2026-12-26T01:00:00Z",
                    "2026-12-26T02:00:00Z",
                    3600,
                )
            },
        ]
    }

    #[test]
    fn facts_use_only_the_session_and_earlier_real_history() {
        let current = session(
            "now",
            "Hades II",
            "2026-12-26T21:30:00Z",
            "2026-12-26T22:15:00Z",
            2700,
        );
        let history = sample_history();
        let facts = facts_for(&current, &history);
        assert_eq!(facts.game, "Hades II");
        assert_eq!(facts.duration_seconds, 2700);
        assert_eq!(
            facts.earlier_same_game, 2,
            "future, deleted and current rows excluded"
        );
        assert_eq!(facts.earlier_same_game_seconds, 5400);
        assert!(facts.last_played_same_game.is_some());
        assert_eq!(facts.recent_other_games, vec!["Celeste".to_string()]);
    }

    #[test]
    fn local_draft_states_exact_facts_only() {
        let current = session(
            "now",
            "Hades II",
            "2026-12-26T21:30:00Z",
            "2026-12-26T22:15:00Z",
            2700,
        );
        let facts = facts_for(&current, &sample_history());
        let draft = local_draft(&facts);
        assert!(draft.contains("Hades II"));
        assert!(draft.contains("45m"), "{draft}");
        assert!(draft.contains("2 earlier recorded sessions"));
        assert!(draft.contains("1h 30m in total"));
        assert!(draft.contains("Celeste"));
        assert!(!draft.contains("fun"), "no invented feelings: {draft}");
        assert!(!draft.contains("boss"), "no invented progress: {draft}");
    }

    #[test]
    fn drafting_is_off_by_default_and_offline_when_enabled_without_endpoint() {
        let current = session(
            "now",
            "Hades II",
            "2026-12-26T21:30:00Z",
            "2026-12-26T22:15:00Z",
            2700,
        );
        let history = vec![current.clone()];
        let mut config = Config::default();
        assert!(!config.note_drafts_enabled);
        assert_eq!(
            draft_for(&current, &history, &config),
            None,
            "off until opted in"
        );
        config.note_drafts_enabled = true;
        let draft = draft_for(&current, &history, &config).expect("local draft");
        assert!(draft.starts_with("Played Hades II for 45m"));
        assert!(!draft.contains("earlier recorded"), "nothing was earlier");
    }

    #[test]
    fn request_body_passes_real_facts_and_forbids_invention() {
        let current = session(
            "now",
            "Hades II",
            "2026-12-26T21:30:00Z",
            "2026-12-26T22:15:00Z",
            2700,
        );
        let facts = facts_for(&current, &sample_history());
        let body = request_body(&facts, "small-model");
        assert_eq!(body["model"], "small-model");
        let system = body["messages"][0]["content"].as_str().unwrap();
        assert!(system.contains("Do not invent"));
        let user = body["messages"][1]["content"].as_str().unwrap();
        assert!(user.contains("\"game\":\"Hades II\""));
        assert!(user.contains("\"earlierSessionsSameGame\":2"));
        assert!(user.contains("Celeste"));
    }

    #[test]
    fn remote_answers_are_cleaned_and_bounded() {
        let text = format!(
            "  A\tnote\nwith   spaces \u{0007}and a lot of words {}",
            "extra words ".repeat(80)
        );
        let text = clean_remote_text(&text);
        assert!(!text.contains('\u{0007}'));
        assert!(text.len() <= 500);
        assert!(!text.contains("  "));
    }
}
