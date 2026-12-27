//! Optional Discord Rich Presence and external goal alerts.
//!
//! Both features are off by default. Discord Rich Presence uses Discord's local
//! IPC pipe (no shared key in a URL and no account password); a Discord
//! application client id must be supplied by the user. External alerts post to
//! a user-supplied https:// webhook and show a desktop notification when a
//! daily play goal is hit. Nothing is sent while local-only mode is on.

use std::fs;
use std::io;
#[cfg(windows)]
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::config::Config;
use crate::shared::Shared;

/// Discord IPC opcodes.
pub const OP_HANDSHAKE: u32 = 0;
pub const OP_FRAME: u32 = 1;
#[allow(dead_code)]
pub const OP_CLOSE: u32 = 2;
#[allow(dead_code)]
pub const OP_PING: u32 = 3;
#[allow(dead_code)]
pub const OP_PONG: u32 = 4;

/// Encode one Discord IPC frame: little-endian opcode, little-endian length,
/// then the UTF-8 JSON payload.
pub fn encode_frame(opcode: u32, payload: &str) -> Vec<u8> {
    let bytes = payload.as_bytes();
    let mut out = Vec::with_capacity(8 + bytes.len());
    out.extend_from_slice(&opcode.to_le_bytes());
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
    out
}

/// Decode one complete frame. Returns (opcode, payload) or None for a short
/// or malformed buffer.
#[allow(dead_code)]
pub fn decode_frame(bytes: &[u8]) -> Option<(u32, String)> {
    if bytes.len() < 8 {
        return None;
    }
    let opcode = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let len = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    if bytes.len() < 8 + len {
        return None;
    }
    let payload = std::str::from_utf8(&bytes[8..8 + len]).ok()?.to_string();
    Some((opcode, payload))
}

pub fn handshake_payload(client_id: &str) -> String {
    json!({ "v": 1, "client_id": client_id.trim() }).to_string()
}

pub fn activity_payload(pid: u32, game: &str, start_unix: i64, nonce: &str) -> String {
    let details: String = format!("Playing {}", game.trim())
        .chars()
        .take(128)
        .collect();
    json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": pid,
            "activity": {
                "details": details,
                "state": "Tracked by Game Hours",
                "timestamps": { "start": start_unix },
                "instance": false,
            }
        },
        "nonce": nonce
    })
    .to_string()
}

pub fn clear_activity_payload(pid: u32, nonce: &str) -> String {
    json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": pid, "activity": null },
        "nonce": nonce
    })
    .to_string()
}

/// What one Discord update should send, if anything. `fingerprint` identifies
/// the game and session start so the same presence is not sent on every tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscordStep {
    Idle,
    Clear,
    Set {
        fingerprint: String,
        game: String,
        start_unix: i64,
    },
}

pub fn plan_discord(
    enabled: bool,
    local_only: bool,
    client_id: &str,
    last_fingerprint: Option<&str>,
    live_game: Option<(&str, &str)>,
) -> DiscordStep {
    if !enabled || local_only || client_id.trim().is_empty() {
        return DiscordStep::Idle;
    }
    match live_game {
        Some((game, start_iso)) => {
            let game = game.trim();
            if game.is_empty() {
                return DiscordStep::Idle;
            }
            let start_unix = crate::timeutil::parse_iso(start_iso)
                .map(|value| value.timestamp())
                .unwrap_or_else(|| Utc::now().timestamp());
            let fingerprint = format!("{}|{}", game.to_lowercase(), start_unix);
            if last_fingerprint == Some(fingerprint.as_str()) {
                DiscordStep::Idle
            } else {
                DiscordStep::Set {
                    fingerprint,
                    game: game.to_string(),
                    start_unix,
                }
            }
        }
        None => {
            if last_fingerprint.is_some() {
                DiscordStep::Clear
            } else {
                DiscordStep::Idle
            }
        }
    }
}

/// Transport abstraction so the IPC protocol is testable without Discord.
pub trait DiscordTransport {
    fn connect(&mut self) -> io::Result<()>;
    fn write_frame(&mut self, opcode: u32, payload: &str) -> io::Result<()>;
}

pub struct DiscordClient<T: DiscordTransport> {
    transport: T,
    connected: bool,
    handshaken: bool,
    last_fingerprint: Option<String>,
}

