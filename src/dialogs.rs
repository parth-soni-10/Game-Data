use std::sync::Arc;

use chrono::NaiveDateTime;
use eframe::egui::{self, Align2, RichText, ScrollArea, TextEdit, Ui};

use crate::shared::Shared;
use crate::share::ShareDialog;
use crate::store::Session;
use crate::timeutil::{format_iso, local_naive, local_to_utc, parse_iso};
use crate::ui_theme::{
    accent, accent_button, bad, muted, muted_color, section,
};

pub enum Dialog {
    Session(SessionEditor),
    Remove(RemoveGames),
    Track(TrackProcess),
    Settings(SettingsDialog),
    Share(ShareDialog),
    Confirm(ConfirmDialog),
}

impl Dialog {
    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        match self {
            Self::Session(dialog) => dialog.show(ctx, shared),
            Self::Remove(dialog) => dialog.show(ctx, shared),
            Self::Track(dialog) => dialog.show(ctx, shared),
            Self::Settings(dialog) => dialog.show(ctx, shared),
            Self::Share(dialog) => dialog.show(ctx, shared),
            Self::Confirm(dialog) => dialog.show(ctx, shared),
        }
    }
}

fn window(title: &str) -> egui::Window<'_> {
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .default_width(680.0)
        .anchor(Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
}

fn local_text(moment: chrono::DateTime<chrono::Utc>) -> String {
    local_naive(moment).format("%Y-%m-%d %H:%M").to_string()
}

fn parse_local(text: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    for format in [
        "%Y-%m-%d %H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%dT%H:%M:%S",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(text.trim(), format) {
            return local_to_utc(naive);
        }
    }
    parse_iso(text)
}

fn field(ui: &mut Ui, label: &str, value: &mut String, hint: &str) {
    ui.label(RichText::new(label).color(muted_color()).size(11.0));
    ui.add(TextEdit::singleline(value).hint_text(hint).desired_width(f32::INFINITY));
}

fn invalid(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(bad()).size(11.0));
}

fn save_row(ui: &mut Ui, label: &str, save: &mut bool, cancel: &mut bool) {
    ui.horizontal(|ui| {
        if ui.add(accent_button(label)).clicked() {
            *save = true;
        }
        if ui.button("Cancel").clicked() {
            *cancel = true;
        }
    });
}

// ------------------------------------------------------------------- session
pub struct SessionEditor {
    pub id: String,
    pub game: String,
    pub start: String,
    pub end: String,
    pub error: String,
    pub open: bool,
}

impl SessionEditor {
    pub fn new(session: &Session) -> Self {
        Self {
            id: session.id.clone(),
            game: session.game.clone(),
            start: parse_iso(&session.start).map(local_text).unwrap_or_default(),
            end: parse_iso(&session.end).map(local_text).unwrap_or_default(),
            error: String::new(),
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut save = false;
        let mut cancel = false;
        window("Edit session").open(&mut keep).show(ctx, |ui| {
            field(ui, "Game", &mut self.game, "");
            field(ui, "Started (local)", &mut self.start, "YYYY-MM-DD HH:MM");
            field(ui, "Ended (local)", &mut self.end, "YYYY-MM-DD HH:MM");
            if !self.error.is_empty() {
                invalid(ui, &self.error);
            }
            save_row(ui, "Save session", &mut save, &mut cancel);
        });
        if cancel {
            keep = false;
        }
        if save {
            match (parse_local(&self.start), parse_local(&self.end)) {
                (Some(start), Some(end)) if end > start && !self.game.trim().is_empty() => {
                    shared.edit_session(&self.id, &self.game, &format_iso(start), &format_iso(end));
                    keep = false;
                }
                _ => self.error = "Check the game name and the times.".into(),
            }
        }
        self.open = keep;
        keep
    }
}

// ------------------------------------------------------------------- remove
pub struct RemoveGames {
    pub open: bool,
}

impl RemoveGames {
    pub fn new() -> Self {
        Self { open: true }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut window_open = self.open;
        let mut remove = None;
        window("Remove a game")
            .open(&mut window_open)
            .show(ctx, |ui| {
                ui.label(muted("Removing stops tracking. Past sessions are kept. A false positive goes into ignored_paths and is never tracked again."));
                ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for (key, name) in shared.tracked_games() {
                        ui.horizontal(|ui| {
                            ui.label(&name);
                            ui.label(RichText::new(&key).color(muted_color()).size(9.0));
                            if ui.small_button("Remove").clicked() {
                                remove = Some(key.clone());
                            }
                        });
                    }
                });
                if ui.button("Close").clicked() {
                    keep = false;
                }
            });
        if !window_open {
            keep = false;
        }
        if let Some(key) = remove {
            shared.remove_tracking(&key);
        }
        self.open = keep;
        keep
    }
}

