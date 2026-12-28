use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use eframe::egui;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::config::Setting;
use crate::detector::LiveSession;
use crate::format::fmt_duration;
use crate::shared::Shared;

/// Tray item that opens the tracked-apps list in the dashboard.
pub const TRACKED_MENU_ID: &str = "tracked";
pub const TRACKED_MENU_LABEL: &str = "Tracked apps";
/// Tray pause and quick-action items.
pub const PAUSE_HOUR_MENU_ID: &str = "pause_hour";
pub const PAUSE_TOGGLE_MENU_ID: &str = "pause_toggle";
pub const LAST_NOT_GAME_MENU_ID: &str = "last_not_game";
pub const START_PLAYING_MENU_ID: &str = "start_playing";
/// Tray item that opens the small quick-add window without the dashboard.
pub const ADD_SESSION_MENU_ID: &str = "add_session";
pub const ADD_SESSION_LABEL: &str = "Add a session…";
pub const PAUSE_HOUR_LABEL: &str = "Pause tracking for 1 hour";
pub const PAUSE_LABEL: &str = "Pause tracking";
pub const RESUME_LABEL: &str = "Resume tracking";
pub const START_PLAYING_LABEL: &str = "Start playing a game…";

/// Label of the tray item that marks the last tracked app as not a game.
pub fn last_not_game_label(last: Option<&str>) -> String {
    match last.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => format!("Not a game: {name}"),
        None => "Not a game: last app".into(),
    }
}

/// Tray tooltip when tracking is paused.
pub fn tray_tooltip_paused(base: String, paused: bool) -> String {
    if paused {
        "Game Hours — paused".into()
    } else {
        base
    }
}
use crate::timeutil::{local_midnight, next_local_midnight, parse_iso};

/// Seconds a live session has run so far. A bad start time counts as zero.
pub fn live_elapsed_seconds(start: &str, now: DateTime<Utc>) -> i64 {
    let Some(started) = parse_iso(start) else {
        return 0;
    };
    (now - started).num_seconds().max(0)
}

/// Part of a live session that falls inside one local day, so a game left
/// open over midnight does not count yesterday in today's total.
pub fn live_seconds_today(start: &str, today: NaiveDate, now: DateTime<Utc>) -> i64 {
    let Some(started) = parse_iso(start) else {
        return 0;
    };
    let Some(day_start) = local_midnight(today) else {
        return 0;
    };
    let Some(day_end) = next_local_midnight(today) else {
        return 0;
    };
    let from = started.min(now).max(day_start);
    let to = now.min(day_end);
    if to <= from {
        0
    } else {
        (to - from).num_seconds()
    }
}