impl<T: DiscordTransport> DiscordClient<T> {
    pub fn new(transport: T) -> Self {
        Self {
            transport,
            connected: false,
            handshaken: false,
            last_fingerprint: None,
        }
    }

    /// Apply one update. A connection failure is non-fatal: the next tick
    /// reconnects, and disabled/local-only mode sends nothing.
    pub fn update(
        &mut self,
        enabled: bool,
        local_only: bool,
        client_id: &str,
        live_game: Option<(&str, &str)>,
        pid: u32,
    ) -> DiscordStep {
        let step = plan_discord(
            enabled,
            local_only,
            client_id,
            self.last_fingerprint.as_deref(),
            live_game,
        );
        if matches!(step, DiscordStep::Idle) {
            return step;
        }
        if !self.connected {
            match self.transport.connect() {
                Ok(()) => {
                    self.connected = true;
                }
                Err(err) => {
                    log::debug!("discord ipc connect failed: {err}");
                    return DiscordStep::Idle;
                }
            }
        }
        if !self.handshaken {
            if self
                .transport
                .write_frame(OP_HANDSHAKE, &handshake_payload(client_id))
                .is_err()
            {
                self.reset();
                return DiscordStep::Idle;
            }
            self.handshaken = true;
        }
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        match &step {
            DiscordStep::Set {
                fingerprint,
                game,
                start_unix,
            } => {
                let payload = activity_payload(pid, game, *start_unix, &nonce);
                if self.transport.write_frame(OP_FRAME, &payload).is_err() {
                    self.reset();
                    return DiscordStep::Idle;
                }
                self.last_fingerprint = Some(fingerprint.clone());
            }
            DiscordStep::Clear => {
                let payload = clear_activity_payload(pid, &nonce);
                if self.transport.write_frame(OP_FRAME, &payload).is_err() {
                    self.reset();
                    return DiscordStep::Idle;
                }
                self.last_fingerprint = None;
            }
            DiscordStep::Idle => {}
        }
        step
    }

    fn reset(&mut self) {
        self.connected = false;
        self.handshaken = false;
    }
}

/// Real Discord IPC pipe on Windows. Discord exposes up to ten named pipes.
#[cfg(windows)]
struct PipeTransport {
    file: Option<std::fs::File>,
}

#[cfg(windows)]
impl PipeTransport {
    fn new() -> Self {
        Self { file: None }
    }
}

#[cfg(windows)]
impl DiscordTransport for PipeTransport {
    fn connect(&mut self) -> io::Result<()> {
        for index in 0..10 {
            let path = format!(r"\\.\pipe\discord-ipc-{index}");
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&path)
            {
                Ok(file) => {
                    self.file = Some(file);
                    return Ok(());
                }
                Err(_) => continue,
            }
        }
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Discord is not running or its IPC pipe is closed",
        ))
    }

    fn write_frame(&mut self, opcode: u32, payload: &str) -> io::Result<()> {
        let Some(file) = self.file.as_mut() else {
            return Err(io::Error::new(io::ErrorKind::NotConnected, "not connected"));
        };
        file.write_all(&encode_frame(opcode, payload))?;
        file.flush()
    }
}

#[cfg(not(windows))]
struct PipeTransport;

#[cfg(not(windows))]
impl PipeTransport {
    fn new() -> Self {
        Self
    }
}

#[cfg(not(windows))]
impl DiscordTransport for PipeTransport {
    fn connect(&mut self) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "Discord IPC is implemented for Windows here",
        ))
    }

    fn write_frame(&mut self, _opcode: u32, _payload: &str) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "unsupported"))
    }
}

/// Saved state for play alerts so each threshold notifies once per day and a
/// break reminder repeats only after another full interval of play.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AlertState {
    pub date: String,
    pub goal_notified: bool,
    pub limit_warned: bool,
    pub limit_reached: bool,
    pub last_break_at: Option<String>,
}

/// A real alert event decided from real play time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertEvent {
    pub kind: &'static str,
    pub title: String,
    pub message: String,
}

fn goal_message(played_seconds: i64, goal_minutes: u64) -> String {
    format!(
        "Daily play goal reached: {} of {}.",
        crate::format::fmt_duration(played_seconds, false),
        crate::format::fmt_duration((goal_minutes * 60) as i64, false)
    )
}