// -------------------------------------------------------------------- track
pub struct TrackProcess {
    pub entries: Vec<(String, String)>,
    pub search: String,
    pub selected: Option<String>,
    pub display: String,
    pub error: String,
    pub open: bool,
}

impl TrackProcess {
    pub fn new() -> Self {
        let snapshot = crate::procs::current_snapshot();
        let mut seen = std::collections::HashSet::new();
        let mut entries = snapshot
            .entries
            .into_iter()
            .filter(|entry| {
                !entry.exe.is_empty() && !entry.name.eq_ignore_ascii_case("gamehours.exe")
            })
            .filter(|entry| seen.insert(entry.name.to_lowercase()))
            .map(|entry| (entry.name, entry.exe))
            .collect::<Vec<_>>();
        entries.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        Self {
            entries,
            search: String::new(),
            selected: None,
            display: String::new(),
            error: String::new(),
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut window_open = self.open;
        let mut add = false;
        window("Add a game")
            .open(&mut window_open)
            .show(ctx, |ui| {
                ui.label(muted("Pick the game's own .exe, not a launcher. Universal detection normally finds games by itself; use this only for a game it missed."));
                ui.add(
                    TextEdit::singleline(&mut self.search)
                        .hint_text("Filter running processes…")
                        .desired_width(f32::INFINITY),
                );
                ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    let needle = self.search.trim().to_lowercase();
                    for (process, path) in &self.entries {
                        if !needle.is_empty()
                            && !process.to_lowercase().contains(&needle)
                            && !path.to_lowercase().contains(&needle)
                        {
                            continue;
                        }
                        if ui
                            .selectable_label(
                                self.selected.as_deref() == Some(process.as_str()),
                                format!("{process}  ·  {path}"),
                            )
                            .clicked()
                        {
                            self.selected = Some(process.clone());
                            if self.display.trim().is_empty() {
                                self.display = std::path::Path::new(process)
                                    .file_stem()
                                    .map(|stem| stem.to_string_lossy().to_string())
                                    .unwrap_or_else(|| process.clone());
                            }
                        }
                    }
                });
                field(ui, "Display name", &mut self.display, "e.g. Valorant");
                if !self.error.is_empty() {
                    invalid(ui, &self.error);
                }
                ui.horizontal(|ui| {
                    if ui.add(accent_button("Track this process")).clicked() {
                        add = true;
                    }
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                });
            });
        if !window_open {
            keep = false;
        }
        if add {
            match self.selected.as_ref() {
                Some(process) if !self.display.trim().is_empty() => {
                    match shared.add_tracked_game(process, &self.display) {
                        Ok(()) => keep = false,
                        Err(err) => self.error = err,
                    }
                }
                _ => self.error = "Pick a process and give it a display name.".into(),
            }
        }
        self.open = keep;
        keep
    }
}

// ------------------------------------------------------------------ settings
pub struct SettingsDialog {
    pub open: bool,
    pub message: String,
}

