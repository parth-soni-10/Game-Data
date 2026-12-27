//! Optional daily play limit warnings.
//!
//! Off by default. When a daily limit is set, one neutral warning fires when
//! the day reaches 80% of the limit and one when the limit is hit. Tracking
//! never stops by itself. The tray tooltip shows the same status.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::shared::Shared;

/// Saved state for daily limit alerts so each threshold notifies once per day.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct AlertState {
    pub date: String,
    pub limit_warned: bool,
    pub limit_reached: bool,
}

/// A real alert event decided from real play time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertEvent {
    pub kind: &'static str,
    pub title: String,
    pub message: String,
}

/// Decide which daily limit alerts are due for today's real seconds. A new
/// local day resets the flags. No limit setting means no event.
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

fn alerts_path(shared: &Shared) -> PathBuf {
    shared.paths.root.join("alerts.json")
}

fn load_alert_state(path: &std::path::Path) -> AlertState {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<AlertState>(&text).ok())
        .unwrap_or_default()
}

/// Run one daily limit check against the live shared state. Returns events sent.
pub fn run_alert_check(shared: &Shared, now: DateTime<Utc>) -> usize {
    let config = shared.config();
    if config.daily_limit_minutes == 0 {
        return 0;
    }
    let today = crate::timeutil::local_naive(now)
        .date()
        .format("%Y-%m-%d")
        .to_string();
    let today_date = crate::timeutil::local_naive(now).date();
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
}
