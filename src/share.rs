use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ab_glyph::{FontArc, PxScale};
use chrono::{Datelike, NaiveDate};
use eframe::egui::{self, ColorImage, RichText, TextureOptions};
use image::{Rgba, RgbaImage};
use imageproc::drawing::{
    draw_filled_circle_mut, draw_filled_rect_mut, draw_text_mut, text_size,
};
use imageproc::rect::Rect as ImageRect;

use crate::aggregate::{period_bounds, records_in_period, PeriodKind};
use crate::format::fmt_duration;
use crate::shared::{session_store, Shared};
use crate::store::Session;
use crate::stores;
use crate::timeutil::{local_date, parse_iso, utcnow};
use crate::ui_theme::{accent_button, muted, section};

const WIDTH: u32 = 1200;
const HEIGHT: u32 = 630;
const BG_TOP: [u8; 3] = [24, 16, 48];
const BG_BOTTOM: [u8; 3] = [5, 3, 15];
const PANEL: [u8; 3] = [25, 19, 50];
const TEXT: [u8; 3] = [255, 255, 255];
const MUTED: [u8; 3] = [156, 163, 175];
const ACCENT: [u8; 3] = [167, 139, 250];
const ACCENT_STRONG: [u8; 3] = [109, 74, 255];
const OK: [u8; 3] = [74, 222, 128];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareRange {
    All,
    Week,
    Month,
    Year,
    Custom,
}