/// Tray tooltip: the same active games with elapsed time, plus today's total.
/// Idle shows today's total when there is one, otherwise just idle.
pub fn tray_tooltip_text(live: &[LiveSession], today_total: i64, now: DateTime<Utc>) -> String {
    let today = fmt_duration(today_total.max(0), false);
    if live.is_empty() {
        return if today_total > 0 {
            format!("Game Hours — {today} today")
        } else {
            "Game Hours — idle".into()
        };
    }
    let parts = live
        .iter()
        .map(|session| {
            format!(
                "{} {}",
                session.game,
                fmt_duration(live_elapsed_seconds(&session.start, now), false)
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("Game Hours — {parts} · {today} today")
}

/// Adds a short update hint to the tray tooltip while a newer release waits.
pub fn tray_tooltip_with_update(base: String, version: Option<&str>) -> String {
    match version.map(str::trim).filter(|version| !version.is_empty()) {
        Some(version) => format!("{base} · Update {version} available"),
        None => base,
    }
}

/// One short line for the app header while a session is active.
pub fn tracking_now_text(
    live: &[LiveSession],
    today_total: i64,
    now: DateTime<Utc>,
) -> Option<String> {
    let first = live.first()?;
    let mut head = format!(
        "{} {}",
        first.game.trim(),
        fmt_duration(live_elapsed_seconds(&first.start, now), false)
    );
    if live.len() > 1 {
        head.push_str(&format!(" +{}", live.len() - 1));
    }
    Some(format!(
        "{head} · {} today",
        fmt_duration(today_total.max(0), false)
    ))
}

pub struct TrayState {
    pub tray: TrayIcon,
    pub startup: CheckMenuItem,
    pub notifications: CheckMenuItem,
    pub status: MenuItem,
    pub pause_toggle: MenuItem,
    pub last_not_game: MenuItem,
    pub last_tracking: Option<bool>,
    pub last_title: String,
    pub last_pause_label: String,
    pub last_not_game_text: String,
    pub menu_rx: Receiver<MenuEvent>,
    pub click_rx: Receiver<TrayIconEvent>,
}

pub fn create(shared: &Arc<Shared>, ctx: egui::Context) -> Option<TrayState> {
    // Debug-only hook: GAMEHOURS_NO_TRAY=1 runs an isolated copy without a
    // tray icon, for screenshots on a machine with no desktop tray.
    #[cfg(debug_assertions)]
    if std::env::var_os("GAMEHOURS_NO_TRAY").is_some() {
        return None;
    }
    let (menu_tx, menu_rx) = mpsc::channel();
    let (click_tx, click_rx) = mpsc::channel();
    let repaint = ctx.clone();
    let menu_shared = shared.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let id = event.id.0.clone();
        match id.as_str() {
            // These need the dashboard. eframe stops repainting a hidden window
            // when idle, so a queued viewport command alone would never run:
            // show the native window first to wake the UI, then queue the open.
            "open" | "track" | "settings" | "remove" | TRACKED_MENU_ID | START_PLAYING_MENU_ID => {
                show_dashboard_window();
                repaint.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                repaint.request_repaint();
                let _ = menu_tx.send(event);
            }
            // Quick-add opens its own small viewport, not the dashboard. A
            // repaint wakes the update loop so it can draw that viewport.
            ADD_SESSION_MENU_ID => {
                let _ = menu_tx.send(event);
                repaint.request_repaint();
            }
            PAUSE_HOUR_MENU_ID => {
                menu_shared.pause_tracking_for_minutes(crate::shared::PAUSE_MINUTES);
                repaint.request_repaint();
            }
            PAUSE_TOGGLE_MENU_ID => {
                menu_shared.toggle_pause_tracking();
                repaint.request_repaint();
            }
            LAST_NOT_GAME_MENU_ID => {
                if let Some(app) = menu_shared.last_tracked_app() {
                    menu_shared.mark_not_a_game(&app.name, &app.exe_path, &app.install_dir);
                    repaint.request_repaint();
                }
            }
            "quit" => {
                menu_shared.shutdown(std::time::Duration::from_millis(800));
                std::process::exit(0);
            }
            "data" => menu_shared.open_data_folder(),
            "sync" => menu_shared.sync.request_sync(),
            "startup" => {
                menu_shared.toggle_startup();
            }
            "notifications" => {
                menu_shared.toggle_notifications();
            }
            _ => {
                let _ = menu_tx.send(event);
                repaint.request_repaint();
            }
        }
    })));
    let repaint = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        // Open on a left click (a double click arrives as two clicks because
        // tray-icon's Windows window class does not enable CS_DBLCLKS).
        let open = matches!(
            &event,
            TrayIconEvent::DoubleClick { .. }
                | TrayIconEvent::Click {
                    button: MouseButton::Left,
                    ..
                }
        );
        if open {
            show_dashboard_window();
            repaint.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        }
        repaint.request_repaint();
        let _ = click_tx.send(event);
    }));
    let menu = Menu::new();
    let open = MenuItem::with_id("open", "Open dashboard", true, None);
    let track = MenuItem::with_id("track", "Add a game…", true, None);
    let add_session = MenuItem::with_id(ADD_SESSION_MENU_ID, ADD_SESSION_LABEL, true, None);
    let sync = MenuItem::with_id("sync", "Sync now", shared.config().sync_enabled(), None);
    let status = MenuItem::with_id("status", "Not configured", false, None);
    let data = MenuItem::with_id("data", "Open data folder", true, None);
    let settings = MenuItem::with_id("settings", "Settings…", true, None);
    let remove = MenuItem::with_id("remove", "Remove a game…", true, None);
    let tracked = MenuItem::with_id(TRACKED_MENU_ID, TRACKED_MENU_LABEL, true, None);
    let start_playing = MenuItem::with_id(START_PLAYING_MENU_ID, START_PLAYING_LABEL, true, None);
    let pause_hour = MenuItem::with_id(PAUSE_HOUR_MENU_ID, PAUSE_HOUR_LABEL, true, None);
    let pause_toggle = MenuItem::with_id(PAUSE_TOGGLE_MENU_ID, PAUSE_LABEL, true, None);
    let last_not_game = MenuItem::with_id(
        LAST_NOT_GAME_MENU_ID,
        last_not_game_label(shared.last_tracked_app().map(|app| app.name).as_deref()),
        true,
        None,
    );
    let startup = CheckMenuItem::with_id(
        "startup",
        "Start with Windows",
        true,
        crate::autostart::is_enabled(),
        None,
    );
    let notifications = CheckMenuItem::with_id(
        "notifications",
        "Notifications",
        true,
        shared.config().enabled(Setting::Notifications),
        None,
    );
    let quit = MenuItem::with_id("quit", "Quit", true, None);
    let sep1 = PredefinedMenuItem::separator();
    let sep2 = PredefinedMenuItem::separator();
    let _ = menu.append(&open);
    let _ = menu.append(&track);
    let _ = menu.append(&add_session);
    let _ = menu.append(&start_playing);
    let _ = menu.append(&sep1);
    let _ = menu.append(&pause_hour);
    let _ = menu.append(&pause_toggle);
    let _ = menu.append(&last_not_game);
    let _ = menu.append(&sync);
    let _ = menu.append(&status);
    let _ = menu.append(&sep2);
    let _ = menu.append(&data);
    let _ = menu.append(&settings);
    let _ = menu.append(&remove);
    let _ = menu.append(&tracked);
    let _ = menu.append(&startup);
    let _ = menu.append(&notifications);
    let _ = menu.append(&quit);
    let tray = match TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip("Game Hours — idle")
        .with_icon(make_icon(false)?)
        .build()
    {
        Ok(tray) => tray,
        Err(err) => {
            log::warn!("tray icon build failed: {err}");
            return None;
        }
    };
    Some(TrayState {
        tray,
        startup,
        notifications,
        status,
        pause_toggle,
        last_not_game,
        last_tracking: None,
        last_title: String::new(),
        last_pause_label: PAUSE_LABEL.into(),
        last_not_game_text: last_not_game_label(None),
        menu_rx,
        click_rx,
    })
}

