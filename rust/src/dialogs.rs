use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;

use chrono::{Datelike, NaiveDateTime};
use eframe::egui::{self, Align2, ComboBox, RichText, ScrollArea, TextEdit, Ui};
use image::RgbaImage;

use crate::cards::{self, ShareRange};
use crate::config::Config;
use crate::library::{
    as_list, normalize_date, pick_game, status_label, Game, ListEntry, ShelfList, MOODS, PLATFORMS,
    STATUSES,
};
use crate::shared::Shared;
use crate::steam;
use crate::steamstore;
use crate::store::Session;
use crate::timeutil::{format_iso, local_naive, local_to_utc, parse_iso, utcnow};
use crate::ui_images::ImageCache;
use crate::ui_theme::{
    accent, accent_button, bad, card_frame, initials, muted, muted_color, placeholder_color,
    section, text_color,
};

pub enum Dialog {
    Game(GameEditor),
    Manual(ManualEditor),
    Session(SessionEditor),
    Pick(PickEditor),
    Wrapped(WrappedView),
    Profile(ProfileView),
    List(ListEditor),
    Steam(SteamImport),
    Discover(DiscoverDialog),
    Remove(RemoveGames),
    Track(TrackProcess),
    Settings(SettingsDialog),
    Share(ShareDialog),
    Confirm(ConfirmDialog),
}

