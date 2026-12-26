//! Live friends presence heartbeat for the web dashboard.
//!
//! While local-only mode is off, the app sends its public key hash and the
//! name of the tracked game to `/api/friends` every 20 seconds. The server
//! keeps that row only for public profiles and expires it after 50 seconds,
//! so closing the app or losing the connection makes the player go offline.
//! No other data is sent, and with local-only mode on the app sends nothing.

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;

use crate::shared::Shared;

/// How often an active game sends a fresh presence heartbeat. The server
/// treats a row as offline after 50 seconds, so one missed beat is safe.
pub const HEARTBEAT_SECONDS: u64 = 20;

/// The friends endpoint uses the same base as uploads, with an override for
/// local testing.
pub fn presence_endpoint() -> String {
    if let Ok(value) = std::env::var("GAMEHOURS_FRIENDS_URL") {
        let value = value.trim().to_string();
        if !value.is_empty() {
            return value;
        }
    }
    let upload = crate::upload::endpoint();
    if let Some(base) = upload.strip_suffix("/api/upload") {
        return format!("{base}/api/friends");
    }
    "https://gamehours.pages.dev/api/friends".into()
}

/// True when this beat should hit the network. A game that is playing always
/// beats; going offline needs one last request only when the last send was
/// online. No request is made when the app has been offline and stays offline.
pub fn should_send(last_online: bool, game: Option<&str>) -> bool {
    game.is_some() || last_online
}

fn clean_game(game: &str) -> Option<String> {
    let mut out = String::new();
    for ch in game.chars() {
        let code = ch as u32;
        if code < 32 || code == 127 {
            continue;
        }
        out.push(ch);
    }
    let text = out.trim();
    if text.is_empty() {
        return None;
    }
    Some(
        text.chars()
            .take(120)
            .collect::<String>()
            .trim()
            .to_string(),
    )
}

fn current_game(shared: &Shared) -> Option<String> {
    let snapshot = shared.snapshot();
    if snapshot.paused || snapshot.live.is_empty() {
        return None;
    }
    snapshot
        .live
        .iter()
        .filter_map(|session| clean_game(&session.game))
        .find(|game| !game.is_empty())
}

fn beat(agent: &ureq::Agent, endpoint: &str, key_hash: &str, game: Option<&str>) -> bool {
    let response = agent
        .post(endpoint)
        .timeout(Duration::from_secs(8))
        .set("Accept", "application/json")
        .send_json(json!({
            "keyHash": key_hash,
            "action": "presence",
            "game": game,
        }));
    match response {
        Ok(resp) => resp.status() == 200,
        Err(err) => {
            log::debug!("presence heartbeat skipped: {err}");
            false
        }
    }
}

pub fn start(shared: Arc<Shared>) {
    let _ = std::thread::Builder::new()
        .name("presence".into())
        .spawn(move || {
            let agent = ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(10))
                .user_agent(concat!("GameHours/", env!("CARGO_PKG_VERSION")))
                .build();
            let endpoint = presence_endpoint();
            let mut last_online = false;
            let mut first = true;
            loop {
                if shared.stop.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                // Give the first tracker scan a moment before the first beat.
                std::thread::sleep(Duration::from_secs(if first {
                    4
                } else {
                    HEARTBEAT_SECONDS
                }));
                first = false;
                if shared.stop.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                // Local-only mode sends nothing, including presence. The server
                // lets an old row expire on its own.
                if shared.config().local_only {
                    last_online = false;
                    continue;
                }
                let key_hash = shared.upload.key_hash();
                if key_hash.trim().is_empty() {
                    last_online = false;
                    continue;
                }
                let game = current_game(&shared);
                if !should_send(last_online, game.as_deref()) {
                    continue;
                }
                if beat(&agent, &endpoint, &key_hash, game.as_deref()) {
                    last_online = game.is_some();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_is_only_sent_once_after_being_online() {
        assert!(!should_send(false, None));
        assert!(should_send(true, None));
        assert!(should_send(false, Some("Hades II")));
        assert!(should_send(true, Some("Hades II")));
    }

    #[test]
    fn game_names_are_trimmed_cleaned_and_bounded() {
        assert_eq!(clean_game("  Hades II \n"), Some("Hades II".into()));
        assert_eq!(clean_game("a\u{0007}b"), Some("ab".into()));
        assert_eq!(clean_game("   "), None);
        let long = "x".repeat(300);
        assert_eq!(clean_game(&long).map(|name| name.len()), Some(120));
    }

    #[test]
    fn friends_endpoint_follows_the_upload_base() {
        let endpoint = presence_endpoint();
        assert!(endpoint.ends_with("/api/friends"), "{endpoint}");
        assert!(!endpoint.ends_with("/api/upload"), "{endpoint}");
    }
}