impl TrayState {
    pub fn poll_menu(&self) -> Vec<String> {
        let mut ids = Vec::new();
        while let Ok(event) = self.menu_rx.try_recv() {
            ids.push(event.id.0.clone());
        }
        ids
    }

    pub fn poll_clicks(&self) -> bool {
        let mut clicked = false;
        while let Ok(event) = self.click_rx.try_recv() {
            match event {
                TrayIconEvent::DoubleClick { .. } => clicked = true,
                TrayIconEvent::Click { button, .. } => {
                    // On Windows, left single-click often opens the app
                    if button == MouseButton::Left {
                        clicked = true;
                    }
                }
                _ => {}
            }
        }
        clicked
    }

    pub fn refresh(&mut self, shared: &Arc<Shared>) {
        let snapshot = shared.snapshot();
        let tracking = !snapshot.live.is_empty();
        if self.last_tracking != Some(tracking) {
            self.last_tracking = Some(tracking);
            if let Some(icon) = make_icon(tracking) {
                let _ = self.tray.set_icon(Some(icon));
            }
        }
        let now = Utc::now();
        let today = crate::timeutil::local_date(now);
        let saved_today = shared.today_playtime_seconds(today);
        let live_today = snapshot
            .live
            .iter()
            .map(|session| live_seconds_today(&session.start, today, now))
            .sum::<i64>();
        let total_today = saved_today + live_today;
        let base = tray_tooltip_paused(
            tray_tooltip_text(&snapshot.live, total_today, now),
            snapshot.paused,
        );
        let limit_note = crate::alerts::limit_status(&shared.config(), total_today);
        let base = crate::alerts::with_limit_status(base, limit_note.as_deref());
        let version = shared.update_info().map(|info| info.version);
        let title = tray_tooltip_with_update(base, version.as_deref());
        if title != self.last_title {
            self.last_title = title.clone();
            let _ = self
                .tray
                .set_tooltip(Some(title.chars().take(120).collect::<String>()));
        }
        let status =
            crate::ui::storage_status_label_with(&shared.sync_status(), shared.config().local_only);
        if self.status.text() != status {
            self.status.set_text(status);
        }
        // Only touch the menu items when the value actually changes; calling
        // set_checked every frame makes the tray menu flicker on hover.
        let startup = crate::autostart::is_enabled();
        if self.startup.is_checked() != startup {
            self.startup.set_checked(startup);
        }
        let notifications = shared.config().enabled(Setting::Notifications);
        if self.notifications.is_checked() != notifications {
            self.notifications.set_checked(notifications);
        }
        let paused = shared.is_tracking_paused();
        let pause_label = if paused { RESUME_LABEL } else { PAUSE_LABEL };
        if self.last_pause_label != pause_label {
            self.last_pause_label = pause_label.into();
            self.pause_toggle.set_text(pause_label);
        }
        let last_text =
            last_not_game_label(shared.last_tracked_app().map(|app| app.name).as_deref());
        if self.last_not_game_text != last_text {
            self.last_not_game_text = last_text.clone();
            self.last_not_game.set_text(last_text);
        }
    }
}