impl Dialog {
    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>, covers: &mut ImageCache) -> bool {
        match self {
            Self::Game(dialog) => dialog.show(ctx, shared, covers),
            Self::Manual(dialog) => dialog.show(ctx, shared),
            Self::Session(dialog) => dialog.show(ctx, shared),
            Self::Pick(dialog) => dialog.show(ctx, shared, covers),
            Self::Wrapped(dialog) => dialog.show(ctx, shared, covers),
            Self::Profile(dialog) => dialog.show(ctx, shared, covers),
            Self::List(dialog) => dialog.show(ctx, shared),
            Self::Steam(dialog) => dialog.show(ctx, shared),
            Self::Discover(dialog) => dialog.show(ctx, shared, covers),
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
    for format in ["%Y-%m-%d %H:%M", "%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M", "%Y-%m-%dT%H:%M:%S"] {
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

fn status_combo(ui: &mut Ui, status: &mut String) {
    ComboBox::from_id_salt("status")
        .selected_text(status_label(status))
        .show_ui(ui, |ui| {
            for (key, label) in STATUSES {
                ui.selectable_value(status, key.to_string(), label);
            }
        });
}

fn rating_combo(ui: &mut Ui, rating: &mut f64) {
    let labels = ["Not rated", "½", "★", "★½", "★★", "★★½", "★★★", "★★★½", "★★★★", "★★★★½", "★★★★★"];
    ComboBox::from_id_salt("rating")
        .selected_text(labels[(normalize_rating_index(*rating)).min(10)])
        .show_ui(ui, |ui| {
            for (index, label) in labels.iter().enumerate() {
                let value = index as f64 * 0.5;
                ui.selectable_value(rating, value, *label);
            }
        });
}

fn normalize_rating_index(rating: f64) -> usize {
    (rating.clamp(0.0, 5.0) * 2.0).round() as usize
}

fn invalid(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(bad()).size(11.0));
}

fn save_row(ui: &mut Ui, save_text: &str, save: &mut bool, cancel: &mut bool) {
    ui.horizontal(|ui| {
        if ui.add(accent_button(save_text)).clicked() {
            *save = true;
        }
        if ui.button("Cancel").clicked() {
            *cancel = true;
        }
    });
}

// ------------------------------------------------------------- game editor
pub struct GameEditor {
    pub draft: Game,
    pub is_new: bool,
    pub genres: String,
    pub tags: String,
    pub moods: String,
    pub released: String,
    pub error: String,
    pub fetching: bool,
    pub fetch_rx: Option<Receiver<Option<steamstore::Details>>>,
    pub cover_path: String,
    pub open: bool,
}

impl GameEditor {
    pub fn new(game: Option<Game>) -> Self {
        let is_new = game.is_none();
        let draft = game.unwrap_or_else(|| {
            let mut game = Game::default();
            game.added = crate::store::now_iso();
            game.updated = game.added.clone();
            game
        });
        Self {
            genres: draft.genres.join(", "),
            tags: draft.tags.join(", "),
            moods: draft.mood_tags.join(", "),
            released: draft.released.clone(),
            cover_path: draft.cover.clone(),
            draft,
            is_new,
            error: String::new(),
            fetching: false,
            fetch_rx: None,
            open: true,
        }
    }

    fn poll_fetch(&mut self) {
        let Some(rx) = self.fetch_rx.take() else { return };
        match rx.try_recv() {
            Ok(result) => {
                self.fetching = false;
                if let Some(info) = result {
                    self.draft.steam_appid = info.appid;
                    if self.draft.name.trim().is_empty() {
                        self.draft.name = info.name;
                    }
                    if !info.cover.is_empty() {
                        self.cover_path = info.cover;
                    }
                    if self.draft.genres.is_empty() {
                        self.genres = info.genres.join(", ");
                    }
                    if self.draft.year.is_none() && !info.year.is_empty() {
                        self.draft.year = info.year.parse().ok();
                    }
                    if self.released.is_empty() {
                        self.released = info.released;
                    }
                    if self.draft.notes.trim().is_empty() {
                        self.draft.notes = info.description;
                    }
                } else {
                    self.error = "Steam did not return a game for that name.".into();
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                self.fetch_rx = Some(rx);
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.fetching = false;
            }
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>, covers: &mut ImageCache) -> bool {
        self.poll_fetch();
        let mut keep = self.open;
        let mut save = false;
        let mut cancel = false;
        window(if self.is_new { "Add a game" } else { "Edit game" })
            .open(&mut keep)
            .show(ctx, |ui| {
                ui.label(RichText::new("A status, a half-star rating and a verdict. Everything except the name is optional.").color(muted_color()).size(11.0));
                ScrollArea::vertical().max_height(560.0).show(ui, |ui| {
                    field(ui, "Name", &mut self.draft.name, "e.g. Elden Ring");
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Status").color(muted_color()).size(11.0));
                            status_combo(ui, &mut self.draft.status);
                        });
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Rating").color(muted_color()).size(11.0));
                            rating_combo(ui, &mut self.draft.rating);
                        });
                    });
                    field(ui, "Verdict", &mut self.draft.verdict, "They cooked · Fine · Why does this exist");
                    ui.label(RichText::new("Review").color(muted_color()).size(11.0));
                    ui.add(TextEdit::multiline(&mut self.draft.review).desired_rows(3).desired_width(f32::INFINITY));
                    ui.checkbox(&mut self.draft.review_spoiler, "This review contains spoilers");
                    ui.checkbox(&mut self.draft.favorite, "Favourite");
                    ui.horizontal(|ui| {
                        ui.label("Platform");
                        ComboBox::from_id_salt("platform")
                            .selected_text(&self.draft.platform)
                            .show_ui(ui, |ui| {
                                for platform in PLATFORMS {
                                    ui.selectable_value(&mut self.draft.platform, platform.to_string(), platform);
                                }
                            });
                        ui.label("Store / operator");
                        ComboBox::from_id_salt("store")
                            .selected_text(&self.draft.store)
                            .show_ui(ui, |ui| {
                                for store in crate::stores::ALL {
                                    ui.selectable_value(&mut self.draft.store, store.to_string(), store);
                                }
                            });
                    });
                    field(ui, "Genres (comma separated)", &mut self.genres, "RPG, Action");
                    field(ui, "Tags", &mut self.tags, "soulslike, open world");
                    field(ui, "Moods (for Pick for me)", &mut self.moods, "focused, epic, spooky");
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            field(ui, "Pace", &mut self.draft.pace, "slow burn · steady · breakneck");
                            field(ui, "Effort", &mut self.draft.effort, "low effort · demanding");
                        });
                        ui.vertical(|ui| {
                            field(ui, "Tone", &mut self.draft.tone, "cozy · melancholic · chaotic");
                            field(ui, "Focus", &mut self.draft.focus, "story · systems · reflexes");
                        });
                    });
                    ui.horizontal(|ui| {
                        let mut year = self.draft.year.unwrap_or(0);
                        ui.label("Year");
                        if ui.add(egui::DragValue::new(&mut year).range(0..=2200)).changed() {
                            self.draft.year = if year > 0 { Some(year) } else { None };
                        }
                        ui.label("Typical session");
                        ui.add(egui::DragValue::new(&mut self.draft.session_minutes).range(0..=900).suffix(" min"));
                    });
                    field(ui, "Release date", &mut self.released, "YYYY-MM-DD (wishlist alerts)");
                    field(ui, "Steam App ID", &mut self.draft.steam_appid, "1245620");
                    ui.horizontal(|ui| {
                        ui.label("Cover");
                        ui.add(TextEdit::singleline(&mut self.cover_path).hint_text("image path or URL").desired_width(f32::INFINITY));
                        if ui.button("Browse…").clicked() {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
                                .pick_file()
                            {
                                self.cover_path = path.display().to_string();
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Fetch from Steam").clicked() {
                            let name = self.draft.name.trim().to_string();
                            let appid = self.draft.steam_appid.trim().to_string();
                            if !name.is_empty() || appid.chars().all(|c| c.is_ascii_digit()) && !appid.is_empty() {
                                let (tx, rx) = mpsc::channel();
                                self.fetch_rx = Some(rx);
                                self.fetching = true;
                                self.error.clear();
                                thread::spawn(move || {
                                    let info = if !appid.is_empty() && appid.chars().all(|c| c.is_ascii_digit()) {
                                        steamstore::details(&appid)
                                    } else {
                                        steamstore::lookup(&name)
                                    };
                                    let _ = tx.send(info);
                                });
                            }
                        }
                        if self.fetching {
                            ui.spinner();
                            ui.label(RichText::new("Fetching…").color(muted_color()));
                        }
                    });
                    ui.label(RichText::new("Notes").color(muted_color()).size(11.0));
                    ui.add(TextEdit::multiline(&mut self.draft.notes).desired_rows(2).desired_width(f32::INFINITY));
                    if !self.error.is_empty() {
                        invalid(ui, &self.error);
                    }
                });
                if !self.cover_path.is_empty() {
                    if let Some(texture) = covers.texture(ctx, &self.cover_path, &self.draft.name) {
                        ui.add(egui::Image::new(&texture).max_size(egui::vec2(72.0, 96.0)));
                    }
                }
                save_row(ui, if self.is_new { "Add game" } else { "Save game" }, &mut save, &mut cancel);
            });
        if cancel {
            keep = false;
        }
        if save {
            if self.draft.name.trim().is_empty() {
                self.error = "The game needs a name.".into();
            } else if !self.released.trim().is_empty() && normalize_date(&self.released).is_empty() {
                self.error = "Release date must be YYYY-MM-DD (or YYYY-MM).".into();
            } else {
                self.draft.genres = as_list(Some(&serde_json::Value::String(self.genres.clone())));
                self.draft.tags = as_list(Some(&serde_json::Value::String(self.tags.clone())));
                self.draft.mood_tags = as_list(Some(&serde_json::Value::String(self.moods.clone())));
                self.draft.released = normalize_date(&self.released);
                self.draft.cover = self.cover_path.clone();
                if self.is_new {
                    self.draft.added = crate::store::now_iso();
                }
                self.draft.updated = crate::store::now_iso();
                shared.upsert_game(self.draft.clone());
                keep = false;
            }
        }
        self.open = keep;
        keep
    }
}

