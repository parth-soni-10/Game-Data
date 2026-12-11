use std::sync::Arc;

use chrono::NaiveDateTime;
use eframe::egui::{self, Align2, RichText, ScrollArea, TextEdit, Ui};

use crate::shared::Shared;
use crate::store::Session;
use crate::timeutil::{format_iso, local_naive, local_to_utc, parse_iso};
use crate::ui_theme::{accent_button, bad, danger_button, muted, muted_color};

pub enum Dialog {
    Session(SessionEditor),
    Remove(RemoveGames),
    Track(TrackProcess),
    Confirm(ConfirmDialog),
}

impl Dialog {
    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        match self {
            Self::Session(dialog) => dialog.show(ctx, shared),
            Self::Remove(dialog) => dialog.show(ctx, shared),
            Self::Track(dialog) => dialog.show(ctx, shared),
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
    ui.add(
        TextEdit::singleline(value)
            .hint_text(hint)
            .desired_width(f32::INFINITY),
    );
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
            start: parse_iso(&session.start)
                .map(local_text)
                .unwrap_or_default(),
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
                    let games = shared.tracked_games();
                    if games.is_empty() {
                        ui.label(muted("No games are being tracked right now. Anything detected while running will appear here."));
                    }
                    for (key, name) in games {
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
    pub hidden: usize,
    pub open: bool,
}

impl TrackProcess {
    pub fn new() -> Self {
        let snapshot = crate::procs::current_snapshot();
        let mut seen = std::collections::HashSet::new();
        let mut hidden = 0usize;
        let mut entries = snapshot
            .entries
            .into_iter()
            .filter(|entry| {
                if entry.exe.is_empty() || entry.name.eq_ignore_ascii_case("gamehours.exe") {
                    return false;
                }
                if let Some(reason) =
                    crate::nongames::reason_for_install(&entry.name, "", &entry.exe)
                {
                    crate::nongames::note_skipped(&entry.name, reason);
                    hidden += 1;
                    return false;
                }
                // A tool outside a game folder is not offered either. The
                // picker lists games only.
                if !crate::nongames::looks_like_game_candidate(&entry.exe) {
                    hidden += 1;
                    return false;
                }
                true
            })
            .filter(|entry| seen.insert(entry.name.to_lowercase()))
            .map(|entry| (entry.name, entry.exe))
            .collect::<Vec<_>>();
        entries.sort_by_key(|entry| entry.0.to_lowercase());
        Self {
            entries,
            search: String::new(),
            selected: None,
            display: String::new(),
            error: String::new(),
            hidden,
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
                if self.hidden > 0 {
                    ui.label(
                        RichText::new(format!(
                            "{} running app(s) are left out — they are not games. Settings → Titles shows why.",
                            self.hidden
                        ))
                        .color(muted_color())
                        .size(10.0),
                    );
                }
                ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    if self.entries.is_empty() {
                        ui.label(muted(
                            "No running game is visible. Start the game first, then open this window.",
                        ));
                    }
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

// ------------------------------------------------------------------- confirm
pub enum PendingDelete {
    Session(String),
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
                if ui.add(danger_button("Delete")).clicked() {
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
            }
            keep = false;
        }
        self.open = keep;
        keep
    }
}