impl ShareRange {
    pub fn label(self) -> &'static str {
        match self {
            ShareRange::All => "All time",
            ShareRange::Week => "This week",
            ShareRange::Month => "This month",
            ShareRange::Year => "This year",
            ShareRange::Custom => "Custom month",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ShareFilter {
    pub range: ShareRange,
    pub game: Option<String>,
    pub store: Option<String>,
    pub custom_year: i32,
    pub custom_month: u32,
}

impl Default for ShareFilter {
    fn default() -> Self {
        let today = local_date(utcnow());
        Self {
            range: ShareRange::Month,
            game: None,
            store: None,
            custom_year: today.year(),
            custom_month: today.month(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct GameShare {
    pub name: String,
    pub seconds: i64,
    pub sessions: i64,
}

#[derive(Clone, Debug)]
pub struct ShareStats {
    pub title: String,
    pub subtitle: String,
    pub total_seconds: i64,
    pub sessions: usize,
    pub games: usize,
    pub avg_per_day: i64,
    pub top_games: Vec<GameShare>,
}

pub fn build_stats(records: &[Session], filter: &ShareFilter, today: NaiveDate) -> ShareStats {
    let (start, end) = match filter.range {
        ShareRange::All => (None, None),
        ShareRange::Week => {
            let (start, end) = period_bounds(PeriodKind::Weekly, today);
            (Some(start), Some(end))
        }
        ShareRange::Month => {
            let (start, end) = period_bounds(PeriodKind::Monthly, today);
            (Some(start), Some(end))
        }
        ShareRange::Year => {
            let (start, end) = period_bounds(PeriodKind::Yearly, today);
            (Some(start), Some(end))
        }
        ShareRange::Custom => {
            let start = NaiveDate::from_ymd_opt(filter.custom_year, filter.custom_month, 1)
                .unwrap_or(today);
            let (next_year, next_month) = if start.month() == 12 {
                (start.year() + 1, 1)
            } else {
                (start.year(), start.month() + 1)
            };
            let end = NaiveDate::from_ymd_opt(next_year, next_month, 1)
                .and_then(|date| date.pred_opt())
                .unwrap_or(start);
            (Some(start), Some(end))
        }
    };

    let mut filtered = records
        .iter()
        .filter(|record| !record.deleted)
        .cloned()
        .collect::<Vec<_>>();
    if let (Some(start), Some(end)) = (start, end) {
        filtered = records_in_period(&filtered, start, end);
    }
    if let Some(game) = &filter.game {
        filtered.retain(|record| record.game.eq_ignore_ascii_case(game));
    }
    if let Some(store) = &filter.store {
        filtered.retain(|record| session_store(record).eq_ignore_ascii_case(store));
    }

    let total_seconds = filtered
        .iter()
        .map(|record| record.duration.max(0))
        .sum::<i64>();
    let sessions = filtered.len();
    let mut by_game: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    for record in &filtered {
        let entry = by_game.entry(record.game.clone()).or_insert((0, 0));
        entry.0 += record.duration.max(0);
        entry.1 += 1;
    }
    let games = by_game.len();
    let mut top_games = by_game
        .into_iter()
        .map(|(name, (seconds, sessions))| GameShare {
            name,
            seconds,
            sessions,
        })
        .collect::<Vec<_>>();
    top_games.sort_by(|a, b| b.seconds.cmp(&a.seconds).then_with(|| a.name.cmp(&b.name)));
    top_games.truncate(6);

    let days = match filter.range {
        ShareRange::All => {
            let first = filtered
                .iter()
                .filter_map(|record| parse_iso(&record.start))
                .map(local_date)
                .min();
            first
                .map(|first| (today - first).num_days() + 1)
                .unwrap_or(1)
                .max(1)
        }
        _ => start
            .zip(end)
            .map(|(start, end)| (end - start).num_days() + 1)
            .unwrap_or(1)
            .max(1),
    };
    let avg_per_day = total_seconds / days;

    let title = match filter.range {
        ShareRange::All => "All time".to_string(),
        ShareRange::Week => "This week".to_string(),
        ShareRange::Month => today.format("%B %Y").to_string(),
        ShareRange::Year => today.format("%Y").to_string(),
        ShareRange::Custom => NaiveDate::from_ymd_opt(filter.custom_year, filter.custom_month, 1)
            .map(|date| date.format("%B %Y").to_string())
            .unwrap_or_else(|| "Custom month".into()),
    };
    let mut subtitle = vec![title.clone()];
    if let Some(game) = &filter.game {
        subtitle.push(game.clone());
    }
    if let Some(store) = &filter.store {
        subtitle.push(store.clone());
    }

    ShareStats {
        title,
        subtitle: subtitle.join(" · "),
        total_seconds,
        sessions,
        games,
        avg_per_day,
        top_games,
    }
}

pub fn summary_text(stats: &ShareStats) -> String {
    let mut lines = vec![
        format!("Game Hours — {}", stats.title),
        format!(
            "{} across {} session{} · {} game{}",
            fmt_duration(stats.total_seconds, false),
            stats.sessions,
            if stats.sessions == 1 { "" } else { "s" },
            stats.games,
            if stats.games == 1 { "" } else { "s" }
        ),
    ];
    if !stats.top_games.is_empty() {
        let top = stats
            .top_games
            .iter()
            .take(3)
            .map(|game| game.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(format!("Top: {top}"));
    }
    lines.push("Tracked locally with Game Hours".into());
    lines.join("\n")
}

// -------------------------------------------------------------------- image
fn color(rgb: [u8; 3]) -> Rgba<u8> {
    Rgba([rgb[0], rgb[1], rgb[2], 255])
}

struct Fonts {
    bold: Option<FontArc>,
    regular: Option<FontArc>,
}

impl Fonts {
    fn load() -> Self {
        Self {
            bold: load_font(true),
            regular: load_font(false),
        }
    }
}

fn load_font(bold: bool) -> Option<FontArc> {
    let candidates = if bold {
        [
            r"C:\Windows\Fonts\seguisb.ttf",
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\arialbd.ttf",
        ]
    } else {
        [
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
            r"C:\Windows\Fonts\segoeui.ttf",
        ]
    };
    for path in candidates {
        if let Ok(data) = fs::read(path) {
            if let Ok(font) = FontArc::try_from_vec(data) {
                return Some(font);
            }
        }
    }
    None
}

fn text_width(font: &FontArc, size: f32, text: &str) -> u32 {
    text_size(PxScale::from(size), font, text).0
}

fn fit_text(font: &FontArc, size: f32, max_width: u32, text: &str) -> String {
    if text_width(font, size, text) <= max_width {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let candidate = format!("{out}{ch}…");
        if text_width(font, size, &candidate) > max_width {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

fn draw_text(
    image: &mut RgbaImage,
    font: Option<&FontArc>,
    size: f32,
    x: i32,
    y: i32,
    rgb: [u8; 3],
    text: &str,
) {
    if let Some(font) = font {
        draw_text_mut(image, color(rgb), x, y, PxScale::from(size), font, text);
    }
}

fn gradient() -> RgbaImage {
    let mut image = RgbaImage::new(WIDTH, HEIGHT);
    for y in 0..HEIGHT {
        let t = y as f32 / HEIGHT as f32;
        let row = [
            (BG_TOP[0] as f32 + (BG_BOTTOM[0] as f32 - BG_TOP[0] as f32) * t) as u8,
            (BG_TOP[1] as f32 + (BG_BOTTOM[1] as f32 - BG_TOP[1] as f32) * t) as u8,
            (BG_TOP[2] as f32 + (BG_BOTTOM[2] as f32 - BG_TOP[2] as f32) * t) as u8,
        ];
        for x in 0..WIDTH {
            image.put_pixel(x, y, color(row));
        }
    }
    image
}

pub fn render(stats: &ShareStats) -> RgbaImage {
    let fonts = Fonts::load();
    let mut image = gradient();
    draw_filled_circle_mut(&mut image, (1120, -40), 250, color([39, 26, 78]));
    draw_filled_circle_mut(&mut image, (1160, 120), 130, color([52, 33, 96]));

    draw_text(&mut image, fonts.bold.as_ref(), 20.0, 64, 46, ACCENT, "GAME HOURS");
    draw_text(&mut image, fonts.bold.as_ref(), 44.0, 64, 78, TEXT, &stats.title);
    draw_text(&mut image, fonts.regular.as_ref(), 20.0, 64, 142, MUTED, &stats.subtitle);

    let margin = 64;
    let gap = 24;
    let card_y = 196;
    let card_h = 112;
    let card_w = (WIDTH - margin * 2 - gap * 2) / 3;
    let cards = [
        ("TIME PLAYED", fmt_duration(stats.total_seconds, false), format!("{} per day", fmt_duration(stats.avg_per_day, false))),
        ("SESSIONS", stats.sessions.to_string(), format!("{} game{}", stats.games, if stats.games == 1 { "" } else { "s" })),
        ("TOP GAME", stats.top_games.first().map(|game| game.name.clone()).unwrap_or_else(|| "—".into()), stats.top_games.first().map(|game| fmt_duration(game.seconds, false)).unwrap_or_else(|| "No sessions".into())),
    ];
    for (index, (label, value, note)) in cards.iter().enumerate() {
        let x = margin + index as u32 * (card_w + gap);
        draw_filled_rect_mut(
            &mut image,
            ImageRect::at(x as i32, card_y).of_size(card_w, card_h),
            color(PANEL),
        );
        draw_filled_rect_mut(
            &mut image,
            ImageRect::at(x as i32, card_y).of_size(card_w, 4),
            color(ACCENT_STRONG),
        );
        draw_text(&mut image, fonts.bold.as_ref(), 13.0, x as i32 + 20, card_y + 18, MUTED, label);
        let value = fonts
            .bold
            .as_ref()
            .map(|font| fit_text(font, 30.0, card_w - 40, value))
            .unwrap_or_else(|| value.clone());
        draw_text(&mut image, fonts.bold.as_ref(), 30.0, x as i32 + 20, card_y + 44, TEXT, &value);
        let note = fonts
            .regular
            .as_ref()
            .map(|font| fit_text(font, 14.0, card_w - 40, note))
            .unwrap_or_else(|| note.clone());
        draw_text(&mut image, fonts.regular.as_ref(), 14.0, x as i32 + 20, card_y + 84, MUTED, &note);
    }

    let panel_y = 340;
    draw_filled_rect_mut(
        &mut image,
        ImageRect::at(margin as i32, panel_y).of_size(WIDTH - margin * 2, 220),
        color(PANEL),
    );
    draw_text(&mut image, fonts.bold.as_ref(), 14.0, margin as i32 + 20, panel_y + 18, MUTED, "TOP GAMES");
    if stats.top_games.is_empty() {
        draw_text(&mut image, fonts.regular.as_ref(), 20.0, margin as i32 + 20, panel_y + 70, MUTED, "No sessions match these filters");
    } else {
        let max = stats
            .top_games
            .iter()
            .map(|game| game.seconds)
            .max()
            .unwrap_or(1)
            .max(1);
        for (index, game) in stats.top_games.iter().take(5).enumerate() {
            let y = panel_y + 56 + index as i32 * 32;
            let name = fonts
                .regular
                .as_ref()
                .map(|font| fit_text(font, 17.0, 380, &game.name))
                .unwrap_or_else(|| game.name.clone());
            draw_text(&mut image, fonts.regular.as_ref(), 17.0, margin as i32 + 20, y, TEXT, &name);
            let bar_x = 560;
            let bar_w = 360;
            draw_filled_rect_mut(
                &mut image,
                ImageRect::at(bar_x, y + 4).of_size(bar_w, 10),
                color([46, 37, 82]),
            );
            let filled = (game.seconds as f32 / max as f32 * bar_w as f32).max(4.0) as u32;
            draw_filled_rect_mut(
                &mut image,
                ImageRect::at(bar_x, y + 4).of_size(filled.min(bar_w), 10),
                color(ACCENT),
            );
            draw_text(
                &mut image,
                fonts.bold.as_ref(),
                15.0,
                950,
                y,
                OK,
                &fmt_duration(game.seconds, false),
            );
        }
    }

    draw_text(
        &mut image,
        fonts.regular.as_ref(),
        14.0,
        64,
        592,
        MUTED,
        &format!(
            "Generated {} · local data only · Game Hours",
            chrono::Local::now().format("%Y-%m-%d %H:%M")
        ),
    );
    image
}

// ------------------------------------------------------------------- dialog
pub struct ShareDialog {
    pub open: bool,
    pub filter: ShareFilter,
    pub games: Vec<String>,
    pub stats: ShareStats,
    pub image: RgbaImage,
    pub texture: Option<egui::TextureHandle>,
    pub summary: String,
    pub message: String,
}

impl ShareDialog {
    pub fn new(shared: &Arc<Shared>) -> Self {
        let records = shared.included_sessions();
        let filter = ShareFilter::default();
        let stats = build_stats(&records, &filter, local_date(utcnow()));
        let image = render(&stats);
        let summary = summary_text(&stats);
        let mut games = records
            .iter()
            .map(|record| record.game.clone())
            .collect::<Vec<_>>();
        games.sort();
        games.dedup();
        Self {
            open: true,
            filter,
            games,
            stats,
            image,
            texture: None,
            summary,
            message: String::new(),
        }
    }

    fn rebuild(&mut self, records: &[Session]) {
        self.stats = build_stats(records, &self.filter, local_date(utcnow()));
        self.summary = summary_text(&self.stats);
        self.image = render(&self.stats);
        self.texture = None;
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut window_open = self.open;
        let mut changed = false;
        egui::Window::new("Share summary")
            .collapsible(false)
            .resizable(true)
            .default_width(780.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .open(&mut window_open)
            .show(ctx, |ui| {
                section(ui, "Filters");
                ui.horizontal_wrapped(|ui| {
                    ui.label("Period");
                    egui::ComboBox::from_id_salt("share-range")
                        .selected_text(self.filter.range.label())
                        .show_ui(ui, |ui| {
                            for range in [
                                ShareRange::All,
                                ShareRange::Week,
                                ShareRange::Month,
                                ShareRange::Year,
                                ShareRange::Custom,
                            ] {
                                if ui
                                    .selectable_label(self.filter.range == range, range.label())
                                    .clicked()
                                {
                                    self.filter.range = range;
                                    changed = true;
                                }
                            }
                        });
                    if self.filter.range == ShareRange::Custom {
                        ui.label("Year");
                        changed |= ui
                            .add(
                                egui::DragValue::new(&mut self.filter.custom_year)
                                    .range(2000..=2100),
                            )
                            .changed();
                        ui.label("Month");
                        changed |= ui
                            .add(
                                egui::DragValue::new(&mut self.filter.custom_month).range(1..=12),
                            )
                            .changed();
                    }
                    ui.label("Game");
                    let game_label = self
                        .filter
                        .game
                        .clone()
                        .unwrap_or_else(|| "All games".into());
                    egui::ComboBox::from_id_salt("share-game")
                        .selected_text(game_label)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(self.filter.game.is_none(), "All games")
                                .clicked()
                            {
                                self.filter.game = None;
                                changed = true;
                            }
                            for game in &self.games {
                                if ui
                                    .selectable_label(
                                        self.filter.game.as_deref() == Some(game.as_str()),
                                        game,
                                    )
                                    .clicked()
                                {
                                    self.filter.game = Some(game.clone());
                                    changed = true;
                                }
                            }
                        });
                    ui.label("Operator");
                    let store_label = self
                        .filter
                        .store
                        .clone()
                        .unwrap_or_else(|| "All operators".into());
                    egui::ComboBox::from_id_salt("share-store")
                        .selected_text(store_label)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(self.filter.store.is_none(), "All operators")
                                .clicked()
                            {
                                self.filter.store = None;
                                changed = true;
                            }
                            for store in stores::ALL {
                                if ui
                                    .selectable_label(
                                        self.filter.store.as_deref() == Some(store),
                                        store,
                                    )
                                    .clicked()
                                {
                                    self.filter.store = Some(store.to_string());
                                    changed = true;
                                }
                            }
                        });
                });
                if changed {
                    self.rebuild(&shared.included_sessions());
                }
                ui.add_space(8.0);
                let texture = self.texture.get_or_insert_with(|| {
                    let color = ColorImage::from_rgba_unmultiplied(
                        [self.image.width() as usize, self.image.height() as usize],
                        self.image.as_raw(),
                    );
                    ctx.load_texture("share-summary", color, TextureOptions::LINEAR)
                });
                let width = ui.available_width().min(720.0);
                let height = width * texture.size()[1] as f32 / texture.size()[0] as f32;
                ui.add(
                    egui::Image::new(&*texture)
                        .fit_to_exact_size(egui::vec2(width, height)),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.add(accent_button("Copy image")).clicked() {
                        self.message = match copy_image(&self.image) {
                            Ok(()) => "Image copied — paste it into WhatsApp or any app.".into(),
                            Err(err) => format!("Could not copy image: {err}"),
                        };
                    }
                    if ui.button("Save PNG").clicked() {
                        match save_png(&self.image, &shared.paths.root) {
                            Some(Ok(path)) => {
                                self.message = format!("Saved to {}", path.display())
                            }
                            Some(Err(err)) => self.message = format!("Could not save: {err}"),
                            None => {}
                        }
                    }
                    if ui.button("WhatsApp").clicked() {
                        let copied = copy_image(&self.image);
                        let url = format!("https://wa.me/?text={}", url_encode(&self.summary));
                        let _ = open::that(url);
                        self.message = if copied.is_ok() {
                            "Image copied — paste it into the WhatsApp chat.".into()
                        } else {
                            "WhatsApp opened with the summary text.".into()
                        };
                    }
                    if ui.button("Copy summary").clicked() {
                        self.message = match arboard::Clipboard::new()
                            .and_then(|mut clipboard| clipboard.set_text(self.summary.clone()))
                        {
                            Ok(()) => "Summary text copied.".into(),
                            Err(err) => format!("Could not copy text: {err}"),
                        };
                    }
                });
                if !self.message.is_empty() {
                    ui.label(RichText::new(&self.message).color(crate::ui_theme::accent()).size(11.0));
                }
                ui.label(muted("The image is generated locally from your sessions. Attach it anywhere that accepts images."));
            });
        if !window_open {
            keep = false;
        }
        self.open = keep;
        keep
    }
}

fn copy_image(image: &RgbaImage) -> Result<(), String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|err| err.to_string())?;
    clipboard
        .set_image(arboard::ImageData {
            width: image.width() as usize,
            height: image.height() as usize,
            bytes: Cow::Owned(image.as_raw().clone()),
        })
        .map_err(|err| err.to_string())
}

fn save_png(image: &RgbaImage, root: &Path) -> Option<Result<PathBuf, String>> {
    let dir = root.join("exports");
    let _ = fs::create_dir_all(&dir);
    let name = format!("GameHours-{}.png", chrono::Local::now().format("%Y%m%d-%H%M%S"));
    let path = rfd::FileDialog::new()
        .set_directory(&dir)
        .set_file_name(name)
        .add_filter("PNG", &["png"])
        .save_file()?;
    Some(image.save(&path).map(|_| path).map_err(|err| err.to_string()))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_by_game_and_operator() {
        let records = vec![
            Session {
                id: "1".into(),
                game: "Hades".into(),
                start: "2026-12-01T10:00:00Z".into(),
                end: "2026-12-01T11:00:00Z".into(),
                duration: 3600,
                deleted: false,
                extra: serde_json::Map::new(),
            },
            Session {
                id: "2".into(),
                game: "Celeste".into(),
                start: "2026-12-02T10:00:00Z".into(),
                end: "2026-12-02T12:00:00Z".into(),
                duration: 7200,
                deleted: false,
                extra: serde_json::Map::from_iter([(
                    "store".to_string(),
                    serde_json::Value::String("Epic".into()),
                )]),
            },
        ];
        let today = NaiveDate::from_ymd_opt(2026, 12, 9).expect("date");
        let all = ShareFilter {
            range: ShareRange::All,
            ..ShareFilter::default()
        };
        let stats = build_stats(&records, &all, today);
        assert_eq!(stats.sessions, 2);
        assert_eq!(stats.games, 2);
        assert_eq!(stats.total_seconds, 10800);
        assert_eq!(stats.top_games[0].name, "Celeste");

        let only_epic = ShareFilter {
            store: Some("Epic".into()),
            ..all.clone()
        };
        let stats = build_stats(&records, &only_epic, today);
        assert_eq!(stats.sessions, 1);
        assert_eq!(stats.total_seconds, 7200);
        assert_eq!(stats.top_games[0].name, "Celeste");

        let only_hades = ShareFilter {
            game: Some("Hades".into()),
            ..all
        };
        let stats = build_stats(&records, &only_hades, today);
        assert_eq!(stats.sessions, 1);
        assert_eq!(stats.total_seconds, 3600);
    }

    #[test]
    fn renders_summary_image() {
        let records = vec![Session {
            id: "1".into(),
            game: "Hades".into(),
            start: "2026-12-01T10:00:00Z".into(),
            end: "2026-12-01T11:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: serde_json::Map::new(),
        }];
        let stats = build_stats(
            &records,
            &ShareFilter {
                range: ShareRange::All,
                ..ShareFilter::default()
            },
            NaiveDate::from_ymd_opt(2026, 12, 9).expect("date"),
        );
        let image = render(&stats);
        assert_eq!(image.width(), WIDTH);
        assert_eq!(image.height(), HEIGHT);
        assert!(image.pixels().any(|pixel| pixel.0[3] == 255));
    }

    #[test]
    fn dialog_builds_from_local_store() {
        let root = std::env::temp_dir().join(format!("gh-share-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let paths = crate::config::AppPaths { root: root.clone() };
        let store = crate::store::SessionStore::load(root.join("sessions.json"));
        let shared = Shared::new(
            paths,
            crate::config::Config::default(),
            crate::config::GameList::default(),
            store,
        );
        let dialog = ShareDialog::new(&shared);
        assert_eq!(dialog.image.width(), WIDTH);
        assert!(dialog.games.is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn dialog_ui_builds() {
        let root = std::env::temp_dir().join(format!("gh-share-ui-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let paths = crate::config::AppPaths { root: root.clone() };
        let store = crate::store::SessionStore::load(root.join("sessions.json"));
        let shared = Shared::new(
            paths,
            crate::config::Config::default(),
            crate::config::GameList::default(),
            store,
        );
        let mut dialog = ShareDialog::new(&shared);
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            dialog.show(ctx, &shared);
        });
        assert!(dialog.open);
        let _ = std::fs::remove_dir_all(root);
    }
}