// ------------------------------------------------------------- manual / sessions
pub struct ManualEditor {
    pub game: String,
    pub platform: String,
    pub start: String,
    pub end: String,
    pub error: String,
    pub open: bool,
}

impl ManualEditor {
    pub fn new(game: String) -> Self {
        let now = utcnow();
        Self {
            game,
            platform: "PC".into(),
            start: local_text(now - chrono::Duration::hours(1)),
            end: local_text(now),
            error: String::new(),
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut save = false;
        let mut cancel = false;
        window("Log a session").open(&mut keep).show(ctx, |ui| {
            ui.label(muted("For console games or a night the tracker missed. It joins the same ledger and charts."));
            field(ui, "Game", &mut self.game, "e.g. Elden Ring");
            ui.horizontal(|ui| {
                ui.label("Platform");
                ComboBox::from_id_salt("manual-platform")
                    .selected_text(&self.platform)
                    .show_ui(ui, |ui| {
                        for platform in PLATFORMS {
                            ui.selectable_value(&mut self.platform, platform.to_string(), platform);
                        }
                    });
            });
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
            let start = parse_local(&self.start);
            let end = parse_local(&self.end);
            match (start, end) {
                (Some(start), Some(end)) if end > start && !self.game.trim().is_empty() => {
                    shared.add_manual_session(&self.game, &format_iso(start), &format_iso(end), &self.platform);
                    keep = false;
                }
                _ => self.error = "Pick a game and make sure the end time is after the start.".into(),
            }
        }
        self.open = keep;
        keep
    }
}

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

// -------------------------------------------------------------------- picker
pub struct PickEditor {
    pub mood: String,
    pub minutes: i64,
    pub result: Option<(Game, String)>,
    pub open: bool,
}

impl PickEditor {
    pub fn new() -> Self {
        Self {
            mood: "anything".into(),
            minutes: 0,
            result: None,
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>, covers: &mut ImageCache) -> bool {
        let mut keep = self.open;
        let mut pick = false;
        window("Pick for me").open(&mut keep).show(ctx, |ui| {
            ui.label(muted("Tell it your mood and how long you have. One pick from your own backlog, not another list to scroll."));
            ui.horizontal(|ui| {
                ComboBox::from_id_salt("pick-mood")
                    .selected_text(
                        MOODS.iter()
                            .find(|(key, _)| *key == self.mood.as_str())
                            .map(|(_, label)| *label)
                            .unwrap_or("Anything"),
                    )
                    .show_ui(ui, |ui| {
                        for (key, label) in MOODS {
                            ui.selectable_value(&mut self.mood, key.to_string(), label);
                        }
                    });
                ComboBox::from_id_salt("pick-time")
                    .selected_text(match self.minutes {
                        0 => "Any amount of time",
                        15 => "15 minutes",
                        30 => "30 minutes",
                        60 => "1 hour",
                        120 => "2 hours",
                        180 => "3 hours",
                        _ => "The whole evening",
                    })
                    .show_ui(ui, |ui| {
                        for (minutes, label) in [(0, "Any amount of time"), (15, "15 minutes"), (30, "30 minutes"), (60, "1 hour"), (120, "2 hours"), (180, "3 hours"), (300, "The whole evening")] {
                            ui.selectable_value(&mut self.minutes, minutes, label);
                        }
                    });
                if ui.add(accent_button("Pick a game")).clicked() {
                    pick = true;
                }
            });
            if let Some((game, reason)) = &self.result {
                ui.add_space(6.0);
                card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let cover = game.cover_url().unwrap_or_default();
                        if let Some(texture) = covers.texture(ctx, &cover, &game.name) {
                            ui.add(egui::Image::new(&texture).max_size(egui::vec2(96.0, 128.0)));
                        } else {
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(96.0, 128.0), egui::Sense::hover());
                            ui.painter().rect_filled(rect, 10.0, placeholder_color(&game.name));
                            ui.painter().text(rect.center(), Align2::CENTER_CENTER, initials(&game.name), egui::FontId::proportional(26.0), text_color());
                        }
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&game.name).size(20.0).strong());
                            let mut meta = vec![status_label(&game.status).to_string()];
                            if !game.genres.is_empty() {
                                meta.push(game.genres.join(", "));
                            }
                            if let Some(year) = game.year {
                                meta.push(year.to_string());
                            }
                            meta.push(game.platform.clone());
                            ui.label(RichText::new(meta.join(" · ")).color(muted_color()).size(11.0));
                            ui.label(RichText::new(reason).color(accent()).size(12.0));
                            ui.horizontal(|ui| {
                                if ui.button("Mark as playing").clicked() {
                                    shared.set_status(&game.id, "playing");
                                }
                                if ui.button("Pick again").clicked() {
                                    pick = true;
                                }
                            });
                        });
                    });
                });
            } else if !pick {
                ui.label(muted("Press Pick a game."));
            }
        });
        if pick {
            let (game, reason) = pick_game(&shared.games(), &shared.included_sessions(), &self.mood, self.minutes);
            self.result = game.map(|game| (game, reason));
        }
        self.open = keep;
        keep
    }
}

// ------------------------------------------------------------------ wrapped
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RecapMode {
    Month,
    Year,
}

pub struct WrappedView {
    pub mode: RecapMode,
    pub year: i32,
    pub month: u32,
    pub image: Option<RgbaImage>,
    pub texture: Option<egui::TextureHandle>,
    pub summary: String,
    pub open: bool,
}

impl WrappedView {
    pub fn new(mode: RecapMode) -> Self {
        let now = local_naive(utcnow());
        Self {
            mode,
            year: now.year(),
            month: now.month(),
            image: None,
            texture: None,
            summary: String::new(),
            open: true,
        }
    }