/// Decide which alerts are due for today's real seconds. A new local day
/// resets the daily flags. No goal/limit/reminder setting means no event.
/// `session_seconds` is the current continuous play time and `now_iso` is the
/// real check time used for the break interval.
pub fn due_alerts(
    config: &Config,
    state: &mut AlertState,
    today: &str,
    played_seconds: i64,
    session_seconds: i64,
    now_iso: &str,
) -> Vec<AlertEvent> {
    if state.date != today {
        let last_break_at = state.last_break_at.clone();
        *state = AlertState {
            date: today.to_string(),
            last_break_at,
            ..AlertState::default()
        };
    }
    let mut events = Vec::new();
    let goal_seconds = (config.daily_goal_minutes * 60) as i64;
    if config.alerts_enabled
        && goal_seconds > 0
        && !state.goal_notified
        && played_seconds >= goal_seconds
    {
        state.goal_notified = true;
        let message = goal_message(played_seconds, config.daily_goal_minutes);
        events.push(AlertEvent {
            kind: "goal_hit",
            title: "Daily play goal reached".into(),
            message,
        });
    }
    let limit_minutes = config.daily_limit_minutes;
    if limit_minutes > 0 {
        let limit_seconds = (limit_minutes * 60) as i64;
        let near_seconds = (limit_seconds * 4) / 5;
        let played = played_seconds.max(0);
        let length = |seconds: i64| crate::format::fmt_duration(seconds, false);
        if !state.limit_warned && played >= near_seconds && played < limit_seconds {
            state.limit_warned = true;
            events.push(AlertEvent {
                kind: "limit_near",
                title: "Daily play limit coming up".into(),
                message: format!(
                    "You're close to today's play limit: {} of {}. No action needed unless you want a break.",
                    length(played),
                    length(limit_seconds)
                ),
            });
        }
        if !state.limit_reached && played >= limit_seconds {
            state.limit_warned = true;
            state.limit_reached = true;
            events.push(AlertEvent {
                kind: "limit_hit",
                title: "Daily play limit reached".into(),
                message: format!(
                    "Today's play limit reached: {} of {}. Game Hours keeps tracking until you pause it or close the game.",
                    length(played),
                    length(limit_seconds)
                ),
            });
        }
    }
    let limit_hit_now = events.iter().any(|event| event.kind == "limit_hit");
    let break_minutes = config.break_reminder_minutes;
    if break_minutes > 0 && session_seconds > 0 && !limit_hit_now {
        let interval = (break_minutes * 60) as i64;
        let now = crate::timeutil::parse_iso(now_iso).unwrap_or_else(Utc::now);
        let due = if session_seconds < interval {
            false
        } else {
            match state
                .last_break_at
                .as_deref()
                .and_then(crate::timeutil::parse_iso)
            {
                Some(last) => (now - last).num_seconds() >= interval,
                None => true,
            }
        };
        if due {
            state.last_break_at = Some(now_iso.to_string());
            events.push(AlertEvent {
                kind: "break_reminder",
                title: "Time for a short break".into(),
                message: format!(
                    "You've been playing for {}. Take a short break whenever you like.",
                    crate::format::fmt_duration(session_seconds, false)
                ),
            });
        }
    }
    events
}

/// Short neutral note for the tray tooltip. None while limits are off or the
/// day is below the warning band, so nothing changes for existing users.
pub fn limit_status(config: &Config, played_seconds: i64) -> Option<String> {
    let limit_minutes = config.daily_limit_minutes;
    if limit_minutes == 0 {
        return None;
    }
    let limit = (limit_minutes * 60) as i64;
    let played = played_seconds.max(0);
    if played >= limit {
        Some("Daily play limit reached".into())
    } else if played * 5 >= limit * 4 {
        let left = (limit - played).max(0);
        Some(format!(
            "Daily play limit close: {} left",
            crate::format::fmt_duration(left, false)
        ))
    } else {
        None
    }
}

pub fn with_limit_status(base: String, status: Option<&str>) -> String {
    match status {
        Some(status) if !status.is_empty() => format!("{base} - {status}"),
        _ => base,
    }
}

