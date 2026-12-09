use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use eframe::egui;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::format::fmt_duration;
use crate::shared::Shared;

pub struct TrayState {
    pub tray: TrayIcon,
    pub startup: CheckMenuItem,
    pub notifications: CheckMenuItem,
    pub status: MenuItem,
    pub last_tracking: Option<bool>,
    pub last_title: String,
    pub menu_rx: Receiver<MenuEvent>,
    pub click_rx: Receiver<TrayIconEvent>,
}

pub fn create(shared: &Arc<Shared>, ctx: egui::Context) -> Option<TrayState> {
    let (menu_tx, menu_rx) = mpsc::channel();
    let (click_tx, click_rx) = mpsc::channel();
    let repaint = ctx.clone();
    MenuEvent::set_event_handler(Some(move |event| {
        let _ = menu_tx.send(event);
        repaint.request_repaint();
    }));
    let repaint = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        let _ = click_tx.send(event);
        repaint.request_repaint();
    }));
    let menu = Menu::new();
    let open = MenuItem::with_id("open", "Open dashboard", true, None);
    let shelf = MenuItem::with_id("shelf", "Open game shelf", true, None);
    let pick = MenuItem::with_id("pick", "Pick for me…", true, None);
    let track = MenuItem::with_id("track", "Track a running process…", true, None);
    let log = MenuItem::with_id("log", "Log a session…", true, None);
    let month = MenuItem::with_id("month", "This month wrapped…", true, None);
    let year = MenuItem::with_id("year", "Year in review…", true, None);
    let share = MenuItem::with_id("share", "Share summary…", true, None);
    let sync = MenuItem::with_id("sync", "Sync now", shared.config().sync_enabled(), None);
    let status = MenuItem::with_id("status", "Not configured", false, None);
    let data = MenuItem::with_id("data", "Open data folder", true, None);
    let settings = MenuItem::with_id("settings", "Settings…", true, None);
    let remove = MenuItem::with_id("remove", "Remove a game…", true, None);
    let startup = CheckMenuItem::with_id("startup", "Start with Windows", true, crate::autostart::is_enabled(), None);
    let notifications = CheckMenuItem::with_id(
        "notifications",
        "Notifications",
        true,
        shared.config().notifications,
        None,
    );
    let quit = MenuItem::with_id("quit", "Quit", true, None);
    let sep1 = PredefinedMenuItem::separator();
    let sep2 = PredefinedMenuItem::separator();
    let sep3 = PredefinedMenuItem::separator();
    let _ = menu.append(&open);
    let _ = menu.append(&shelf);
    let _ = menu.append(&pick);
    let _ = menu.append(&track);
    let _ = menu.append(&log);
    let _ = menu.append(&month);
    let _ = menu.append(&year);
    let _ = menu.append(&share);
    let _ = menu.append(&sep1);
    let _ = menu.append(&sync);
    let _ = menu.append(&status);
    let _ = menu.append(&sep2);
    let _ = menu.append(&data);
    let _ = menu.append(&settings);
    let _ = menu.append(&remove);
    let _ = menu.append(&startup);
    let _ = menu.append(&notifications);
    let _ = menu.append(&sep3);
    let _ = menu.append(&quit);
    let tray = match TrayIconBuilder::new()
        .with_menu(Box::new(menu))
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
        last_tracking: None,
        last_title: String::new(),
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
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                clicked = true;
            }
            if let TrayIconEvent::DoubleClick { .. } = event {
                clicked = true;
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
        let title = if snapshot.live.is_empty() {
            "Game Hours — idle".to_string()
        } else {
            let parts = snapshot
                .live
                .iter()
                .map(|session| {
                    format!(
                        "{} {}",
                        session.game,
                        fmt_duration(
                            (chrono::Utc::now()
                                - crate::timeutil::parse_iso(&session.start)
                                    .unwrap_or_else(chrono::Utc::now))
                            .num_seconds(),
                            true
                        )
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("Game Hours — {parts}")
        };
        if title != self.last_title {
            self.last_title = title.clone();
            let _ = self.tray.set_tooltip(Some(title.chars().take(120).collect::<String>()));
        }
        let status = shared.sync_status();
        if self.status.text() != status {
            self.status.set_text(status);
        }
        self.startup.set_checked(crate::autostart::is_enabled());
        self.notifications.set_checked(shared.config().notifications);
    }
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