    fn refresh(&mut self, shared: &Arc<Shared>) {
        let records = shared.included_sessions();
        let games = shared.games();
        if self.mode == RecapMode::Month {
            let stats = cards::build_wrapped(&records, &games, self.year, self.month);
            self.summary = cards::wrapped_summary(&stats);
            self.image = Some(cards::render_wrapped(&stats));
        } else {
            let stats = cards::build_year_wrapped(&records, &games, self.year);
            self.summary = cards::year_summary(&stats);
            self.image = Some(cards::render_year(&stats));
        }
        self.texture = None;
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>, _covers: &mut ImageCache) -> bool {
        if self.image.is_none() {
            self.refresh(shared);
        }
        let mut keep = self.open;
        let mut save = false;
        let mut copy = false;
        window(if self.mode == RecapMode::Month { "Month wrapped" } else { "Year in review" })
            .open(&mut keep)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if self.mode == RecapMode::Month {
                        ComboBox::from_id_salt("wrapped-month")
                            .selected_text(format!("{} {}", month_name(self.month), self.year))
                            .show_ui(ui, |ui| {
                                let now = local_naive(utcnow());
                                for offset in 0..24 {
                                    let mut year = now.year();
                                    let mut month = now.month() as i32 - offset;
                                    while month <= 0 {
                                        month += 12;
                                        year -= 1;
                                    }
                                    let month = month as u32;
                                    if ui
                                        .selectable_label(self.month == month && self.year == year, format!("{} {}", month_name(month), year))
                                        .clicked()
                                    {
                                        self.month = month;
                                        self.year = year;
                                        self.refresh(shared);
                                    }
                                }
                            });
                    } else {
                        ComboBox::from_id_salt("wrapped-year")
                            .selected_text(self.year.to_string())
                            .show_ui(ui, |ui| {
                                let now = local_naive(utcnow()).year();
                                for year in (now - 6..=now).rev() {
                                    if ui.selectable_label(self.year == year, year.to_string()).clicked() {
                                        self.year = year;
                                        self.refresh(shared);
                                    }
                                }
                            });
                    }
                    if ui.add(accent_button("Save card…")).clicked() {
                        save = true;
                    }
                    if ui.button("Copy summary").clicked() {
                        copy = true;
                    }
                });
                if let Some(image) = &self.image {
                    if self.texture.is_none() {
                        let size = [image.width() as usize, image.height() as usize];
                        let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                        self.texture = Some(ctx.load_texture("wrapped-preview", color, egui::TextureOptions::LINEAR));
                    }
                    if let Some(texture) = &self.texture {
                        let available = ui.available_size();
                        let max = egui::vec2(available.x.min(520.0), (available.y - 80.0).max(260.0));
                        ui.add(egui::Image::new(texture).max_size(max));
                    }
                }
                ui.label(RichText::new(self.summary.replace('\n', "  ·  ")).color(muted_color()).size(11.0));
            });
        if save {
            if let Some(image) = &self.image {
                let default = if self.mode == RecapMode::Month {
                    shared.paths.exports_dir().join(format!("GameHours-Wrapped-{}-{:02}.png", self.year, self.month))
                } else {
                    shared.paths.exports_dir().join(format!("GameHours-Year-In-Review-{}.png", self.year))
                };
                if let Some(path) = rfd::FileDialog::new().add_filter("PNG", &["png"]).set_file_name(default.file_name().unwrap_or_default().to_string_lossy()).save_file() {
                    let _ = cards::save_card(image, &path);
                }
            }
        }
        if copy {
            ctx.copy_text(self.summary.clone());
        }
        self.open = keep;
        keep
    }
}

fn month_name(month: u32) -> String {
    chrono::NaiveDate::from_ymd_opt(2000, month.clamp(1, 12), 1)
        .map(|date| date.format("%B").to_string())
        .unwrap_or_default()
}

pub struct ProfileView {
    pub image: Option<RgbaImage>,
    pub texture: Option<egui::TextureHandle>,
    pub summary: String,
    pub open: bool,
}

impl ProfileView {
    pub fn new() -> Self {
        Self {
            image: None,
            texture: None,
            summary: String::new(),
            open: true,
        }
    }

    fn refresh(&mut self, shared: &Arc<Shared>) {
        let stats = cards::build_profile(&shared.included_sessions(), &shared.games());
        self.summary = cards::profile_summary(&stats);
        self.image = Some(cards::render_profile(&stats));
        self.texture = None;
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>, _covers: &mut ImageCache) -> bool {
        if self.image.is_none() {
            self.refresh(shared);
        }
        let mut keep = self.open;
        let mut save = false;
        let mut copy = false;
        window("Player card").open(&mut keep).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.add(accent_button("Save card…")).clicked() {
                    save = true;
                }
                if ui.button("Copy summary").clicked() {
                    copy = true;
                }
            });
            if let Some(image) = &self.image {
                if self.texture.is_none() {
                    let size = [image.width() as usize, image.height() as usize];
                    let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                    self.texture = Some(ctx.load_texture("profile-preview", color, egui::TextureOptions::LINEAR));
                }
                if let Some(texture) = &self.texture {
                    ui.add(egui::Image::new(texture).max_size(egui::vec2(520.0, 520.0)));
                }
            }
            ui.label(RichText::new(self.summary.replace('\n', "  ·  ")).color(muted_color()).size(11.0));
        });
        if save {
            if let Some(image) = &self.image {
                if let Some(path) = rfd::FileDialog::new().add_filter("PNG", &["png"]).set_file_name("GameHours-Player-Card.png").save_file() {
                    let _ = cards::save_card(image, &path);
                }
            }
        }
        if copy {
            ctx.copy_text(self.summary.clone());
        }
        self.open = keep;
        keep
    }
}

// --------------------------------------------------------------------- lists
pub struct ListEditor {
    pub list: ShelfList,
    pub add_game: Option<String>,
    pub open: bool,
    pub error: String,
}

