use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use chrono::NaiveDateTime;
use eframe::egui::{self, Align2, Color32, RichText, ScrollArea, TextEdit, Ui};

use crate::shared::Shared;
use crate::store::Session;
use crate::timeutil::{format_iso, local_naive, local_to_utc, parse_iso};
use crate::ui_theme::{accent_button, bad, danger_button, mono, muted, muted_color, truncate};

pub enum Dialog {
    Session(SessionEditor),
    Remove(RemoveGames),
    Track(TrackProcess),
    Confirm(ConfirmDialog),
    KeyQr(KeyQrDialog),
}

impl Dialog {
    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        match self {
            Self::Session(dialog) => dialog.show(ctx, shared),
            Self::Remove(dialog) => dialog.show(ctx, shared),
            Self::Track(dialog) => dialog.show(ctx, shared),
            Self::Confirm(dialog) => dialog.show(ctx, shared),
            Self::KeyQr(dialog) => dialog.show(ctx),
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
    pub entries: Vec<crate::picker::PickerEntry>,
    pub search: String,
    /// The program path of the selected row.
    pub selected: Option<String>,
    pub display: String,
    pub folder_path: String,
    pub folder_note: String,
    pub error: String,
    pub hidden: usize,
    pub loading: bool,
    loader: Option<Receiver<crate::picker::PickerList>>,
    pub open: bool,
}

impl TrackProcess {
    /// Start the read on a worker thread. The list arrives on a later frame.
    pub fn new(folders: Vec<String>) -> Self {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::picker::load(&folders));
        });
        Self {
            entries: Vec::new(),
            search: String::new(),
            selected: None,
            display: String::new(),
            folder_path: String::new(),
            folder_note: String::new(),
            error: String::new(),
            hidden: 0,
            loading: true,
            loader: Some(receiver),
            open: true,
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(receiver) = self.loader.take() else {
            return;
        };
        match receiver.try_recv() {
            Ok(list) => {
                self.entries = list.entries;
                self.hidden = list.hidden;
                self.loading = false;
            }
            Err(TryRecvError::Empty) => {
                self.loader = Some(receiver);
                ctx.request_repaint_after(Duration::from_millis(120));
            }
            Err(TryRecvError::Disconnected) => self.loading = false,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        self.poll(ctx);
        let mut keep = self.open;
        let mut window_open = self.open;
        let mut add = false;
        let mut add_folder = false;
        let mut choose_folder = false;
        window("Add a game")
            .default_width(560.0)
            .max_width(560.0)
            .open(&mut window_open)
            .show(ctx, |ui| {
                ui.label(muted("Pick the game's own .exe, not a launcher. If the scan missed it, add its folder below."));
                ui.add_space(8.0);
                ui.label(RichText::new("Game folder").color(muted_color()).size(11.0));
                ui.horizontal(|ui| {
                    // Leave room for the button so the field and the button stay
                    // on one line at the 560 px window width.
                    ui.add(
                        TextEdit::singleline(&mut self.folder_path)
                            .hint_text("Paste a folder path, or browse")
                            .desired_width((ui.available_width() - 88.0).max(140.0)),
                    );
                    if ui.button("Browse…").clicked() {
                        choose_folder = true;
                    }
                });
                if !self.folder_path.trim().is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(truncate(self.folder_path.trim(), 64))
                                .font(mono(9.0))
                                .color(muted_color()),
                        )
                        .truncate(),
                    );
                }
                ui.horizontal(|ui| {
                    if ui.button("Add folder").clicked() {
                        add_folder = true;
                    }
                });
                if !self.folder_note.is_empty() {
                    ui.label(
                        RichText::new(&self.folder_note)
                            .color(muted_color())
                            .size(10.0),
                    );
                }
                ui.separator();
                ui.label(muted("Or pick a program below."));
                ui.add(
                    TextEdit::singleline(&mut self.search)
                        .hint_text("Filter installed and running programs…")
                        .desired_width(f32::INFINITY),
                );
                if self.loading {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(muted("Reading installed programs once…"));
                    });
                } else {
                    if self.hidden > 0 {
                        ui.label(
                            RichText::new(format!(
                                "{} installed or running app(s) are left out — they are not games. Settings → Titles shows why.",
                                self.hidden
                            ))
                            .color(muted_color())
                            .size(10.0),
                        );
                    }
                    ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        if self.entries.is_empty() {
                            ui.label(muted(
                                "No installed or running game is visible. Add its folder above, use Library → Scan, or start the game and open this window again.",
                            ));
                        }
                        let needle = self.search.trim().to_lowercase();
                        let config = shared.config();
                        for entry in &self.entries {
                            if config.is_app_ignored(&entry.name, &entry.path, "")
                                || config.is_app_removed(&entry.name, &entry.path, "")
                            {
                                continue;
                            }
                            if !needle.is_empty()
                                && !entry.name.to_lowercase().contains(&needle)
                                && !entry.path.to_lowercase().contains(&needle)
                            {
                                continue;
                            }
                            if ui
                                .selectable_label(
                                    self.selected.as_deref() == Some(entry.path.as_str()),
                                    format!("{}  ·  {}", entry.name, entry.path),
                                )
                                .clicked()
                            {
                                self.selected = Some(entry.path.clone());
                                if self.display.trim().is_empty() {
                                    let name = entry.name.trim();
                                    self.display = if name.to_lowercase().ends_with(".exe") {
                                        name[..name.len() - 4].to_string()
                                    } else {
                                        name.to_string()
                                    };
                                }
                            }
                        }
                    });
                }
                field(ui, "Display name", &mut self.display, "e.g. Valorant");
                if !self.error.is_empty() {
                    invalid(ui, &self.error);
                }
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!self.loading, accent_button("Track this process"))
                        .clicked()
                    {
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
        if choose_folder {
            // rfd shows the native folder dialog. It must run on the thread that
            // owns the window (macOS requires this), so it is called here, after
            // the window is painted, and not on a worker thread. The call blocks
            // the paint loop while the dialog is open; that is the normal way to
            // show a modal dialog in eframe. Cancel returns None, so the typed
            // path, the note and the error stay as they were.
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Choose the game folder")
                .pick_folder()
            {
                self.folder_path = path.to_string_lossy().to_string();
                self.folder_note.clear();
                self.error.clear();
                ctx.request_repaint();
            }
        }
        if add_folder {
            match shared.add_game_folder(&self.folder_path) {
                Ok(added) => {
                    self.folder_path = added.path.clone();
                    self.folder_note = added.message();
                    self.error.clear();
                }
                Err(err) => {
                    self.folder_note.clear();
                    self.error = err;
                }
            }
        }
        if add {
            match self.selected.as_ref() {
                Some(path) if !self.display.trim().is_empty() => {
                    match shared.add_tracked_game(path, &self.display) {
                        Ok(()) => keep = false,
                        Err(err) => self.error = err,
                    }
                }
                _ => self.error = "Pick a program and give it a display name.".into(),
            }
        }
        self.open = keep;
        keep
    }
}