impl SettingsDialog {
    pub fn new() -> Self {
        Self {
            open: true,
            message: String::new(),
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut window_open = self.open;
        let config = shared.config();
        window("Settings").open(&mut window_open).show(ctx, |ui| {
            section(ui, "Appearance");
            let theme_mode = config.theme_mode.clone();
            let theme_label = match theme_mode.as_str() {
                "dark" => "Dark",
                "light" => "Light",
                _ => "System default",
            };
            egui::ComboBox::from_label("Theme")
                .selected_text(theme_label)
                .show_ui(ui, |ui| {
                    for (value, label) in [
                        ("system", "System default"),
                        ("dark", "Dark"),
                        ("light", "Light"),
                    ] {
                        if ui.selectable_label(theme_mode == value, label).clicked() {
                            shared.update_config(|config| config.theme_mode = value.to_string());
                            self.message = format!("Theme set to {label}");
                        }
                    }
                });
            ui.label(muted("System default follows your Windows light/dark setting."));

            ui.add_space(8.0);
            section(ui, "Windows");
            let mut start_with_windows = crate::autostart::is_enabled();
            if ui
                .add_enabled(
                    crate::autostart::supported(),
                    egui::Checkbox::new(&mut start_with_windows, "Start with Windows"),
                )
                .changed()
            {
                let enabled = crate::autostart::set_enabled(start_with_windows);
                self.message = if enabled {
                    "Start with Windows is on".into()
                } else {
                    "Start with Windows could not be changed".into()
                };
            }
            let mut start_minimized = config.start_minimized;
            if ui
                .checkbox(&mut start_minimized, "Start minimized in the tray")
                .changed()
            {
                shared.update_config(|config| config.start_minimized = start_minimized);
            }
            let mut notifications = config.notifications;
            if ui
                .checkbox(&mut notifications, "Session notifications")
                .changed()
            {
                shared.update_config(|config| config.notifications = notifications);
            }
            let mut aggressive = config.aggressive_detection;
            if ui
                .checkbox(&mut aggressive, "Aggressive detection — record every visible game")
                .changed()
            {
                shared.update_config(|config| config.aggressive_detection = aggressive);
            }
            ui.label(muted("Aggressive detection catches small, 2D, repacked and cracked games that lack engine signatures. Newly seen apps are notified; remove any false positive from Remove a game."));

            ui.add_space(8.0);
            section(ui, "Stores / operators");
            ui.label(muted("Turn a store off to stop tracking it and leave its sessions out of charts."));
            let mut disabled = config.disabled_stores.clone();
            for store in crate::stores::ALL {
                let mut included = !disabled.iter().any(|item| item.eq_ignore_ascii_case(store));
                if ui.checkbox(&mut included, store).changed() {
                    if included {
                        disabled.retain(|item| !item.eq_ignore_ascii_case(store));
                    } else if !disabled.iter().any(|item| item.eq_ignore_ascii_case(store)) {
                        disabled.push(store.to_string());
                    }
                    shared.update_config(|config| config.disabled_stores = disabled.clone());
                }
            }

            ui.add_space(8.0);
            section(ui, "Data");
            ui.label(
                RichText::new(shared.paths.root.display().to_string())
                    .color(muted_color())
                    .size(10.0),
            );
            if ui.button("Open data folder").clicked() {
                shared.open_data_folder();
            }
            if !self.message.is_empty() {
                ui.label(RichText::new(&self.message).color(accent()).size(11.0));
            }
            if ui.button("Close").clicked() {
                keep = false;
            }
        });
        if !window_open {
            keep = false;
        }
        self.open = keep;
        keep
    }
}

// ------------------------------------------------------------------- confirm
pub enum PendingDelete {
    Session(String),
    Tracking(String),
}

pub struct ConfirmDialog {
    pub message: String,
    pub pending: PendingDelete,
    pub open: bool,
}

impl ConfirmDialog {
    pub fn new(message: impl Into<String>, pending: PendingDelete) -> Self {
        Self {
            message: message.into(),
            pending,
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut window_open = self.open;
        let mut confirm = false;
        window("Confirm").open(&mut window_open).show(ctx, |ui| {
            ui.label(&self.message);
            ui.horizontal(|ui| {
                if ui.add(accent_button("Delete")).clicked() {
                    confirm = true;
                }
                if ui.button("Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if !window_open {
            keep = false;
        }
        if confirm {
            match &self.pending {
                PendingDelete::Session(id) => {
                    shared.delete_session(id);
                }
                PendingDelete::Tracking(key) => {
                    shared.remove_tracking(key);
                }
            }
            keep = false;
        }
        self.open = keep;
        keep
    }
}