impl ListEditor {
    pub fn new(list: Option<ShelfList>) -> Self {
        Self {
            list: list.unwrap_or_default(),
            add_game: None,
            open: true,
            error: String::new(),
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut save = false;
        let mut cancel = false;
        let games = shared.games();
        window(if self.list.name == "Untitled list" { "New list" } else { "Edit list" })
            .open(&mut keep)
            .show(ctx, |ui| {
                field(ui, "Name", &mut self.list.name, "Best of 2026");
                ui.checkbox(&mut self.list.ranked, "Ranked");
                ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    let mut remove = None;
                    let mut move_up = None;
                    let mut move_down = None;
                    for (index, entry) in self.list.entries.iter_mut().enumerate() {
                        let name = games.iter().find(|game| game.id == entry.game_id).map(|game| game.name.as_str()).unwrap_or("Missing game");
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{}. {}", index + 1, name)).strong());
                            if ui.small_button("↑").clicked() {
                                move_up = Some(index);
                            }
                            if ui.small_button("↓").clicked() {
                                move_down = Some(index);
                            }
                            if ui.small_button("✕").clicked() {
                                remove = Some(index);
                            }
                        });
                        ui.add(TextEdit::singleline(&mut entry.note).hint_text("note").desired_width(f32::INFINITY));
                    }
                    if let Some(index) = remove {
                        self.list.entries.remove(index);
                    }
                    if let Some(index) = move_up {
                        if index > 0 {
                            self.list.entries.swap(index, index - 1);
                        }
                    }
                    if let Some(index) = move_down {
                        if index + 1 < self.list.entries.len() {
                            self.list.entries.swap(index, index + 1);
                        }
                    }
                });
                let available = games
                    .iter()
                    .filter(|game| !self.list.entries.iter().any(|entry| entry.game_id == game.id))
                    .map(|game| (game.id.clone(), game.name.clone()))
                    .collect::<Vec<_>>();
                ComboBox::from_id_salt("list-add")
                    .selected_text(
                        self.add_game
                            .as_ref()
                            .and_then(|id| available.iter().find(|(game_id, _)| game_id == id))
                            .map(|(_, name)| name.as_str())
                            .unwrap_or("Add a game…"),
                    )
                    .show_ui(ui, |ui| {
                        for (id, name) in &available {
                            ui.selectable_value(&mut self.add_game, Some(id.clone()), name);
                        }
                    });
                if ui.button("Add selected").clicked() {
                    if let Some(id) = self.add_game.take() {
                        self.list.entries.push(ListEntry {
                            game_id: id,
                            note: String::new(),
                            extra: serde_json::Map::new(),
                        });
                    }
                }
                if !self.error.is_empty() {
                    invalid(ui, &self.error);
                }
                save_row(ui, "Save list", &mut save, &mut cancel);
            });
        if cancel {
            keep = false;
        }
        if save {
            if self.list.name.trim().is_empty() {
                self.error = "Give the list a name.".into();
            } else {
                if self.list.id.trim().is_empty() {
                    self.list.id = uuid::Uuid::new_v4().simple().to_string();
                }
                shared.save_list(self.list.clone());
                keep = false;
            }
        }
        self.open = keep;
        keep
    }
}

// --------------------------------------------------------------- steam import
struct ImportRow {
    name: String,
    appid: String,
    minutes: i64,
    on_shelf: bool,
    checked: bool,
}

pub struct SteamImport {
    rows: Vec<ImportRow>,
    pub header: String,
    pub add_status: String,
    pub open: bool,
}

impl SteamImport {
    pub fn new(shared: &Arc<Shared>) -> Self {
        let installed = steam::games(None);
        let playtime = steam::read_playtime(None);
        let existing_appids = shared
            .games()
            .into_iter()
            .map(|game| game.steam_appid)
            .filter(|appid| !appid.is_empty())
            .collect::<std::collections::HashSet<_>>();
        let existing_names = shared
            .games()
            .into_iter()
            .map(|game| game.name.to_lowercase())
            .collect::<std::collections::HashSet<_>>();
        let mut rows = installed
            .into_iter()
            .map(|game| {
                let minutes = playtime.get(&game.appid).map(|time| time.minutes).unwrap_or(0);
                let on_shelf = existing_appids.contains(&game.appid) || existing_names.contains(&game.name.to_lowercase());
                ImportRow {
                    name: game.name,
                    appid: game.appid,
                    minutes,
                    on_shelf,
                    checked: !on_shelf,
                }
            })
            .collect::<Vec<_>>();
        rows.sort_by(|a, b| b.minutes.cmp(&a.minutes).then_with(|| a.name.cmp(&b.name)));
        let header = if rows.is_empty() { "No Steam games were found on this PC.".into() } else { format!("{} installed game(s)", rows.len()) };
        Self { rows, header, add_status: "backlog".into(), open: true }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut import = false;
        let mut cancel = false;
        window("Import Steam library").open(&mut keep).show(ctx, |ui| {
            ui.label(muted("Installed Steam games and the playtime Steam already recorded. Games already on the shelf are left alone."));
            ui.label(RichText::new(&self.header).color(muted_color()).size(11.0));
            ui.horizontal(|ui| {
                if ui.button("Select all").clicked() {
                    for row in &mut self.rows {
                        if !row.on_shelf {
                            row.checked = true;
                        }
                    }
                }
                if ui.button("Clear selection").clicked() {
                    for row in &mut self.rows {
                        row.checked = false;
                    }
                }
                ui.label("Add as");
                ComboBox::from_id_salt("import-status")
                    .selected_text(self.status_label_for_import())
                    .show_ui(ui, |ui| {
                        for key in ["backlog", "playing", "played", "wishlist"] {
                            if ui.selectable_label(self.add_status == key, status_label(key)).clicked() {
                                self.add_status = key.to_string();
                            }
                        }
                    });
            });
            ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for row in &mut self.rows {
                    ui.horizontal(|ui| {
                        if row.on_shelf {
                            ui.add_enabled(false, egui::Checkbox::new(&mut row.checked, ""));
                        } else {
                            ui.checkbox(&mut row.checked, "");
                        }
                        ui.label(RichText::new(&row.name).strong());
                        ui.label(RichText::new(if row.minutes > 0 { format!("{:.1}h on Steam", row.minutes as f64 / 60.0) } else { "no playtime".into() }).color(muted_color()).size(11.0));
                        if row.on_shelf {
                            ui.label(RichText::new("already added").color(muted_color()).size(10.0));
                        }
                    });
                }
            });
            save_row(ui, "Import selected", &mut import, &mut cancel);
        });
        if cancel {
            keep = false;
        }
        if import {
            for row in &self.rows {
                if !row.checked || row.on_shelf {
                    continue;
                }
                let mut game = Game::default();
                game.name = row.name.clone();
                game.status = self.add_status.clone();
                game.platform = "PC".into();
                game.store = "Steam".into();
                game.steam_appid = row.appid.clone();
                game.steam_minutes = row.minutes;
                game.cover = steamstore::cover_url(&row.appid);
                game.source = "steam".into();
                game.added = crate::store::now_iso();
                game.updated = game.added.clone();
                shared.upsert_game(game);
            }
            keep = false;
        }
        self.open = keep;
        keep
    }

    fn status_label_for_import(&self) -> &'static str {
        match self.add_status.as_str() {
            "playing" => "Playing",
            "played" => "Played",
            "wishlist" => "Wishlist",
            _ => "Backlog",
        }
    }
}

