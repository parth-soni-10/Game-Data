use super::sessions::session_range;
use super::widgets::*;
use super::*;
use crate::shared::TrackedApp;

pub(super) const LEFT_OUT_LIMIT: usize = 200;

/// The web sign-in key is masked like the web login page. Dashes stay so the
/// key groups are easy to count; every other character is a bullet.
pub(super) fn mask_key(key: &str) -> String {
    key.chars()
        .map(|ch| if ch == '-' { '-' } else { '•' })
        .collect()
}

/// Opens the native JSON file picker. rfd sets up COM on the calling thread;
/// on Windows the picker gets its own thread so an apartment model already set
/// by the window loop cannot make the dialog return as an empty pick.
pub(super) fn pick_import_file() -> Option<std::path::PathBuf> {
    let open = || {
        rfd::FileDialog::new()
            .set_title("Import sessions from JSON")
            .add_filter("JSON", &["json"])
            .pick_file()
    };
    #[cfg(target_os = "windows")]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("import-picker".into())
            .spawn(move || {
                let _ = tx.send(open());
            });
        if spawned.is_err() {
            return None;
        }
        rx.recv().ok().flatten()
    }
    #[cfg(not(target_os = "windows"))]
    {
        open()
    }
}

pub(super) fn pick_playnite_file() -> Option<std::path::PathBuf> {
    let open = || {
        rfd::FileDialog::new()
            .set_title("Import Playnite CSV export")
            .add_filter("Playnite CSV", &["csv"])
            .pick_file()
    };
    #[cfg(target_os = "windows")]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("playnite-picker".into())
            .spawn(move || {
                let _ = tx.send(open());
            });
        if spawned.is_err() {
            return None;
        }
        rx.recv().ok().flatten()
    }
    #[cfg(not(target_os = "windows"))]
    {
        open()
    }
}

/// The default key handlers in `ui.rs`: dashboard, settings, sessions search,
/// library, reload local data and quit. Shown in the Settings tests; the live
/// labels come from `hotkey::app_label` and can be rebound by the user.
#[allow(dead_code)]
pub(super) const SHORTCUTS: [(&str, &str); 6] = [
    ("Ctrl+D", "Dashboard"),
    ("Ctrl+S", "Settings"),
    ("Ctrl+F", "Sessions and search"),
    ("Ctrl+L", "Library"),
    ("Ctrl+R", "Reload local data"),
    ("Ctrl+Q", "Quit"),
];

/// The Pause tracking header: one heading on the left and a quiet state chip
/// on the right. Returns the row rect so the drifting snow can stay out of it.
pub(super) fn pause_header(ui: &mut Ui, paused: bool) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    let chip_text = pause_state_label(paused);
    let font = FontId::proportional(10.5);
    let text_w = ui
        .painter()
        .layout_no_wrap(chip_text.to_string(), font.clone(), text_color())
        .size()
        .x;
    let chip_w = text_w + 18.0;
    let chip = Rect::from_min_size(
        egui::pos2(rect.right() - chip_w, rect.center().y - 10.0),
        Vec2::new(chip_w, 20.0),
    );
    let painter = ui.painter();
    painter.text(
        egui::pos2(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        "Pause tracking",
        FontId::proportional(11.5),
        text_color(),
    );
    let fill = if paused {
        with_alpha(accent(), if crate::ui_theme::is_light() { 30 } else { 24 })
    } else {
        panel_soft()
    };
    painter.rect(
        chip,
        chip.height() * 0.5,
        fill,
        Stroke::new(1.0_f32, if paused { accent() } else { line() }),
        StrokeKind::Inside,
    );
    painter.text(
        chip.center(),
        Align2::CENTER_CENTER,
        chip_text,
        font,
        if paused { accent() } else { muted_color() },
    );
    rect
}

pub(super) fn card_heading(ui: &mut Ui, icon_name: &str, label: &str, meta: Option<&str>) {
    ui.horizontal(|ui| {
        section_icon(ui, icon_name, label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(meta) = meta {
                ui.label(
                    RichText::new(meta.to_uppercase())
                        .font(mono(10.0))
                        .color(faint_color()),
                );
            }
        });
    });
    ui.add_space(GAP_SM);
}

/// One settings row: label and note on the left, control on the right, with
/// the same height and rhythm in every card.
pub(super) fn setting_toggle(ui: &mut Ui, label: &str, note: &str, value: &mut bool) -> bool {
    let mut changed = false;
    let width = ui.available_width();
    let text_w = (width - 56.0).max(120.0);
    let row_h = if note.is_empty() { 32.0 } else { 44.0 };
    ui.horizontal(|ui| {
        ui.set_min_height(row_h);
        ui.allocate_ui_with_layout(
            Vec2::new(text_w, row_h),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(text_w);
                ui.add_space(if note.is_empty() { 7.0 } else { 3.0 });
                ui.add(
                    egui::Label::new(
                        RichText::new(label)
                            .font(FontId::proportional(12.0))
                            .color(text_color()),
                    )
                    .truncate(),
                );
                if !note.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(note)
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                        )
                        .truncate(),
                    );
                }
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if switch(ui, label, value).changed() {
                changed = true;
            }
        });
    });
    changed
}

