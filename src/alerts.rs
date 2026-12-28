//! Optional per-day-of-week play limit warnings, tray countdown and reason note.
//!
//! Off by default. Each weekday can have its own limit; a missing weekday
//! falls back to the older single daily limit value. One neutral warning fires
//! when the day reaches 80% of the limit and one when the limit is hit.
//! Tracking never stops by itself. The tray tooltip shows the live countdown
//! and the daily summary can record an optional reason for extra time.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::shared::Shared;

/// Monday-first keys used in `config.json` for per-day limits.
pub const WEEKDAY_KEYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
pub const WEEKDAY_NAMES: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// Saved state for daily limit alerts and today's optional reason.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AlertState {
    pub date: String,
    pub limit_warned: bool,
    pub limit_reached: bool,
    /// Optional reason typed by the user when going past today's limit.
    pub reason: String,
}

/// A real alert event decided from real play time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertEvent {
    pub kind: &'static str,
    pub title: String,
    pub message: String,
}

/// Real today's limit and progress for the Home daily summary card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitSummary {
    pub limit_seconds: i64,
    pub played_seconds: i64,
    pub remaining_seconds: i64,
    pub reached: bool,
    pub reason: String,
}

pub fn weekday_key(date: NaiveDate) -> &'static str {
    WEEKDAY_KEYS[date.weekday().num_days_from_monday() as usize]
}

pub fn weekday_name(date: NaiveDate) -> &'static str {
    WEEKDAY_NAMES[date.weekday().num_days_from_monday() as usize]
}

/// The configured limit for this weekday. An explicit weekday entry wins,
/// including 0 which means no limit that day; otherwise the older
/// `daily_limit_minutes` value applies to every day.
pub fn effective_limit_minutes(config: &Config, date: NaiveDate) -> u64 {
    config
        .daily_limits
        .get(weekday_key(date))
        .copied()
        .unwrap_or(config.daily_limit_minutes)
}

fn limit_for_day_string(config: &Config, day: &str) -> u64 {
    match NaiveDate::parse_from_str(day.trim(), "%Y-%m-%d") {
        Ok(date) => effective_limit_minutes(config, date),
        Err(_) => config.daily_limit_minutes,
    }
}

/// Decide which daily limit alerts are due for today's real seconds. A new
/// local day resets the flags and reason. No limit for the weekday means no
/// event.
pub fn due_alerts(
    config: &Config,
    state: &mut AlertState,
    today: &str,
    played_seconds: i64,
) -> Vec<AlertEvent> {
    if state.date != today {
        *state = AlertState {
            date: today.to_string(),
            ..AlertState::default()
        };
    }
    let mut events = Vec::new();
    let limit_minutes = limit_for_day_string(config, today);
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
                    "Today's play limit reached: {} of {}. Game Hours keeps tracking until you pause it or close the game. You can add an optional reason on the daily summary.",
                    length(played),
                    length(limit_seconds)
                ),
            });
        }
    }
    events
}

/// Short neutral tray tooltip line with a live countdown while a limit is set.
pub fn limit_status(config: &Config, played_seconds: i64, today: NaiveDate) -> Option<String> {
    let limit_minutes = effective_limit_minutes(config, today);
    if limit_minutes == 0 {
        return None;
    }
    let limit = (limit_minutes * 60) as i64;
    let played = played_seconds.max(0);
    if played >= limit {
        Some("Daily play limit reached".into())
    } else {
        let left = (limit - played).max(0);
        Some(format!(
            "Daily play limit: {} left",
            crate::format::fmt_duration(left, false)
        ))
    }
}

/// Progress for the Home daily summary card. None when no limit applies today.
pub fn limit_summary(
    config: &Config,
    today: NaiveDate,
    played_seconds: i64,
    reason: &str,
) -> Option<LimitSummary> {
    let limit_minutes = effective_limit_minutes(config, today);
    if limit_minutes == 0 {
        return None;
    }
    let limit_seconds = (limit_minutes * 60) as i64;
    let played_seconds = played_seconds.max(0);
    Some(LimitSummary {
        limit_seconds,
        played_seconds,
        remaining_seconds: (limit_seconds - played_seconds).max(0),
        reached: played_seconds >= limit_seconds,
        reason: reason.trim().to_string(),
    })
}