// ------------------------------------------------------------------- discover
pub struct DiscoverDialog {
    pub search: String,
    pub hits: Vec<steamstore::SearchHit>,
    pub status: String,
    pub searching: bool,
    pub rx: Option<Receiver<Vec<steamstore::SearchHit>>>,
    pub selected: Option<String>,
    pub open: bool,
}

impl DiscoverDialog {
    pub fn new() -> Self {
        Self {
            search: String::new(),
            hits: Vec::new(),
            status: "Search the Steam Store catalogue.".into(),
            searching: false,
            rx: None,
            selected: None,
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>, covers: &mut ImageCache) -> bool {
        let mut keep = self.open;
        let mut start_search = false;
        let mut add = None;
        let mut cancel = false;
        window("Discover games").open(&mut keep).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let response = ui.add(TextEdit::singleline(&mut self.search).hint_text("Search 100,000+ games…").desired_width(420.0));
                if response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                    start_search = true;
                }
                if ui.add(accent_button("Search")).clicked() {
                    start_search = true;
                }
            });
            if let Some(rx) = &self.rx {
                if let Ok(results) = rx.try_recv() {
                    self.hits = results;
                    self.searching = false;
                    self.rx = None;
                    self.status = if self.hits.is_empty() { "No results (or Steam is unreachable).".into() } else { format!("{} result(s)", self.hits.len()) };
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(150));
                }
            }
            ui.label(RichText::new(&self.status).color(muted_color()).size(11.0));
            ScrollArea::vertical().max_height(430.0).show(ui, |ui| {
                for hit in &self.hits {
                    let selected = self.selected.as_deref() == Some(hit.appid.as_str());
                    let row = ui.horizontal(|ui| {
                        if let Some(texture) = covers.texture(ctx, &hit.cover, &hit.name) {
                            ui.add(egui::Image::new(&texture).max_size(egui::vec2(44.0, 58.0)));
                        } else {
                            let (rect, _) = ui.allocate_exact_size(egui::vec2(44.0, 58.0), egui::Sense::hover());
                            ui.painter().rect_filled(rect, 6.0, placeholder_color(&hit.name));
                            ui.painter().text(rect.center(), Align2::CENTER_CENTER, initials(&hit.name), egui::FontId::proportional(14.0), text_color());
                        }
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&hit.name).strong());
                            ui.label(RichText::new(format!("App ID {}  ·  {}", hit.appid, hit.price)).color(muted_color()).size(10.0));
                        });
                    }).response;
                    let response = ui.interact(row.rect, egui::Id::new(("discover-hit", &hit.appid)), egui::Sense::click());
                    if response.clicked() {
                        self.selected = Some(hit.appid.clone());
                    }
                    response.context_menu(|ui| {
                        if ui.button("Add to backlog").clicked() {
                            add = Some((hit.clone(), "backlog"));
                            ui.close_menu();
                        }
                        if ui.button("Add to wishlist").clicked() {
                            add = Some((hit.clone(), "wishlist"));
                            ui.close_menu();
                        }
                        if ui.button("Open Steam page").clicked() {
                            let _ = open::that(steamstore::store_page(&hit.appid));
                            ui.close_menu();
                        }
                        if ui.button("Watch trailer").clicked() {
                            if let Some(details) = steamstore::details(&hit.appid) {
                                if let Some(movie) = details.movies.first() {
                                    let url = if !movie.mp4.is_empty() { &movie.mp4 } else { &movie.webm };
                                    if !url.is_empty() {
                                        let _ = open::that(url);
                                    }
                                }
                            }
                            ui.close_menu();
                        }
                    });
                    if selected {
                        ui.painter().rect_stroke(ui.max_rect(), 6.0_f32, egui::Stroke::new(1.0_f32, accent()), egui::StrokeKind::Inside);
                    }
                }
            });
            ui.horizontal(|ui| {
                let selected = self.selected.clone().and_then(|appid| self.hits.iter().find(|hit| hit.appid == appid).cloned());
                if ui.add(accent_button("Add to backlog")).clicked() {
                    if let Some(hit) = &selected {
                        add = Some((hit.clone(), "backlog"));
                    }
                }
                if ui.button("Add to wishlist").clicked() {
                    if let Some(hit) = &selected {
                        add = Some((hit.clone(), "wishlist"));
                    }
                }
                if ui.button("Open Steam page").clicked() {
                    if let Some(hit) = &selected {
                        let _ = open::that(steamstore::store_page(&hit.appid));
                    }
                }
                if ui.button("Close").clicked() {
                    cancel = true;
                }
            });
        });
        if start_search && !self.searching {
            let term = self.search.trim().to_string();
            if !term.is_empty() {
                self.searching = true;
                let (tx, rx) = mpsc::channel();
                self.rx = Some(rx);
                thread::spawn(move || {
                    let _ = tx.send(steamstore::search(&term, 24));
                });
            }
        }
        if let Some((hit, status)) = add {
            let mut game = Game::default();
            game.name = hit.name.clone();
            game.status = status.into();
            game.platform = "PC".into();
            game.store = "Steam".into();
            game.steam_appid = hit.appid.clone();
            game.cover = hit.cover.clone();
            game.source = "steam".into();
            game.added = crate::store::now_iso();
            game.updated = game.added.clone();
            shared.upsert_game(game);
            self.status = format!("{} added to {}.", hit.name, status_label(status));
        }
        if cancel {
            keep = false;
        }
        self.open = keep;
        keep
    }
}