/// Settings row with a note that wraps instead of truncating. Used where the
/// note has to stay complete at the smallest window, such as the screenshot
/// privacy note.
pub(super) fn setting_toggle_wrapped(
    ui: &mut Ui,
    label: &str,
    note: &str,
    value: &mut bool,
) -> bool {
    let mut changed = false;
    let width = ui.available_width();
    let text_w = (width - 56.0).max(120.0);
    ui.with_layout(Layout::left_to_right(Align::TOP), |ui| {
        ui.allocate_ui_with_layout(Vec2::new(text_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(text_w);
            ui.add_space(3.0);
            ui.add(
                egui::Label::new(
                    RichText::new(label)
                        .font(FontId::proportional(12.0))
                        .color(text_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_XS);
            ui.add(
                egui::Label::new(
                    RichText::new(note)
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                )
                .wrap(),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
            if switch(ui, label, value).changed() {
                changed = true;
            }
        });
    });
    changed
}

/// Human readable size for the data folder line, in binary units.
pub(super) fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = "B";
    for next in ["KB", "MB", "GB", "TB"] {
        if value < KB {
            break;
        }
        value /= KB;
        unit = next;
    }
    if value >= 100.0 {
        format!("{value:.0} {unit}")
    } else {
        format!("{value:.1} {unit}")
    }
}

/// Zoom factors the Appearance card offers. The value is clamped so text can
/// never become unreadable or oversized.
pub(super) const UI_SCALE_LEVELS: [(&str, &str, f32); 4] = [
    ("0.9", "Small", 0.9),
    ("1.0", "Normal", 1.0),
    ("1.15", "Large", 1.15),
    ("1.3", "Larger", 1.3),
];

pub(super) fn clamp_ui_scale(scale: f32) -> f32 {
    if !scale.is_finite() {
        return 1.0;
    }
    (scale.clamp(0.8, 1.5) * 100.0).round() / 100.0
}

/// Key used by the segmented control for the saved zoom factor.
pub(super) fn ui_scale_key(scale: f32) -> &'static str {
    let clamped = clamp_ui_scale(scale);
    UI_SCALE_LEVELS
        .iter()
        .min_by(|a, b| {
            (a.2 - clamped)
                .abs()
                .partial_cmp(&(b.2 - clamped).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|level| level.0)
        .unwrap_or("1.0")
}

/// Short label for a weekly goal in minutes, e.g. "5h 0m" or "45m".
pub(super) fn goal_minutes_label(minutes: u64) -> String {
    if minutes == 0 {
        return "off".into();
    }
    let hours = minutes / 60;
    let rest = minutes % 60;
    if hours == 0 {
        format!("{rest}m")
    } else {
        format!("{hours}h {rest}m")
    }
}

/// "Last played 22 Dec 2026", or "Last played: never" for an app with no
/// dated session yet. A bad date is shown as plain text, never hidden.
pub(super) fn last_played_label(last_played: Option<&str>) -> String {
    let Some(raw) = last_played.map(str::trim).filter(|value| !value.is_empty()) else {
        return "Last played: never".into();
    };
    match crate::timeutil::parse_iso(raw) {
        Some(when) => format!(
            "Last played {}",
            when.with_timezone(&chrono::Local).format("%d %b %Y")
        ),
        None => format!("Last played {raw}"),
    }
}

/// Settings uses two columns on a normal window and one column on a narrow
/// window so cards never clip. The threshold is the page width inside the
/// sidebar and page padding.
pub(super) const SETTINGS_TWO_COLUMN_MIN_WIDTH: f32 = 900.0;
pub(super) const SETTINGS_COLUMN_GAP: f32 = GAP_LG;

/// Two columns when the page has room for two readable cards, else one.
pub(super) fn settings_columns(page_width: f32) -> usize {
    if page_width >= SETTINGS_TWO_COLUMN_MIN_WIDTH {
        2
    } else {
        1
    }
}

/// Width of one card. In two-column mode each card gets half the page minus
/// the gap; in one-column mode the card fills the page.
pub(super) fn settings_card_width(page_width: f32) -> f32 {
    if settings_columns(page_width) == 2 {
        ((page_width - SETTINGS_COLUMN_GAP) * 0.5).floor()
    } else {
        page_width
    }
}

/// Short quiet state for the Pause tracking header chip.
pub(super) fn pause_state_label(paused: bool) -> &'static str {
    if paused {
        "Paused"
    } else {
        "Not paused"
    }
}

/// Plain words for the Settings privacy card, one short line each.
pub(super) const PRIVACY_URL: &str = "https://gamehours.pages.dev/privacy";
pub(super) const PRIVACY_LINES: [&str; 4] = [
    "Sessions, games and settings stay on this PC in the Game Hours data folder.",
    "Local-only mode (off by default for new installs) sends nothing to the Game Hours server when it is on. With it off, sessions go to your private web profile at app start and when a session ends. The public leaderboard shows your name and totals only if you turn it on.",
    "An update check asks GitHub, and a poster search sends the game name to Steam. Nothing else leaves this PC.",
    "Delete games in Library or remove sessions, or delete the folder in Settings → Data & maintenance. The full note is on the website privacy page.",
];

/// Case-insensitive, word-start search from the Settings search box. An empty
/// query shows every row. Every typed word must start a word in the card
/// section heading, row label, note or keyword; mid-word matches do not count.
#[derive(Clone, Debug, Default)]
pub(super) struct SettingsSearch {
    query: String,
}

const IMPORTS_SEARCH: (&[&str], &[&str]) = (
    &[
        "Game lengths & achievements",
        "Game lengths",
        "Achievements",
        "HowLongToBeat",
        "Lookup + style",
    ],
    &[
        "Game lengths & achievements",
        "Cache real HowLongToBeat lengths and poll counts and Steam achievement progress without a password or any store write. Pick one length style per game; the choice is saved in extras.json.",
        "GAME LENGTHS",
        "Game title for HowLongToBeat",
        "Look up length",
        "No length data yet. Look up a game title to read real HowLongToBeat times and poll counts. A failed lookup says why and adds nothing; missing poll counts say not checked.",
        "ACHIEVEMENTS",
        "Refresh achievements",
        "Import Steam shortcuts",
    ],
);

const EMULATORS_SEARCH: (&[&str], &[&str]) = (
    &[
        "Emulators & ROM folders",
        "Emulators",
        "ROM folders",
        "Automatic",
    ],
    &[
        "Emulators & ROM folders",
        "Supported: RetroArch, Switch (yuzu/Ryujinx), PS3 (RPCS3), PS4 (shadPS4), Xbox (xemu), Xbox 360 (Xenia), GameCube/Wii (Dolphin), PS2 (PCSX2), PSP (PPSSPP), PS1 (DuckStation), mGBA, Cemu and Citra. Discovery reads real config files and configured game folders only.",
        "No emulators or ROM folders found yet. Add the folder that holds them in Settings → Game folders, then discover again.",
        "Discover emulators & ROM folders",
    ],
);

const RECONCILE_SEARCH: (&[&str], &[&str]) = (
    &["Missed hours", "Missed-hours gaps", "Gaps", "Reconcile"],
    &[
        "Missed hours",
        "Gaps",
        "6 hours to 7 days",
        "Add the real hours, ignore, or dismiss them.",
        "Review missed hours",
        "No gaps between saved sessions are waiting. Gaps of 6 hours to 7 days appear here when the app was closed or the PC was off.",
        "GAP(S) RESOLVED",
    ],
);

const SOFTWARE_SEARCH: (&[&str], &[&str]) = (
    &["Test detection", "Detection reasons", "Software", "Reasons"],
    &[
        "Test detection",
        "See what is running now and, for each app, why it is counted or ignored from the built-in non-game rules and your own answers.",
        "non-game rules",
    ],
);

const OVERLAY_SEARCH: (&[&str], &[&str]) = (
    &["In-play overlay", "Overlay", "Windowed", "Borderless", "Always on top"],
    &[
        "Show a small overlay while tracking",
        "An always-on-top click-through window shows the current session time and today's total. It works over windowed and borderless games. Exclusive full-screen games are not supported: drawing inside them needs DirectX hooks or admin rights, which Game Hours does not use.",
        "Windowed",
    ],
);

const SAVE_PLAYTIME_SEARCH: (&[&str], &[&str]) = (
    &[
        "In-game save playtime",
        "Save file playtime",
        "Save playtime",
        "In-game time",
    ],
    &[
        "Read documented save files for in-game playtime",
        "Off by default. When on, Game Hours reads the newest save file of supported games, read-only, and shows the in-game save time next to the tracked total in the game summary. Supported: Minecraft Java statistics and Stardew Valley PC saves. Other games show not checked with a reason. Saves are never written, moved or repaired.",
        "read-only",
        "not checked",
        "Minecraft",
        "Stardew Valley",
    ],
);

impl SettingsSearch {
    pub(super) fn new(input: &str) -> Self {
        Self {
            query: input
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase(),
        }
    }

    pub(super) fn active(&self) -> bool {
        !self.query.is_empty()
    }

    fn matches(&self, terms: &[&str]) -> bool {
        let words: Vec<&str> = self
            .query
            .split(|ch: char| !ch.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        if words.is_empty() {
            return false;
        }
        let haystack = terms.join(" ").to_lowercase();
        let haystack_words: Vec<&str> = haystack
            .split(|ch: char| !ch.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        words
            .iter()
            .all(|word| haystack_words.iter().any(|part| part.starts_with(word)))
    }

    pub(super) fn row(&self, section: &[&str], terms: &[&str]) -> bool {
        if !self.active() {
            return true;
        }
        let mut all_terms = Vec::with_capacity(section.len() + terms.len());
        all_terms.extend_from_slice(section);
        all_terms.extend_from_slice(terms);
        self.matches(&all_terms)
    }
}

/// Keeps the gap before a row only when some earlier row in the same card was
/// drawn, so filtering does not leave empty bands at the top of a card.
#[derive(Default)]
pub(super) struct RowGaps {
    count: usize,
}

impl RowGaps {
    pub(super) fn gap(&mut self, ui: &mut Ui, gap: f32) {
        if self.count > 0 && gap > 0.0 {
            ui.add_space(gap);
        }
        self.count += 1;
    }
}

pub(super) fn settings_no_results_text(query: &str) -> String {
    format!("No settings match “{}”.", query.trim())
}

impl GameHoursApp {
    // --------------------------------------------------------------- settings

    pub(super) fn settings(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let content = ui.ctx().content_rect();
                let settings_w = page_content_width(content.width());
                ui.set_width(settings_w);
                self.page_header(
                    ui,
                    "SETTINGS",
                    "Preferences",
                    "Detection, appearance and data. Hours also sync to your private dashboard key.",
                );
                ui.add_space(GAP_SM);
                let search_w = settings_w.min(420.0);
                search_field(
                    ui,
                    "settings-search",
                    &mut self.settings_search,
                    "Search settings…",
                    search_w,
                    CONTROL_H,
                );
                ui.add_space(GAP_SM);
                self.update_banner(ui);
                let search = SettingsSearch::new(&self.settings_search);
                let left = [
                    Self::appearance_card as fn(&mut Self, &mut Ui, &SettingsSearch, &mut bool),
                    Self::system_card,
                    Self::shortcuts_card,
                    Self::detection_card,
                    Self::user_rules_card,
                    Self::advanced_detection_card,
                    Self::game_folders_card,
                    Self::tracking_card,
                    Self::tracked_apps_card,
                    Self::ignored_apps_card,
                    Self::left_out_card,
                ];
                let right = [
                    Self::local_only_card as fn(&mut Self, &mut Ui, &SettingsSearch, &mut bool),
                    Self::transparency_card,
                    Self::devices_card,
                    Self::stores_card,
                    Self::imports_card,
                    Self::emulators_card,
                    Self::reconcile_card,
                    Self::overlay_card,
                    Self::save_playtime_card,
                    Self::software_card,
                    Self::limits_card,
                    Self::private_card,
                    Self::detection_log_card,
                    Self::titles_card,
                    Self::updates_card,
                    Self::cleaner_card,
                    Self::data_card,
                    Self::performance_card,
                    Self::privacy_card,
                    Self::account_card,
                    Self::conflicts_card,
                ];
                let mut drawn = [false, false];
                if settings_columns(settings_w) == 2 {
                    let card_w = settings_card_width(settings_w);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = SETTINGS_COLUMN_GAP;
                        ui.allocate_ui_with_layout(
                            Vec2::new(card_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(card_w);
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for card in left.iter() {
                                    card(self, ui, &search, &mut drawn[0]);
                                }
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(card_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(card_w);
                                ui.spacing_mut().item_spacing.y = 0.0;
                                for card in right.iter() {
                                    card(self, ui, &search, &mut drawn[1]);
                                }
                            },
                        );
                    });
                } else {
                    ui.set_width(settings_card_width(settings_w));
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for card in left.iter().chain(right.iter()) {
                        card(self, ui, &search, &mut drawn[0]);
                    }
                }
                if search.active() && !drawn[0] && !drawn[1] {
                    ui.set_width(settings_w);
                    tight_card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(settings_no_results_text(&self.settings_search))
                                .font(display_font(14.0))
                                .color(text_color()),
                        );
                        ui.add_space(GAP_XS);
                        ui.label(
                            RichText::new("Try another setting name, or clear the search to see every setting.")
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                        );
                        ui.add_space(GAP_SM);
                        if quiet_button(ui, "Clear search").clicked() {
                            self.settings_search.clear();
                        }
                    });
                }
                ui.add_space(GAP_XL);
            });
    }

    fn appearance_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let section = ["Appearance", "Theme"];
        let show_theme = search.row(
            &section,
            &[
                "Theme",
                "System",
                "Dark",
                "Light",
                "Dark is the default. System follows the Windows light or dark theme automatically.",
            ],
        );
        let show_winter = search.row(
            &section,
            &[
                "Winter theme",
                "Cool blue colours and snow in December. It turns off by itself after New Year's.",
            ],
        );
        let show_high_contrast =
            search.row(&section, &["High contrast", "Accessibility", "contrast"]);
        let show_reduce_motion =
            search.row(&section, &["Reduce motion", "Accessibility", "motion"]);
        let show_colorblind = search.row(
            &section,
            &[
                "Colour-blind-safe charts",
                "Color blind",
                "chart patterns",
                "Accessibility",
            ],
        );
        let show_graph = search.row(&section, &["Graph colour"]);
        let show_text_size = search.row(
            &section,
            &["Text size", "Small", "Normal", "Large", "Larger"],
        );
        let show_language = search.row(
            &section,
            &[
                "Language",
                "English",
                "Only English is checked so far. More languages join when their strings are checked.",
            ],
        );
        if !(show_theme
            || show_winter
            || show_high_contrast
            || show_reduce_motion
            || show_colorblind
            || show_graph
            || show_text_size
            || show_language)
        {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let mut gaps = RowGaps::default();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "paint-board", "Appearance", Some("Theme"));
            if show_theme {
                gaps.gap(ui, GAP_MD);
                let current = self.shared.config().theme_mode;
                if let Some(value) = crate::ui_theme::segmented(
                    ui,
                    &current,
                    &[("system", "System"), ("dark", "Dark"), ("light", "Light")],
                ) {
                    self.shared.update_config(|config| config.theme_mode = value);
                }
                ui.add_space(GAP_MD);
                ui.label(
                    RichText::new(
                        "Dark is the default. System follows the Windows light or dark theme automatically.",
                    )
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
                );
            }
            if show_winter {
                gaps.gap(ui, GAP_MD);
                let mut winter = self.shared.config().winter_theme;
                if setting_toggle_wrapped(
                    ui,
                    "Winter theme",
                    "Cool blue colours and snow in December. It turns off by itself after New Year's.",
                    &mut winter,
                ) {
                    self.shared
                        .update_config(|config| config.winter_theme = winter);
                }
            }
            if show_colorblind {
                gaps.gap(ui, GAP_MD);
                let mut charts = self.shared.config().colorblind_charts;
                if setting_toggle(
                    ui,
                    "Colour-blind-safe charts",
                    "Use a colour-blind-safe series palette and stripe, dot or line pattern fills, so chart series are never told apart by colour alone.",
                    &mut charts,
                ) {
                    self.shared
                        .update_config(|config| config.colorblind_charts = charts);
                    crate::ui_theme::set_colorblind_charts(charts);
                    let mode = self.shared.config().theme_mode;
                    let winter = crate::ui_theme::winter_now(self.shared.config().winter_theme);
                    crate::ui_theme::apply_theme(ui.ctx(), &mode, winter);
                }
            }
            if show_high_contrast {
                gaps.gap(ui, GAP_MD);
                let mut high = self.shared.config().high_contrast;
                if setting_toggle(
                    ui,
                    "High contrast",
                    "Use black/white surfaces, brighter borders and stronger text contrast in both themes.",
                    &mut high,
                ) {
                    self.shared
                        .update_config(|config| config.high_contrast = high);
                    let mode = self.shared.config().theme_mode;
                    let winter = crate::ui_theme::winter_now(self.shared.config().winter_theme);
                    crate::ui_theme::set_high_contrast(high);
                    crate::ui_theme::apply_theme(ui.ctx(), &mode, winter);
                }
            }
            if show_reduce_motion {
                gaps.gap(ui, GAP_MD);
                let mut motion = self.shared.config().reduce_motion;
                if setting_toggle(
                    ui,
                    "Reduce motion",
                    "Hide the drifting snow and stop app motion while keeping the same screens and data.",
                    &mut motion,
                ) {
                    self.shared
                        .update_config(|config| config.reduce_motion = motion);
                    let mode = self.shared.config().theme_mode;
                    let winter = crate::ui_theme::winter_now(self.shared.config().winter_theme);
                    crate::ui_theme::set_reduce_motion(motion);
                    crate::ui_theme::apply_theme(ui.ctx(), &mode, winter);
                }
            }
            if show_graph {
                gaps.gap(ui, GAP_MD);
                ui.label(
                    RichText::new("Graph colour")
                        .font(FontId::proportional(11.0))
                        .color(text_color()),
                );
                ui.add_space(GAP_XS);
                let mut graph = crate::ui_theme::graph_color();
                if graph_color_picker(ui, &mut graph) {
                    self.shared.update_config(|config| {
                        config.graph_color = crate::ui_theme::hex_color(graph)
                    });
                }
            }
            if show_text_size {
                gaps.gap(ui, GAP_MD);
                ui.label(
                    RichText::new("Text size")
                        .font(FontId::proportional(11.0))
                        .color(text_color()),
                );
                ui.add_space(GAP_XS);
                let saved_scale = clamp_ui_scale(self.shared.config().ui_scale);
                let scale_key = ui_scale_key(saved_scale);
                let scale_options: Vec<(&str, &str)> = UI_SCALE_LEVELS
                    .iter()
                    .map(|(key, label, _)| (*key, *label))
                    .collect();
                if let Some(parsed) = crate::ui_theme::segmented(ui, scale_key, &scale_options)
                    .and_then(|value| value.parse::<f32>().ok())
                {
                    let scale = clamp_ui_scale(parsed);
                    self.shared
                        .update_config(|config| config.ui_scale = scale);
                }
            }
            if show_language {
                gaps.gap(ui, GAP_MD);
                ui.label(
                    RichText::new("Language")
                        .font(FontId::proportional(11.0))
                        .color(text_color()),
                );
                ui.add_space(GAP_XS);
                if let Some(language) = crate::ui_theme::segmented(
                    ui,
                    &self.shared.config().language,
                    &[("en", "English")],
                ) {
                    self.shared
                        .update_config(|config| config.language = language);
                }
                ui.label(
                    RichText::new(
                        "Only English is checked so far. More languages join when their strings are checked.",
                    )
                    .font(FontId::proportional(10.0))
                    .color(muted_color()),
                );
            }
        });
    }

    fn system_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let config = self.shared.config();
        let section = ["System & alerts", "Windows"];
        let show_startup = search.row(
            &section,
            &["Start with Windows", "Launch Game Hours when you sign in."],
        );
        let show_minimized = search.row(
            &section,
            &[
                "Start minimized",
                "Open in the tray at Windows sign-in. A normal launch still opens the dashboard.",
            ],
        );
        let show_low_memory = search.row(
            &section,
            &[
                "Low-memory tray mode",
                "Start hidden in the tray, stop painting while hidden and wake the hidden window every 30 seconds instead of every 2 seconds.",
            ],
        );
        let show_notifications = search.row(
            &section,
            &[
                "Session notifications",
                "Show a Windows notification when a session starts or ends.",
            ],
        );
        let show_goal = search.row(
            &section,
            &[
                "Daily playtime goal",
                "Show today's progress toward your goal in the week card and web dashboard.",
                "Minutes per day",
            ],
        );
        let show_weekly = search.row(
            &section,
            &[
                "Weekly playtime goal",
                "Show a small progress bar toward your weekly goal",
                "Minutes per week",
            ],
        );
        if !(show_startup || show_minimized || show_notifications || show_goal || show_weekly) {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "notification-01", "System & alerts", Some("Windows"));
            if show_startup {
                let mut startup = crate::autostart::is_enabled();
                if !crate::autostart::supported() {
                    startup = false;
                }
                if setting_toggle(
                    ui,
                    "Start with Windows",
                    "Launch Game Hours when you sign in.",
                    &mut startup,
                ) {
                    let changed = crate::autostart::set_enabled(startup);
                    if !changed {
                        self.notice = Some("Start with Windows could not be changed".into());
                    } else if startup && crate::autostart::temporary_location() {
                        self.notice = Some(
                            "Start with Windows is on — move the exe to a permanent folder".into(),
                        );
                    }
                }
            }
            if show_low_memory {
                let mut low_memory = config.low_memory_tray;
                if setting_toggle(
                    ui,
                    "Low-memory tray mode",
                    "Start hidden in the tray, stop painting while hidden and wake the hidden window every 30 seconds instead of every 2 seconds. Open the dashboard from the tray when needed; tracking keeps running.",
                    &mut low_memory,
                ) {
                    self.shared.update_config(|config| config.low_memory_tray = low_memory);
                }
            }
            if show_minimized {
                let mut minimized = config.enabled(Setting::StartMinimized);
                if setting_toggle(
                    ui,
                    "Start minimized",
                    "Open in the tray at Windows sign-in. A normal launch still opens the dashboard.",
                    &mut minimized,
                ) {
                    self.shared.update_config(|config| {
                        config.set_enabled(Setting::StartMinimized, minimized)
                    });
                }
            }
            if show_notifications {
                let mut notifications = config.enabled(Setting::Notifications);
                if setting_toggle(
                    ui,
                    "Session notifications",
                    "Show a Windows notification when a session starts or ends.",
                    &mut notifications,
                ) {
                    self.shared.update_config(|config| {
                        config.set_enabled(Setting::Notifications, notifications)
                    });
                }
            }
            let saved_goal = config.daily_goal_minutes;
            let mut goal = saved_goal > 0;
            let mut goal_dirty = false;
            if show_goal {
                if setting_toggle(
                    ui,
                    "Daily playtime goal",
                    "Show today's progress toward your goal in the week card and web dashboard.",
                    &mut goal,
                ) {
                    self.shared.update_config(|config| {
                        config.daily_goal_minutes = if goal { 120 } else { 0 }
                    });
                    goal_dirty = true;
                }
                if goal {
                    let mut minutes = if saved_goal > 0 {
                        saved_goal.clamp(15, 1440)
                    } else {
                        120
                    };
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Minutes per day")
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                        );
                        let changed = ui
                            .add(
                                egui::DragValue::new(&mut minutes)
                                    .range(15..=1440)
                                    .speed(5)
                                    .suffix(" min"),
                            )
                            .changed();
                        if changed {
                            self.shared
                                .update_config(|config| config.daily_goal_minutes = minutes);
                            goal_dirty = true;
                        }
                    });
                }
            }
            let saved_weekly = self.shared.config().weekly_goal_minutes;
            let mut weekly = saved_weekly > 0;
            let mut weekly_dirty = false;
            if show_weekly {
                if setting_toggle(
                    ui,
                    "Weekly playtime goal",
                    &format!(
                        "Show a small progress bar toward your weekly goal (now {}).",
                        goal_minutes_label(saved_weekly)
                    ),
                    &mut weekly,
                ) {
                    self.shared.update_config(|config| {
                        config.weekly_goal_minutes = if weekly { 300 } else { 0 }
                    });
                    weekly_dirty = true;
                }
                if weekly {
                    let mut minutes = if saved_weekly > 0 {
                        saved_weekly.clamp(15, 10080)
                    } else {
                        300
                    };
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Minutes per week")
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                        );
                        let changed = ui
                            .add(
                                egui::DragValue::new(&mut minutes)
                                    .range(15..=10080)
                                    .speed(15)
                                    .suffix(" min"),
                            )
                            .changed();
                        if changed {
                            self.shared
                                .update_config(|config| config.weekly_goal_minutes = minutes);
                            weekly_dirty = true;
                        }
                    });
                }
            }
            if goal_dirty || weekly_dirty {
                self.shared.upload.request_sync();
            }
        });
    }

    fn shortcuts_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let section = ["Keyboard shortcuts", "Keys"];
        let config = self.shared.config();
        let entries: Vec<(crate::hotkey::AppAction, String)> = crate::hotkey::AppAction::ALL
            .iter()
            .map(|action| (*action, crate::hotkey::app_label(&config, *action)))
            .collect();
        let rows: Vec<bool> = entries
            .iter()
            .map(|(action, keys)| search.row(&section, &[keys.as_str(), action.title()]))
            .collect();
        if !rows.iter().any(|show| *show) {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "settings-02", "Keyboard shortcuts", Some("Keys"));
            ui.label(
                RichText::new(
                    "Use these keys while the Game Hours window is open. Click a key button and press the new keys.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_SM);
            for ((action, _), show) in entries.iter().zip(rows.iter()) {
                if *show {
                    self.hotkey_rebind_row(
                        ui,
                        crate::hotkey::Binding::App(*action),
                        action.title(),
                    );
                }
            }
        });
    }

    fn detection_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let config = self.shared.config();
        let section = ["Detection", "Core"];
        let show_all_games = search.row(
            &section,
            &[
                "Universal detection",
                "Find running games by process and window signatures, including repacks.",
            ],
        );
        let show_steam = search.row(
            &section,
            &[
                "Steam library scan",
                "Add installed Steam and library-folder games automatically.",
            ],
        );
        let show_test = search.row(
            &section,
            &[
                "Test detection",
                "See what is running now and why each app is counted or ignored.",
            ],
        );
        if !(show_all_games || show_steam || show_test) {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "radar-01", "Detection", Some("Core"));
            if show_all_games {
                let mut all_games = config.enabled(Setting::DetectAllGames);
                if setting_toggle(
                    ui,
                    "Universal detection",
                    "Find running games by process and window signatures, including repacks.",
                    &mut all_games,
                ) {
                    self.shared.update_config(|config| {
                        config.set_enabled(Setting::DetectAllGames, all_games)
                    });
                }
            }
            if show_steam {
                let mut steam = config.enabled(Setting::DetectSteam);
                if setting_toggle(
                    ui,
                    "Steam library scan",
                    "Add installed Steam and library-folder games automatically.",
                    &mut steam,
                ) {
                    self.shared.set_detect_steam(steam);
                }
            }
            if show_test {
                ui.add_space(GAP_MD);
                let results_id = ui.make_persistent_id("detection-test-results");
                ui.horizontal(|ui| {
                    if secondary_button(ui, "Test detection").clicked() {
                        let rows = crate::gamedetect::test_detection(&self.shared.config());
                        ui.data_mut(|data| data.insert_temp(results_id, rows));
                    }
                    ui.label(
                        RichText::new("Shows running apps and the real reason each one is counted or ignored.")
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    );
                });
                if let Some(rows) = ui.data(|data| data.get_temp::<Vec<crate::gamedetect::DetectionCheck>>(results_id)) {
                    ui.add_space(GAP_SM);
                    if rows.is_empty() {
                        ui.label(
                            RichText::new("Nothing is running now that detection can see.")
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                        );
                    } else {
                        ui.label(mono_label(format!("RUNNING NOW · {}", rows.len()), 10.0));
                        ui.add_space(GAP_XS);
                        for row in &rows {
                            ui.horizontal(|ui| {
                                ui.allocate_ui_with_layout(
                                    Vec2::new((ui.available_width() - 150.0).max(140.0), 34.0),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&row.app)
                                                    .font(FontId::proportional(11.5))
                                                    .color(text_color()),
                                            )
                                            .truncate(),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!("{} · {}", row.process, row.reason))
                                                    .font(mono(9.5))
                                                    .color(faint_color()),
                                            )
                                            .truncate(),
                                        );
                                    },
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let color = match row.verdict {
                                        crate::gamedetect::DetectionVerdict::BuiltIn
                                        | crate::gamedetect::DetectionVerdict::UserRule => accent(),
                                        crate::gamedetect::DetectionVerdict::NotAGame => muted_color(),
                                        crate::gamedetect::DetectionVerdict::Ignored => faint_color(),
                                    };
                                    ui.label(
                                        RichText::new(row.verdict.label())
                                            .font(FontId::proportional(10.5))
                                            .color(color),
                                    );
                                });
                            });
                            ui.add_space(2.0);
                        }
                    }
                }
            }
        });
    }

    /// User-edited executable names. One simple list, with pause, resume and
    /// remove. Built-in detection rules are not changed.
    fn user_rules_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let config = self.shared.config();
        let rules = config.user_game_rules.clone();
        let section = ["User detection rules", "Detection rules", "User rules"];
        let input_id = ui.make_persistent_id("user-rule-input");
        let error_id = ui.make_persistent_id("user-rule-error");
        let mut input = ui.data(|data| data.get_temp::<String>(input_id).unwrap_or_default());
        let mut error = ui.data(|data| data.get_temp::<String>(error_id).unwrap_or_default());
        let show_add = search.row(
            &section,
            &[
                "Add a game executable",
                "User detection rules",
                "hollow_knight.exe",
                "Examples",
            ],
        );
        let row_visible: Vec<bool> = rules
            .iter()
            .map(|rule| {
                search.row(
                    &section,
                    &[
                        rule.name.as_str(),
                        rule.exe.as_str(),
                        if rule.paused { "Resume" } else { "Pause" },
                        "Remove",
                    ],
                )
            })
            .collect();
        let show_empty =
            rules.is_empty() && search.row(&section, &["NO USER RULES YET", "No user rules yet"]);
        if !show_add && !row_visible.iter().any(|show| *show) && !show_empty {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let mut action: Option<(u8, String)> = None;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(
                ui,
                "radar-01",
                "User detection rules",
                Some(&format!("{} rules", rules.len())),
            );
            ui.label(
                RichText::new(
                    "Add a game's executable name and it is tracked as soon as it runs, even when the built-in rules do not know it. Built-in rules stay as they are. A not-a-game rule or ignored app still wins.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_XS);
            ui.label(
                RichText::new("Examples: hollow_knight.exe → Hollow Knight, celeste.exe, MyIndieGame.exe")
                    .font(mono(9.5))
                    .color(faint_color()),
            );
            if show_add {
                ui.add_space(GAP_MD);
                let width = (ui.available_width() - 92.0).max(120.0);
                let mut submit = false;
                ui.horizontal(|ui| {
                    let response = text_field(
                        ui,
                        "user-rule-input-field",
                        &mut input,
                        "Game executable, e.g. hollow_knight.exe",
                        width,
                        CONTROL_H,
                    );
                    if response.lost_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter))
                    {
                        submit = true;
                    }
                    if secondary_button(ui, "Add rule").clicked() {
                        submit = true;
                    }
                });
                if submit {
                    let mut updated = self.shared.config();
                    match updated.add_user_game_rule(&input) {
                        Ok(_) => {
                            self.shared.save_config(updated);
                            input.clear();
                            error.clear();
                        }
                        Err(message) => error = message,
                    }
                }
                if !error.is_empty() {
                    ui.label(
                        RichText::new(&error)
                            .font(FontId::proportional(10.5))
                            .color(text_color()),
                    );
                }
            }
            ui.add_space(GAP_MD);
            if rules.is_empty() {
                ui.label(mono_label("NO USER RULES YET", 10.0));
            } else {
                for (rule, show) in rules.iter().zip(row_visible.iter()) {
                    if !*show {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        let width = (ui.available_width() - 148.0).max(120.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(width, 34.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&rule.name)
                                            .font(FontId::proportional(11.5))
                                            .color(if rule.paused { muted_color() } else { text_color() }),
                                    )
                                    .truncate(),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "{}{}",
                                            rule.exe,
                                            if rule.paused { " · paused" } else { "" }
                                        ))
                                        .font(mono(9.5))
                                        .color(faint_color()),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if quiet_button(ui, "Remove").clicked() {
                                action = Some((2, rule.exe.clone()));
                            }
                            let label = if rule.paused { "Resume" } else { "Pause" };
                            if quiet_button(ui, label).clicked() {
                                action = Some((if rule.paused { 1 } else { 0 }, rule.exe.clone()));
                            }
                        });
                    });
                }
            }
        });
        if let Some((kind, exe)) = action {
            self.shared.update_config(|config| match kind {
                0 => {
                    config.set_user_game_rule_paused(&exe, true);
                }
                1 => {
                    config.set_user_game_rule_paused(&exe, false);
                }
                _ => {
                    config.remove_user_game_rule(&exe);
                }
            });
        }
        ui.data_mut(|data| data.insert_temp(input_id, input));
        ui.data_mut(|data| data.insert_temp(error_id, error));
    }

    /// The scan switches. They live in their own card below the first screen,
    /// so the core settings fit a 720-tall window without a cut card.
    fn advanced_detection_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let config = self.shared.config();
        let section = ["Advanced detection", "Scan"];
        let show_aggressive = search.row(
            &section,
            &[
                "Aggressive fallback",
                "Catch small, 2D and unusual games. Switch a false find off in Library.",
            ],
        );
        let show_all_disks = search.row(
            &section,
            &[
                "Scan every disk",
                "Look for plain game folders on each fixed disk during a library scan.",
            ],
        );
        if !(show_aggressive || show_all_disks) {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "radar-02", "Advanced detection", Some("Scan"));
            if show_aggressive {
                let mut aggressive = config.enabled(Setting::AggressiveDetection);
                if setting_toggle(
                    ui,
                    "Aggressive fallback",
                    "Catch small, 2D and unusual games. Switch a false find off in Library.",
                    &mut aggressive,
                ) {
                    self.shared.update_config(|config| {
                        config.set_enabled(Setting::AggressiveDetection, aggressive)
                    });
                }
            }
            if show_all_disks {
                let mut all_disks = config.enabled(Setting::ScanAllDisks);
                if setting_toggle(
                    ui,
                    "Scan every disk",
                    "Look for plain game folders on each fixed disk during a library scan.",
                    &mut all_disks,
                ) {
                    self.shared.update_config(|config| {
                        config.set_enabled(Setting::ScanAllDisks, all_disks)
                    });
                }
            }
        });
    }

    /// Saved game folders shown plainly, with a note naming any saved path
    /// that no longer exists. The saved entry stays in the list.
    fn game_folders_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let section = ["Game folders", "Folders"];
        let show_folders = search.row(
            &section,
            &[
                "Saved game folders",
                "this folder no longer exists",
                "Game folders",
            ],
        );
        if !show_folders {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let config = self.shared.config();
        let state = self.shared.scan_snapshot();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "folder-01", "Game folders", Some("Scan"));
            if config.game_folders.is_empty() {
                ui.label(
                    RichText::new("No saved game folders yet. Use Add game in Library to add one.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
                return;
            }
            for folder in &config.game_folders {
                let missing = state.missing_folders.iter().any(|item| item == folder);
                ui.add(
                    egui::Label::new(
                        RichText::new(folder)
                            .font(FontId::proportional(10.5))
                            .color(text_color()),
                    )
                    .truncate(),
                )
                .on_hover_text(folder);
                if missing {
                    ui.label(
                        RichText::new("this folder no longer exists")
                            .font(FontId::proportional(10.5))
                            .color(text_color()),
                    );
                }
            }
        });
    }

    /// One Settings row to rebind a shortcut by pressing the keys. Click the
    /// key button, then press the new combination (for example Ctrl+Alt+F9 or
    /// Win+Shift+S). Escape cancels. A refused combination leaves the old keys
    /// in place and shows a short plain message in the notice card.
    fn hotkey_rebind_row(&mut self, ui: &mut Ui, binding: crate::hotkey::Binding, label: &str) {
        let recording = self.hotkey_recording == Some(binding);
        let current = crate::hotkey::binding_label(&self.shared.config(), binding);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(label)
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
            );
            let button_text = if recording {
                "Press keys…".to_string()
            } else {
                current
            };
            if secondary_button(ui, &button_text).clicked() {
                self.hotkey_recording = Some(binding);
            }
        });
        if !recording {
            return;
        }
        let pressed = ui.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        let Some((key, modifiers)) = pressed else {
            return;
        };
        if key == egui::Key::Escape {
            self.hotkey_recording = None;
            return;
        }
        if crate::hotkey::is_modifier_key(key) {
            return;
        }
        let Some(combo) = crate::hotkey::from_egui(key, modifiers, crate::hotkey::win_key_down())
        else {
            self.hotkey_recording = None;
            self.notice = Some(crate::hotkey::invalid_message());
            return;
        };
        match crate::hotkey::binding_apply(&self.shared, binding, combo) {
            Ok(key) => {
                self.hotkey_recording = None;
                self.notice = None;
                log::info!("shortcut {} set to {}", label, key.label());
            }
            Err(message) => {
                self.hotkey_recording = None;
                self.notice = Some(message);
            }
        }
    }

    /// What counts as playing time. A short pair card next to the scan card.
    fn tracking_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let config = self.shared.config();
        let paused = self.shared.is_tracking_paused();
        let mut pause_action: Option<u8> = None;
        let section = ["Tracking", "Time"];
        let idle_seconds = config.idle_pause_seconds;
        let idle_note = if idle_seconds > 0 {
            format!(
                "Stop counting after {} minutes without keyboard or mouse input.",
                (idle_seconds / 60).max(1)
            )
        } else {
            "Stop counting after a while without keyboard or mouse input.".into()
        };
        let pause_keys = crate::hotkey::shortcut_label(&config, crate::hotkey::Slot::Pause);
        let screenshot_keys =
            crate::hotkey::shortcut_label(&config, crate::hotkey::Slot::Screenshot);
        let shot_note = if crate::hotkey::supported() {
            format!(
                "Off by default. Press {} while a tracked game window has focus to save a screenshot on this PC only. Screenshots are never uploaded.",
                screenshot_keys
            )
        } else {
            "Off by default. Screenshot capture is not available on this system yet. Screenshots are local only and never uploaded.".to_string()
        };
        let show_focus = search.row(
            &section,
            &[
                "Focus-only tracking",
                "Count a session only while the game is the foreground window.",
            ],
        );
        let show_idle = search.row(
            &section,
            &["Pause when idle", idle_note.as_str(), "Idle limit"],
        );
        let show_pause = search.row(
            &section,
            &[
                "Pause tracking",
                "Pause for 1 hour",
                "Until I turn it on",
                "Resume tracking",
                "Nothing is recorded while tracking is paused.",
            ],
        );
        let show_break = search.row(
            &section,
            &[
                "Break note after a long session",
                "Show a gentle note after 2 hours of play. Off by default.",
            ],
        );
        let show_global = search.row(
            &section,
            &[
                "Global shortcut to pause or resume",
                pause_keys.as_str(),
                crate::hotkey::HOTKEY_LABEL,
                "Pause keys",
                "Save keys",
                "works while Game Hours runs in the tray. Off by default.",
                "Global shortcut is not available on this system yet. Pause from the tray or the Track screen.",
            ],
        );
        let show_screenshots = search.row(
            &section,
            &[
                "Screenshot capture",
                shot_note.as_str(),
                screenshot_keys.as_str(),
                "Screenshot keys",
                "Save keys",
            ],
        );
        if !(show_focus || show_idle || show_pause || show_break || show_global || show_screenshots)
        {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let mut gaps = RowGaps::default();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "timer-02", "Tracking", Some("Time"));
            if show_focus {
                gaps.gap(ui, 0.0);
                let mut focus_only = config.enabled(Setting::CountOnlyFocused);
                if setting_toggle(
                    ui,
                    "Focus-only tracking",
                    "Count a session only while the game is the foreground window.",
                    &mut focus_only,
                ) {
                    self.shared.update_config(|config| {
                        config.set_enabled(Setting::CountOnlyFocused, focus_only)
                    });
                }
            }
            if show_idle {
                gaps.gap(ui, 0.0);
                let mut idle_pause = idle_seconds > 0;
                if setting_toggle(ui, "Pause when idle", &idle_note, &mut idle_pause) {
                    self.shared.update_config(|config| {
                        config.idle_pause_seconds = if idle_pause { 300 } else { 0 }
                    });
                }
                if idle_pause {
                    let mut minutes = (idle_seconds / 60).clamp(1, 120);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Idle limit")
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                        );
                        let changed = ui
                            .add(
                                egui::DragValue::new(&mut minutes)
                                    .range(1..=120)
                                    .speed(1)
                                    .suffix(" min"),
                            )
                            .changed();
                        if changed {
                            self.shared
                                .update_config(|config| config.idle_pause_seconds = minutes * 60);
                        }
                    });
                }
            }
            if show_pause {
                gaps.gap(ui, GAP_SM);
                let header_rect = pause_header(ui, paused);
                crate::snow::keep_clear(ui, header_rect);
                ui.add_space(GAP_SM);
                let clicks = equal_icon_buttons(
                    ui,
                    &[
                        ("pause", "Pause for 1 hour"),
                        ("pause", "Until I turn it on"),
                    ],
                    false,
                );
                if clicks.first().copied().unwrap_or(false) {
                    pause_action = Some(0);
                }
                if clicks.get(1).copied().unwrap_or(false) {
                    pause_action = Some(1);
                }
                if paused {
                    ui.add_space(GAP_SM);
                    if equal_icon_buttons(ui, &[("play", "Resume tracking")], true)
                        .first()
                        .copied()
                        .unwrap_or(false)
                    {
                        pause_action = Some(2);
                    }
                }
                ui.add_space(GAP_SM);
                ui.label(
                    RichText::new("Nothing is recorded while tracking is paused.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
            }
            if show_break {
                gaps.gap(ui, GAP_SM);
                let mut break_note = config.enabled(Setting::LongSessionNote);
                if setting_toggle(
                    ui,
                    "Break note after a long session",
                    "Show a gentle note after 2 hours of play. Off by default.",
                    &mut break_note,
                ) {
                    self.shared.update_config(|config| {
                        config.set_enabled(Setting::LongSessionNote, break_note)
                    });
                }
            }
            if show_global {
                gaps.gap(ui, 0.0);
                if crate::hotkey::supported() {
                    let mut shortcut = config.enabled(Setting::GlobalShortcut);
                    if setting_toggle(
                        ui,
                        "Global shortcut to pause or resume",
                        &format!(
                            "{} works while Game Hours runs in the tray. Off by default.",
                            pause_keys
                        ),
                        &mut shortcut,
                    ) {
                        self.shared.update_config(|config| {
                            config.set_enabled(Setting::GlobalShortcut, shortcut)
                        });
                    }
                    ui.add_space(GAP_XS);
                    self.hotkey_rebind_row(
                        ui,
                        crate::hotkey::Binding::Global(crate::hotkey::Slot::Pause),
                        "Pause keys",
                    );
                } else {
                    ui.label(
                        RichText::new(
                            "Global shortcut is not available on this system yet. Pause from the tray or the Track screen.",
                        )
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                    );
                }
            }
            if show_screenshots {
                gaps.gap(ui, GAP_SM);
                let mut screenshots = config.enabled(Setting::ScreenshotCapture);
                if setting_toggle_wrapped(ui, "Screenshot capture", &shot_note, &mut screenshots) {
                    self.shared.update_config(|config| {
                        config.set_enabled(Setting::ScreenshotCapture, screenshots)
                    });
                }
                if crate::hotkey::supported() {
                    self.hotkey_rebind_row(
                        ui,
                        crate::hotkey::Binding::Global(crate::hotkey::Slot::Screenshot),
                        "Screenshot keys",
                    );
                }
            }
        });
        match pause_action {
            Some(0) => self
                .shared
                .pause_tracking_for_minutes(crate::shared::PAUSE_MINUTES),
            Some(1) => self.shared.pause_tracking_until_resumed(),
            Some(2) => self.shared.resume_tracking(),
            _ => {}
        }
    }

    /// One switch per app Game Hours has recorded: on means it is tracked as a
    /// game, off means not a game. The same actions as Not a game and Restore,
    /// including sync. Explicit buttons stay beside the switch.
    fn tracked_apps_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let apps = self.shared.tracked_apps();
        let mut change: Option<(TrackedApp, bool)> = None;
        let section = ["Tracked apps", "Track"];
        let row_visible: Vec<bool> = apps
            .iter()
            .map(|app| {
                let switch_label = format!("Track {} as a game", app.name);
                let action_label = if app.ignored {
                    "Restore as a game"
                } else {
                    "Not a game"
                };
                search.row(
                    &section,
                    &[
                        app.name.as_str(),
                        switch_label.as_str(),
                        action_label,
                        app.matched_rule.as_deref().unwrap_or(""),
                    ],
                )
            })
            .collect();
        let show_empty = apps.is_empty()
            && search.row(&section, &["NO TRACKED APPS YET", "No tracked apps yet"]);
        if !row_visible.iter().any(|show| *show) && !show_empty {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(
                ui,
                "list-view",
                "Tracked apps",
                Some(&format!("{} apps", apps.len())),
            );
            ui.label(
                RichText::new(
                    "Switch an app on to track it as a game, or off to mark it not a game. Off keeps it out of the library, search and totals. On brings it back as a game; sessions you deleted stay deleted.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            if apps.is_empty() {
                ui.label(mono_label("NO TRACKED APPS YET", 10.0));
                return;
            }
            for (app, show) in apps.iter().zip(row_visible.iter()) {
                if !*show {
                    continue;
                }
                let mut on = !app.ignored;
                let switch_label = format!("Track {} as a game", app.name);
                ui.horizontal(|ui| {
                    let text_w = (ui.available_width() - 56.0).max(120.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(text_w, 40.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(text_w);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&app.name)
                                        .font(FontId::proportional(11.5))
                                        .color(text_color()),
                                )
                                .truncate(),
                            );
                            let meta = format!(
                                "{} · {} · {}",
                                count_label(app.sessions, "session", "sessions"),
                                crate::format::fmt_duration(app.total_seconds, false),
                                last_played_label(app.last_played.as_deref())
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(truncate(&meta, 88))
                                        .font(mono(9.5))
                                        .color(faint_color()),
                                )
                                .truncate(),
                            );
                            if let Some(rule) = &app.matched_rule {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(truncate(rule, 88))
                                            .font(mono(9.5))
                                            .color(faint_color()),
                                    )
                                    .truncate(),
                                );
                            }
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if switch(ui, &switch_label, &mut on).changed() {
                            change = Some((app.clone(), on));
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_XS);
                    if app.ignored {
                        let label = format!("Restore {} as a game", app.name);
                        let enabled = ui.is_enabled();
                        let response = quiet_button(ui, "Restore as a game");
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, enabled, &label)
                        });
                        if response.clicked() {
                            change = Some((app.clone(), true));
                        }
                    } else {
                        let label = format!("Mark {} not a game", app.name);
                        let enabled = ui.is_enabled();
                        let response = quiet_button(ui, "Not a game");
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, enabled, &label)
                        });
                        if response.clicked() {
                            change = Some((app.clone(), false));
                        }
                    }
                });
                ui.add_space(GAP_XS);
            }
        });
        if let Some((app, on)) = change {
            self.shared.set_app_as_game(
                &app.name,
                &app.exe_path,
                &app.exe_key,
                &app.install_dir,
                on,
            );
        }
    }

    /// Encrypted device pairing and the paired device list with one-click
    /// revoke. Invite links carry no access key or pairing code.
    fn devices_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let show = search.row(
            &["Paired devices", "Device pairing", "Pair phone", "Revoke"],
            &[
                "Pair a second device with encrypted X25519 key exchange and AES-256-GCM envelopes. The invite link never contains your access key or 6-digit code.",
                "Paired devices and one-click revoke.",
            ],
        );
        if !show {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let registry = self.shared.paired_devices();
        let mut start_pairing = false;
        let mut revoke: Option<String> = None;
        let invite_id = egui::Id::unique("gh-pairing-invite");
        let pairing = ui.data(|data| data.get_temp::<(String, String)>(invite_id));
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(
                ui,
                "shield-01",
                "Paired devices",
                Some("Encrypted"),
            );
            ui.add(
                egui::Label::new(
                    RichText::new("Pairing uses real X25519 key agreement, HKDF-SHA256 and AES-256-GCM. The invite link carries only a session id, ephemeral public key and expiry: never your access key or the 6-digit code. The code is shown here for the device to type.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_SM);
            if let Some((uri, code)) = &pairing {
                soft_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(mono_label(format!("PAIRING CODE {code} · EXPIRES IN 5 MINUTES"), 8.0));
                    ui.add(
                        egui::Label::new(
                            RichText::new(uri)
                                .font(mono(8.5))
                                .color(text_color()),
                        )
                        .truncate(),
                    );
                    ui.label(
                        RichText::new("Open the invite on the second device and type the code shown above. No shared key is in the link.")
                            .font(FontId::proportional(10.0))
                            .color(muted_color()),
                    );
                });
                ui.add_space(GAP_XS);
            }
            if secondary_button(ui, "Create pairing invite").clicked() {
                start_pairing = true;
            }
            ui.add_space(GAP_SM);
            if registry.devices.is_empty() {
                ui.label(
                    RichText::new("No paired devices yet. Phone pairing needs a mobile client that accepts this invite; a second Game Hours PC can use the same encrypted handshake. Live pairing has not been checked without another device.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
            } else {
                for device in &registry.devices {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(&device.name)
                                    .font(FontId::proportional(11.5))
                                    .color(text_color()),
                            );
                            ui.label(
                                RichText::new(format!("Paired {}", device.paired_at))
                                    .font(mono(8.0))
                                    .color(faint_color()),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if crate::ui_theme::danger_icon_button(
                                ui,
                                "trash",
                                &format!("Revoke {}", device.name),
                            )
                            .clicked()
                            {
                                revoke = Some(device.id.clone());
                            }
                        });
                    });
                }
            }
        });
        if start_pairing {
            let now = crate::timeutil::utcnow().timestamp();
            match crate::pairing::DesktopPairing::start(now) {
                Ok(session) => {
                    ui.data_mut(|data| {
                        data.insert_temp(
                            invite_id,
                            (session.invite_uri(), session.code().to_string()),
                        );
                    });
                    self.notice = Some(
                        "Pairing invite created. The code is shown on this PC and is not in the link."
                            .into(),
                    );
                }
                Err(err) => self.notice = Some(err.to_string()),
            }
        }
        if let Some(id) = revoke {
            let name = self
                .shared
                .revoke_paired_device(&id)
                .map(|device| device.name)
                .unwrap_or_else(|| "device".into());
            self.notice = Some(format!(
                "Revoked {name}. Its key is no longer accepted for pairing."
            ));
        }
    }

    /// Read-only game-length and achievement lookups from public data. No
    /// sign-in, no passwords and no writes to any store.
    fn imports_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let (section, terms) = IMPORTS_SEARCH;
        if !search.row(section, terms) {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let mut refresh_achievements = false;
        let mut lookup_length = false;
        let mut chosen_length_style: Option<(String, String)> = None;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "download-01", "Game lengths & achievements", Some("Lookup + style"));
            ui.add(
                egui::Label::new(
                    RichText::new("Cache real HowLongToBeat lengths and poll counts and Steam achievement progress without a password or any store write. Pick one length style per game; the choice is saved in extras.json.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_SM);
            ui.label(mono_label("GAME LENGTHS", 8.0));
            ui.horizontal_wrapped(|ui| {
                text_field(
                    ui,
                    "length-query",
                    &mut self.length_query,
                    "Game title for HowLongToBeat",
                    190.0,
                    32.0,
                );
                if secondary_button(ui, "Look up length").clicked() {
                    lookup_length = true;
                }
            });
            if !self.length_note.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(self.length_note.clone())
                            .font(FontId::proportional(10.0))
                            .color(muted_color()),
                    )
                    .wrap(),
                );
            }
            let length_cache = self.shared.length_cache();
            let length_styles = self.shared.extras_snapshot();
            if length_cache.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new("No length data yet. Look up a game title to read real HowLongToBeat times and poll counts. A failed lookup says why and adds nothing; missing poll counts say not checked.")
                            .font(FontId::proportional(10.0))
                            .color(faint_color()),
                    )
                    .wrap(),
                );
            } else {
                for length in length_cache.values().take(5) {
                    let selected = length_styles.length_style(&length.game);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_XS);
                        ui.label(
                            RichText::new(&length.game)
                                .font(FontId::proportional(10.5))
                                .color(text_color()),
                        )
                        .on_hover_text(length.summary());
                        for style in crate::lengths::LengthStyle::ALL {
                            if ui
                                .selectable_label(selected == style, style.label())
                                .clicked()
                            {
                                chosen_length_style =
                                    Some((length.game.clone(), style.key().to_string()));
                            }
                        }
                        ui.label(
                            RichText::new(length.style_summary(selected))
                                .font(mono(8.5))
                                .color(muted_color()),
                        );
                        ui.label(
                            RichText::new(format!("{} · {}", length.source, length.fetched_at))
                                .font(mono(8.0))
                                .color(faint_color()),
                        );
                    });
                }
            }
            ui.add_space(GAP_SM);
            ui.label(mono_label("ACHIEVEMENTS", 8.0));
            let achievement_cache = self.shared.achievement_cache();
            if achievement_cache.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::achievements::NO_ACHIEVEMENT_KEY_NOTE)
                            .font(FontId::proportional(10.0))
                            .color(faint_color()),
                    )
                    .wrap(),
                );
            } else {
                for progress in achievement_cache.values().take(5) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(&progress.game)
                                .font(FontId::proportional(10.5))
                                .color(text_color()),
                        );
                        ui.label(
                            RichText::new(progress.label())
                                .font(mono(8.5))
                                .color(muted_color()),
                        );
                        ui.label(
                            RichText::new(format!("{} · {}", progress.source, progress.fetched_at))
                                .font(mono(8.0))
                                .color(faint_color()),
                        );
                    });
                }
            }
            if crate::achievements::steam_achievements_configured(&self.shared)
                && secondary_button(ui, "Refresh achievements").clicked()
            {
                refresh_achievements = true;
            }
            ui.add_space(GAP_XS);
            if secondary_button(ui, "Import Steam shortcuts").clicked() {
                self.notice = Some(match self.shared.import_steam_shortcuts() {
                    Ok((_, message)) => message,
                    Err(err) => err,
                });
            }
            ui.add_space(GAP_XS);
        });
        if refresh_achievements {
            let games = self.shared.import_cache().games;
            let mut updated = 0usize;
            let mut error = None;
            for game in games
                .iter()
                .filter(|game| game.appid.chars().all(|ch| ch.is_ascii_digit()))
                .take(10)
            {
                match self.shared.refresh_achievements(&game.appid, &game.name) {
                    Ok(_) => updated += 1,
                    Err(err) => {
                        error = Some(err);
                        break;
                    }
                }
            }
            self.notice = Some(match error {
                Some(err) if updated == 0 => err,
                Some(err) => format!("Updated {updated} game(s), then: {err}"),
                None => format!("Updated real achievement progress for {updated} game(s)."),
            });
        }
        if lookup_length {
            let query = self.length_query.trim().to_string();
            match self.shared.lookup_game_length(&query) {
                Ok(length) => {
                    let style = self.shared.extras_snapshot().length_style(&length.game);
                    self.length_note = format!("{} - {}", length.game, length.style_summary(style));
                }
                Err(err) => self.length_note = err,
            }
        }
        if let Some((game, style)) = chosen_length_style {
            let label = crate::lengths::LengthStyle::from_key(&style)
                .map(|value| value.label())
                .unwrap_or("Length style");
            self.shared.update_extras(|extras| {
                extras.set_length_style(&game, &style);
            });
            self.length_note =
                format!("{game}: {label} selected for HowLongToBeat length and poll count.");
        }
    }

    /// Discovered emulator installs and ROM folders. Runs automatically on
    /// first start and can be refreshed after adding a game folder.
    fn emulators_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let (section, terms) = EMULATORS_SEARCH;
        if !search.row(section, terms) {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let discovery = self.shared.emulator_discovery();
        let mut refresh = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(
                ui,
                "gamepad-01",
                "Emulators & ROM folders",
                Some("Automatic"),
            );
            ui.add(
                egui::Label::new(
                    RichText::new("Supported: RetroArch, Switch (yuzu/Ryujinx), PS3 (RPCS3), PS4 (shadPS4), Xbox (xemu), Xbox 360 (Xenia), GameCube/Wii (Dolphin), PS2 (PCSX2), PSP (PPSSPP), PS1 (DuckStation), mGBA, Cemu and Citra. Discovery reads real config files and configured game folders only.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_SM);
            if discovery.emulators.is_empty() && discovery.rom_folders.is_empty() {
                ui.label(
                    RichText::new("No emulators or ROM folders found yet. Add the folder that holds them in Settings → Game folders, then discover again.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
            } else {
                ui.label(mono_label(
                    format!(
                        "{} EMULATOR(S) · {} ROM FOLDER(S)",
                        discovery.emulators.len(),
                        discovery.rom_folders.len()
                    ),
                    8.0,
                ));
                for emulator in discovery.emulators.iter().take(8) {
                    ui.label(
                        RichText::new(format!(
                            "{} ({})",
                            emulator.name, emulator.source
                        ))
                        .font(FontId::proportional(10.5))
                        .color(text_color()),
                    );
                }
                for folder in discovery.rom_folders.iter().take(8) {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "{} ROMs: {} ({})",
                                folder.family, folder.path, folder.source
                            ))
                            .font(mono(8.5))
                            .color(muted_color()),
                        )
                        .truncate(),
                    );
                }
                if !discovery.scanned_at.is_empty() {
                    ui.label(
                        RichText::new(format!("Last discovered {}", discovery.scanned_at))
                            .font(mono(8.0))
                            .color(faint_color()),
                    );
                }
            }
            ui.add_space(GAP_XS);
            if secondary_button(ui, "Discover emulators & ROM folders").clicked() {
                refresh = true;
            }
        });
        if refresh {
            let found = self.shared.refresh_emulator_discovery();
            self.notice = Some(format!(
                "Found {} emulator(s) and {} ROM folder(s).",
                found.emulators.len(),
                found.rom_folders.len()
            ));
        }
    }

    /// Missed-hours gaps: opens the small reconcile screen.
    fn reconcile_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let (section, terms) = RECONCILE_SEARCH;
        if !search.row(section, terms) {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let gaps = self.shared.pending_missed_gaps();
        let decisions = self.shared.reconcile_decisions();
        let handled = decisions.ignored.len() + decisions.dismissed.len() + decisions.added.len();
        let mut open = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "clock-01", "Missed hours", Some("Gaps"));
            if !gaps.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{} gap(s) between saved sessions of 6 hours to 7 days. Add the real hours, ignore, or dismiss them.",
                            gaps.len()
                        ))
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                    )
                    .wrap(),
                );
                ui.add_space(GAP_SM);
                if primary_button(ui, "Review missed hours").clicked() {
                    open = true;
                }
            } else {
                ui.add(
                    egui::Label::new(
                        RichText::new("No gaps between saved sessions are waiting. Gaps of 6 hours to 7 days appear here when the app was closed or the PC was off.")
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    )
                    .wrap(),
                );
            }
            if handled > 0 {
                ui.label(mono_label(format!("{handled} GAP(S) RESOLVED"), 8.0));
            }
        });
        if open {
            self.dialog = Some(Dialog::Reconcile(ReconcileDialog::new(gaps)));
        }
    }

    fn overlay_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let (section, terms) = OVERLAY_SEARCH;
        if !search.row(section, terms) {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let mut enabled = self.shared.config().overlay_enabled;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "timer-02", "In-play overlay", Some("Windowed"));
            if setting_toggle_wrapped(
                ui,
                "Show a small overlay while tracking",
                "An always-on-top click-through window shows the current session time and today's total. It works over windowed and borderless games. Exclusive full-screen games are not supported: drawing inside them needs DirectX hooks or admin rights, which Game Hours does not use.",
                &mut enabled,
            ) {
                self.shared
                    .update_config(|config| config.overlay_enabled = enabled);
            }
        });
    }

    fn save_playtime_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let (section, terms) = SAVE_PLAYTIME_SEARCH;
        if !search.row(section, terms) {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let mut enabled = self.shared.config().save_playtime_enabled;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "timer-02", "In-game save playtime", Some("Read-only"));
            if setting_toggle_wrapped(
                ui,
                "Read documented save files for in-game playtime",
                "Off by default. When on, Game Hours reads the newest save file of supported games, read-only, and shows the in-game save time next to the tracked total in the game summary. Supported: Minecraft Java statistics and Stardew Valley PC saves. Other games show not checked with a reason. Saves are never written, moved or repaired.",
                &mut enabled,
            ) {
                self.shared
                    .update_config(|config| config.save_playtime_enabled = enabled);
            }
        });
    }

    fn software_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let (section, terms) = SOFTWARE_SEARCH;
        if !search.row(section, terms) {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let mut open = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "list-view", "Test detection", Some("Reasons"));
            ui.add(
                egui::Label::new(
                    RichText::new("See what is running now and, for each app, why it is counted or ignored from the built-in non-game rules and your own answers.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_SM);
            if secondary_button(ui, "Test detection").clicked() {
                open = true;
            }
        });
        if open {
            self.dialog = Some(Dialog::Software(SoftwareDialog::new(
                self.shared.software_report(),
            )));
        }
    }

    fn limits_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let config = self.shared.config();
        let show = search.row(
            &["Daily play limit", "Limits", "Warnings", "Weekday limits"],
            &[
                "Optional per-day-of-week play limit. A tray notification warns once when you are close and once when the limit is hit, and the tray shows a live countdown. Off by default, no shaming language, easy to turn off. Tracking never stops by itself.",
            ],
        );
        if !show {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let mut limit_on =
            config.daily_limit_minutes > 0 || config.daily_limits.values().any(|value| *value > 0);
        let fallback = if config.daily_limit_minutes > 0 {
            config.daily_limit_minutes
        } else {
            90
        };
        let mut days: Vec<u64> = crate::alerts::WEEKDAY_KEYS
            .iter()
            .map(|key| config.daily_limits.get(*key).copied().unwrap_or(fallback))
            .collect();
        let mut changed = false;
        let mut toggled = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(
                ui,
                "timer-02",
                "Daily play limit",
                Some(if limit_on { "On" } else { "Off" }),
            );
            if setting_toggle_wrapped(
                ui,
                "Daily play limit",
                "Off by default. Set a minutes-per-day limit for each weekday; 0 turns that weekday off. The tray shows a live countdown, warns once near the limit and once when it is reached. Nothing is shamed and tracking keeps running until you pause or close the game.",
                &mut limit_on,
            ) {
                toggled = true;
            }
            if limit_on {
                if toggled && days.iter().all(|value| *value == 0) {
                    days = vec![90; 7];
                }
                ui.add_space(GAP_XS);
                for (index, key) in crate::alerts::WEEKDAY_KEYS.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(crate::alerts::WEEKDAY_NAMES[index])
                                .font(FontId::proportional(11.0))
                                .color(text_color()),
                        );
                        let response = ui.add(
                            egui::DragValue::new(&mut days[index])
                                .range(0..=1440)
                                .speed(5)
                                .suffix(" min"),
                        );
                        if response.changed() {
                            changed = true;
                        }
                        if *key == "mon" {
                            ui.label(
                                RichText::new("0 = no limit that day")
                                    .font(FontId::proportional(9.5))
                                    .color(faint_color()),
                            );
                        }
                    });
                }
            }
            ui.add(
                egui::Label::new(
                    RichText::new("Warnings are gentle tray notifications. They work with local-only mode and send nothing to a server. An optional reason can be added on the daily summary when you go past the limit.")
                        .font(FontId::proportional(10.0))
                        .color(muted_color()),
                )
                .wrap(),
            );
        });
        if toggled || changed {
            if limit_on {
                let map: std::collections::BTreeMap<String, u64> = crate::alerts::WEEKDAY_KEYS
                    .iter()
                    .enumerate()
                    .map(|(index, key)| ((*key).to_string(), days[index]))
                    .collect();
                self.shared.update_config(|config| {
                    config.daily_limit_minutes = 0;
                    config.daily_limits = map;
                });
                let active = days.iter().filter(|value| **value > 0).count();
                self.notice = Some(format!("Saved: daily limit set for {active} weekday(s)."));
            } else {
                self.shared.update_config(|config| {
                    config.daily_limit_minutes = 0;
                    config.daily_limits.clear();
                });
                self.notice = Some("Daily play limit is off.".into());
            }
            let _ = std::fs::remove_file(self.shared.paths.root.join("alerts.json"));
        }
    }

    /// Per-game private mode switches. A private game is never recorded, is
    /// left out of totals, the leaderboard and every sync payload.
    fn private_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let config = self.shared.config();
        let mut titles = self
            .cache
            .all
            .iter()
            .map(|session| session.game.clone())
            .collect::<Vec<_>>();
        for game in self.shared.scan_snapshot().results {
            if !crate::nongames::is_non_game_title(&game.name) {
                titles.push(game.name);
            }
        }
        titles.extend(config.private_games.iter().cloned());
        titles.sort_by_key(|title| title.to_lowercase());
        titles.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        titles.retain(|title| !crate::nongames::is_non_game_title(title));
        let section = ["Private games", "Private mode", "Private"];
        let matching = titles
            .iter()
            .filter(|title| search.row(&section, &[title.as_str()]))
            .cloned()
            .collect::<Vec<_>>();
        let show_intro = search.row(
            &section,
            &[
                "Per-game private mode",
                "never record hours or last played",
                "totals, leaderboard and sync",
            ],
        );
        if !show_intro && matching.is_empty() {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let mut change: Option<(String, bool)> = None;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(
                ui,
                "eye-off",
                "Private games",
                Some(&format!(
                    "{} private",
                    config.private_games.len()
                )),
            );
            ui.add(
                egui::Label::new(
                    RichText::new("Turn a game private so it never records hours or last played. Private games are left out of local totals, the leaderboard and every upload or sync. Turn it off any time; history is kept locally.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_SM);
            if matching.is_empty() {
                ui.label(
                    RichText::new("No game titles yet. Play or add a game first.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
            }
            for title in matching.iter().take(60) {
                let mut private = config.is_game_private(title);
                if setting_toggle(
                    ui,
                    title,
                    if private {
                        "Private: not recorded, not in totals, not synced"
                    } else {
                        ""
                    },
                    &mut private,
                ) {
                    change = Some((title.clone(), private));
                }
            }
            if matching.len() > 60 {
                ui.label(mono_label(
                    format!("SHOWING 60 OF {} - SEARCH TO FIND MORE", matching.len()),
                    8.0,
                ));
            }
        });
        if let Some((title, private)) = change {
            self.shared
                .update_config(|config| config.set_game_private(&title, private));
            self.shared.bump();
            self.shared.upload.request_sync();
            self.shared.refresh_leaderboard();
            self.notice = Some(if private {
                format!("{title} is private now. It will not be recorded, counted or synced.")
            } else {
                format!("{title} is no longer private.")
            });
        }
    }

    /// Copyable, redacted detection log for bug reports. Shows what was seen
    /// and why an app was counted or ignored; separate from the app log.
    fn detection_log_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let show = search.row(
            &["Detection log", "Bug report", "Counted or ignored"],
            &[
                "Copy a redacted detection log for a bug report. It shows what was seen and why an app was counted or ignored, with paths and usernames removed. Separate from the crash/application log.",
                "Copy detection log",
            ],
        );
        if !show {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let entries = crate::detlog::entries();
        let count = entries.len();
        let mut copy = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(
                ui,
                "search-01",
                "Detection log",
                Some("For bug reports"),
            );
            ui.add(
                egui::Label::new(
                    RichText::new("Shows each process Game Hours saw and why it was counted, ignored or not counted. Paths and usernames are redacted before saving to detection-log.txt (separate from the application log). Copy it into a bug report.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_SM);
            if count == 0 {
                ui.label(
                    RichText::new("No detection decisions recorded yet.")
                        .font(FontId::proportional(10.5))
                        .color(faint_color()),
                );
            } else {
                ui.label(mono_label(
                    format!("{count} RECORDED DECISION(S) - NEWEST FIRST WHEN COPIED"),
                    8.0,
                ));
                for entry in entries.iter().rev().take(3) {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "{} {} — {}",
                                entry.action.label(),
                                entry.process,
                                entry.reason
                            ))
                            .font(FontId::proportional(10.0))
                            .color(text_color()),
                        )
                        .truncate(),
                    );
                }
            }
            ui.add_space(GAP_SM);
            if secondary_button(ui, "Copy detection log").clicked() {
                copy = true;
            }
        });
        if copy {
            let report = crate::detlog::report();
            match copy_key_with(&report, copy_key_to_clipboard) {
                Ok(()) => {
                    self.notice = Some(
                        "Copied the redacted detection log. Paths and usernames are removed."
                            .into(),
                    );
                }
                Err(err) => self.notice = Some(err),
            }
        }
    }

    fn stores_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let mut disabled = self.shared.config().disabled_stores;
        let mut changed = false;
        let section = ["Stores", "Charts"];
        let stores: Vec<(&str, bool)> = crate::stores::ALL
            .iter()
            .map(|store| (*store, search.row(&section, &[*store])))
            .collect();
        if !stores.iter().any(|(_, show)| *show) {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "store-01", "Stores", Some("Charts"));
            ui.label(
                RichText::new(
                    "Turn a store off to stop tracking it and keep its sessions out of the charts.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                for (store, show) in stores {
                    if !show {
                        continue;
                    }
                    let included = !disabled.iter().any(|item| item.eq_ignore_ascii_case(store));
                    if store_chip(ui, store, included).changed() {
                        changed = true;
                        if included {
                            disabled.push(store.to_string());
                        } else {
                            disabled.retain(|item| !item.eq_ignore_ascii_case(store));
                        }
                    }
                }
            });
            for note in crate::scan::STORE_DETECTION_NOTES {
                ui.add(
                    egui::Label::new(
                        RichText::new(note)
                            .font(FontId::proportional(10.0))
                            .color(faint_color()),
                    )
                    .wrap(),
                );
            }
        });
        if changed {
            self.shared
                .update_config(|config| config.disabled_stores = disabled);
            self.shared.upload.request_sync();
        }
    }

    fn titles_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let config = self.shared.config();
        let mut titles = self
            .cache
            .all
            .iter()
            .map(|session| session.game.clone())
            .collect::<Vec<_>>();
        for game in self.shared.scan_snapshot().results {
            if !crate::nongames::is_non_game_title(&game.name) {
                titles.push(game.name);
            }
        }
        titles.sort_by_key(|title| title.to_lowercase());
        titles.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        titles.sort_by_key(|title| !config.is_hidden_title(title));
        titles.retain(|title| !crate::nongames::is_non_game_title(title));
        let total = titles.len();
        let mut change: Option<(String, bool)> = None;
        let section = ["Titles", "Hide / show", "Hide", "show"];
        let title_visible: Vec<bool> = titles
            .iter()
            .map(|title| search.row(&section, &[title.as_str(), "Hide title", "Show title"]))
            .collect();
        let more_label = if self.titles_all {
            "Show less".to_string()
        } else {
            format!("Show all {total}")
        };
        let show_more =
            total > 5 && search.row(&section, &[more_label.as_str(), "Show all", "Show less"]);
        let show_empty =
            titles.is_empty() && search.row(&section, &["NO TITLES YET", "No titles yet"]);
        if search.active() && !show_empty && !title_visible.iter().any(|show| *show) && !show_more {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "list-view", "Titles", Some("Hide / show"));
            ui.label(
                RichText::new(
                    "Switch a title off to hide it and stop tracking it. Its sessions are kept.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            const PREVIEW: usize = 5;
            if titles.is_empty() {
                ui.label(mono_label("NO TITLES YET", 10.0));
            } else {
                let shown = if search.active() {
                    total
                } else if self.titles_all {
                    total.min(60)
                } else {
                    total.min(PREVIEW)
                };
                for (title, show) in titles
                    .iter()
                    .take(shown)
                    .zip(title_visible.iter().take(shown))
                {
                    if !*show {
                        continue;
                    }
                    let mut enabled = !config.is_hidden_title(title);
                    if setting_toggle(ui, title, "", &mut enabled) {
                        change = Some((title.clone(), !enabled));
                    }
                }
                if show_more {
                    ui.add_space(GAP_SM);
                    if secondary_button(ui, &more_label).clicked() {
                        self.titles_all = !self.titles_all;
                    }
                }
                if !search.active() && self.titles_all && total > 60 {
                    ui.add_space(GAP_SM);
                    ui.label(mono_label(format!("SHOWING 60 OF {total}"), 10.0));
                }
            }
        });
        if let Some((title, hidden)) = change {
            self.shared
                .update_config(|config| config.set_title_hidden(&title, hidden));
            self.shared.upload.request_sync();
        }
    }

    /// The programs the rule refused, with the reason. This sits below the
    /// other settings and grows with its content, so the page stays one scroll.
    fn left_out_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let skipped = crate::nongames::skipped();
        let groups = crate::nongames::grouped_skipped(&skipped);
        let section = ["Left out", "programs", "rule reason"];
        let intro = "These programs are not games, so no list can show them. Each group is one rule reason; open a group to read its rows.";
        let group_visible: Vec<bool> = groups
            .iter()
            .map(|(group, rows)| {
                search.row(&section, &[group.label()])
                    || rows
                        .iter()
                        .any(|item| search.row(&section, &[item.name.as_str(), item.reason]))
            })
            .collect();
        let card_matches = search.row(&section, &[intro, "NONE SEEN YET"])
            || group_visible.iter().any(|show| *show);
        if !card_matches {
            return;
        }
        if !self.left_out_seeded && !skipped.is_empty() {
            if let Some((index, _)) = groups
                .iter()
                .enumerate()
                .find(|(_, (_, rows))| !rows.is_empty())
            {
                self.left_out_open[index] = true;
            }
            self.left_out_seeded = true;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(
                ui,
                "filter",
                "Left out",
                Some(&format!("{} programs", skipped.len())),
            );
            ui.label(
                RichText::new(
                    "These programs are not games, so no list can show them. Each group is one rule reason; open a group to read its rows.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            if skipped.is_empty() {
                ui.label(mono_label("NONE SEEN YET", 10.0));
                return;
            }

            let total = skipped.len();
            if total > LEFT_OUT_LIMIT {
                ui.horizontal(|ui| {
                    if self.left_out_all {
                        ui.label(mono_label(format!("SHOWING ALL {total}"), 10.0));
                        if secondary_button(ui, "Show less").clicked() {
                            self.left_out_all = false;
                        }
                    } else {
                        ui.label(mono_label(
                            format!("SHOWING THE FIRST {LEFT_OUT_LIMIT} OF {total}"),
                            7.5,
                        ));
                        if secondary_button(ui, "Show all").clicked() {
                            self.left_out_all = true;
                            self.left_out_open = [true; 5];
                        }
                    }
                });
                ui.add_space(GAP_XS);
            }

            let mut remaining = if self.left_out_all {
                usize::MAX
            } else {
                LEFT_OUT_LIMIT
            };
            for (index, (group, rows)) in groups.iter().enumerate() {
                if !group_visible[index] {
                    continue;
                }
                let group_match = search.row(&section, &[group.label()]);
                let visible_rows: Vec<_> = if group_match {
                    crate::nongames::rows_newest_first(rows).collect()
                } else {
                    crate::nongames::rows_newest_first(rows)
                        .filter(|item| {
                            search.row(&section, &[item.name.as_str(), item.reason])
                        })
                        .collect()
                };
                let open = self.left_out_open[index];
                let marker = if open { "-" } else { "+" };
                let header = format!("{marker}  {}", group.label());
                let visible_count = visible_rows.len();
                let meta = count_label(visible_count, "program", "programs");
                if crate::ui_theme::choice_row(ui, open, &header, &meta, 36.0).changed() {
                    self.left_out_open[index] = !open;
                }
                if open {
                    let take = visible_count.min(remaining);
                    for item in visible_rows.into_iter().take(take) {
                        kv_row(
                            ui,
                            24.0,
                            item.name.as_str(),
                            FontId::proportional(11.0),
                            text_color(),
                            item.reason,
                            FontId::proportional(10.0),
                            muted_color(),
                        );
                    }
                    remaining = remaining.saturating_sub(take);
                    if take < visible_count {
                        let note = if take == 0 {
                            format!("NOT SHOWN: THE {LEFT_OUT_LIMIT}-ROW LIMIT IS REACHED")
                        } else {
                            format!("SHOWING {take} OF {visible_count} IN THIS GROUP")
                        };
                        ui.label(mono_label(note, 10.0));
                    }
                }
                ui.add_space(GAP_XS);
            }
        });
    }

    /// The apps marked "This is not a game", with a one-click restore. A
    /// restore brings the app back as a game; sessions deleted by hand stay
    /// deleted, and the card says so.
    fn ignored_apps_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let rules = self.shared.config().active_ignored_apps();
        let mut undo: Option<crate::apprules::AppRule> = None;
        let section = ["Ignored apps", "Ignored", "not a game"];
        let row_visible: Vec<bool> = rules
            .iter()
            .map(|rule| {
                let note = if !rule.path.is_empty() {
                    format!("{} · {}", rule.exe, rule.path)
                } else {
                    rule.exe.clone()
                };
                search.row(
                    &section,
                    &[rule.name.as_str(), note.as_str(), "Restore as a game"],
                )
            })
            .collect();
        let show_empty = rules.is_empty()
            && search.row(&section, &["NO IGNORED APPS YET", "No ignored apps yet"]);
        if !row_visible.iter().any(|show| *show) && !show_empty {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(
                ui,
                "eye-off",
                "Ignored apps",
                Some(&format!("{} apps", rules.len())),
            );
            ui.label(
                RichText::new(
                    "Apps marked not a game. They stay out of the library, search and totals. Restoring one brings the app back as a game. It does not bring back sessions you already deleted.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            if rules.is_empty() {
                ui.label(mono_label("NO IGNORED APPS YET", 10.0));
                return;
            }
            for (rule, show) in rules.iter().zip(row_visible.iter()) {
                if !*show {
                    continue;
                }
                let note = if !rule.path.is_empty() {
                    format!("{} · {}", rule.exe, rule.path)
                } else {
                    rule.exe.clone()
                };
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 64.0).max(120.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(width, 34.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&rule.name)
                                        .font(FontId::proportional(11.5))
                                        .color(text_color()),
                                )
                                .truncate(),
                            );
                            if !note.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(truncate(&note, 88))
                                            .font(mono(10.0))
                                            .color(faint_color()),
                                    )
                                    .truncate(),
                                );
                            }
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let undo_label = format!("Restore {} as a game", rule.name);
                        let enabled = ui.is_enabled();
                        let response = quiet_button(ui, "Restore as a game");
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Button, enabled, &undo_label)
                        });
                        if response.clicked() {
                            undo = Some(rule.clone());
                        }
                    });
                });
            }
        });
        if let Some(rule) = undo {
            self.shared.undo_app_rule(&rule);
        }
    }

    fn cleaner_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let section = ["Cleaner", "Recycle Bin"];
        let show_toggle = search.row(
            &section,
            &[
                "Auto-clean Recycle Bin",
                "Empty the Windows Recycle Bin once when Game Hours starts.",
                "This deletes all items in the Windows Recycle Bin only. It never touches files outside the Recycle Bin. It uses the normal Windows Recycle Bin and needs no admin rights.",
            ],
        );
        let show_status = search.row(
            &section,
            &[
                "Cleaner last run",
                "cleaner-log.txt",
                "Cleaner has not run yet.",
            ],
        );
        if !(show_toggle || show_status) {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "trash", "Cleaner", Some("Recycle Bin"));
            if show_toggle {
                let mut auto_clean = self.shared.config().enabled(Setting::AutoCleanRecycleBin);
                if setting_toggle_wrapped(
                    ui,
                    "Auto-clean Recycle Bin",
                    "When on, Game Hours empties the Windows Recycle Bin once each time it starts. This deletes all items in the Windows Recycle Bin only, never files outside it. It uses the normal Recycle Bin and needs no admin rights.",
                    &mut auto_clean,
                ) {
                    self.shared.update_config(|config| {
                        config.set_enabled(Setting::AutoCleanRecycleBin, auto_clean)
                    });
                }
            }
            if show_status {
                let last = crate::cleaner::last_log_line(&self.shared.paths.root)
                    .unwrap_or_else(|| "Cleaner has not run yet.".to_string());
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("Last cleaner check: {last}"))
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    )
                    .wrap(),
                );
            }
        });
    }

    fn data_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let mut pick_import = false;
        let section = ["Data & maintenance", "Local ledger", "Data", "maintenance"];
        let show_storage = search.row(
            &section,
            &[
                "Storage",
                "Open folder",
                "Data folder",
                "stored",
                "games watched",
                "on disk",
            ],
        );
        let show_scan = search.row(&section, &["Scan for games"]);
        let show_remove = search.row(&section, &["Remove game"]);
        let show_add = search.row(&section, &["Add game"]);
        let show_export_json = search.row(&section, &["Export JSON"]);
        let show_export_csv = search.row(&section, &["Export CSV"]);
        let show_restore = search.row(&section, &["Restore backup", "Restore backup…"]);
        let show_import = search.row(&section, &["Import JSON", "Import JSON…"]);
        let show_full_export = search.row(
            &section,
            &[
                "Export everything",
                "Full export",
                "Export all data",
                "single file",
            ],
        );
        let show_full_import = search.row(
            &section,
            &[
                "Import everything",
                "Full import",
                "Import full export",
                "another PC",
            ],
        );
        let show_use_import = search.row(&section, &["Use import.json", "import.json"]);
        let show_playnite_library = search.row(
            &section,
            &[
                "Import from Playnite",
                "Playnite library",
                "installed Playnite",
            ],
        );
        let show_playnite_csv = search.row(
            &section,
            &["Import Playnite CSV", "Playnite export", "Playnite file"],
        );
        let show_delete_all = search.row(
            &section,
            &["Delete everything", "Delete all data", "Reset app", "Wipe"],
        );
        let show_files = search.row(&section, &["sessions.json", "games.json", "config.json"]);
        let show_first_buttons = show_scan || show_remove || show_add;
        let show_second_buttons = show_export_json
            || show_export_csv
            || show_restore
            || show_import
            || show_use_import
            || show_full_export
            || show_full_import
            || show_playnite_library
            || show_playnite_csv
            || show_delete_all;
        if !(show_storage || show_first_buttons || show_second_buttons || show_files) {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "database", "Data & maintenance", Some("Local ledger"));
            ui.add_space(GAP_XS);
            ui.add(
                egui::Label::new(
                    RichText::new(self.shared.data_health_report())
                        .font(FontId::proportional(10.0))
                        .color(muted_color()),
                )
                .wrap(),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(crate::trustlog::verify(&self.shared.paths.root).label)
                        .font(FontId::proportional(10.0))
                        .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_SM);
            let mut gaps = RowGaps::default();
            if show_storage {
                gaps.gap(ui, 0.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        let path_w = (ui.available_width()
                            - pill_button_width(ui, Some("folder-01"), "Open folder")
                            - GAP_MD)
                            .max(80.0);
                        ui.set_max_width(path_w);
                        ui.label(mono_label("STORAGE", 10.0));
                        ui.add_space(GAP_XS);
                        ui.add(
                            egui::Label::new(
                                RichText::new(truncate(
                                    &self.shared.paths.root.display().to_string(),
                                    72,
                                ))
                                .font(mono(10.0))
                                .color(text_color()),
                            )
                            .truncate(),
                        );
                        ui.add_space(GAP_XS);
                        let folder_size = format_bytes(self.shared.data_folder_bytes());
                        ui.label(
                            RichText::new(format!(
                                "{} stored · {} games watched · {} on disk",
                                count_label(self.cache.all.len(), "session", "sessions"),
                                self.shared.tracked_games().len(),
                                folder_size
                            ))
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                        );
                        if let Ok(text) = std::fs::read_to_string(
                            self.shared.paths.root.join("non-games-removed.txt"),
                        ) {
                            if let Some(first) = text.lines().next() {
                                ui.label(
                                    RichText::new(first)
                                        .font(FontId::proportional(10.5))
                                        .color(muted_color()),
                                );
                            }
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primary_icon_button(ui, "folder-01", "Open folder").clicked() {
                            self.shared.open_data_folder();
                        }
                    });
                });
            }
            if show_first_buttons {
                gaps.gap(ui, GAP_MD);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                    if show_scan && secondary_icon_button(ui, "radar-01", "Scan for games").clicked()
                    {
                        self.screen = Screen::Library;
                    }
                    if show_remove && secondary_icon_button(ui, "trash", "Remove game").clicked() {
                        self.dialog = Some(Dialog::Remove(RemoveGames::new()));
                    }
                    if show_add && secondary_icon_button(ui, "add-01", "Add game").clicked() {
                        self.dialog = Some(Dialog::Track(TrackProcess::new(
                            self.shared.config().game_folders,
                        )));
                    }
                });
            }
            if show_second_buttons {
                gaps.gap(ui, GAP_SM);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                    let root = self.shared.paths.root.clone();
                    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
                    if show_export_json
                        && secondary_icon_button(ui, "download-01", "Export JSON").clicked()
                    {
                        let path = root.join(format!("sessions-export-{stamp}.json"));
                        match self.shared.sessions.export_json(&path) {
                            Ok(()) => {
                                self.notice =
                                    Some(format!("Exported playtime to {}", path.display()))
                            }
                            Err(err) => self.notice = Some(format!("Export failed: {err}")),
                        }
                    }
                    if show_export_csv
                        && secondary_icon_button(ui, "download-01", "Export CSV").clicked()
                    {
                        let path = root.join(format!("sessions-export-{stamp}.csv"));
                        match self.shared.sessions.export_csv(&path) {
                            Ok(()) => {
                                self.notice =
                                    Some(format!("Exported playtime to {}", path.display()))
                            }
                            Err(err) => self.notice = Some(format!("Export failed: {err}")),
                        }
                    }
                    if show_restore
                        && secondary_icon_button(ui, "database", "Restore backup…").clicked()
                    {
                        self.dialog = Some(Dialog::Restore(RestoreBackupDialog::new(
                            self.shared.list_backups(),
                        )));
                    }
                    if show_import
                        && secondary_icon_button(ui, "upload-01", "Import JSON…").clicked()
                    {
                        pick_import = true;
                    }
                    if show_use_import
                        && secondary_icon_button(ui, "upload-01", "Use import.json").clicked()
                    {
                        let source = root.join("import.json");
                        if !source.exists() {
                            self.notice = Some(
                                "No import.json in the data folder — use Import JSON… to choose a file"
                                    .into(),
                            );
                        } else {
                            match self.shared.sessions.import_json(&source) {
                                Ok(result) => {
                                    let done = root.join(format!("import.done-{stamp}.json"));
                                    let _ = std::fs::rename(&source, &done);
                                    self.shared.bump();
                                    self.rebuild();
                                    self.shared.sync.request_push();
                                    self.dialog = Some(Dialog::ImportResult(ImportResultDialog::new(
                                        result,
                                        "import.json",
                                    )));
                                }
                                Err(err) => {
                                    self.notice = Some(format!("Import failed (import.json): {err}"))
                                }
                            }
                        }
                    }
                    if show_full_export
                        && secondary_icon_button(ui, "download-01", "Export everything").clicked()
                    {
                        let path = root.join(format!("gamehours-export-{stamp}.json"));
                        match crate::fullbackup::write_full_export(&self.shared, &path) {
                            Ok(export) => {
                                self.notice = Some(format!(
                                    "Exported {} session(s), games, extras and settings to {}",
                                    export.sessions.len(),
                                    path.display()
                                ));
                            }
                            Err(err) => self.notice = Some(format!("Export failed: {err}")),
                        }
                    }
                    if show_full_import
                        && secondary_icon_button(ui, "upload-01", "Import everything").clicked()
                    {
                        if let Some(path) = pick_import_file() {
                            match crate::fullbackup::preview_full_import(&path) {
                                Ok(preview) => {
                                    self.dialog = Some(Dialog::FullImport(FullImportDialog::new(preview)));
                                }
                                Err(err) => {
                                    let name = path
                                        .file_name()
                                        .and_then(|part| part.to_str())
                                        .unwrap_or("file");
                                    self.notice = Some(format!("Import failed ({name}): {err}"));
                                }
                            }
                        }
                    }
                    if show_playnite_library
                        && secondary_icon_button(ui, "upload-01", "Import from Playnite").clicked()
                    {
                        match crate::playnite::installed_library_path() {
                            Some(path) => match crate::playnite::preview_from_path(&path) {
                                Ok(preview) => {
                                    self.dialog = Some(Dialog::PlayniteImport(PlayniteImportDialog::new(preview)));
                                }
                                Err(err) => self.notice = Some(format!("Playnite import failed: {err}")),
                            },
                            None => {
                                self.notice = Some(
                                    "Playnite was not found at %APPDATA%\\Playnite\\library\\games.db. Export your Playnite library to CSV and use Import Playnite CSV.".into(),
                                );
                            }
                        }
                    }
                    if show_playnite_csv
                        && secondary_icon_button(ui, "upload-01", "Import Playnite CSV").clicked()
                    {
                        if let Some(path) = pick_playnite_file() {
                            match crate::playnite::preview_from_path(&path) {
                                Ok(preview) => {
                                    self.dialog = Some(Dialog::PlayniteImport(PlayniteImportDialog::new(preview)));
                                }
                                Err(err) => {
                                    let name = path
                                        .file_name()
                                        .and_then(|part| part.to_str())
                                        .unwrap_or("file");
                                    self.notice = Some(format!("Playnite import failed ({name}): {err}"));
                                }
                            }
                        }
                    }
                    if show_delete_all
                        && secondary_icon_button(ui, "trash", "Delete everything").clicked()
                    {
                        self.dialog = Some(Dialog::Confirm(ConfirmDialog::new(
                            "Delete everything in Game Hours on this PC? This removes all sessions, settings, added games, imported hours, extras, caches, screenshots, covers, backups and logs. It cannot be undone. Nothing is sent to the server and local-only mode stays as it is.",
                            PendingDelete::Everything,
                        )));
                    }
                });
            }
            if show_files {
                gaps.gap(ui, GAP_MD);
                ui.label(
                    RichText::new("sessions.json  ·  games.json  ·  config.json")
                        .font(mono(10.0))
                        .color(faint_color()),
                );
            }
        });
        if pick_import {
            if let Some(path) = pick_import_file() {
                self.import_sessions_from(&path);
            }
        }
    }

    fn import_sessions_from(&mut self, path: &std::path::Path) {
        let name = path
            .file_name()
            .and_then(|part| part.to_str())
            .map(str::to_string)
            .unwrap_or_else(|| path.display().to_string());
        match self.shared.sessions.import_json(path) {
            Ok(result) => {
                self.shared.bump();
                self.rebuild();
                self.shared.sync.request_push();
                self.dialog = Some(Dialog::ImportResult(ImportResultDialog::new(result, name)));
            }
            Err(err) => self.notice = Some(format!("Import failed ({name}): {err}")),
        }
    }

    /// Short plain-words privacy note, with a link to the website page.
    fn local_only_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let mut local_only = self.shared.config().local_only;
        let mut changed = false;
        let section = ["Local-only mode", "Local only", "local-only"];
        let show = search.row(
            &section,
            &[
                "When this is on, Game Hours sends nothing to the Game Hours server: no key hash, device, game names, sessions, ratings, rules, goals or deletes. The leaderboard and web sign-in are off.",
                "Local-only mode",
                "Turning this off lets Game Hours sync your data to the web dashboard again.",
                "Tracking, library, stats, charts, reviews, goals and export work on local data with this on.",
            ],
        );
        if !show {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(
                ui,
                "shield-01",
                "Local-only mode",
                Some(if local_only { "On" } else { "Off" }),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "When this is on, Game Hours sends nothing to the Game Hours server: no key hash, device, game names, sessions, ratings, rules, goals or deletes. The leaderboard and web sign-in are off.",
                    )
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_SM);
            ui.horizontal(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new("Local-only mode")
                            .font(FontId::proportional(12.0))
                            .color(text_color()),
                    )
                    .truncate(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if switch(ui, "Local-only mode", &mut local_only).changed() {
                        changed = true;
                    }
                });
            });
            ui.add_space(GAP_XS);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "Turning this off lets Game Hours sync your data to the web dashboard again.",
                    )
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
                )
                .wrap(),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "Tracking, library, stats, charts, reviews, goals and export work on local data with this on.",
                    )
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
                )
                .wrap(),
            );
        });
        if changed {
            self.shared.set_local_only(local_only);
            self.notice = Some(if local_only {
                "Local-only mode is on. Nothing is sent to the Game Hours server.".into()
            } else {
                "Local-only mode is off. Game Hours may sync to the web dashboard again.".into()
            });
        }
    }

    /// Field-by-field list built from the real upload payload code.
    fn transparency_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let config = self.shared.config();
        let section = [
            "Upload transparency",
            "What leaves this PC",
            "Upload fields",
            "Transparency",
        ];
        let show = search.row(
            &section,
            &[
                "Upload transparency",
                "field by field",
                "what leaves this PC",
                "local-only mode",
            ],
        );
        if !show {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let mut open_help = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(
                ui,
                "upload-01",
                "Upload transparency",
                Some("Field by field"),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(crate::transparency::status_line(config.local_only))
                        .font(FontId::proportional(10.5))
                        .color(text_color()),
                )
                .wrap(),
            );
            let mut last_group = "";
            for row in crate::transparency::SENT_FIELDS {
                if row.group != last_group {
                    last_group = row.group;
                    ui.add_space(GAP_XS);
                    ui.label(mono_label(row.group.to_uppercase(), 8.0));
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{} - {}", row.field, row.detail))
                            .font(mono(9.0))
                            .color(muted_color()),
                    )
                    .wrap(),
                );
            }
            ui.add_space(GAP_SM);
            ui.label(mono_label("STAYS ON THIS PC", 8.0));
            for (title, detail) in crate::transparency::STAYS_LOCAL {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{title} - {detail}"))
                            .font(FontId::proportional(10.0))
                            .color(muted_color()),
                    )
                    .wrap(),
                );
            }
            ui.add_space(GAP_SM);
            if secondary_button(ui, "Open upload help page").clicked() {
                open_help = true;
            }
        });
        if open_help {
            if let Err(err) = open::that("https://gamehours.pages.dev/help/what-leaves-my-pc") {
                self.notice = Some(format!("Could not open the upload help page: {err}"));
            }
        }
    }

    /// Published idle CPU and memory measurement from the real release build.
    fn performance_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let section = ["Performance", "Benchmark", "Performance budget"];
        let show = search.row(
            &section,
            &[
                "Performance budget",
                "Idle CPU",
                "memory use",
                "benchmark",
                "measured",
            ],
        );
        if !show {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "chart-02", "Performance", Some("Measured"));
            match crate::perf::published() {
                Ok(snapshot) => {
                    for line in crate::perf::summary_lines(&snapshot) {
                        ui.add(
                            egui::Label::new(
                                RichText::new(line)
                                    .font(FontId::proportional(10.5))
                                    .color(muted_color()),
                            )
                            .wrap(),
                        );
                    }
                }
                Err(_) => {
                    ui.add(
                        egui::Label::new(
                            RichText::new("The published performance result could not be read.")
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                        )
                        .wrap(),
                    );
                }
            }
        });
    }

    fn privacy_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let mut open_page = false;
        let section = ["Privacy", "On this PC"];
        let line_visible: Vec<bool> = PRIVACY_LINES
            .iter()
            .map(|line| search.row(&section, &[*line]))
            .collect();
        let show_open = search.row(
            &section,
            &["Open privacy page", "privacy page", "website privacy"],
        );
        if !line_visible.iter().any(|show| *show) && !show_open {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "shield-01", "Privacy", Some("On this PC"));
            for (line, show) in PRIVACY_LINES.iter().zip(line_visible.iter()) {
                if !*show {
                    continue;
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(*line)
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    )
                    .wrap(),
                );
            }
            if show_open {
                ui.add_space(GAP_SM);
                if secondary_icon_button(ui, "shield-01", "Open privacy page").clicked() {
                    open_page = true;
                }
            }
        });
        if open_page {
            if let Err(err) = open::that(PRIVACY_URL) {
                self.notice = Some(format!("Could not open the privacy page: {err}"));
            }
        }
    }

    /// The account key for the web dashboard, with copy and QR actions.
    fn account_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        if self.shared.config().local_only {
            let section = ["Web sign-in", "Off"];
            let show = search.row(
                &section,
                &[
                    "Web sign-in is off while local-only mode is on. Turn it off above to use the web dashboard.",
                    "Web sign-in",
                ],
            );
            if !show {
                return;
            }
            if *drawn {
                ui.add_space(GAP_MD);
            }
            *drawn = true;
            tight_card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                card_heading(ui, "key-01", "Web sign-in", Some("Off"));
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Web sign-in is off while local-only mode is on. Turn it off above to use the web dashboard.",
                        )
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                    )
                    .wrap(),
                );
            });
            return;
        }
        let key = self.shared.upload.key().to_string();
        let busy = self.shared.account_busy();
        let mut copy = false;
        let mut show_qr = false;
        let mut reset_key = false;
        let mut toggle_key = false;
        let shown_key = if self.key_hidden {
            mask_key(&key)
        } else {
            key.clone()
        };
        let section = ["Web sign-in", "Phone", "gamehours.pages.dev"];
        let show_info = search.row(
            &section,
            &[
                "Use this key on gamehours.pages.dev, or scan the QR code to sign in on your phone.",
                "Web sign-in key",
                "key",
            ],
        );
        let show_copy = search.row(&section, &["Copy key"]);
        let show_toggle = search.row(&section, &["Show key", "Hide key"]);
        let show_qr_control = search.row(&section, &["Show QR", "QR code"]);
        let show_reset = search.row(&section, &["Reset key", "Reset key…"]);
        let show_busy = busy && search.row(&section, &["Resetting the web key…"]);
        let show_buttons = show_copy || show_toggle || show_qr_control || show_reset;
        if !(show_info || show_buttons || show_busy) {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "key-01", "Web sign-in", Some("Phone"));
            if show_info {
                ui.label(
                    RichText::new(
                        "Use this key on gamehours.pages.dev, or scan the QR code to sign in on your phone.",
                    )
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
                );
                ui.add_space(GAP_MD);
                ui.add(
                    egui::Label::new(
                        RichText::new(&shown_key)
                            .font(mono_semibold(13.0))
                            .color(text_color()),
                    )
                    .selectable(true),
                );
            }
            if show_buttons {
                if show_info {
                    ui.add_space(GAP_MD);
                }
                ui.horizontal_wrapped(|ui| {
                    if show_copy && primary_icon_button(ui, "key-01", "Copy key").clicked() {
                        copy = true;
                    }
                    if show_toggle
                        && secondary_icon_button(
                            ui,
                            "eye-off",
                            if self.key_hidden { "Show key" } else { "Hide key" },
                        )
                        .clicked()
                    {
                        toggle_key = true;
                    }
                    if show_qr_control
                        && secondary_icon_button(ui, "qr-code-01", "Show QR").clicked()
                    {
                        show_qr = true;
                    }
                    if show_reset {
                        let clicked = ui
                            .add_enabled_ui(!busy, |ui| {
                                secondary_icon_button(ui, "alert-circle", "Reset key…")
                            })
                            .inner
                            .clicked();
                        if clicked {
                            reset_key = true;
                        }
                    }
                });
            }
            if show_busy {
                ui.add_space(GAP_XS);
                ui.label(
                    RichText::new("Resetting the web key…")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
            }
        });
        if copy {
            if let Err(message) = copy_key_with(&key, copy_key_to_clipboard) {
                self.notice = Some(message);
            }
        }
        if toggle_key {
            self.key_hidden = !self.key_hidden;
        }
        if show_qr {
            self.dialog = Some(Dialog::KeyQr(KeyQrDialog::new(&key)));
        }
        if reset_key {
            self.dialog = Some(Dialog::KeyReset(KeyResetDialog::new()));
        }
    }

    fn conflicts_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let conflicts = self.shared.conflicts();
        if conflicts.is_empty() {
            return;
        }
        let section = ["Sync conflicts", "sync conflicts", "pending", "sync"];
        let intro = if conflicts.len() == 1 {
            "This session was edited differently on two devices. Nothing was pushed yet — pick a version to resume sync."
        } else {
            "These sessions were edited differently on two devices. Nothing was pushed yet — pick a version for each to resume sync."
        };
        let show = search.row(
            &section,
            &[
                intro,
                "Keep mine",
                "Use theirs",
                "Keep all mine",
                "Use all theirs",
            ],
        ) || conflicts
            .iter()
            .any(|conflict| search.row(&section, &[conflict.local.game.as_str()]));
        if !show {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        let mut action: Option<(String, bool)> = None;
        let mut resolve_all: Option<bool> = None;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(
                ui,
                "alert-circle",
                "Sync conflicts",
                Some(&format!("{} pending", conflicts.len())),
            );
            ui.label(
                RichText::new(intro)
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            for conflict in &conflicts {
                soft_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(&conflict.local.game)
                            .font(display_font(13.0))
                            .color(text_color()),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Mine: {} · {} · {}",
                            session_range(&conflict.local),
                            fmt_duration(conflict.local.duration, false),
                            if conflict.local.deleted {
                                "deleted"
                            } else {
                                "kept"
                            }
                        ))
                        .font(mono(10.0))
                        .color(muted_color()),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Theirs: {} · {} · {}",
                            session_range(&conflict.remote),
                            fmt_duration(conflict.remote.duration, false),
                            if conflict.remote.deleted {
                                "deleted"
                            } else {
                                "kept"
                            }
                        ))
                        .font(mono(10.0))
                        .color(muted_color()),
                    );
                    ui.add_space(GAP_SM);
                    ui.horizontal(|ui| {
                        if quiet_button(ui, "Keep mine").clicked() {
                            action = Some((conflict.id.clone(), false));
                        }
                        if primary_button(ui, "Use theirs").clicked() {
                            action = Some((conflict.id.clone(), true));
                        }
                    });
                });
                ui.add_space(GAP_SM);
            }
            ui.horizontal(|ui| {
                if quiet_button(ui, "Keep all mine").clicked() {
                    resolve_all = Some(false);
                }
                if primary_button(ui, "Use all theirs").clicked() {
                    resolve_all = Some(true);
                }
            });
        });
        if let Some((id, use_remote)) = action {
            self.shared.resolve_conflict(&id, use_remote);
        }
        if let Some(use_remote) = resolve_all {
            self.shared.resolve_all_conflicts(use_remote);
        }
    }

    fn updates_card(&mut self, ui: &mut Ui, search: &SettingsSearch, drawn: &mut bool) {
        let status = self.shared.update_status();
        let checking = status.starts_with("Checking for updates");
        let info = self.shared.update_info();
        let auto_note = info
            .as_ref()
            .map(|info| self.shared.update_auto_note(info, utcnow()));
        let mut check_now = false;
        let mut update_now = false;
        let mut notes = false;
        let mut rollback_now = false;
        let rollback_ready = crate::updater::rollback_available();
        let mut auto_update = self.shared.config().enabled(Setting::AutoUpdate);
        let mut toggle_auto = false;
        let store_managed = crate::updater::updates_managed_by_store();
        let section = ["Updates", "Microsoft Store", "GitHub", "Update"];
        let show_auto = !store_managed
            && search.row(
                &section,
                &[
                    "Automatic updates",
                    "At 08:00 each morning, when no game is running, install a newer release and restart. Off stops all automatic installs; Check now still works.",
                    "Check now",
                ],
            );
        let show_status = search.row(&section, &["Update status", status.as_str()]);
        let info_text = info.as_ref().map(|info| {
            let note = if auto_update {
                auto_note.clone().unwrap_or_default()
            } else {
                "Automatic updates are off. Use Update now to install it.".into()
            };
            format!("Update {} is ready. {note}", info.version)
        });
        let show_info = info_text
            .as_deref()
            .is_some_and(|text| search.row(&section, &[text]));
        let show_check = !store_managed && search.row(&section, &["Check now", "Checking…"]);
        let show_update = info.is_some() && search.row(&section, &["Update now"]);
        let show_notes = info.is_some() && search.row(&section, &["Release notes"]);
        let show_rollback = !store_managed
            && rollback_ready
            && search.row(
                &section,
                &["Go back to last version", "Rollback", "Previous version"],
            );
        let show_buttons = show_check || show_update || show_notes || show_rollback;
        if !(show_auto || show_status || show_info || show_buttons) {
            return;
        }
        if *drawn {
            ui.add_space(GAP_MD);
        }
        *drawn = true;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(
                ui,
                "system-update-01",
                "Updates",
                Some(if store_managed { "Microsoft Store" } else { "GitHub" }),
            );
            let mut gaps = RowGaps::default();
            if show_auto {
                gaps.gap(ui, 0.0);
                if setting_toggle(
                    ui,
                    "Automatic updates",
                    "At 08:00 each morning, when no game is running, install a newer release and restart. Off stops all automatic installs; Check now still works.",
                    &mut auto_update,
                ) {
                    toggle_auto = true;
                }
            }
            if show_status {
                gaps.gap(ui, GAP_SM);
                ui.label(
                    RichText::new(&status)
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
            }
            if show_info {
                if let Some(text) = &info_text {
                    gaps.gap(ui, if show_status { 0.0 } else { GAP_SM });
                    ui.label(
                        RichText::new(text)
                            .font(FontId::proportional(10.5))
                            .color(text_color()),
                    );
                }
            }
            if show_buttons {
                gaps.gap(ui, GAP_MD);
                ui.horizontal_wrapped(|ui| {
                    if show_check {
                        let clicked = ui
                            .add_enabled_ui(!checking, |ui| {
                                secondary_icon_button(
                                    ui,
                                    "refresh-01",
                                    if checking { "Checking…" } else { "Check now" },
                                )
                            })
                            .inner
                            .clicked();
                        if clicked {
                            check_now = true;
                        }
                    }
                    if show_update
                        && primary_icon_button(ui, "download-04", "Update now").clicked()
                    {
                        update_now = true;
                    }
                    if show_notes && quiet_button(ui, "Release notes").clicked() {
                        notes = true;
                    }
                    if show_rollback
                        && secondary_icon_button(ui, "refresh-01", "Go back to last version").clicked()
                    {
                        rollback_now = true;
                    }
                });
                if show_rollback {
                    ui.add_space(GAP_XS);
                    ui.label(
                        RichText::new("Rollback restores the previous copy saved by the last update. Game Hours uses one stable channel only - no beta or preview builds.")
                            .font(FontId::proportional(10.0))
                            .color(muted_color()),
                    );
                }
            }
        });
        if toggle_auto {
            self.shared
                .update_config(|config| config.set_enabled(Setting::AutoUpdate, auto_update));
        }
        if check_now {
            self.shared.check_updates();
        }
        if update_now {
            if let Some(info) = info {
                self.dialog = Some(Dialog::Update(UpdateConfirmDialog::new(info.version)));
            }
        }
        if notes {
            if let Err(err) = self.shared.open_release_notes() {
                self.notice = Some(err);
            }
        }
        if rollback_now {
            if let Err(err) = self.shared.rollback_update() {
                self.notice = Some(err);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_are_shown_in_binary_units() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(1024 * 1024), "1.0 MB");
        assert_eq!(format_bytes(250 * 1024 * 1024), "250 MB");
        assert_eq!(format_bytes(3 * 1024 * 1024 * 1024), "3.0 GB");
    }

    #[test]
    fn zoom_scale_is_clamped_and_maps_to_a_level() {
        assert_eq!(clamp_ui_scale(0.2), 0.8);
        assert_eq!(clamp_ui_scale(9.0), 1.5);
        assert_eq!(clamp_ui_scale(f32::NAN), 1.0);
        assert_eq!(clamp_ui_scale(1.154), 1.15);
        assert_eq!(ui_scale_key(0.9), "0.9");
        assert_eq!(ui_scale_key(1.0), "1.0");
        assert_eq!(ui_scale_key(1.12), "1.15");
        assert_eq!(ui_scale_key(1.5), "1.3");
    }

    #[test]
    fn weekly_goal_label_reads_in_hours_and_minutes() {
        assert_eq!(goal_minutes_label(0), "off");
        assert_eq!(goal_minutes_label(45), "45m");
        assert_eq!(goal_minutes_label(300), "5h 0m");
        assert_eq!(goal_minutes_label(630), "10h 30m");
    }

    #[test]
    fn last_played_label_names_the_date_or_never() {
        assert_eq!(last_played_label(None), "Last played: never");
        assert_eq!(last_played_label(Some("  ")), "Last played: never");
        let label = last_played_label(Some("2026-12-22T18:20:00Z"));
        assert!(label.starts_with("Last played "), "{label}");
        assert!(label.contains("2026"), "{label}");
        assert_eq!(
            last_played_label(Some("not a date")),
            "Last played not a date"
        );
    }

    fn card_visible(search: &SettingsSearch, section: &[&str], rows: &[&[&str]]) -> bool {
        rows.iter().any(|terms| search.row(section, terms))
    }

    #[test]
    fn empty_settings_search_keeps_every_row_visible() {
        let search = SettingsSearch::new("   ");
        assert!(!search.active());
        let rows: &[(&[&str], &[&str])] = &[
            (&["Appearance", "Theme"], &["Winter theme"]),
            (&["Appearance", "Theme"], &["Graph colour"]),
            (&["Appearance", "Theme"], &["Text size"]),
            (&["Appearance", "Theme"], &["Language"]),
            (&["System & alerts", "Windows"], &["Start with Windows"]),
            (&["System & alerts", "Windows"], &["Start minimized"]),
            (&["System & alerts", "Windows"], &["Session notifications"]),
            (&["System & alerts", "Windows"], &["Daily playtime goal"]),
            (&["System & alerts", "Windows"], &["Weekly playtime goal"]),
            (&["Keyboard shortcuts", "Keys"], &["Ctrl+D", "Dashboard"]),
            (&["Detection", "Core"], &["Universal detection"]),
            (&["Detection", "Core"], &["Steam library scan"]),
            (&["Advanced detection", "Scan"], &["Aggressive fallback"]),
            (&["Advanced detection", "Scan"], &["Scan every disk"]),
            (&["Game folders", "Folders"], &["Saved game folders"]),
            (&["Tracking", "Time"], &["Focus-only tracking"]),
            (&["Tracking", "Time"], &["Pause when idle"]),
            (&["Tracking", "Time"], &["Pause tracking"]),
            (&["Tracking", "Time"], &["Break note after a long session"]),
            (
                &["Tracking", "Time"],
                &["Global shortcut to pause or resume"],
            ),
            (&["Tracking", "Time"], &["Screenshot capture"]),
            (&["Tracked apps", "Track"], &["Tracked apps"]),
            (&["Ignored apps", "Ignored"], &["Ignored apps"]),
            (&["Left out", "programs"], &["Left out"]),
            (&["Local-only mode", "local-only"], &["Local-only mode"]),
            (&["Stores", "Charts"], &["Steam"]),
            (&["Titles", "Hide / show"], &["Titles"]),
            (&["Updates", "GitHub"], &["Automatic updates"]),
            (&["Updates", "GitHub"], &["Check now"]),
            (&["Data & maintenance", "Local ledger"], &["Open folder"]),
            (&["Data & maintenance", "Local ledger"], &["Export JSON"]),
            (
                &["Data & maintenance", "Local ledger"],
                &["Restore backup…"],
            ),
            (&["Data & maintenance", "Local ledger"], &["Import JSON…"]),
            (
                &["Data & maintenance", "Local ledger"],
                &["Use import.json"],
            ),
            (
                &["Performance", "Benchmark"],
                &["Performance budget", "Idle CPU"],
            ),
            (&["Privacy", "On this PC"], &["Open privacy page"]),
            (&["Web sign-in", "Phone"], &["Copy key"]),
            (&["Web sign-in", "Phone"], &["Show QR"]),
            (&["Web sign-in", "Phone"], &["Reset key…"]),
            (&["Sync conflicts", "pending"], &["Sync conflicts"]),
        ];
        for (section, terms) in rows {
            assert!(
                search.row(section, terms),
                "empty search hid a real row: {terms:?}"
            );
        }
    }

    #[test]
    fn ai_note_drafting_setting_is_gone() {
        let source = include_str!("settings.rs");
        let production = source.split("#[cfg(test)]").next().unwrap_or(source);
        for gone in [
            "AI session drafts",
            "Draft session notes",
            "Save draft settings",
            "drafting_card",
            "note_draft_endpoint",
            "note_draft_key",
        ] {
            assert!(!production.contains(gone), "{gone} is still in Settings");
        }
    }

    #[test]
    fn overlay_setting_is_searchable_and_explains_the_fullscreen_limit() {
        let (section, terms) = OVERLAY_SEARCH;
        for query in [
            "overlay",
            "windowed",
            "borderless",
            "always on top",
            "click-through",
            "full-screen",
        ] {
            let search = SettingsSearch::new(query);
            assert!(search.row(section, terms), "query {query} did not match");
        }
        assert!(!SettingsSearch::new("winter").row(section, terms));
        let production = include_str!("settings.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap_or("");
        for text in [
            "In-play overlay",
            "Show a small overlay while tracking",
            "Exclusive full-screen games are not supported",
            "config.overlay_enabled = enabled",
        ] {
            assert!(production.contains(text), "missing {text}");
        }
    }

    #[test]
    fn save_playtime_setting_is_searchable_and_explains_read_only_scope() {
        let (section, terms) = SAVE_PLAYTIME_SEARCH;
        for query in [
            "save file",
            "in-game",
            "playtime",
            "minecraft",
            "stardew",
            "read-only",
            "not checked",
        ] {
            let search = SettingsSearch::new(query);
            assert!(search.row(section, terms), "query {query} did not match");
        }
        let production = include_str!("settings.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap_or("");
        assert!(production.contains("config.save_playtime_enabled = enabled"));
        assert!(production.contains("Saves are never written, moved or repaired."));
    }

    #[test]
    fn performance_card_search_finds_the_measured_budget() {
        let search = SettingsSearch::new("cpu");
        let section = ["Performance", "Benchmark", "Performance budget"];
        assert!(search.row(
            &section,
            &[
                "Performance budget",
                "Idle CPU",
                "memory use",
                "benchmark",
                "measured",
            ],
        ));
        assert!(!search.row(&["Updates", "GitHub"], &["Check now"]));
    }

    #[test]
    fn settings_search_matches_names_and_notes_without_case_sensitivity() {
        let winter = SettingsSearch::new("WINTER");
        let appearance = ["Appearance", "Theme"];
        assert!(winter.row(
            &appearance,
            &[
                "Winter theme",
                "Cool blue colours and snow in December. It turns off by itself after New Year's.",
            ],
        ));
        assert!(!winter.row(&appearance, &["Graph colour"]));
        assert!(!winter.row(&["Detection", "Core"], &["Universal detection"]));

        let daily = SettingsSearch::new("daily goal");
        assert!(daily.row(
            &["System & alerts", "Windows"],
            &[
                "Daily playtime goal",
                "Show today's progress toward your goal in the week card and web dashboard.",
                "Minutes per day",
            ],
        ));
        assert!(!daily.row(&["System & alerts", "Windows"], &["Start with Windows"]));

        let foreground = SettingsSearch::new("foreground");
        let tracking = ["Tracking", "Time"];
        assert!(foreground.row(
            &tracking,
            &[
                "Focus-only tracking",
                "Count a session only while the game is the foreground window.",
            ],
        ));
        assert!(!foreground.row(&tracking, &["Pause tracking"]));

        let theme = SettingsSearch::new("dark");
        assert!(theme.row(
            &appearance,
            &["Theme", "System", "Dark", "Light", "Dark is the default. System follows the Windows light or dark theme automatically."],
        ));
        assert!(!theme.row(&appearance, &["Graph colour"]));

        let qr = SettingsSearch::new("qr");
        let web = ["Web sign-in", "Phone", "gamehours.pages.dev"];
        assert!(qr.row(&web, &["Show QR", "QR code"]));
        assert!(!qr.row(&web, &["Copy key"]));
    }

    #[test]
    fn settings_search_matches_a_section_heading_and_skips_empty_sections() {
        let appearance = SettingsSearch::new("appearance");
        let section = ["Appearance", "Theme"];
        assert!(appearance.row(&section, &["Winter theme"]));
        assert!(appearance.row(&section, &["Graph colour"]));
        assert!(!appearance.row(&["Detection", "Core"], &["Universal detection"]));

        let winter = SettingsSearch::new("winter");
        let appearance_rows: &[&[&str]] = &[
            &["Theme", "Dark", "Light"],
            &["Winter theme", "Cool blue colours"],
            &["Graph colour"],
            &["Text size"],
            &["Language"],
        ];
        let detection_rows: &[&[&str]] = &[
            &["Universal detection", "Find running games"],
            &[
                "Steam library scan",
                "Add installed Steam and library-folder games automatically.",
            ],
        ];
        assert!(card_visible(&winter, &section, appearance_rows));
        assert!(!card_visible(
            &winter,
            &["Detection", "Core"],
            detection_rows
        ));
    }

    #[test]
    fn settings_search_shows_a_clear_no_results_message_and_clearing_restores_rows() {
        let none = SettingsSearch::new("zzzz not real");
        assert!(none.active());
        let section = ["Appearance", "Theme"];
        assert!(!card_visible(
            &none,
            &section,
            &[&["Winter theme"], &["Graph colour"], &["Text size"]]
        ));
        assert_eq!(
            settings_no_results_text("  zzzz not real  "),
            "No settings match “zzzz not real”."
        );
        let source = include_str!("settings.rs");
        assert!(source.contains("settings_no_results_text(&self.settings_search)"));
        assert!(source.contains("Clear search"));
        assert!(source.contains("\"settings-search\""));

        let mut query = String::from("winter");
        let filtered = SettingsSearch::new(&query);
        assert!(!filtered.row(&section, &["Graph colour"]));
        query.clear();
        let cleared = SettingsSearch::new(&query);
        assert!(!cleared.active());
        assert!(cleared.row(&section, &["Graph colour"]));
        assert!(cleared.row(&["System & alerts", "Windows"], &["Session notifications"]));
    }

    #[test]
    fn page_width_follows_the_window_at_large_text_and_normal_size_is_unchanged() {
        for (window, zoom) in [(642.0_f32, 1.15_f32), (770.0, 1.15), (1320.0, 1.15)] {
            let screen = window / zoom;
            let available = screen - SIDEBAR_W - PAGE_PAD * 2.0;
            let page = page_content_width(screen);
            assert!(
                (page - available).abs() <= 0.01,
                "{window} at {zoom}: page {page} does not match available {available}"
            );
            let card = settings_card_width(page);
            assert!(
                card <= page + 0.01,
                "{window} at {zoom}: card {card} wider than page {page}"
            );
        }
        let large_642 = page_content_width(642.0 / 1.15);
        assert!(large_642 < 320.0);
        assert_eq!(settings_columns(large_642), 1);
        let normal_1320 = page_content_width(1320.0);
        assert_eq!(normal_1320, 1320.0 - SIDEBAR_W - PAGE_PAD * 2.0);
        assert_eq!(settings_columns(normal_1320), 2);
    }

    #[test]
    fn settings_search_quit_keeps_only_the_keyboard_shortcuts_card() {
        let search = SettingsSearch::new("quit");
        assert!(search.row(&["Keyboard shortcuts", "Keys"], &["Ctrl+Q", "Quit"]));
        for (section, terms) in [
            IMPORTS_SEARCH,
            EMULATORS_SEARCH,
            RECONCILE_SEARCH,
            SOFTWARE_SEARCH,
        ] {
            assert!(
                !search.row(section, terms),
                "quit wrongly matched a card: {terms:?}"
            );
        }
        let source = include_str!("settings.rs");
        let production = source.split("#[cfg(test)]").next().unwrap_or(source);
        assert!(
            !production.contains("_search: &SettingsSearch"),
            "a Settings card still ignores the search"
        );
    }

    type CardRow = Vec<&'static str>;
    type CardSection = Vec<&'static str>;
    type CardSpec = (&'static str, CardSection, Vec<CardRow>);

    fn settings_card_catalog() -> Vec<CardSpec> {
        vec!
        [
            (
                "appearance",
                vec!["Appearance", "Theme"],
                vec![
                    vec!["Theme", "System", "Dark", "Light"],
                    vec!["Winter theme", "Cool blue colours"],
                    vec!["High contrast", "Accessibility", "contrast"],
                    vec!["Reduce motion", "Accessibility", "motion"],
                    vec!["Colour-blind-safe charts", "Color blind", "chart patterns"],
                    vec!["Graph colour"],
                    vec!["Text size", "Small", "Normal", "Large", "Larger"],
                    vec!["Language", "English"],
                ],
            ),
            (
                "system",
                vec!["System & alerts", "Windows"],
                vec![
                    vec!["Start with Windows"],
                    vec!["Start minimized"],
                    vec!["Low-memory tray mode"],
                    vec!["Session notifications"],
                    vec!["Daily playtime goal", "Minutes per day"],
                    vec!["Weekly playtime goal", "Minutes per week"],
                ],
            ),
            (
                "keyboard shortcuts",
                vec!["Keyboard shortcuts", "Keys"],
                SHORTCUTS
                    .iter()
                    .map(|(keys, action)| vec![*keys, *action])
                    .collect(),
            ),
            (
                "detection",
                vec!["Detection", "Core"],
                vec![
                    vec!["Universal detection"],
                    vec!["Steam library scan"],
                    vec!["Test detection"],
                ],
            ),
            (
                "user detection rules",
                vec!["User detection rules", "Detection rules", "User rules"],
                vec![
                    vec!["Add a game executable", "User detection rules", "hollow_knight.exe", "Examples"],
                    vec!["NO USER RULES YET", "No user rules yet"],
                ],
            ),
            (
                "advanced detection",
                vec!["Advanced detection", "Scan"],
                vec![vec!["Aggressive fallback"], vec!["Scan every disk"]],
            ),
            (
                "game folders",
                vec!["Game folders", "Folders"],
                vec![vec!["Saved game folders", "this folder no longer exists", "Game folders"]],
            ),
            (
                "tracking",
                vec!["Tracking", "Time"],
                vec![
                    vec!["Focus-only tracking"],
                    vec!["Pause when idle", "Idle limit"],
                    vec!["Pause tracking", "Resume"],
                    vec!["Break note after a long session"],
                    vec!["Global shortcut to pause or resume"],
                    vec!["Screenshot capture"],
                ],
            ),
            (
                "tracked apps",
                vec!["Tracked apps", "Track"],
                vec![vec!["Track as a game"], vec!["NO TRACKED APPS YET", "No tracked apps yet"]],
            ),
            (
                "ignored apps",
                vec!["Ignored apps", "Ignored", "not a game"],
                vec![vec!["Ignored apps"], vec!["not a game"]],
            ),
            (
                "left out",
                vec!["Left out", "programs", "rule reason"],
                vec![vec!["Left out"], vec!["NONE SEEN YET"]],
            ),
            (
                "local-only mode",
                vec!["Local-only mode", "Local only", "local-only"],
                vec![vec!["Local-only mode"]],
            ),
            (
                "upload transparency",
                vec!["Upload transparency", "What leaves this PC", "Upload fields", "Transparency"],
                vec![vec!["Upload transparency", "field by field", "what leaves this PC", "local-only mode"]],
            ),
            (
                "paired devices",
                vec!["Paired devices", "Device pairing", "Pair phone", "Revoke"],
                vec![vec!["Paired devices and one-click revoke."]],
            ),
            (
                "stores",
                vec!["Stores", "Charts"],
                vec![vec!["Steam"], vec!["Epic"], vec!["GOG"]],
            ),
            (
                "imports",
                IMPORTS_SEARCH.0.to_vec(),
                IMPORTS_SEARCH.1.iter().map(|term| vec![*term]).collect(),
            ),
            (
                "emulators",
                EMULATORS_SEARCH.0.to_vec(),
                EMULATORS_SEARCH.1.iter().map(|term| vec![*term]).collect(),
            ),
            (
                "reconcile",
                RECONCILE_SEARCH.0.to_vec(),
                RECONCILE_SEARCH.1.iter().map(|term| vec![*term]).collect(),
            ),
            (
                "overlay",
                OVERLAY_SEARCH.0.to_vec(),
                OVERLAY_SEARCH.1.iter().map(|term| vec![*term]).collect(),
            ),
            (
                "save playtime",
                SAVE_PLAYTIME_SEARCH.0.to_vec(),
                SAVE_PLAYTIME_SEARCH
                    .1
                    .iter()
                    .map(|term| vec![*term])
                    .collect(),
            ),
            (
                "software",
                SOFTWARE_SEARCH.0.to_vec(),
                SOFTWARE_SEARCH.1.iter().map(|term| vec![*term]).collect(),
            ),
            (
                "limits",
                vec!["Daily play limit", "Limits", "Warnings", "Weekday limits"],
                vec![vec!["Daily play limit"]],
            ),
            (
                "private games",
                vec!["Private games", "Private mode", "Private"],
                vec![vec!["Per-game private mode", "never record hours or last played"]],
            ),
            (
                "detection log",
                vec!["Detection log", "Bug report", "Counted or ignored"],
                vec![vec!["Copy detection log"]],
            ),
            (
                "titles",
                vec!["Titles", "Hide / show", "Hide", "show"],
                vec![vec!["Show all", "Show less"], vec!["NO TITLES YET", "No titles yet"]],
            ),
            (
                "updates",
                vec!["Updates", "GitHub", "Update"],
                vec![
                    vec!["Automatic updates", "Check now"],
                    vec!["Update status"],
                    vec!["Update now"],
                    vec!["Release notes"],
                    vec!["Go back to last version", "Rollback", "Previous version"],
                ],
            ),
            (
                "cleaner",
                vec!["Cleaner", "Recycle Bin"],
                vec![
                    vec!["Auto-clean Recycle Bin", "Windows Recycle Bin"],
                    vec!["Cleaner last run", "cleaner-log.txt"],
                ],
            ),
            (
                "data",
                vec!["Data & maintenance", "Local ledger", "Data", "maintenance"],
                vec![
                    vec!["Storage", "Open folder", "Data folder"],
                    vec!["Scan for games"],
                    vec!["Export JSON"],
                    vec!["Export CSV"],
                    vec!["Restore backup", "Restore backup…"],
                    vec!["Import JSON", "Import JSON…"],
                    vec!["Export everything", "Full export"],
                    vec!["Import everything", "Full import"],
                    vec!["Use import.json", "import.json"],
                ],
            ),
            (
                "performance",
                vec!["Performance", "Benchmark", "Performance budget"],
                vec![vec!["Performance budget", "Idle CPU", "memory use", "benchmark", "measured"]],
            ),
            (
                "privacy",
                vec!["Privacy", "On this PC"],
                PRIVACY_LINES
                    .iter()
                    .map(|line| vec![*line])
                    .chain(std::iter::once(vec!["Open privacy page", "privacy page", "website privacy"]))
                    .collect(),
            ),
            (
                "web sign-in",
                vec!["Web sign-in", "Phone", "gamehours.pages.dev"],
                vec![
                    vec!["Copy key"],
                    vec!["Show key", "Hide key"],
                    vec!["Show QR", "QR code"],
                    vec!["Reset key", "Reset key…"],
                    vec!["Web sign-in is off while local-only mode is on. Turn it off above to use the web dashboard."],
                ],
            ),
            (
                "sync conflicts",
                vec!["Sync conflicts", "sync conflicts", "pending", "sync"],
                vec![
                    vec!["Keep mine", "Use theirs"],
                    vec!["This session was edited differently on two devices."],
                ],
            ),
        ]
    }

    #[test]
    fn settings_search_quit_returns_only_the_quit_keyboard_shortcut() {
        let search = SettingsSearch::new("quit");
        let shortcuts = vec!["Keyboard shortcuts", "Keys"];
        let visible: Vec<&str> = SHORTCUTS
            .iter()
            .filter(|(keys, action)| search.row(&shortcuts, &[*keys, *action]))
            .map(|(_, action)| *action)
            .collect();
        assert_eq!(visible, vec!["Quit"]);
        for (name, section, rows) in settings_card_catalog() {
            if name == "keyboard shortcuts" {
                continue;
            }
            assert!(
                !search.row(&section, &[]),
                "quit matched the section for {name}"
            );
            for row in &rows {
                assert!(
                    !search.row(&section, row),
                    "quit matched an unrelated card {name}: {row:?}"
                );
            }
        }
    }

    #[test]
    fn settings_search_update_returns_only_update_settings() {
        let search = SettingsSearch::new("UPDATE");
        let updates = vec!["Updates", "GitHub", "Update"];
        for row in [
            &["Automatic updates", "Check now"][..],
            &["Update status"][..],
            &["Update now"][..],
            &["Release notes"][..],
            &["Go back to last version", "Rollback", "Previous version"][..],
        ] {
            assert!(
                search.row(&updates, row),
                "update hid an update setting: {row:?}"
            );
        }
        let privacy = vec!["Privacy", "On this PC"];
        let visible_privacy: Vec<&str> = PRIVACY_LINES
            .iter()
            .copied()
            .filter(|line| search.row(&privacy, &[*line]))
            .collect();
        assert_eq!(visible_privacy, vec![PRIVACY_LINES[2]]);
        assert!(!search.row(
            &privacy,
            &["Open privacy page", "privacy page", "website privacy"]
        ));
        for (name, section, rows) in settings_card_catalog() {
            if name == "updates" || name == "privacy" {
                continue;
            }
            assert!(
                !search.row(&section, &[]),
                "update matched the section for {name}"
            );
            for row in &rows {
                assert!(
                    !search.row(&section, row),
                    "update matched an unrelated card {name}: {row:?}"
                );
            }
        }
    }

    #[test]
    fn empty_settings_search_returns_every_card() {
        let search = SettingsSearch::new(" \t  ");
        assert!(!search.active());
        let catalog = settings_card_catalog();
        assert_eq!(catalog.len(), 32);
        for (name, section, rows) in &catalog {
            assert!(!rows.is_empty(), "{name} has no test rows");
            for row in rows {
                assert!(
                    search.row(section, row),
                    "empty search hid card {name}: {row:?}"
                );
            }
        }
    }

    #[test]
    fn settings_search_matches_word_starts_and_shows_no_results_for_unknown_words() {
        let art = SettingsSearch::new("art");
        assert!(!art.row(
            &["Appearance", "Theme"],
            &[
                "Colour-blind-safe charts",
                "Use a colour-blind-safe series palette and stripe, dashed lines and patterns."
            ]
        ));
        assert!(!art.row(
            &["System & alerts", "Windows"],
            &["Start with Windows", "Launch Game Hours when you sign in."]
        ));
        assert!(!art.row(&["Keyboard shortcuts", "Keys"], &["Ctrl+Q", "Quit"]));

        let winter = SettingsSearch::new("winter");
        assert!(winter.row(
            &["Appearance", "Theme"],
            &["Winter theme", "Cool blue colours and snow in December."]
        ));

        let none = SettingsSearch::new("zzzz not real");
        for (section, terms) in [
            (&["Appearance", "Theme"][..], &["Winter theme"][..]),
            (&["Keyboard shortcuts", "Keys"][..], &["Ctrl+Q", "Quit"][..]),
            IMPORTS_SEARCH,
            EMULATORS_SEARCH,
            RECONCILE_SEARCH,
            SOFTWARE_SEARCH,
        ] {
            assert!(
                !none.row(section, terms),
                "unknown query matched a card: {terms:?}"
            );
        }
    }

    #[test]
    fn settings_search_is_narrow_friendly() {
        for window in [640.0_f32, 800.0, 1280.0] {
            let page = page_content_width(window);
            let search_w = page.min(420.0);
            assert!(
                search_w <= page + 0.5,
                "search overflows at {window}: {search_w} > {page}"
            );
            assert!(
                search_w >= 240.0,
                "search too narrow at {window}: {search_w}"
            );
        }
    }

    #[test]
    fn settings_filter_keeps_control_values_and_saves_while_filtered() {
        use crate::config::{AppPaths, Config, GameList, Setting};
        use crate::shared::Shared;
        use crate::store::SessionStore;

        let root =
            std::env::temp_dir().join(format!("gh-settings-filter-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let shared = Shared::new(
            AppPaths { root: root.clone() },
            Config::default(),
            GameList::load(root.join("games.json")),
            SessionStore::load(root.join("sessions.json")),
        );

        let system = ["System & alerts", "Windows"];
        let notification_row = [
            "Session notifications",
            "Show a Windows notification when a session starts or ends.",
        ];
        let filtered = SettingsSearch::new("notifications");
        assert!(filtered.row(&system, &notification_row));
        assert!(!filtered.row(
            &system,
            &["Start minimized", "Open in the tray at Windows sign-in."]
        ));

        let before = shared.config().enabled(Setting::Notifications);
        shared.update_config(|config| config.set_enabled(Setting::Notifications, !before));
        assert_eq!(shared.config().enabled(Setting::Notifications), !before);
        assert_eq!(
            Config::load(&root.join("config.json")).enabled(Setting::Notifications),
            !before,
            "a filtered toggle still saves to config.json"
        );

        let minutes = SettingsSearch::new("minutes per day");
        assert!(minutes.row(
            &system,
            &[
                "Daily playtime goal",
                "Show today's progress toward your goal in the week card and web dashboard.",
                "Minutes per day",
            ],
        ));
        assert!(!minutes.row(&system, &notification_row));
        shared.update_config(|config| config.daily_goal_minutes = 420);
        assert_eq!(shared.config().daily_goal_minutes, 420);
        assert_eq!(
            Config::load(&root.join("config.json")).daily_goal_minutes,
            420,
            "a filtered number field still saves to config.json"
        );

        let theme = SettingsSearch::new("dark");
        let appearance = ["Appearance", "Theme"];
        assert!(theme.row(&appearance, &["Theme", "Dark", "Light", "System"]));
        assert!(!theme.row(&appearance, &["Winter theme", "Cool blue colours"]));
        shared.update_config(|config| config.theme_mode = "light".into());
        assert_eq!(shared.config().theme_mode, "light");
        assert_eq!(
            Config::load(&root.join("config.json")).theme_mode,
            "light",
            "a filtered dropdown still saves to config.json"
        );

        let data = SettingsSearch::new("export json");
        let data_section = ["Data & maintenance", "Local ledger"];
        assert!(data.row(&data_section, &["Export JSON"]));
        assert!(!data.row(&data_section, &["Remove game"]));

        let cleared = SettingsSearch::new("");
        assert!(!cleared.active());
        assert!(cleared.row(&system, &notification_row));
        let saved = Config::load(&root.join("config.json"));
        assert_eq!(saved.enabled(Setting::Notifications), !before);
        assert_eq!(saved.daily_goal_minutes, 420);
        assert_eq!(saved.theme_mode, "light");
        drop(shared);
        let _ = std::fs::remove_dir_all(&root);
    }
}