// -------------------------------------------------------------------- key qr
pub struct KeyQrDialog {
    qr: Result<crate::qr::QrMatrix, String>,
    pub open: bool,
}

impl KeyQrDialog {
    pub fn new(key: &str) -> Self {
        Self {
            qr: crate::qr::login_qr(key),
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let mut keep = self.open;
        let mut window_open = self.open;
        window("Sign in on your phone")
            .default_width(360.0)
            .open(&mut window_open)
            .show(ctx, |ui| {
                match &self.qr {
                    Ok(matrix) => draw_qr(ui, matrix),
                    Err(err) => invalid(ui, err),
                }
                ui.add_space(8.0);
                ui.label(muted(
                    "Scan with your phone camera to open Game Hours and sign in to this account.",
                ));
                ui.horizontal(|ui| {
                    if ui.button("Close").clicked() {
                        keep = false;
                    }
                });
            });
        if !window_open {
            keep = false;
        }
        self.open = keep;
        keep
    }
}

fn draw_qr(ui: &mut Ui, matrix: &crate::qr::QrMatrix) {
    const QUIET: usize = 4;
    const SIZE: f32 = 264.0;
    let total = (matrix.size + QUIET * 2) as f32;
    let cell = (SIZE / total).max(1.0).floor();
    let side = cell * total;
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
        let painter = ui.painter();
        painter.rect_filled(rect, 4.0, Color32::WHITE);
        let dark = Color32::from_rgb(16, 18, 14);
        for row in 0..matrix.size {
            for col in 0..matrix.size {
                if matrix.is_dark(row, col) {
                    let x = rect.left() + (col + QUIET) as f32 * cell;
                    let y = rect.top() + (row + QUIET) as f32 * cell;
                    painter.rect_filled(
                        egui::Rect::from_min_size(
                            egui::pos2(x, y),
                            egui::vec2(cell + 0.5, cell + 0.5),
                        ),
                        0.0,
                        dark,
                    );
                }
            }
        }
    });
}

// ------------------------------------------------------------------- confirm
pub enum PendingDelete {
    Session(String),
    App {
        name: String,
        exe_path: String,
        install_dir: String,
    },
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
                PendingDelete::App {
                    name,
                    exe_path,
                    install_dir,
                } => {
                    shared.delete_app(name, exe_path, install_dir);
                }
            }
            keep = false;
        }
        self.open = keep;
        keep
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_plain_game_in_a_program_folder_is_offered() {
        let exe = r"C:\Program Files\SomeStudio\SomeGame\SomeGame.exe";
        // The picker and the library scan use the same rule.
        assert_eq!(
            crate::nongames::reason_for_install("SomeGame", "Some Studio", exe),
            None
        );
    }

    #[test]
    fn the_picker_still_refuses_known_non_games() {
        for (name, exe) in [
            ("vlc.exe", r"C:\Program Files\VideoLAN\VLC\vlc.exe"),
            (
                "AvastUI.exe",
                r"C:\Program Files\Avast Software\Avast\AvastUI.exe",
            ),
            (
                "DriverBooster.exe",
                r"C:\Program Files\IObit\Driver Booster\DriverBooster.exe",
            ),
        ] {
            assert!(
                crate::nongames::reason_for_install(name, "", exe).is_some(),
                "{name} must stay out of the picker"
            );
        }
    }
}