// ---------------------------------------------------------------- remove games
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
        window("Remove a game").open(&mut window_open).show(ctx, |ui| {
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

// ------------------------------------------------------------------- tracking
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
            .filter(|entry| !entry.exe.is_empty() && !entry.name.eq_ignore_ascii_case("gamehours.exe"))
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
        window("Track a running process").open(&mut window_open).show(ctx, |ui| {
            ui.label(muted("Pick the game's own .exe, not a launcher. Universal detection normally finds games by itself; use this only for a game it missed."));
            ui.add(TextEdit::singleline(&mut self.search).hint_text("Filter running processes…").desired_width(f32::INFINITY));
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

// -------------------------------------------------------------------- sharing
pub struct ShareDialog {
    pub range: ShareRange,
    pub custom_year: i32,
    pub custom_month: u32,
    pub game_filter: Option<String>,
    pub store_filter: Option<String>,
    pub image: Option<RgbaImage>,
    pub texture: Option<egui::TextureHandle>,
    pub summary: String,
    pub message: String,
    pub open: bool,
}

impl ShareDialog {
    pub fn new() -> Self {
        let now = local_naive(utcnow());
        Self {
            range: ShareRange::AllTime,
            custom_year: now.year(),
            custom_month: now.month(),
            game_filter: None,
            store_filter: None,
            image: None,
            texture: None,
            summary: String::new(),
            message: String::new(),
            open: true,
        }
    }

    fn refresh(&mut self, shared: &Arc<Shared>) {
        let stats = cards::build_share(
            &shared.included_sessions(),
            &shared.games(),
            self.range,
            self.custom_year,
            self.custom_month,
            self.game_filter.as_deref(),
            self.store_filter.as_deref(),
        );
        self.summary = cards::share_summary(&stats);
        self.image = Some(cards::render_share(&stats));
        self.texture = None;
    }

    fn copy_image(&self) -> Result<(), String> {
        let Some(image) = &self.image else {
            return Err("Generate a summary first.".into());
        };
        let mut clipboard = arboard::Clipboard::new().map_err(|err| err.to_string())?;
        clipboard
            .set_image(arboard::ImageData {
                width: image.width() as usize,
                height: image.height() as usize,
                bytes: std::borrow::Cow::Owned(image.as_raw().clone()),
            })
            .map_err(|err| err.to_string())
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        if self.image.is_none() {
            self.refresh(shared);
        }
        let games = shared.games();
        let mut keep = self.open;
        let mut window_open = self.open;
        let mut needs_refresh = false;
        let mut copy_image = false;
        let mut copy_summary = false;
        let mut save = false;
        let mut whatsapp = false;
        window("Share summary").open(&mut window_open).show(ctx, |ui| {
            ui.label(muted("Generate a shareable image from the local ledger. Copy the image and paste it into WhatsApp, Discord, X, a note — anywhere that accepts images."));
            ui.horizontal_wrapped(|ui| {
                ComboBox::from_id_salt("share-range")
                    .selected_text(match self.range {
                        ShareRange::AllTime => "All time",
                        ShareRange::Week => "This week",
                        ShareRange::Month => "This month",
                        ShareRange::Year => "This year",
                        ShareRange::CustomMonth => "Custom month",
                    })
                    .show_ui(ui, |ui| {
                        for (range, label) in [
                            (ShareRange::AllTime, "All time"),
                            (ShareRange::Week, "This week"),
                            (ShareRange::Month, "This month"),
                            (ShareRange::Year, "This year"),
                            (ShareRange::CustomMonth, "Custom month"),
                        ] {
                            if ui.selectable_label(self.range == range, label).clicked() {
                                self.range = range;
                                needs_refresh = true;
                            }
                        }
                    });
                if self.range == ShareRange::CustomMonth {
                    ComboBox::from_id_salt("share-month")
                        .selected_text(month_name(self.custom_month))
                        .show_ui(ui, |ui| {
                            for month in 1..=12 {
                                if ui.selectable_label(self.custom_month == month, month_name(month)).clicked() {
                                    self.custom_month = month;
                                    needs_refresh = true;
                                }
                            }
                        });
                    ComboBox::from_id_salt("share-year")
                        .selected_text(self.custom_year.to_string())
                        .show_ui(ui, |ui| {
                            let now = local_naive(utcnow()).year();
                            for year in (now - 6..=now).rev() {
                                if ui.selectable_label(self.custom_year == year, year.to_string()).clicked() {
                                    self.custom_year = year;
                                    needs_refresh = true;
                                }
                            }
                        });
                }
            });
            ui.horizontal_wrapped(|ui| {
                ComboBox::from_id_salt("share-game")
                    .selected_text(self.game_filter.as_deref().unwrap_or("All games"))
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(self.game_filter.is_none(), "All games").clicked() {
                            self.game_filter = None;
                            needs_refresh = true;
                        }
                        for game in &games {
                            let selected = self.game_filter.as_deref() == Some(game.name.as_str());
                            if ui.selectable_label(selected, &game.name).clicked() {
                                self.game_filter = Some(game.name.clone());
                                needs_refresh = true;
                            }
                        }
                    });
                ComboBox::from_id_salt("share-store")
                    .selected_text(self.store_filter.as_deref().unwrap_or("All operators"))
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(self.store_filter.is_none(), "All operators").clicked() {
                            self.store_filter = None;
                            needs_refresh = true;
                        }
                        for store in crate::stores::ALL {
                            let selected = self.store_filter.as_deref() == Some(store);
                            if ui.selectable_label(selected, store).clicked() {
                                self.store_filter = Some(store.to_string());
                                needs_refresh = true;
                            }
                        }
                    });
                if ui.add(accent_button("Generate")).clicked() {
                    needs_refresh = true;
                }
            });
            if let Some(image) = &self.image {
                if self.texture.is_none() {
                    let size = [image.width() as usize, image.height() as usize];
                    let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                    self.texture = Some(ctx.load_texture("share-preview", color, egui::TextureOptions::LINEAR));
                }
                if let Some(texture) = &self.texture {
                    let available = ui.available_size();
                    let max = egui::vec2(available.x.min(500.0), (available.y - 90.0).max(260.0));
                    ui.add(egui::Image::new(texture).max_size(max));
                }
            }
            ui.label(RichText::new(&self.summary).color(muted_color()).size(10.0));
            ui.horizontal_wrapped(|ui| {
                if ui.add(accent_button("Copy image")).clicked() {
                    copy_image = true;
                }
                if ui.button("Save PNG…").clicked() {
                    save = true;
                }
                if ui.button("WhatsApp").clicked() {
                    whatsapp = true;
                }
                if ui.button("Copy summary").clicked() {
                    copy_summary = true;
                }
                if ui.button("Open exports folder").clicked() {
                    let _ = std::fs::create_dir_all(shared.paths.exports_dir());
                    let _ = open::that(shared.paths.exports_dir());
                }
                if ui.button("Close").clicked() {
                    keep = false;
                }
            });
            if !self.message.is_empty() {
                ui.label(RichText::new(&self.message).color(accent()).size(10.0));
            }
        });
        if !window_open {
            keep = false;
        }
        if needs_refresh {
            self.refresh(shared);
        }
        if copy_image {
            self.message = match self.copy_image() {
                Ok(()) => "Image copied — paste it into WhatsApp or any app.".into(),
                Err(err) => format!("Could not copy the image: {err}"),
            };
        }
        if copy_summary {
            ctx.copy_text(self.summary.clone());
            self.message = "Summary copied to the clipboard.".into();
        }
        if save {
            if let Some(image) = &self.image {
                let default = shared
                    .paths
                    .exports_dir()
                    .join(format!("GameHours-Share-{}.png", self.range_label().replace(' ', "-")));
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("PNG", &["png"])
                    .set_file_name(default.file_name().unwrap_or_default().to_string_lossy())
                    .save_file()
                {
                    match cards::save_card(image, &path) {
                        Ok(()) => self.message = format!("Saved to {}", path.display()),
                        Err(err) => self.message = format!("Could not save: {err}"),
                    }
                }
            }
        }
        if whatsapp {
            let copied = self.copy_image();
            let url = format!("https://wa.me/?text={}", url_encode(&self.summary));
            match open::that(url) {
                Ok(()) if copied.is_ok() => {
                    self.message = "WhatsApp opened with the summary text. Paste the copied image into the chat.".into()
                }
                Ok(()) => self.message = "WhatsApp opened with the summary text.".into(),
                Err(err) => self.message = format!("Could not open WhatsApp: {err}"),
            }
        }
        self.open = keep;
        keep
    }

    fn range_label(&self) -> String {
        match self.range {
            ShareRange::AllTime => "All-time".into(),
            ShareRange::Week => "This-week".into(),
            ShareRange::Month => "This-month".into(),
            ShareRange::Year => "This-year".into(),
            ShareRange::CustomMonth => format!("{}-{:02}", self.custom_year, self.custom_month),
        }
    }
}

