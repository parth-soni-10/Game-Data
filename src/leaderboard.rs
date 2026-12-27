//! Global leaderboard account settings and the public leaderboard read.
//!
//! The account is found on the web by the SHA-256 hash of the access key. The
//! desktop app sends only that hash, never the raw key. The leaderboard is off
//! by default; the opt-in flag and the username live on the account profile in
//! Supabase, so every device sees the same state.

use std::time::Duration;

use log::warn;
use serde_json::{json, Value};

use crate::config::Config;

/// One-line reason shown while local-only mode is on.
pub const LOCAL_ONLY_NOTE: &str = "Local-only mode is on. The leaderboard is off.";
const USER_AGENT: &str = "GameHours/2.0 (+rust)";
pub const USERNAME_MIN: usize = 3;
pub const USERNAME_MAX: usize = 20;
pub const RESERVED_USERNAMES: &[&str] = &[
    "admin",
    "administrator",
    "moderator",
    "mod",
    "official",
    "support",
    "staff",
    "system",
    "owner",
    "root",
    "gamehours",
    "null",
    "undefined",
    "anonymous",
];
pub const TAKEN_MESSAGE: &str = "That username is already taken.";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountState {
    pub username: String,
    pub display_name: String,
    pub leaderboard_opt_in: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UsernameError {
    Length,
    Characters,
    Reserved,
}

impl UsernameError {
    pub fn message(&self) -> &'static str {
        match self {
            UsernameError::Length => "Username must be 3 to 20 characters.",
            UsernameError::Characters => "Use only letters, numbers and underscore.",
            UsernameError::Reserved => "That username is reserved. Pick another.",
        }
    }
}

impl std::fmt::Display for UsernameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

/// Trim and check a username: 3 to 20 characters, letters, numbers and
/// underscore, and not a reserved name. The check does not care about case.
pub fn validate_username(raw: &str) -> Result<String, UsernameError> {
    let name = raw.trim();
    let count = name.chars().count();
    if !(USERNAME_MIN..=USERNAME_MAX).contains(&count) {
        return Err(UsernameError::Length);
    }
    if !name
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    {
        return Err(UsernameError::Characters);
    }
    let lower = name.to_ascii_lowercase();
    if RESERVED_USERNAMES.iter().any(|reserved| *reserved == lower) {
        return Err(UsernameError::Reserved);
    }
    Ok(name.to_string())
}

/// The neutral name used when an account has no username yet. Matches the SQL
/// public_leaderboard_players() function and the web functions.
#[allow(dead_code)]
pub fn fallback_display_name(profile_id: &str) -> String {
    let hex = profile_id
        .chars()
        .filter(|ch| *ch != '-')
        .collect::<String>()
        .to_ascii_lowercase();
    format!("Player-{}", hex.chars().take(6).collect::<String>())
}

pub fn parse_account_state(value: &Value) -> Result<AccountState, String> {
    let object = value
        .as_object()
        .ok_or_else(|| "account reply is not an object".to_string())?;
    let username = object
        .get("username")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    let display_name = object
        .get("displayName")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            if username.is_empty() {
                "Player".into()
            } else {
                username.clone()
            }
        });
    let leaderboard_opt_in = object
        .get("leaderboardOptIn")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(AccountState {
        username,
        display_name,
        leaderboard_opt_in,
    })
}

/// Copy the account state from the server into the local cache. Returns true
/// when something changed and the config should be saved.
pub fn apply_account_state(config: &mut Config, state: &AccountState) -> bool {
    let changed = config.leaderboard_username != state.username
        || config.leaderboard_display_name != state.display_name
        || config.leaderboard_opt_in != state.leaderboard_opt_in;
    if changed {
        config.leaderboard_username = state.username.clone();
        config.leaderboard_display_name = state.display_name.clone();
        config.leaderboard_opt_in = state.leaderboard_opt_in;
    }
    changed
}

/// The account endpoint is on the same site as the upload endpoint.
pub fn account_endpoint_for(upload_endpoint: &str) -> String {
    let trimmed = upload_endpoint.trim().trim_end_matches('/');
    if let Some(base) = trimmed.strip_suffix("/upload") {
        return format!("{base}/account");
    }
    if let Some((base, _)) = trimmed.rsplit_once('/') {
        if !base.is_empty() {
            return format!("{base}/account");
        }
    }
    "https://gamehours.pages.dev/api/account".into()
}

