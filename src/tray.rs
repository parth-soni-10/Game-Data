use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use eframe::egui;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::config::Setting;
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
    let menu_shared = shared.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let id = event.id.0.clone();
        match id.as_str() {
            // These need the dashboard. eframe stops repainting a hidden window
            // when idle, so a queued viewport command alone would never run:
            // show the native window first to wake the UI, then queue the open.
            "open" | "track" | "settings" | "remove" => {
                show_dashboard_window();
                repaint.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                repaint.request_repaint();
                let _ = menu_tx.send(event);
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
    }));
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
    let sync = MenuItem::with_id("sync", "Sync now", shared.config().sync_enabled(), None);
    let status = MenuItem::with_id("status", "Not configured", false, None);
    let data = MenuItem::with_id("data", "Open data folder", true, None);
    let settings = MenuItem::with_id("settings", "Settings…", true, None);
    let remove = MenuItem::with_id("remove", "Remove a game…", true, None);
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
    let _ = menu.append(&sep1);
    let _ = menu.append(&sync);
    let _ = menu.append(&status);
    let _ = menu.append(&sep2);
    let _ = menu.append(&data);
    let _ = menu.append(&settings);
    let _ = menu.append(&remove);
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
            let _ = self
                .tray
                .set_tooltip(Some(title.chars().take(120).collect::<String>()));
        }
        let status = shared.sync_status();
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
    }
}

#[cfg(windows)]
fn show_dashboard_window() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    let title = "Game Hours\0".encode_utf16().collect::<Vec<_>>();
    unsafe {
        let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_RESTORE);
            ShowWindow(hwnd, SW_SHOW);
            BringWindowToTop(hwnd);
            SetForegroundWindow(hwnd);
        }
    }
}

#[cfg(not(windows))]
fn show_dashboard_window() {}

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