fn url_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

// ------------------------------------------------------------------- settings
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
                        if ui
                            .selectable_label(theme_mode == value, label)
                            .clicked()
                        {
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
            if ui.checkbox(&mut start_minimized, "Start minimized in the tray").changed() {
                shared.update_config(|config| config.start_minimized = start_minimized);
            }
            let mut notifications = config.notifications;
            if ui.checkbox(&mut notifications, "Session and wishlist notifications").changed() {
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
            ui.label(muted("Turn a store off to stop tracking it and leave its sessions out of charts, recaps and shares."));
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
            ui.label(RichText::new(shared.paths.root.display().to_string()).color(muted_color()).size(10.0));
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
    Game(String),
    List(String),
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
                PendingDelete::Game(id) => {
                    shared.remove_library_game(id);
                }
                PendingDelete::List(id) => {
                    shared.remove_list(id);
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

// -------------------------------------------------------------------- helpers
pub fn export_shelf(shared: &Arc<Shared>) {
    if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).set_file_name("game-shelf.json").save_file() {
        let text = serde_json::to_string_pretty(&shared.library.payload()).unwrap_or_default();
        let _ = std::fs::write(path, text + "\n");
    }
}

pub fn import_shelf(shared: &Arc<Shared>) {
    if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
        if let Ok(text) = std::fs::read_to_string(path) {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                let data = if value.is_array() {
                    serde_json::from_value::<crate::library::LibraryData>(serde_json::json!({"games": value, "lists": []})).unwrap_or_default()
                } else {
                    serde_json::from_value::<crate::library::LibraryData>(value).unwrap_or_default()
                };
                shared.library.merge(data);
                shared.bump();
                shared.sync.request_push();
            }
        }
    }
}

pub fn _unused_config(_config: &Config) {}