pub fn account_endpoint() -> String {
    account_endpoint_for(&crate::upload::endpoint())
}

/// The public leaderboard endpoint is on the same site as the upload endpoint.
pub fn leaderboard_endpoint_for(upload_endpoint: &str) -> String {
    let trimmed = upload_endpoint.trim().trim_end_matches('/');
    if let Some(base) = trimmed.strip_suffix("/upload") {
        return format!("{base}/leaderboard");
    }
    if let Some((base, _)) = trimmed.rsplit_once('/') {
        if !base.is_empty() {
            return format!("{base}/leaderboard");
        }
    }
    "https://gamehours.pages.dev/api/leaderboard".into()
}

pub fn leaderboard_endpoint() -> String {
    leaderboard_endpoint_for(&crate::upload::endpoint())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountChange {
    SetUsername(String),
    SetOptIn(bool),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeaderboardEntry {
    pub rank: u64,
    pub name: String,
    pub seconds: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeaderboardData {
    pub range_label: String,
    pub games: Vec<LeaderboardEntry>,
    pub players: Vec<LeaderboardEntry>,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .user_agent(USER_AGENT)
        .build()
}

fn error_code(body: &Value) -> &str {
    body.get("error")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn username_error_message(code: &str) -> &'static str {
    match code {
        "reserved_username" => "That username is reserved. Pick another.",
        "invalid_username" => "Use 3 to 20 letters, numbers and underscore.",
        "username_taken" => TAKEN_MESSAGE,
        _ => "Could not save the username. Try again.",
    }
}

fn post_account(
    agent: &ureq::Agent,
    account_url: &str,
    body: &Value,
) -> Result<(u16, Value), String> {
    match agent
        .post(account_url)
        .set("Accept", "application/json")
        .send_json(body.clone())
    {
        Ok(response) => Ok((
            response.status(),
            response.into_json::<Value>().unwrap_or(Value::Null),
        )),
        Err(ureq::Error::Status(code, response)) => {
            Ok((code, response.into_json::<Value>().unwrap_or(Value::Null)))
        }
        Err(err) => {
            warn!("account request failed: {err}");
            Err(
                "Could not reach the leaderboard service. Check your connection and try again."
                    .into(),
            )
        }
    }
}

fn account_from_reply(status: u16, body: &Value, failure: &str) -> Result<AccountState, String> {
    if status == 401 {
        return Err("The account key was not accepted. Try again later.".into());
    }
    if status >= 400 {
        let code = error_code(body);
        if matches!(
            code,
            "username_taken" | "reserved_username" | "invalid_username"
        ) {
            return Err(username_error_message(code).into());
        }
        return Err(failure.into());
    }
    let account = body
        .get("account")
        .ok_or_else(|| "The service reply had no account details.".to_string())?;
    parse_account_state(account).map_err(|_| "The service reply had no account details.".into())
}

/// Send one account change to the web account endpoint. Setting a username
/// first does the read-only availability lookup, then saves. The server repeats
/// the lookup before it saves and the database unique constraint is the final
/// guard, so two accounts cannot take the same name.
pub fn send_account_change(
    account_url: &str,
    key_hash: &str,
    change: &AccountChange,
) -> Result<AccountState, String> {
    let agent = agent();
    match change {
        AccountChange::SetUsername(raw) => {
            let name = validate_username(raw).map_err(|err| err.message().to_string())?;
            let check = post_account(
                &agent,
                account_url,
                &json!({
                    "keyHash": key_hash,
                    "action": "check",
                    "username": name,
                }),
            )?;
            if check.0 == 401 {
                return Err("The account key was not accepted. Try again later.".into());
            }
            if check.0 >= 400 {
                let code = error_code(&check.1);
                if matches!(code, "reserved_username" | "invalid_username") {
                    return Err(username_error_message(code).into());
                }
                return Err("Could not check the username. Try again.".into());
            }
            if check.1.get("available").and_then(Value::as_bool) != Some(true) {
                return Err(TAKEN_MESSAGE.into());
            }
            let (status, body) = post_account(
                &agent,
                account_url,
                &json!({
                    "keyHash": key_hash,
                    "action": "username",
                    "username": name,
                }),
            )?;
            account_from_reply(status, &body, "Could not save the username. Try again.")
        }
        AccountChange::SetOptIn(on) => {
            let (status, body) = post_account(
                &agent,
                account_url,
                &json!({
                    "keyHash": key_hash,
                    "action": "leaderboard",
                    "leaderboardOptIn": on,
                }),
            )?;
            account_from_reply(
                status,
                &body,
                "Could not update the leaderboard setting. Try again.",
            )
        }
    }
}

fn rotation_failure(status: u16, body: &Value) -> String {
    match error_code(body) {
        "key_in_use" => {
            "That new key is already used by another account. Try resetting again.".into()
        }
        "invalid_key" if status == 401 => {
            "The old key was not accepted. It may already be replaced; check the key in Settings."
                .into()
        }
        "key_unchanged" | "invalid_new_key" => {
            "The service did not accept the new key. The old key is still in use.".into()
        }
        _ => "Could not reset the key. The old key is still in use.".into(),
    }
}

/// Ask the account endpoint to move this profile from the old key hash to the
/// new key hash. Both values are hashes; the raw keys never leave the PC. A
/// lost reply is retried once, and the server treats a retry as success when
/// the new hash already owns the profile.
pub fn send_key_rotation(account_url: &str, old_hash: &str, new_hash: &str) -> Result<(), String> {
    let agent = agent();
    let body = json!({
        "keyHash": old_hash,
        "action": "rotate",
        "newKeyHash": new_hash,
    });
    for attempt in 0..2 {
        let reply = agent
            .post(account_url)
            .set("Accept", "application/json")
            .send_json(body.clone());
        let (status, value) = match reply {
            Ok(response) => (
                response.status(),
                response.into_json::<Value>().unwrap_or(Value::Null),
            ),
            Err(ureq::Error::Status(code, response)) => {
                (code, response.into_json::<Value>().unwrap_or(Value::Null))
            }
            Err(err) => {
                warn!("key reset request failed: {err}");
                if attempt == 0 {
                    continue;
                }
                return Err(
                    "Could not reach the account service. Check your connection and try again."
                        .into(),
                );
            }
        };
        if status < 500 {
            if status == 200 && value.get("ok").and_then(Value::as_bool) == Some(true) {
                return Ok(());
            }
            return Err(rotation_failure(status, &value));
        }
        if attempt == 0 {
            continue;
        }
        return Err("Could not reset the key. The old key is still in use.".into());
    }
    Err("Could not reset the key. The old key is still in use.".into())
}

fn parse_entries(rows: Option<&Value>, name_field: &str, limit: usize) -> Vec<LeaderboardEntry> {
    let Some(items) = rows.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if entries.len() >= limit {
            break;
        }
        let Some(object) = item.as_object() else {
            continue;
        };
        let name = object
            .get(name_field)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        if name.is_empty() {
            continue;
        }
        let seconds = object
            .get("seconds")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            .max(0);
        if seconds <= 0 {
            continue;
        }
        let rank = object
            .get("rank")
            .and_then(Value::as_u64)
            .filter(|rank| *rank > 0)
            .unwrap_or(index as u64 + 1);
        entries.push(LeaderboardEntry {
            rank,
            name: name.chars().take(200).collect(),
            seconds,
        });
    }
    entries
}

pub fn parse_leaderboard(value: &Value) -> Result<LeaderboardData, String> {
    let object = value
        .as_object()
        .ok_or_else(|| "leaderboard reply is not an object".to_string())?;
    let games = object
        .get("games")
        .and_then(Value::as_array)
        .ok_or_else(|| "leaderboard reply has no game list".to_string())?;
    let players = object
        .get("players")
        .and_then(Value::as_array)
        .ok_or_else(|| "leaderboard reply has no player list".to_string())?;
    let range_label = object
        .get("rangeLabel")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|label| !label.is_empty())
        .unwrap_or("All time")
        .to_string();
    Ok(LeaderboardData {
        range_label,
        games: parse_entries(Some(&Value::Array(games.clone())), "name", 50),
        players: parse_entries(Some(&Value::Array(players.clone())), "username", 50),
    })
}

pub fn fetch_leaderboard(url: &str) -> Result<LeaderboardData, String> {
    let agent = agent();
    match agent.get(url).set("Accept", "application/json").call() {
        Ok(response) => {
            let value = response
                .into_json::<Value>()
                .map_err(|err| format!("leaderboard reply is not JSON: {err}"))?;
            parse_leaderboard(&value)
        }
        Err(ureq::Error::Status(code, _)) => Err(format!("Leaderboard request failed ({code}).")),
        Err(err) => {
            warn!("leaderboard request failed: {err}");
            Err(
                "Could not reach the leaderboard service. Check your connection and try again."
                    .into(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::thread;

    #[derive(Debug)]
    struct Seen {
        path: String,
        body: Value,
    }

    /// Local server that reads one request per scripted reply and keeps each
    /// body for the test.
    fn scripted(replies: Vec<(u16, Value)>) -> (String, thread::JoinHandle<Vec<Seen>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.set_nonblocking(true).expect("nonblocking");
        let addr = listener.local_addr().expect("addr");
        let handle = thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let mut seen = Vec::new();
            while seen.len() < replies.len() && std::time::Instant::now() < deadline {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let mut data = Vec::new();
                        let mut buf = [0u8; 4096];
                        let mut header_end = None;
                        let mut content_len = 0usize;
                        loop {
                            let read = stream.read(&mut buf).unwrap_or(0);
                            if read == 0 {
                                break;
                            }
                            data.extend_from_slice(&buf[..read]);
                            if header_end.is_none() {
                                if let Some(pos) =
                                    data.windows(4).position(|window| window == b"\r\n\r\n")
                                {
                                    header_end = Some(pos + 4);
                                    let headers =
                                        String::from_utf8_lossy(&data[..pos]).to_lowercase();
                                    for line in headers.lines() {
                                        if let Some(value) = line.strip_prefix("content-length:") {
                                            content_len = value.trim().parse().unwrap_or(0);
                                        }
                                    }
                                }
                            }
                            if let Some(end) = header_end {
                                if data.len() >= end + content_len {
                                    break;
                                }
                            }
                        }
                        let end = header_end.unwrap_or(data.len());
                        let head = String::from_utf8_lossy(&data[..end]).to_string();
                        let (first_line, _) = head.split_once("\r\n").unwrap_or(("", ""));
                        let path = first_line
                            .split_whitespace()
                            .nth(1)
                            .unwrap_or_default()
                            .to_string();
                        let body =
                            serde_json::from_slice::<Value>(&data[end..]).unwrap_or(Value::Null);
                        let (status, reply) = &replies[seen.len()];
                        let text = reply.to_string();
                        let response = format!(
                            "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                            text.len()
                        );
                        let _ = stream.write_all(response.as_bytes());
                        let _ = stream.flush();
                        seen.push(Seen { path, body });
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
            seen
        });
        (format!("http://{addr}/api/account"), handle)
    }

    fn account_reply(opt_in: bool) -> Value {
        json!({
            "ok": true,
            "account": {
                "username": "Parth_7",
                "displayName": "Parth_7",
                "leaderboardOptIn": opt_in,
            }
        })
    }

    #[test]
    fn key_rotation_sends_only_both_hashes_and_accepts_a_clean_reply() {
        let (url, server) = scripted(vec![(200, json!({ "ok": true, "rotated": true }))]);
        let old_hash = "a".repeat(64);
        let new_hash = "b".repeat(64);
        send_key_rotation(&url, &old_hash, &new_hash).expect("rotation ok");
        let seen = server.join().expect("server");
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].path, "/api/account");
        assert_eq!(seen[0].body["action"], "rotate");
        assert_eq!(seen[0].body["keyHash"], old_hash);
        assert_eq!(seen[0].body["newKeyHash"], new_hash);
        assert!(
            seen[0].body.get("key").is_none(),
            "raw key must not be sent"
        );
        assert!(
            seen[0].body.get("newKey").is_none(),
            "raw new key must not be sent"
        );
    }

    #[test]
    fn key_rotation_reports_a_used_key_and_does_not_retry_a_refusal() {
        let (url, server) = scripted(vec![(
            409,
            json!({ "error": "key_in_use", "message": "taken" }),
        )]);
        let err = send_key_rotation(&url, &"a".repeat(64), &"b".repeat(64)).unwrap_err();
        assert!(err.contains("already used"), "{err}");
        assert_eq!(server.join().expect("server").len(), 1);
    }

    #[test]
    fn key_rotation_retries_one_server_failure_then_succeeds() {
        let (url, server) = scripted(vec![
            (502, json!({ "error": "unavailable" })),
            (200, json!({ "ok": true, "rotated": true })),
        ]);
        send_key_rotation(&url, &"a".repeat(64), &"b".repeat(64)).expect("retry ok");
        let seen = server.join().expect("server");
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].body["action"], "rotate");
        assert_eq!(seen[1].body["action"], "rotate");
    }

    #[test]
    fn usernames_are_trimmed_validated_and_reserved_names_blocked() {
        assert_eq!(validate_username("  Parth_7 ").unwrap(), "Parth_7");
        assert_eq!(validate_username("abc").unwrap(), "abc");
        assert!(validate_username("ab").is_err());
        assert!(validate_username(&"a".repeat(21)).is_err());
        assert_eq!(
            validate_username("bad name"),
            Err(UsernameError::Characters)
        );
        assert_eq!(
            validate_username("bad-name"),
            Err(UsernameError::Characters)
        );
        assert_eq!(validate_username("café"), Err(UsernameError::Characters));
        assert_eq!(validate_username("Admin"), Err(UsernameError::Reserved));
        assert_eq!(validate_username("GAMEHOURS"), Err(UsernameError::Reserved));
        assert_eq!(validate_username("player1").unwrap(), "player1");
        assert_eq!(validate_username(&"a".repeat(20)).unwrap().len(), 20);
    }

    #[test]
    fn fallback_name_uses_a_short_profile_id() {
        assert_eq!(
            fallback_display_name("44254e58-5389-47f9-aed6-76e565df6821"),
            "Player-44254e"
        );
        assert_eq!(fallback_display_name("ABC"), "Player-abc");
    }

    #[test]
    fn config_is_off_by_default_and_account_changes_are_applied() {
        let mut config = Config::default();
        assert!(!config.leaderboard_opt_in);
        assert!(config.leaderboard_username.is_empty());

        let state = AccountState {
            username: "Parth_7".into(),
            display_name: "Parth_7".into(),
            leaderboard_opt_in: true,
        };
        assert!(apply_account_state(&mut config, &state));
        assert!(config.leaderboard_opt_in);
        assert_eq!(config.leaderboard_username, "Parth_7");
        assert_eq!(config.leaderboard_display_name, "Parth_7");
        assert!(!apply_account_state(&mut config, &state));

        let off = AccountState {
            username: "Parth_7".into(),
            display_name: "Parth_7".into(),
            leaderboard_opt_in: false,
        };
        assert!(apply_account_state(&mut config, &off));
        assert!(!config.leaderboard_opt_in);
    }

    #[test]
    fn account_and_leaderboard_endpoints_share_the_upload_site() {
        assert_eq!(
            account_endpoint_for("https://gamehours.pages.dev/api/upload"),
            "https://gamehours.pages.dev/api/account"
        );
        assert_eq!(
            leaderboard_endpoint_for("https://gamehours.pages.dev/api/upload"),
            "https://gamehours.pages.dev/api/leaderboard"
        );
        assert_eq!(
            account_endpoint_for("http://127.0.0.1:9/api/upload"),
            "http://127.0.0.1:9/api/account"
        );
        assert_eq!(
            leaderboard_endpoint_for("http://127.0.0.1:9/api/upload"),
            "http://127.0.0.1:9/api/leaderboard"
        );
    }

    #[test]
    fn setting_a_username_checks_then_saves_with_only_the_key_hash() {
        let (url, server) = scripted(vec![
            (
                200,
                json!({ "ok": true, "available": true, "username": "Parth_7" }),
            ),
            (200, account_reply(false)),
        ]);
        let state = send_account_change(
            &url,
            &"a".repeat(64),
            &AccountChange::SetUsername("  Parth_7 ".into()),
        )
        .expect("username saved");
        assert_eq!(state.username, "Parth_7");
        assert!(!state.leaderboard_opt_in);
        let seen = server.join().expect("server");
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].body["action"], "check");
        assert_eq!(seen[0].body["username"], "Parth_7");
        assert_eq!(seen[1].body["action"], "username");
        assert_eq!(seen[0].body["keyHash"], "a".repeat(64));
        assert!(
            seen[0].body.get("key").is_none(),
            "raw key must not be sent"
        );
    }

    #[test]
    fn a_taken_name_stops_before_the_save_request() {
        let (url, server) = scripted(vec![(
            200,
            json!({ "ok": true, "available": false, "username": "Taken_Name" }),
        )]);
        let err = send_account_change(
            &url,
            &"b".repeat(64),
            &AccountChange::SetUsername("Taken_Name".into()),
        )
        .expect_err("taken name must fail");
        assert_eq!(err, TAKEN_MESSAGE);
        let seen = server.join().expect("server");
        assert_eq!(seen.len(), 1, "no save request when the check says taken");
        assert_eq!(seen[0].body["action"], "check");
    }

    #[test]
    fn a_race_on_save_reports_the_name_taken() {
        let (url, server) = scripted(vec![
            (200, json!({ "ok": true, "available": true })),
            (
                409,
                json!({ "error": "username_taken", "message": "That username is already taken." }),
            ),
        ]);
        let err = send_account_change(
            &url,
            &"c".repeat(64),
            &AccountChange::SetUsername("Race_Name".into()),
        )
        .expect_err("unique constraint race must fail");
        assert_eq!(err, TAKEN_MESSAGE);
        let seen = server.join().expect("server");
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[1].body["action"], "username");
    }

    #[test]
    fn invalid_and_reserved_names_fail_before_any_request() {
        for bad in ["ab", "bad name", "Admin"] {
            let err = send_account_change(
                "http://127.0.0.1:1/api/account",
                &"d".repeat(64),
                &AccountChange::SetUsername(bad.into()),
            )
            .expect_err("bad name must fail");
            assert!(!err.is_empty());
        }
    }

    #[test]
    fn opting_in_and_out_saves_the_account_flag() {
        for wanted in [true, false] {
            let (url, server) = scripted(vec![(200, account_reply(wanted))]);
            let state =
                send_account_change(&url, &"e".repeat(64), &AccountChange::SetOptIn(wanted))
                    .expect("opt-in saved");
            assert_eq!(state.leaderboard_opt_in, wanted);
            let seen = server.join().expect("server");
            assert_eq!(seen.len(), 1);
            assert_eq!(seen[0].body["action"], "leaderboard");
            assert_eq!(seen[0].body["leaderboardOptIn"], wanted);
        }
    }

    #[test]
    fn account_errors_are_readable() {
        let (url, server) = scripted(vec![(401, json!({ "error": "invalid_key" }))]);
        let err = send_account_change(&url, &"f".repeat(64), &AccountChange::SetOptIn(true))
            .expect_err("bad key must fail");
        assert!(err.contains("key was not accepted"), "{err}");
        let _ = server.join();

        let (url, server) = scripted(vec![(500, json!({ "error": "unavailable" }))]);
        let err = send_account_change(&url, &"f".repeat(64), &AccountChange::SetOptIn(true))
            .expect_err("server error must fail");
        assert!(err.contains("Could not update"), "{err}");
        let _ = server.join();
    }

    #[test]
    fn leaderboard_parses_only_public_fields() {
        let value = json!({
            "ok": true,
            "range": "all",
            "rangeLabel": "All time",
            "games": [
                { "rank": 1, "name": "Hades II", "seconds": 7200, "key_hash": "leak" },
                { "rank": 2, "name": "", "seconds": 10 },
                { "rank": 3, "name": "Celeste", "seconds": 0 },
            ],
            "players": [
                { "rank": 1, "username": "Parth_7", "seconds": 9000 },
                { "rank": 2, "username": "Player-abc123", "seconds": 3600 },
            ],
        });
        let data = parse_leaderboard(&value).expect("valid leaderboard");
        assert_eq!(data.range_label, "All time");
        assert_eq!(data.games.len(), 1);
        assert_eq!(data.games[0].name, "Hades II");
        assert_eq!(data.games[0].seconds, 7200);
        assert_eq!(data.players.len(), 2);
        assert_eq!(data.players[0].name, "Parth_7");
        assert!(parse_leaderboard(&json!({})).is_err());
        assert!(parse_leaderboard(&json!([])).is_err());
    }

    #[test]
    fn leaderboard_fetch_reads_the_public_list() {
        let (account_url, server) = scripted(vec![(
            200,
            json!({
                "ok": true,
                "rangeLabel": "All time",
                "games": [{ "rank": 1, "name": "Hades II", "seconds": 3600 }],
                "players": [{ "rank": 1, "username": "Parth_7", "seconds": 3600 }],
            }),
        )]);
        let url = account_url.replace("/account", "/leaderboard");
        let data = fetch_leaderboard(&url).expect("leaderboard");
        assert_eq!(data.games[0].name, "Hades II");
        assert_eq!(data.players[0].name, "Parth_7");
        let seen = server.join().expect("server");
        assert_eq!(seen[0].path, "/api/leaderboard");
    }

    // Keep the channel import used when the scripted server grows.
    #[allow(dead_code)]
    fn _unused() -> mpsc::Sender<()> {
        let (tx, _rx) = mpsc::channel();
        tx
    }
}

