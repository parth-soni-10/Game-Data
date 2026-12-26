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

/// The real key handlers in `ui.rs`: dashboard, settings, sessions search,
/// library, reload local data and quit.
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

/// Round a price to cents and drop a zero value (which means no price).
pub(super) fn parse_price_value(price: f64) -> Option<f64> {
    if !price.is_finite() || price <= 0.0 {
        return None;
    }
    Some((price.min(100_000.0) * 100.0).round() / 100.0)
}

pub(super) fn format_cost(value: f64) -> String {
    if !value.is_finite() || value < 0.0 {
        return "$0.00".into();
    }
    format!("${value:.2}")
}

/// Settings is one column at every width, so no card leaves a hole under a
/// shorter column and every block keeps the same gap.
pub(super) fn settings_card_width(page_width: f32) -> f32 {
    page_width.max(240.0)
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
    "Local-only mode (on by default for new installs) sends nothing to the Game Hours server. With it off, sessions go to your private web profile at app start and when a session ends. The public leaderboard shows your name and totals only if you turn it on.",
    "An update check asks GitHub, and a poster search sends the game name to Steam. Nothing else leaves this PC.",
    "Delete games in Library or remove sessions, or delete the folder in Settings → Data & maintenance. The full note is on the website privacy page.",
];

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
                self.update_banner(ui);
                let left = [
                    Self::appearance_card as fn(&mut Self, &mut Ui),
                    Self::system_card,
                    Self::shortcuts_card,
                    Self::detection_card,
                    Self::advanced_detection_card,
                    Self::tracking_card,
                    Self::tracked_apps_card,
                    Self::ignored_apps_card,
                    Self::left_out_card,
                ];
                let right = [
                    Self::local_only_card as fn(&mut Self, &mut Ui),
                    Self::stores_card,
                    Self::cost_card,
                    Self::titles_card,
                    Self::updates_card,
                    Self::data_card,
                    Self::privacy_card,
                    Self::account_card,
                    Self::conflicts_card,
                ];
                ui.set_width(settings_card_width(settings_w));
                ui.spacing_mut().item_spacing.y = 0.0;
                // One column at every window size. Two separate column flows
                // left a large blank under the shorter column's last card.
                for (position, card) in left.iter().chain(right.iter()).enumerate() {
                    if position > 0 {
                        ui.add_space(GAP_MD);
                    }
                    card(self, ui);
                }
                ui.add_space(GAP_XL);
                ui.add_space(suggest_scroll_clearance());
            });
    }

    fn appearance_card(&mut self, ui: &mut Ui) {
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "paint-board", "Appearance", Some("Theme"));
            let current = self.shared.config().theme_mode;
            if let Some(value) = crate::ui_theme::segmented(
                ui,
                &current,
                &[("system", "System"), ("dark", "Dark"), ("light", "Light")],
            ) {
                self.shared
                    .update_config(|config| config.theme_mode = value.clone());
            }
            ui.add_space(GAP_MD);
            ui.label(
                RichText::new(
                    "Dark is the default. System follows the Windows light or dark theme automatically.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_MD);

            let mut winter = self.shared.config().winter_theme;
            if setting_toggle(
                ui,
                "Winter theme",
                "Cool blue colours and snow in December. It turns off by itself after New Year's.",
                &mut winter,
            ) {
                self.shared
                    .update_config(|config| config.winter_theme = winter);
            }
            ui.add_space(GAP_MD);

            ui.label(
                RichText::new("Graph colour")
                    .font(FontId::proportional(11.0))
                    .color(text_color()),
            );
            ui.add_space(GAP_XS);
            let mut graph = crate::ui_theme::graph_color();
            if graph_color_picker(ui, &mut graph) {
                self.shared
                    .update_config(|config| config.graph_color = crate::ui_theme::hex_color(graph));
            }
            ui.add_space(GAP_MD);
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
            ui.add_space(GAP_MD);
            ui.label(
                RichText::new("Language")
                    .font(FontId::proportional(11.0))
                    .color(text_color()),
            );
            ui.add_space(GAP_XS);
            if let Some(language) =
                crate::ui_theme::segmented(ui, &self.shared.config().language, &[("en", "English")])
            {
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
        });
    }

    fn system_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "notification-01", "System & alerts", Some("Windows"));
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
            let mut minimized = config.enabled(Setting::StartMinimized);
            if setting_toggle(
                ui,
                "Start minimized",
                "Open in the tray at Windows sign-in. A normal launch still opens the dashboard.",
                &mut minimized,
            ) {
                self.shared
                    .update_config(|config| config.set_enabled(Setting::StartMinimized, minimized));
            }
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
            let saved_goal = config.daily_goal_minutes;
            let mut goal = saved_goal > 0;
            let mut goal_dirty = false;
            if setting_toggle(
                ui,
                "Daily playtime goal",
                "Show today's progress toward your goal in the week card and web dashboard.",
                &mut goal,
            ) {
                self.shared
                    .update_config(|config| config.daily_goal_minutes = if goal { 120 } else { 0 });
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
            let saved_weekly = self.shared.config().weekly_goal_minutes;
            let mut weekly = saved_weekly > 0;
            let mut weekly_dirty = false;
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
            if goal_dirty || weekly_dirty {
                self.shared.upload.request_sync();
            }
        });
    }

    fn shortcuts_card(&mut self, ui: &mut Ui) {
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "settings-02", "Keyboard shortcuts", Some("Keys"));
            ui.label(
                RichText::new("Use these keys while the Game Hours window is open.")
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
            );
            ui.add_space(GAP_SM);
            for (keys, action) in SHORTCUTS {
                kv_row(
                    ui,
                    26.0,
                    keys,
                    mono_semibold(10.0),
                    accent(),
                    action,
                    FontId::proportional(11.0),
                    text_color(),
                );
            }
        });
    }

    fn detection_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "radar-01", "Detection", Some("Core"));
            let mut all_games = config.enabled(Setting::DetectAllGames);
            if setting_toggle(
                ui,
                "Universal detection",
                "Find running games by process and window signatures, including repacks.",
                &mut all_games,
            ) {
                self.shared
                    .update_config(|config| config.set_enabled(Setting::DetectAllGames, all_games));
            }
            let mut steam = config.enabled(Setting::DetectSteam);
            if setting_toggle(
                ui,
                "Steam library scan",
                "Add installed Steam and library-folder games automatically.",
                &mut steam,
            ) {
                self.shared.set_detect_steam(steam);
            }
        });
    }

    /// The scan switches. They live in their own card below the first screen,
    /// so the core settings fit a 720-tall window without a cut card.
    fn advanced_detection_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "radar-02", "Advanced detection", Some("Scan"));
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
            let mut all_disks = config.enabled(Setting::ScanAllDisks);
            if setting_toggle(
                ui,
                "Scan every disk",
                "Look for plain game folders on each fixed disk during a library scan.",
                &mut all_disks,
            ) {
                self.shared
                    .update_config(|config| config.set_enabled(Setting::ScanAllDisks, all_disks));
            }
        });
    }

    /// What counts as playing time. A short pair card next to the scan card.
    fn tracking_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        let paused = self.shared.is_tracking_paused();
        let mut pause_action: Option<u8> = None;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "timer-02", "Tracking", Some("Time"));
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
            let idle_seconds = config.idle_pause_seconds;
            let mut idle_pause = idle_seconds > 0;
            let idle_note = if idle_seconds > 0 {
                format!(
                    "Stop counting after {} minutes without keyboard or mouse input.",
                    (idle_seconds / 60).max(1)
                )
            } else {
                "Stop counting after a while without keyboard or mouse input.".into()
            };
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
            ui.add_space(GAP_SM);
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
            ui.add_space(GAP_SM);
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
            if crate::hotkey::supported() {
                let mut shortcut = config.enabled(Setting::GlobalShortcut);
                if setting_toggle(
                    ui,
                    "Global shortcut to pause or resume",
                    &format!(
                        "{} works while Game Hours runs in the tray. Off by default.",
                        crate::hotkey::HOTKEY_LABEL
                    ),
                    &mut shortcut,
                ) {
                    self.shared.update_config(|config| {
                        config.set_enabled(Setting::GlobalShortcut, shortcut)
                    });
                }
            } else {
                ui.label(
                    RichText::new(
                        "Global shortcut is not available on this system yet. Pause from the tray or the Track screen.",
                    )
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
                );
            }
            ui.add_space(GAP_SM);
            let mut screenshots = config.enabled(Setting::ScreenshotCapture);
            let shot_note = if crate::hotkey::supported() {
                format!(
                    "Off by default. Press {} while a tracked game window has focus to save a screenshot on this PC only. Screenshots are never uploaded.",
                    crate::hotkey::SCREENSHOT_HOTKEY_LABEL
                )
            } else {
                "Off by default. Screenshot capture is not available on this system yet. Screenshots are local only and never uploaded.".to_string()
            };
            if setting_toggle_wrapped(ui, "Screenshot capture", &shot_note, &mut screenshots) {
                self.shared.update_config(|config| {
                    config.set_enabled(Setting::ScreenshotCapture, screenshots)
                });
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
    fn tracked_apps_card(&mut self, ui: &mut Ui) {
        let apps = self.shared.tracked_apps();
        let mut change: Option<(TrackedApp, bool)> = None;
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
            for app in &apps {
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

    /// Optional cost per hour. Off by default. Enter the price you paid for a
    /// game and the dashboard can show what each hour cost.
    fn cost_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        let enabled = config.enabled(Setting::ShowCostPerHour);
        let mut totals: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
        for session in &self.cache.all {
            if session.deleted {
                continue;
            }
            *totals.entry(session.game.clone()).or_default() += session.duration.max(0);
        }
        let mut games: Vec<(String, i64)> = totals.into_iter().collect();
        games.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
        });
        games.truncate(8);
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "coins-01", "Cost per hour", Some("Optional"));
            let mut on = enabled;
            if setting_toggle(
                ui,
                "Show cost per hour",
                "Off by default. Enter a price for a game to see its cost per hour.",
                &mut on,
            ) {
                self.shared
                    .update_config(|config| config.set_enabled(Setting::ShowCostPerHour, on));
            }
            if !enabled {
                return;
            }
            if games.is_empty() {
                ui.label(mono_label("NO GAMES TO PRICE YET", 10.0));
                return;
            }
            for (name, seconds) in &games {
                ui.horizontal(|ui| {
                    let text_w = (ui.available_width() - 130.0).max(100.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(text_w, 28.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(text_w);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(truncate(name, 40))
                                        .font(FontId::proportional(11.0))
                                        .color(text_color()),
                                )
                                .truncate(),
                            );
                            if let Some(price) =
                                (*seconds > 0).then(|| config.game_price(name)).flatten()
                            {
                                let per_hour = price * 3600.0 / (*seconds as f64);
                                ui.label(
                                    RichText::new(format!("{} per hour", format_cost(per_hour)))
                                        .font(mono(9.5))
                                        .color(faint_color()),
                                );
                            }
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut price = config.game_price(name).unwrap_or(0.0);
                        let label = format!("Price paid for {name}");
                        let response = ui.add(
                            egui::DragValue::new(&mut price)
                                .range(0.0..=9999.0)
                                .speed(1.0)
                                .prefix("$")
                                .suffix(" paid"),
                        );
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Slider, ui.is_enabled(), &label)
                        });
                        if response.changed() {
                            let value = parse_price_value(price);
                            self.shared
                                .update_config(|config| config.set_game_price(name, value));
                        }
                    });
                });
            }
        });
    }

    fn stores_card(&mut self, ui: &mut Ui) {
        let mut disabled = self.shared.config().disabled_stores;
        let mut changed = false;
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
                for store in crate::stores::ALL {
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
        });
        if changed {
            self.shared
                .update_config(|config| config.disabled_stores = disabled);
            self.shared.upload.request_sync();
        }
    }

    fn titles_card(&mut self, ui: &mut Ui) {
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
                let shown = if self.titles_all {
                    total.min(60)
                } else {
                    total.min(PREVIEW)
                };
                for title in titles.iter().take(shown) {
                    let mut enabled = !config.is_hidden_title(title);
                    if setting_toggle(ui, title, "", &mut enabled) {
                        change = Some((title.clone(), !enabled));
                    }
                }
                if total > PREVIEW {
                    ui.add_space(GAP_SM);
                    let label = if self.titles_all {
                        "Show less".to_string()
                    } else {
                        format!("Show all {total}")
                    };
                    if secondary_button(ui, &label).clicked() {
                        self.titles_all = !self.titles_all;
                    }
                }
                if self.titles_all && total > 60 {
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
    fn left_out_card(&mut self, ui: &mut Ui) {
        let skipped = crate::nongames::skipped();
        let groups = crate::nongames::grouped_skipped(&skipped);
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
                let open = self.left_out_open[index];
                let marker = if open { "-" } else { "+" };
                let header = format!("{marker}  {}", group.label());
                let meta = count_label(rows.len(), "program", "programs");
                if crate::ui_theme::choice_row(ui, open, &header, &meta, 36.0).changed() {
                    self.left_out_open[index] = !open;
                }
                if open {
                    let take = rows.len().min(remaining);
                    for item in crate::nongames::rows_newest_first(rows).take(take) {
                        kv_row(
                            ui,
                            24.0,
                            &item.name,
                            FontId::proportional(11.0),
                            text_color(),
                            item.reason,
                            FontId::proportional(10.0),
                            muted_color(),
                        );
                    }
                    remaining = remaining.saturating_sub(take);
                    if take < rows.len() {
                        let note = if take == 0 {
                            format!("NOT SHOWN: THE {LEFT_OUT_LIMIT}-ROW LIMIT IS REACHED")
                        } else {
                            format!("SHOWING {take} OF {} IN THIS GROUP", rows.len())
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
    fn ignored_apps_card(&mut self, ui: &mut Ui) {
        let rules = self.shared.config().active_ignored_apps();
        let mut undo: Option<crate::apprules::AppRule> = None;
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
            for rule in &rules {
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

    fn data_card(&mut self, ui: &mut Ui) {
        let mut pick_import = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "database", "Data & maintenance", Some("Local ledger"));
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
            ui.add_space(GAP_MD);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                if secondary_icon_button(ui, "radar-01", "Scan for games").clicked() {
                    self.screen = Screen::Library;
                }
                if secondary_icon_button(ui, "trash", "Remove game").clicked() {
                    self.dialog = Some(Dialog::Remove(RemoveGames::new()));
                }
                if secondary_icon_button(ui, "add-01", "Add game").clicked() {
                    self.dialog = Some(Dialog::Track(TrackProcess::new(
                        self.shared.config().game_folders,
                    )));
                }
            });
            ui.add_space(GAP_SM);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                let root = self.shared.paths.root.clone();
                let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
                if secondary_icon_button(ui, "download-01", "Export JSON").clicked() {
                    let path = root.join(format!("sessions-export-{stamp}.json"));
                    match self.shared.sessions.export_json(&path) {
                        Ok(()) => {
                            self.notice = Some(format!("Exported playtime to {}", path.display()))
                        }
                        Err(err) => self.notice = Some(format!("Export failed: {err}")),
                    }
                }
                if secondary_icon_button(ui, "download-01", "Export CSV").clicked() {
                    let path = root.join(format!("sessions-export-{stamp}.csv"));
                    match self.shared.sessions.export_csv(&path) {
                        Ok(()) => {
                            self.notice = Some(format!("Exported playtime to {}", path.display()))
                        }
                        Err(err) => self.notice = Some(format!("Export failed: {err}")),
                    }
                }
                if secondary_icon_button(ui, "database", "Restore backup…").clicked() {
                    self.dialog = Some(Dialog::Restore(RestoreBackupDialog::new(
                        self.shared.list_backups(),
                    )));
                }
                if secondary_icon_button(ui, "upload-01", "Import JSON…").clicked() {
                    pick_import = true;
                }
                if secondary_icon_button(ui, "upload-01", "Use import.json").clicked() {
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
            });
            ui.add_space(GAP_MD);
            ui.label(
                RichText::new("sessions.json  ·  games.json  ·  config.json")
                    .font(mono(10.0))
                    .color(faint_color()),
            );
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
    fn local_only_card(&mut self, ui: &mut Ui) {
        let mut local_only = self.shared.config().local_only;
        let mut changed = false;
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

    fn privacy_card(&mut self, ui: &mut Ui) {
        let mut open_page = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "shield-01", "Privacy", Some("On this PC"));
            for line in PRIVACY_LINES {
                ui.add(
                    egui::Label::new(
                        RichText::new(line)
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    )
                    .wrap(),
                );
            }
            ui.add_space(GAP_SM);
            if secondary_icon_button(ui, "shield-01", "Open privacy page").clicked() {
                open_page = true;
            }
        });
        if open_page {
            if let Err(err) = open::that(PRIVACY_URL) {
                self.notice = Some(format!("Could not open the privacy page: {err}"));
            }
        }
    }

    /// The account key for the web dashboard, with copy and QR actions.
    fn account_card(&mut self, ui: &mut Ui) {
        if self.shared.config().local_only {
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
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "key-01", "Web sign-in", Some("Phone"));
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
            ui.add_space(GAP_MD);
            ui.horizontal_wrapped(|ui| {
                if primary_icon_button(ui, "key-01", "Copy key").clicked() {
                    copy = true;
                }
                if secondary_icon_button(
                    ui,
                    "eye-off",
                    if self.key_hidden { "Show key" } else { "Hide key" },
                )
                .clicked()
                {
                    toggle_key = true;
                }
                if secondary_icon_button(ui, "qr-code-01", "Show QR").clicked() {
                    show_qr = true;
                }
                let clicked = ui
                    .add_enabled_ui(!busy, |ui| {
                        secondary_icon_button(ui, "alert-circle", "Reset key…")
                    })
                    .inner
                    .clicked();
                if clicked {
                    reset_key = true;
                }
            });
            if busy {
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

    fn conflicts_card(&mut self, ui: &mut Ui) {
        let conflicts = self.shared.conflicts();
        if conflicts.is_empty() {
            return;
        }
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
            let intro = if conflicts.len() == 1 {
                "This session was edited differently on two devices. Nothing was pushed yet — pick a version to resume sync."
            } else {
                "These sessions were edited differently on two devices. Nothing was pushed yet — pick a version for each to resume sync."
            };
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
                            if conflict.local.deleted { "deleted" } else { "kept" }
                        ))
                        .font(mono(10.0))
                        .color(muted_color()),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Theirs: {} · {} · {}",
                            session_range(&conflict.remote),
                            fmt_duration(conflict.remote.duration, false),
                            if conflict.remote.deleted { "deleted" } else { "kept" }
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

    fn updates_card(&mut self, ui: &mut Ui) {
        let status = self.shared.update_status();
        let checking = status.starts_with("Checking for updates");
        let info = self.shared.update_info();
        let auto_note = info
            .as_ref()
            .map(|info| self.shared.update_auto_note(info, utcnow()));
        let mut check_now = false;
        let mut update_now = false;
        let mut notes = false;
        let mut auto_update = self.shared.config().enabled(Setting::AutoUpdate);
        let mut toggle_auto = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "system-update-01", "Updates", Some("GitHub"));
            if setting_toggle(
                ui,
                "Automatic updates",
                "At 08:00 each morning, when no game is running, install a newer release and restart. Off stops all automatic installs; Check now still works.",
                &mut auto_update,
            ) {
                toggle_auto = true;
            }
            ui.add_space(GAP_SM);
            ui.label(
                RichText::new(&status)
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
            );
            if let Some(info) = &info {
                let note = if auto_update {
                    auto_note.clone().unwrap_or_default()
                } else {
                    "Automatic updates are off. Use Update now to install it.".into()
                };
                ui.label(
                    RichText::new(format!("Update {} is ready. {note}", info.version))
                        .font(FontId::proportional(10.5))
                        .color(text_color()),
                );
            }
            ui.add_space(GAP_MD);
            ui.horizontal_wrapped(|ui| {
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
                if info.is_some() {
                    if primary_icon_button(ui, "download-04", "Update now").clicked() {
                        update_now = true;
                    }
                    if quiet_button(ui, "Release notes").clicked() {
                        notes = true;
                    }
                }
            });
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

    #[test]
    fn prices_round_to_cents_and_zero_means_no_price() {
        assert_eq!(parse_price_value(0.0), None);
        assert_eq!(parse_price_value(-5.0), None);
        assert_eq!(parse_price_value(f64::INFINITY), None);
        assert_eq!(parse_price_value(19.999), Some(20.0));
        assert_eq!(parse_price_value(12.345), Some(12.35));
        assert_eq!(format_cost(2.5), "$2.50");
        assert_eq!(format_cost(f64::NAN), "$0.00");
    }
}