fn show_dashboard_window() {
    let _ = crate::window_state::reveal_existing_window();
}

fn make_icon(tracking: bool) -> Option<Icon> {
    let size = 32u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let accent = if tracking {
        [74u8, 222, 128]
    } else {
        [167u8, 139, 250]
    };
    let center = 16.0f32;
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            let distance = (dx * dx + dy * dy).sqrt();
            let index = ((y * size + x) * 4) as usize;
            let ring = (distance - 11.5).abs() <= 1.8;
            let hand_vertical = dx.abs() <= 1.1 && dy > -8.0 && dy < 1.0;
            let hand_horizontal = dy.abs() <= 1.1 && dx > 0.0 && dx < 7.0;
            let dot = distance <= 2.2;
            if ring || hand_vertical || hand_horizontal || dot {
                rgba[index] = accent[0];
                rgba[index + 1] = accent[1];
                rgba[index + 2] = accent[2];
                rgba[index + 3] = 255;
            } else if distance <= 13.5 {
                rgba[index] = accent[0];
                rgba[index + 1] = accent[1];
                rgba[index + 2] = accent[2];
                rgba[index + 3] = 28;
            }
        }
    }
    Icon::from_rgba(rgba, size, size).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeutil::format_iso;

    fn live(game: &str, start: DateTime<Utc>) -> LiveSession {
        LiveSession {
            game: game.into(),
            start: format_iso(start),
            session_id: "test-session".into(),
            exe: String::new(),
            exe_path: String::new(),
        }
    }

    #[test]
    fn tooltip_shows_today_when_idle_and_live_time_when_playing() {
        let now = parse_iso("2026-12-18T12:00:00Z").expect("now");
        assert_eq!(tray_tooltip_text(&[], 0, now), "Game Hours — idle");
        assert_eq!(
            tray_tooltip_text(&[], 4800, now),
            "Game Hours — 1h 20m today"
        );
        let one = [live("Hades II", now - chrono::Duration::minutes(42))];
        assert_eq!(
            tray_tooltip_text(&one, 4800, now),
            "Game Hours — Hades II 42m · 1h 20m today"
        );
        let two = [
            live("Hades II", now - chrono::Duration::minutes(42)),
            live("Hollow Knight", now - chrono::Duration::minutes(10)),
        ];
        assert_eq!(
            tray_tooltip_text(&two, 4800, now),
            "Game Hours — Hades II 42m, Hollow Knight 10m · 1h 20m today"
        );
    }

    #[test]
    fn header_line_is_absent_when_idle_and_short_when_playing() {
        let now = parse_iso("2026-12-18T12:00:00Z").expect("now");
        assert_eq!(tracking_now_text(&[], 4800, now), None);
        let one = [live("Hades II", now - chrono::Duration::minutes(42))];
        assert_eq!(
            tracking_now_text(&one, 4800, now).as_deref(),
            Some("Hades II 42m · 1h 20m today")
        );
        let two = [
            live("Hades II", now - chrono::Duration::minutes(42)),
            live("Hollow Knight", now - chrono::Duration::minutes(10)),
        ];
        assert_eq!(
            tracking_now_text(&two, 0, now).as_deref(),
            Some("Hades II 42m +1 · 0s today")
        );
    }

    #[test]
    fn tooltip_mentions_an_available_update() {
        assert_eq!(
            tray_tooltip_with_update("Game Hours — idle".into(), Some("2.7.0-build.119")),
            "Game Hours — idle · Update 2.7.0-build.119 available"
        );
        assert_eq!(
            tray_tooltip_with_update("Game Hours — idle".into(), None),
            "Game Hours — idle"
        );
    }

    #[test]
    fn live_time_today_stops_at_local_midnight() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 18).expect("date");
        let midnight = local_midnight(today).expect("midnight");
        let now = midnight + chrono::Duration::minutes(30);
        let yesterday = midnight - chrono::Duration::hours(2);
        assert_eq!(live_seconds_today(&format_iso(yesterday), today, now), 1800);
        let tomorrow = now + chrono::Duration::hours(24);
        assert_eq!(
            live_seconds_today(&format_iso(now), today, tomorrow),
            live_seconds_today(
                &format_iso(now),
                today,
                next_local_midnight(today).expect("end")
            )
        );
        assert_eq!(live_seconds_today("not a date", today, now), 0);
        assert_eq!(live_elapsed_seconds("not a date", now), 0);
        assert_eq!(
            live_elapsed_seconds(&format_iso(now - chrono::Duration::minutes(5)), now),
            300
        );
    }

    #[test]
    fn tracked_apps_menu_item_uses_the_sidebar_label() {
        assert_eq!(TRACKED_MENU_ID, "tracked");
        assert_eq!(TRACKED_MENU_LABEL, crate::ui::TRACKED_APPS_LABEL);
    }

    #[test]
    fn pause_and_last_app_tray_labels_are_plain() {
        assert_eq!(PAUSE_HOUR_LABEL, "Pause tracking for 1 hour");
        assert_eq!(PAUSE_LABEL, "Pause tracking");
        assert_eq!(RESUME_LABEL, "Resume tracking");
        assert_eq!(START_PLAYING_LABEL, "Start playing a game…");
        assert_eq!(ADD_SESSION_MENU_ID, "add_session");
        assert_eq!(ADD_SESSION_LABEL, "Add a session…");
        assert_eq!(
            last_not_game_label(Some("BatteryHub")),
            "Not a game: BatteryHub"
        );
        assert_eq!(last_not_game_label(None), "Not a game: last app");
        assert_eq!(
            tray_tooltip_paused("Game Hours — idle".into(), true),
            "Game Hours — paused"
        );
        assert_eq!(
            tray_tooltip_paused("Game Hours — idle".into(), false),
            "Game Hours — idle"
        );
    }
}