/// The public profile endpoint is on the same site as the upload endpoint.
pub fn profile_endpoint_for(upload_endpoint: &str) -> String {
    let trimmed = upload_endpoint.trim().trim_end_matches('/');
    if let Some(base) = trimmed.strip_suffix("/upload") {
        return format!("{base}/profile");
    }
    if let Some((base, _)) = trimmed.rsplit_once('/') {
        if !base.is_empty() {
            return format!("{base}/profile");
        }
    }
    "https://gamehours.pages.dev/api/profile".into()
}

pub fn profile_endpoint() -> String {
    profile_endpoint_for(&crate::upload::endpoint())
}

/// One game row in a public player profile.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerGame {
    pub name: String,
    pub seconds: i64,
}

/// One recent play row in a public player profile.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentPlay {
    pub game: String,
    pub started_at: String,
    pub seconds: i64,
}

/// One day of playtime for the profile heatmap.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayDay {
    pub date: String,
    pub seconds: i64,
}

/// Public details of one opted-in player, shown in the leaderboard popup.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerProfile {
    pub display_name: String,
    pub total_seconds: i64,
    pub session_count: u64,
    pub top_games: Vec<PlayerGame>,
    pub recent: Vec<RecentPlay>,
    pub play_days: Vec<PlayDay>,
}

