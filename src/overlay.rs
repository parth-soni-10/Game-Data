//! Live in-play overlay text, viewport setup and helper formatting.
//!
//! What is possible in this stack: a small always-on-top native window drawn
//! by egui over windowed and borderless games. True drawing inside exclusive
//! full-screen DirectX/Vulkan games needs DLL injection or admin hooks, which
//! Game Hours does not use. The overlay reports that limit in Settings.

use chrono::{DateTime, NaiveDate, Utc};

use crate::detector::LiveSession;
use crate::format::fmt_duration;
use crate::timeutil::{local_date, parse_iso};
use crate::tray::live_seconds_today;

/// Native viewport settings for the optional compact overlay window.
pub fn window_builder() -> eframe::egui::ViewportBuilder {
    eframe::egui::ViewportBuilder::default()
        .with_title("Game Hours Overlay")
        .with_inner_size([270.0, 86.0])
        .with_decorations(false)
        .with_always_on_top()
        .with_resizable(false)
        .with_active(false)
        .with_taskbar(false)
        .with_mouse_passthrough(true)
}

/// Heading, detail line and whether a game is running, from real tracking data.
pub fn overlay_view(
    live: &[LiveSession],
    saved_today: i64,
    now: DateTime<Utc>,
) -> (String, String, bool) {
    let today: NaiveDate = local_date(now);
    let live_today = live
        .iter()
        .map(|session| live_seconds_today(&session.start, today, now))
        .sum::<i64>();
    let today_total = saved_today.max(0) + live_today;
    match live.first() {
        Some(first) => {
            let elapsed = session_elapsed(&first.start, now);
            let heading = if live.len() > 1 {
                format!("{} +{}", first.game, live.len() - 1)
            } else {
                first.game.clone()
            };
            let detail = format!(
                "{} this session · {} today",
                fmt_duration(elapsed, true),
                fmt_duration(today_total, false)
            );
            (heading, detail, true)
        }
        None => (
            "No game running".into(),
            format!("{} today", fmt_duration(today_total, false)),
            false,
        ),
    }
}

/// Elapsed live session seconds from a live start string (0 when unreadable).
pub fn session_elapsed(start: &str, now: DateTime<Utc>) -> i64 {
    parse_iso(start)
        .map(|started| (now - started).num_seconds().max(0))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeutil::{format_iso, local_to_utc};
    use chrono::NaiveDate;

    fn local_noon() -> DateTime<Utc> {
        local_to_utc(
            NaiveDate::from_ymd_opt(2026, 12, 27)
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap(),
        )
        .expect("local noon")
    }

    fn live_session(game: &str, start: DateTime<Utc>) -> LiveSession {
        LiveSession {
            game: game.into(),
            start: format_iso(start),
            session_id: String::new(),
            exe: String::new(),
            exe_path: String::new(),
        }
    }

    #[test]
    fn overlay_viewport_is_compact_always_on_top_and_click_through() {
        let builder = window_builder();
        assert_eq!(builder.title.as_deref(), Some("Game Hours Overlay"));
        assert_eq!(builder.inner_size, Some(eframe::egui::vec2(270.0, 86.0)));
        assert_eq!(builder.decorations, Some(false));
        assert_eq!(
            builder.window_level,
            Some(eframe::egui::WindowLevel::AlwaysOnTop)
        );
        assert_eq!(builder.resizable, Some(false));
        assert_eq!(builder.active, Some(false));
        assert_eq!(builder.taskbar, Some(false));
        assert_eq!(builder.mouse_passthrough, Some(true));
    }

    #[test]
    fn idle_overlay_shows_todays_real_total() {
        let now = local_noon();
        let (heading, detail, running) = overlay_view(&[], 5400, now);
        assert_eq!(heading, "No game running");
        assert!(!running);
        assert_eq!(detail, "1h 30m today");
    }

    #[test]
    fn live_overlay_shows_session_elapsed_and_today_total() {
        let now = local_noon();
        let start = now - chrono::Duration::minutes(15);
        let live = vec![live_session("Hades II", start)];
        let (heading, detail, running) = overlay_view(&live, 3600, now);
        assert_eq!(heading, "Hades II");
        assert!(running);
        assert_eq!(detail, "15m 00s this session · 1h 15m today");
        assert_eq!(session_elapsed(&format_iso(start), now), 900);
        assert_eq!(session_elapsed("bad", now), 0);
    }

    #[test]
    fn multiple_live_sessions_are_counted_together() {
        let now = local_noon();
        let a = vec![live_session("Game A", now - chrono::Duration::minutes(10))];
        let both = vec![
            live_session("Game A", now - chrono::Duration::minutes(10)),
            live_session("Game B", now - chrono::Duration::minutes(5)),
        ];
        let (heading, detail, _) = overlay_view(&both, 0, now);
        assert_eq!(heading, "Game A +1");
        assert!(detail.contains("15m") && detail.contains("this session"));
        let (_, only_one, _) = overlay_view(&a, 0, now);
        assert!(only_one.contains("10m") && only_one.contains("this session"));
    }
}