pub fn with_limit_status(base: String, status: Option<&str>) -> String {
    match status {
        Some(status) if !status.is_empty() => format!("{base} - {status}"),
        _ => base,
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

/// Today's optional over-limit reason from the saved alerts file.
pub fn limit_reason(shared: &Shared, today: NaiveDate) -> String {
    let today = today.format("%Y-%m-%d").to_string();
    let state = load_alert_state(&alerts_path(shared));
    if state.date == today {
        state.reason
    } else {
        String::new()
    }
}

/// Save the optional reason shown on the daily summary, keeping today's
/// warning flags intact.
pub fn set_limit_reason(shared: &Shared, today: NaiveDate, reason: &str) {
    let path = alerts_path(shared);
    let day = today.format("%Y-%m-%d").to_string();
    let mut state = load_alert_state(&path);
    if state.date != day {
        state = AlertState {
            date: day,
            ..AlertState::default()
        };
    }
    state.reason = reason.trim().chars().take(200).collect();
    let _ = crate::config::write_json(&path, &state);
}

/// Run one daily limit check against the live shared state. Returns events sent.
pub fn run_alert_check(shared: &Shared, now: DateTime<Utc>) -> usize {
    let config = shared.config();
    let today_date = crate::timeutil::local_naive(now).date();
    if effective_limit_minutes(&config, today_date) == 0 {
        return 0;
    }
    let today = today_date.format("%Y-%m-%d").to_string();
    let played = shared.today_playtime_seconds(today_date);
    let path = alerts_path(shared);
    let mut state = load_alert_state(&path);
    let events = due_alerts(&config, &mut state, &today, played);
    if events.is_empty() {
        return 0;
    }
    let _ = crate::config::write_json(&path, &state);
    for event in &events {
        crate::notify::notify(&event.title, &event.message);
        log::info!("alert {} fired as a desktop notification", event.kind);
    }
    events.len()
}

/// Start the background daily limit check thread.
pub fn start(shared: Arc<Shared>) {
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
    use crate::config::Config;

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").expect("date")
    }

    #[test]
    fn daily_limit_warns_once_near_and_once_at_limit_without_shaming() {
        let config = Config {
            daily_limit_minutes: 60,
            ..Config::default()
        };
        let mut state = AlertState::default();
        assert!(due_alerts(&config, &mut state, "2026-12-27", 2800).is_empty());
        let near = due_alerts(&config, &mut state, "2026-12-27", 3000);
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
        assert!(due_alerts(&config, &mut state, "2026-12-27", 3200).is_empty());
        let hit = due_alerts(&config, &mut state, "2026-12-27", 3600);
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].kind, "limit_hit");
        assert!(hit[0].message.contains("Today's play limit reached"));
        assert!(
            hit[0].message.contains("keeps tracking until you pause it"),
            "no auto-stop or shame"
        );
        assert!(
            hit[0]
                .message
                .contains("optional reason on the daily summary"),
            "{}",
            hit[0].message
        );
        assert!(due_alerts(&config, &mut state, "2026-12-27", 9000).is_empty());
        // New day resets both limit flags.
        let next = due_alerts(&config, &mut state, "2026-12-28", 3600);
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].kind, "limit_hit");
        // Off by default and off with 0.
        let off = Config::default();
        assert_eq!(off.daily_limit_minutes, 0);
        let mut fresh = AlertState::default();
        assert!(due_alerts(&off, &mut fresh, "2026-12-27", 99999).is_empty());
    }

    #[test]
    fn weekday_limits_use_the_real_day_and_zero_can_turn_a_day_off() {
        let mut config = Config {
            daily_limit_minutes: 60,
            ..Config::default()
        };
        config.daily_limits.insert("mon".into(), 30);
        config.daily_limits.insert("sun".into(), 0);
        // 2026-12-27 is a Sunday: explicit 0 means no limit today.
        assert_eq!(effective_limit_minutes(&config, date("2026-12-27")), 0);
        let mut state = AlertState::default();
        assert!(due_alerts(&config, &mut state, "2026-12-27", 10000).is_empty());
        assert_eq!(limit_status(&config, 10000, date("2026-12-27")), None);
        // Monday uses its own 30 minute limit.
        assert_eq!(effective_limit_minutes(&config, date("2026-12-28")), 30);
        let near = due_alerts(&config, &mut state, "2026-12-28", 1500);
        assert_eq!(near.len(), 1);
        assert_eq!(near[0].kind, "limit_near");
        let hit = due_alerts(&config, &mut state, "2026-12-28", 1800);
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].kind, "limit_hit");
        // Tuesday has no explicit key and falls back to the old 60 minute value.
        assert_eq!(effective_limit_minutes(&config, date("2026-12-29")), 60);
        assert_eq!(weekday_key(date("2026-12-29")), "tue");
        assert_eq!(weekday_name(date("2026-12-29")), "Tue");
    }

    #[test]
    fn tray_limit_status_shows_a_real_countdown_and_hit_state() {
        let off = Config::default();
        assert_eq!(limit_status(&off, 99999, date("2026-12-27")), None);
        let config = Config {
            daily_limit_minutes: 60,
            ..Config::default()
        };
        assert_eq!(
            limit_status(&config, 0, date("2026-12-27")).as_deref(),
            Some("Daily play limit: 1h 00m left")
        );
        assert_eq!(
            limit_status(&config, 2500, date("2026-12-27")).as_deref(),
            Some("Daily play limit: 18m left")
        );
        assert_eq!(
            limit_status(&config, 3000, date("2026-12-27")).as_deref(),
            Some("Daily play limit: 10m left")
        );
        assert_eq!(
            limit_status(&config, 3600, date("2026-12-27")).as_deref(),
            Some("Daily play limit reached")
        );
        let base = "Game Hours - Hades II 10m".to_string();
        assert_eq!(with_limit_status(base.clone(), None), base);
        assert!(with_limit_status(
            base,
            limit_status(&config, 3600, date("2026-12-27")).as_deref()
        )
        .ends_with("Daily play limit reached"));
    }

    #[test]
    fn daily_summary_reason_is_saved_per_day_and_shown_with_limit() {
        let root = std::env::temp_dir().join(format!("gh-limit-reason-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let shared = Shared::new(
            crate::config::AppPaths { root: root.clone() },
            Config {
                local_only: true,
                daily_limit_minutes: 30,
                ..Config::default()
            },
            crate::config::GameList::load(root.join("games.json")),
            crate::store::SessionStore::load(root.join("sessions.json")),
        );
        let today = date("2026-12-28");
        assert_eq!(limit_reason(&shared, today), "");
        let config = shared.config();
        let summary = limit_summary(&config, today, 2400, "").expect("limit");
        assert!(summary.reached);
        assert_eq!(summary.remaining_seconds, 0);
        assert_eq!(summary.limit_seconds, 1800);
        assert_eq!(summary.played_seconds, 2400);
        set_limit_reason(&shared, today, "  finishing a boss fight  ");
        assert_eq!(limit_reason(&shared, today), "finishing a boss fight");
        let summary = limit_summary(&shared.config(), today, 2400, &limit_reason(&shared, today))
            .expect("limit");
        assert_eq!(summary.reason, "finishing a boss fight");
        // A different day has no reason yet.
        assert_eq!(limit_reason(&shared, date("2026-12-29")), "");
        // Saving a reason keeps the same-day alert flags in the file.
        let path = root.join("alerts.json");
        let mut state = load_alert_state(&path);
        assert_eq!(state.date, "2026-12-28");
        state.limit_reached = true;
        crate::config::write_json(&path, &state).unwrap();
        set_limit_reason(&shared, today, "one more round");
        assert!(load_alert_state(&path).limit_reached);
        assert!(limit_summary(&Config::default(), today, 2400, "").is_none());
        let _ = std::fs::remove_dir_all(root);
    }
}