/// Reply of `/api/profile`: either private (no stats) or public with details.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileReply {
    Private,
    Public(PlayerProfile),
}

fn profile_seconds(value: Option<&Value>) -> i64 {
    value
        .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f.round() as i64)))
        .unwrap_or(0)
        .max(0)
}

/// Read the profile reply. The server returns `{ok, public, profile}` where
/// `profile` holds `displayName, totalSeconds, sessionCount, topGames,
/// recentActivity, playDays`. Missing lists are treated as empty.
pub fn parse_profile(value: &Value) -> Result<ProfileReply, String> {
    let object = value
        .as_object()
        .ok_or_else(|| "profile reply is not an object".to_string())?;
    if object.get("public").and_then(Value::as_bool) != Some(true) {
        return Ok(ProfileReply::Private);
    }
    let raw = object
        .get("profile")
        .and_then(Value::as_object)
        .ok_or_else(|| "profile reply has no profile".to_string())?;
    let display_name = raw
        .get("displayName")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("Player")
        .to_string();
    let top_games = raw
        .get("topGames")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let name = row.get("name").and_then(Value::as_str)?.trim();
                    let seconds = profile_seconds(row.get("seconds"));
                    if name.is_empty() || seconds <= 0 {
                        return None;
                    }
                    Some(PlayerGame {
                        name: name.to_string(),
                        seconds,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let recent = raw
        .get("recentActivity")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let game = row.get("game").and_then(Value::as_str)?.trim();
                    let started_at = row.get("startedAt").and_then(Value::as_str)?.trim();
                    let seconds = profile_seconds(row.get("seconds"));
                    if game.is_empty() || started_at.is_empty() || seconds <= 0 {
                        return None;
                    }
                    Some(RecentPlay {
                        game: game.to_string(),
                        started_at: started_at.to_string(),
                        seconds,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let play_days = raw
        .get("playDays")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let date = row.get("date").and_then(Value::as_str)?.trim();
                    let seconds = profile_seconds(row.get("seconds"));
                    if date.len() != 10 || seconds <= 0 {
                        return None;
                    }
                    Some(PlayDay {
                        date: date.to_string(),
                        seconds,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(ProfileReply::Public(PlayerProfile {
        display_name,
        total_seconds: profile_seconds(raw.get("totalSeconds")),
        session_count: profile_seconds(raw.get("sessionCount")) as u64,
        top_games,
        recent,
        play_days,
    }))
}

fn encode_query(name: &str) -> String {
    let mut out = String::new();
    for byte in name.trim().bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Full URL for one player's public profile.
pub fn profile_url(base: &str, name: &str) -> String {
    format!("{}?name={}", base.trim_end_matches('/'), encode_query(name))
}

/// Fetch one player's public profile. Private or unknown names come back as
/// `ProfileReply::Private`, never as an error.
pub fn fetch_profile(url: &str, name: &str) -> Result<ProfileReply, String> {
    let agent = agent();
    match agent
        .get(&profile_url(url, name))
        .set("Accept", "application/json")
        .call()
    {
        Ok(response) => {
            let value = response
                .into_json::<Value>()
                .map_err(|err| format!("profile reply is not JSON: {err}"))?;
            parse_profile(&value)
        }
        Err(ureq::Error::Status(code, _)) => Err(format!("Profile request failed ({code}).")),
        Err(err) => {
            warn!("profile request failed: {err}");
            Err(
                "Could not reach the leaderboard service. Check your connection and try again."
                    .into(),
            )
        }
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;

    #[test]
    fn a_public_profile_reply_parses_every_section() {
        let reply = parse_profile(&json!({
            "ok": true,
            "public": true,
            "profile": {
                "displayName": "Parth",
                "totalSeconds": 7200,
                "sessionCount": 3,
                "topGames": [
                    { "name": "Hades II", "seconds": 3600 },
                    { "name": "Bad", "seconds": 0 },
                    { "name": "", "seconds": 10 }
                ],
                "recentActivity": [
                    { "game": "Hades II", "startedAt": "2026-12-20T10:00:00Z", "seconds": 1800 },
                    { "game": "Old", "startedAt": "", "seconds": 60 }
                ],
                "playDays": [
                    { "date": "2026-12-20", "seconds": 1800 },
                    { "date": "bad", "seconds": 3600 },
                    { "date": "2026-12-19", "seconds": 0 }
                ]
            }
        }))
        .expect("profile");
        let ProfileReply::Public(profile) = reply else {
            panic!("must be public");
        };
        assert_eq!(profile.display_name, "Parth");
        assert_eq!(profile.total_seconds, 7200);
        assert_eq!(profile.session_count, 3);
        assert_eq!(profile.top_games.len(), 1);
        assert_eq!(profile.top_games[0].name, "Hades II");
        assert_eq!(profile.recent.len(), 1);
        assert_eq!(profile.recent[0].started_at, "2026-12-20T10:00:00Z");
        assert_eq!(profile.play_days.len(), 1);
        assert_eq!(profile.play_days[0].date, "2026-12-20");
        assert_eq!(profile.play_days[0].seconds, 1800);
    }

    #[test]
    fn a_private_profile_returns_no_stats_and_missing_lists_are_empty() {
        assert_eq!(
            parse_profile(&json!({"ok": true, "public": false})).unwrap(),
            ProfileReply::Private
        );
        let ProfileReply::Public(profile) = parse_profile(&json!({
            "public": true,
            "profile": { "displayName": "Ana", "totalSeconds": 60, "sessionCount": 1 }
        }))
        .unwrap() else {
            panic!("must be public");
        };
        assert_eq!(profile.display_name, "Ana");
        assert!(profile.top_games.is_empty());
        assert!(profile.recent.is_empty());
        assert!(profile.play_days.is_empty());
    }

    #[test]
    fn profile_url_encodes_the_name_and_endpoint_matches_the_upload_site() {
        assert_eq!(
            profile_endpoint_for("https://example.test/api/upload"),
            "https://example.test/api/profile"
        );
        assert_eq!(
            profile_url("https://example.test/api/profile", "Parth 7"),
            "https://example.test/api/profile?name=Parth%207"
        );
    }
}