pub fn webhook_body(
    event: &AlertEvent,
    played_seconds: i64,
    goal_minutes: u64,
    today: &str,
) -> serde_json::Value {
    json!({
        "event": event.kind,
        "title": event.title,
        "content": format!("{} - {}", event.title, event.message),
        "message": event.message,
        "date": today,
        "playedSeconds": played_seconds,
        "goalMinutes": goal_minutes,
    })
}

fn send_webhook(url: &str, body: &serde_json::Value) -> bool {
    let url = url.trim();
    if !url.starts_with("https://") {
        return false;
    }
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(8))
        .user_agent(concat!("GameHours/", env!("CARGO_PKG_VERSION")))
        .build();
    match agent
        .post(url)
        .set("Content-Type", "application/json")
        .send_json(body.clone())
    {
        Ok(response) => response.status() >= 200 && response.status() < 300,
        Err(err) => {
            log::debug!("alert webhook failed: {err}");
            false
        }
    }
}

fn alerts_path(shared: &Shared) -> PathBuf {
    shared.paths.root.join("alerts.json")
}

fn load_alert_state(path: &std::path::Path) -> AlertState {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<AlertState>(&text).ok())
        .unwrap_or_default()
}

/// Run one alert check against the live shared state. Returns events sent.
pub fn run_alert_check(shared: &Shared, now: DateTime<Utc>) -> usize {
    let config = shared.config();
    if !config.alerts_enabled
        && config.daily_limit_minutes == 0
        && config.break_reminder_minutes == 0
    {
        return 0;
    }
    let today = crate::timeutil::local_naive(now)
        .date()
        .format("%Y-%m-%d")
        .to_string();
    let today_date = crate::timeutil::local_naive(now).date();
    let played = shared.today_playtime_seconds(today_date);
    let live = shared.snapshot().live;
    let session_seconds = live
        .iter()
        .filter_map(|item| crate::timeutil::parse_iso(&item.start))
        .map(|start| (now - start).num_seconds().max(0))
        .max()
        .unwrap_or(0);
    let path = alerts_path(shared);
    let mut state = load_alert_state(&path);
    let now_iso = crate::timeutil::format_iso(now);
    if session_seconds == 0 {
        state.last_break_at = None;
    }
    let events = due_alerts(
        &config,
        &mut state,
        &today,
        played,
        session_seconds,
        &now_iso,
    );
    if events.is_empty() {
        return 0;
    }
    let _ = crate::config::write_json(&path, &state);
    for event in &events {
        crate::notify::notify(&event.title, &event.message);
        let external_allowed = config.alerts_enabled && !config.local_only;
        if event.kind == "goal_hit"
            && external_allowed
            && !config.alert_webhook_url.trim().is_empty()
        {
            let body = webhook_body(event, played, config.daily_goal_minutes, &today);
            let sent = send_webhook(&config.alert_webhook_url, &body);
            log::info!(
                "alert {} fired; webhook {}",
                event.kind,
                if sent { "sent" } else { "failed or skipped" }
            );
        } else {
            log::info!("alert {} fired as a desktop notification", event.kind);
        }
    }
    events.len()
}

/// Start the background Discord presence and alert threads.
pub fn start(shared: Arc<Shared>) {
    let discord_shared = shared.clone();
    let _ = std::thread::Builder::new()
        .name("discord-presence".into())
        .spawn(move || {
            let mut client = DiscordClient::new(PipeTransport::new());
            loop {
                if discord_shared
                    .stop
                    .load(std::sync::atomic::Ordering::SeqCst)
                {
                    break;
                }
                let config = discord_shared.config();
                let live = discord_shared.snapshot().live;
                let current = live
                    .first()
                    .map(|session| (session.game.clone(), session.start.clone()));
                let live_ref = current
                    .as_ref()
                    .map(|(game, start)| (game.as_str(), start.as_str()));
                let step = client.update(
                    config.discord_rpc_enabled,
                    config.local_only,
                    &config.discord_client_id,
                    live_ref,
                    std::process::id(),
                );
                if !matches!(step, DiscordStep::Idle) {
                    log::debug!("discord presence update: {step:?}");
                }
                std::thread::sleep(Duration::from_secs(10));
            }
        });
    let _ = std::thread::Builder::new()
        .name("play-alerts".into())
        .spawn(move || loop {
            if shared.stop.load(std::sync::atomic::Ordering::SeqCst) {
                break;
            }
            let _ = run_alert_check(&shared, Utc::now());
            std::thread::sleep(Duration::from_secs(15));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockTransport {
        connects: usize,
        frames: Vec<(u32, String)>,
        fail_connect: bool,
        fail_write: bool,
    }

    impl MockTransport {
        fn new() -> Self {
            Self {
                connects: 0,
                frames: Vec::new(),
                fail_connect: false,
                fail_write: false,
            }
        }
    }

    impl DiscordTransport for MockTransport {
        fn connect(&mut self) -> io::Result<()> {
            self.connects += 1;
            if self.fail_connect {
                Err(io::Error::new(io::ErrorKind::ConnectionRefused, "closed"))
            } else {
                Ok(())
            }
        }

        fn write_frame(&mut self, opcode: u32, payload: &str) -> io::Result<()> {
            if self.fail_write {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "broken"));
            }
            self.frames.push((opcode, payload.to_string()));
            Ok(())
        }
    }

    #[test]
    fn ipc_frames_round_trip_with_little_endian_header() {
        let frame = encode_frame(OP_FRAME, r#"{"cmd":"SET_ACTIVITY"}"#);
        assert_eq!(frame[0], 1);
        assert_eq!(&frame[4..8], &22u32.to_le_bytes());
        let (opcode, payload) = decode_frame(&frame).expect("frame");
        assert_eq!(opcode, OP_FRAME);
        assert_eq!(payload, r#"{"cmd":"SET_ACTIVITY"}"#);
        assert!(decode_frame(&frame[..6]).is_none());
        assert!(decode_frame(&[1, 0, 0, 0, 50, 0, 0, 0]).is_none());
    }

    #[test]
    fn discord_is_off_by_default_and_sends_nothing_until_enabled() {
        let config = Config::default();
        assert!(!config.discord_rpc_enabled);
        let mut client = DiscordClient::new(MockTransport::new());
        let live = Some(("Hades II", "2026-12-27T10:00:00Z"));
        assert_eq!(
            client.update(false, false, "123456", live, 42),
            DiscordStep::Idle
        );
        assert_eq!(
            client.update(true, true, "123456", live, 42),
            DiscordStep::Idle,
            "local-only sends nothing"
        );
        assert_eq!(
            client.update(true, false, "", live, 42),
            DiscordStep::Idle,
            "no client id, no invented id"
        );
        assert_eq!(client.transport.connects, 0);
        assert!(client.transport.frames.is_empty());
    }

    #[test]
    fn discord_sets_activity_with_game_and_start_then_clears_it() {
        let mut client = DiscordClient::new(MockTransport::new());
        let start = "2026-12-27T10:00:00Z";
        let step = client.update(true, false, "123456", Some(("Hades II", start)), 42);
        assert!(matches!(step, DiscordStep::Set { .. }));
        assert_eq!(client.transport.frames.len(), 2);
        assert_eq!(client.transport.frames[0].0, OP_HANDSHAKE);
        assert!(client.transport.frames[0]
            .1
            .contains("\"client_id\":\"123456\""));
        let (opcode, payload) = &client.transport.frames[1];
        assert_eq!(*opcode, OP_FRAME);
        let value: serde_json::Value = serde_json::from_str(payload).unwrap();
        assert_eq!(value["cmd"], "SET_ACTIVITY");
        assert_eq!(value["args"]["pid"], 42);
        assert_eq!(value["args"]["activity"]["details"], "Playing Hades II");
        assert_eq!(
            value["args"]["activity"]["timestamps"]["start"],
            crate::timeutil::parse_iso(start).unwrap().timestamp()
        );
        // Same game and start: nothing new is sent on the next tick.
        let before = client.transport.frames.len();
        let again = client.update(true, false, "123456", Some(("Hades II", start)), 42);
        assert_eq!(again, DiscordStep::Idle);
        assert_eq!(client.transport.frames.len(), before);
        // Game exits: clears activity.
        let cleared = client.update(true, false, "123456", None, 42);
        assert_eq!(cleared, DiscordStep::Clear);
        assert_eq!(client.transport.frames.len(), before + 1);
        let last: serde_json::Value =
            serde_json::from_str(&client.transport.frames.last().unwrap().1).unwrap();
        assert!(last["args"]["activity"].is_null());
    }

    #[test]
    fn discord_reconnects_after_failures_and_never_panics() {
        let mut transport = MockTransport::new();
        transport.fail_connect = true;
        let mut client = DiscordClient::new(transport);
        assert_eq!(
            client.update(
                true,
                false,
                "123456",
                Some(("Celeste", "2026-12-27T10:00:00Z")),
                1
            ),
            DiscordStep::Idle
        );
        client.transport.fail_connect = false;
        assert!(matches!(
            client.update(
                true,
                false,
                "123456",
                Some(("Celeste", "2026-12-27T10:00:00Z")),
                1
            ),
            DiscordStep::Set { .. }
        ));
        client.transport.fail_write = true;
        let before = client.transport.frames.len();
        assert_eq!(
            client.update(
                true,
                false,
                "123456",
                Some(("Hades II", "2026-12-27T11:00:00Z")),
                1
            ),
            DiscordStep::Idle
        );
        assert_eq!(
            client.transport.frames.len(),
            before,
            "failed write sends nothing"
        );
        client.transport.fail_write = false;
        assert!(matches!(
            client.update(
                true,
                false,
                "123456",
                Some(("Hades II", "2026-12-27T11:00:00Z")),
                1
            ),
            DiscordStep::Set { .. }
        ));
    }

    #[test]
    fn goal_alert_fires_once_per_day_only_when_enabled_and_goal_met() {
        let mut config = Config {
            alerts_enabled: true,
            daily_goal_minutes: 60,
            ..Config::default()
        };
        let mut state = AlertState::default();
        let now = "2026-12-27T12:00:00Z";
        assert!(due_alerts(&config, &mut state, "2026-12-27", 1800, 0, now).is_empty());
        let events = due_alerts(&config, &mut state, "2026-12-27", 3600, 0, now);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "goal_hit");
        assert!(
            events[0].message.contains("1h 00m of 1h 00m"),
            "{}",
            events[0].message
        );
        assert!(due_alerts(&config, &mut state, "2026-12-27", 7200, 0, now).is_empty());
        // A new day resets the real date and allows one alert again.
        let next = due_alerts(&config, &mut state, "2026-12-28", 3600, 0, now);
        assert_eq!(next.len(), 1);
        // Off means nothing, and no goal means nothing.
        config.alerts_enabled = false;
        assert!(due_alerts(&config, &mut state, "2026-12-29", 99999, 0, now).is_empty());
        config.alerts_enabled = true;
        config.daily_goal_minutes = 0;
        assert!(due_alerts(&config, &mut state, "2026-12-29", 99999, 0, now).is_empty());
    }

    #[test]
    fn break_reminder_does_not_double_notify_when_the_limit_is_hit_that_tick() {
        let config = Config {
            daily_limit_minutes: 60,
            break_reminder_minutes: 60,
            ..Config::default()
        };
        let mut state = AlertState::default();
        let now = "2026-12-27T12:00:00Z";
        let events = due_alerts(&config, &mut state, "2026-12-27", 3600, 3600, now);
        assert_eq!(
            events
                .iter()
                .filter(|event| event.kind == "break_reminder")
                .count(),
            0,
            "one limit-hit notification is enough; no duplicate break toast"
        );
        assert!(events.iter().any(|event| event.kind == "limit_hit"));
        // A later continuous-play interval still gives the gentle break nudge.
        let later = due_alerts(&config, &mut state, "2026-12-27", 3600, 3660, now);
        assert!(later.iter().any(|event| event.kind == "break_reminder"));
    }

    #[test]
    fn daily_limit_warns_once_near_and_once_at_limit_without_shaming() {
        let config = Config {
            daily_limit_minutes: 60,
            ..Config::default()
        };
        let mut state = AlertState::default();
        let now = "2026-12-27T12:00:00Z";
        assert!(due_alerts(&config, &mut state, "2026-12-27", 2800, 0, now).is_empty());
        let near = due_alerts(&config, &mut state, "2026-12-27", 3000, 0, now);
        assert_eq!(near.len(), 1);
        assert_eq!(near[0].kind, "limit_near");
        assert!(
            near[0].message.contains("50m of 1h 00m"),
            "{}",
            near[0].message
        );
        assert!(!near[0].message.to_lowercase().contains("bad"));
        assert!(!near[0].message.to_lowercase().contains("fail"));
        // Still below the limit: no repeat.
        assert!(due_alerts(&config, &mut state, "2026-12-27", 3200, 0, now).is_empty());
        let hit = due_alerts(&config, &mut state, "2026-12-27", 3600, 0, now);
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].kind, "limit_hit");
        assert!(hit[0].message.contains("Today's play limit reached"));
        assert!(
            hit[0].message.contains("keeps tracking until you pause it"),
            "no auto-stop or shame"
        );
        assert!(due_alerts(&config, &mut state, "2026-12-27", 9000, 0, now).is_empty());
        // New day resets both limit flags.
        let next = due_alerts(&config, &mut state, "2026-12-28", 3600, 0, now);
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].kind, "limit_hit");
        // Off by default and off with 0.
        let off = Config::default();
        assert_eq!(off.daily_limit_minutes, 0);
        assert_eq!(off.break_reminder_minutes, 0);
        let mut fresh = AlertState::default();
        assert!(due_alerts(&off, &mut fresh, "2026-12-27", 99999, 99999, now).is_empty());
    }

    #[test]
    fn break_reminder_fires_after_each_real_interval_of_continuous_play() {
        let config = Config {
            break_reminder_minutes: 45,
            ..Config::default()
        };
        let mut state = AlertState::default();
        assert!(due_alerts(
            &config,
            &mut state,
            "2026-12-27",
            0,
            44 * 60,
            "2026-12-27T12:00:00Z"
        )
        .is_empty());
        let first = due_alerts(
            &config,
            &mut state,
            "2026-12-27",
            0,
            45 * 60,
            "2026-12-27T12:00:00Z",
        );
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].kind, "break_reminder");
        assert!(first[0].message.contains("45m"), "{}", first[0].message);
        assert!(first[0].message.contains("whenever you like"));
        // Same time again: suppressed until another full interval passes.
        assert!(due_alerts(
            &config,
            &mut state,
            "2026-12-27",
            0,
            50 * 60,
            "2026-12-27T12:10:00Z"
        )
        .is_empty());
        let second = due_alerts(
            &config,
            &mut state,
            "2026-12-27",
            0,
            95 * 60,
            "2026-12-27T12:45:00Z",
        );
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].kind, "break_reminder");
        // A new session resets last_break_at (run_alert_check does this when idle).
        state.last_break_at = None;
        let next_session = due_alerts(
            &config,
            &mut state,
            "2026-12-27",
            0,
            45 * 60,
            "2026-12-27T13:00:00Z",
        );
        assert_eq!(next_session.len(), 1);
    }

    #[test]
    fn tray_limit_status_is_short_neutral_and_off_by_default() {
        let off = Config::default();
        assert_eq!(limit_status(&off, 99999), None);
        let config = Config {
            daily_limit_minutes: 60,
            ..Config::default()
        };
        assert_eq!(limit_status(&config, 0), None);
        assert_eq!(limit_status(&config, 2500), None);
        assert_eq!(
            limit_status(&config, 3000).as_deref(),
            Some("Daily play limit close: 10m left")
        );
        assert_eq!(
            limit_status(&config, 3600).as_deref(),
            Some("Daily play limit reached")
        );
        let base = "Game Hours - Hades II 10m".to_string();
        assert_eq!(with_limit_status(base.clone(), None), base);
        assert!(
            with_limit_status(base, limit_status(&config, 3600).as_deref())
                .ends_with("Daily play limit reached")
        );
    }

    #[test]
    fn webhook_body_carries_real_goal_values_and_https_is_required() {
        let event = AlertEvent {
            kind: "goal_hit",
            title: "Daily play goal reached".into(),
            message: "Daily play goal reached: 1h of 1h.".into(),
        };
        let body = webhook_body(&event, 3600, 60, "2026-12-27");
        assert_eq!(body["event"], "goal_hit");
        assert_eq!(body["playedSeconds"], 3600);
        assert_eq!(body["goalMinutes"], 60);
        assert_eq!(body["date"], "2026-12-27");
        assert!(body["content"]
            .as_str()
            .unwrap()
            .contains("Daily play goal reached"));
        assert!(!send_webhook("http://insecure.example/hook", &body));
        assert!(!send_webhook("", &body));
    }
}
