use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use chrono::{Datelike, NaiveDate};
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Frame, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::aggregate::{
    build_period, daily_totals, records_in_period, shift_anchor, Bucket, PeriodData, PeriodKind,
};
use crate::config::Setting;
use crate::detector::LiveSession;
use crate::dialogs::{
    ConfirmDialog, Dialog, PendingDelete, RemoveGames, SessionEditor, TrackProcess,
};
use crate::format::fmt_duration;
use crate::shared::{session_store, Shared};
use crate::store::Session;
use crate::timeutil::{local_date, local_naive, parse_iso, utcnow};
use crate::tray::TrayState;
use crate::ui_theme::{
    accent, accent_fill, badge, bg, card_frame, display_font, faint_color, highlight, line,
    live_dot, mono, mono_label, mono_medium, mono_semibold, muted_color, on_accent, panel_soft,
    primary_button, quiet_button, section, sidebar, soft_frame, store_chip, switch, text_color,
    tight_card_frame, truncate, with_alpha, CONTROL_H, GAP_LG, GAP_MD, GAP_SM, GAP_XL, GAP_XS,
    RADIUS,
};

/// One left bar, one content width, one column rhythm.
const SIDEBAR_W: f32 = 224.0;
const PAGE_PAD: f32 = GAP_XL;
/// Poster tiles keep a 3:4 shape at every window size and fill the width.
const TILE_MIN_W: f32 = 132.0;
const TILE_MAX_W: f32 = 260.0;
const TILE_MAX_COLS: usize = 10;
const TILE_NAME_H: f32 = 20.0;
const SIDE_COL: f32 = 280.0;
const ROW_H: f32 = 48.0;
const LIB_ROW_H: f32 = 64.0;
const LEFT_OUT_LIMIT: usize = 200;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Home,
    Sessions,
    Library,
    Settings,
}

struct DataCache {
    revision: u64,
    date: NaiveDate,
    period: PeriodData,
    history: Vec<Session>,
    all: Vec<Session>,
    week: PeriodData,
    week_sessions: usize,
    heatmap: Vec<(NaiveDate, i64)>,
    store_totals: Vec<(String, i64)>,
    /// Play time per game in the shown period, longest first.
    game_totals: Vec<(String, i64)>,
    previous_total: i64,
    today_seconds: i64,
    streak: u32,
}

impl Default for DataCache {
    fn default() -> Self {
        let today = local_date(utcnow());
        Self {
            revision: 0,
            date: today,
            period: build_period(&[], PeriodKind::Weekly, today, None),
            history: Vec::new(),
            all: Vec::new(),
            week: build_period(&[], PeriodKind::Weekly, today, None),
            week_sessions: 0,
            heatmap: Vec::new(),
            store_totals: Vec::new(),
            game_totals: Vec::new(),
            previous_total: 0,
            today_seconds: 0,
            streak: 0,
        }
    }
}

enum RowAction {
    Edit(Session),
    Delete(Session),
}

#[derive(Default)]
struct CoverCache {
    textures: HashMap<String, Option<egui::TextureHandle>>,
    by_name: HashMap<String, String>,
}

pub struct GameHoursApp {
    shared: std::sync::Arc<Shared>,
    kind: PeriodKind,
    anchor: NaiveDate,
    cache: DataCache,
    dialog: Option<Dialog>,
    tray: Option<TrayState>,
    quit: bool,
    status_message: String,
    first_frame: bool,
    theme_mode: String,
    screen: Screen,
    search: String,
    scan_search: String,
    scan_started: bool,
    focus_search: bool,
    window_visible: bool,
    covers: CoverCache,
    left_out_all: bool,
    left_out_open: [bool; 5],
    left_out_seeded: bool,
    titles_all: bool,
    key_notice: Option<String>,
}

impl GameHoursApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        shared: std::sync::Arc<Shared>,
        tray: Option<TrayState>,
    ) -> Self {
        let theme_mode = shared.config().theme_mode;
        crate::ui_theme::apply_theme(&cc.egui_ctx, &theme_mode);
        let tray_missing = tray.is_none();
        #[cfg(debug_assertions)]
        let initial_screen = match std::env::var("GAMEHOURS_START_SCREEN").as_deref() {
            Ok("sessions") => Screen::Sessions,
            Ok("library") => Screen::Library,
            Ok("settings") => Screen::Settings,
            _ => Screen::Home,
        };
        #[cfg(not(debug_assertions))]
        let initial_screen = Screen::Home;
        let key_notice = shared.upload.take_new_key();
        let window_visible = tray_missing
            || !shared.config().enabled(Setting::StartMinimized)
            || key_notice.is_some();
        let mut app = Self {
            shared,
            kind: PeriodKind::Weekly,
            anchor: local_date(utcnow()),
            cache: DataCache::default(),
            dialog: None,
            tray,
            quit: false,
            status_message: String::new(),
            first_frame: false,
            theme_mode,
            screen: initial_screen,
            search: String::new(),
            scan_search: String::new(),
            scan_started: false,
            focus_search: false,
            window_visible,
            covers: CoverCache::default(),
            left_out_all: false,
            left_out_open: [false; 5],
            left_out_seeded: false,
            titles_all: false,
            key_notice,
        };
        // Debug-only screenshot hook: GAMEHOURS_PERIOD=monthly|yearly
        #[cfg(debug_assertions)]
        match std::env::var("GAMEHOURS_PERIOD").as_deref() {
            Ok("monthly") => app.kind = PeriodKind::Monthly,
            Ok("yearly") => app.kind = PeriodKind::Yearly,
            _ => {}
        }
        app.rebuild();
        // Debug-only screenshot hook: GAMEHOURS_DIALOG=track|remove|edit|confirm
        #[cfg(debug_assertions)]
        {
            match std::env::var("GAMEHOURS_DIALOG").as_deref() {
                Ok("track") => {
                    app.dialog = Some(Dialog::Track(TrackProcess::new(
                        app.shared.config().game_folders,
                    )))
                }
                Ok("remove") => app.dialog = Some(Dialog::Remove(RemoveGames::new())),
                Ok("edit") => {
                    if let Some(session) = app.cache.all.first() {
                        app.dialog = Some(Dialog::Session(SessionEditor::new(session)));
                    }
                }
                Ok("confirm") => {
                    if let Some(session) = app.cache.all.first() {
                        app.dialog = Some(Dialog::Confirm(ConfirmDialog::new(
                            format!("Delete the {} session?", session.game),
                            PendingDelete::Session(session.id.clone()),
                        )));
                    }
                }
                _ => {}
            }
            // Debug-only screenshot hook: GAMEHOURS_FOLDER=<path>
            if let (Ok(folder), Some(Dialog::Track(track))) =
                (std::env::var("GAMEHOURS_FOLDER"), app.dialog.as_mut())
            {
                track.folder_path = folder;
            }
        }
        app.shared.sync.request_sync();
        if tray_missing {
            app.show_window(&cc.egui_ctx);
        } else if app.shared.config().enabled(Setting::StartMinimized) && app.key_notice.is_none() {
            // eframe/winit may still realize the native window on Windows;
            // explicitly hide it so startup is genuinely tray-first.
            app.window_visible = false;
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        app
    }

    fn rebuild(&mut self) {
        let mut all = self
            .shared
            .included_sessions()
            .into_iter()
            .filter(|record| !record.deleted)
            .collect::<Vec<_>>();
        all.sort_by(|a, b| b.start.cmp(&a.start));
        let today = local_date(utcnow());
        let period = build_period(&all, self.kind, self.anchor, None);
        let history = records_in_period(&all, period.start, period.end);
        let week = build_period(&all, PeriodKind::Weekly, today, None);
        let week_sessions = records_in_period(&all, week.start, week.end).len();
        let mut store_map: BTreeMap<String, i64> = BTreeMap::new();
        let mut game_map: BTreeMap<String, i64> = BTreeMap::new();
        for session in &history {
            *store_map.entry(session_store(session)).or_insert(0) += session.duration;
            *game_map.entry(session.game.clone()).or_insert(0) += session.duration;
        }
        let mut store_totals = store_map.into_iter().collect::<Vec<_>>();
        store_totals.sort_by_key(|entry| std::cmp::Reverse(entry.1));
        let mut game_totals = game_map.into_iter().collect::<Vec<_>>();
        game_totals.sort_by_key(|entry| std::cmp::Reverse(entry.1));
        let previous_anchor = shift_anchor(self.kind, self.anchor, -1);
        let previous_total = build_period(&all, self.kind, previous_anchor, None).total_seconds;
        let heatmap_start =
            today - chrono::Duration::days(today.weekday().num_days_from_monday() as i64 + 7 * 11);
        let heatmap = daily_totals(&all, heatmap_start, today);
        let today_seconds = heatmap
            .iter()
            .find(|(day, _)| *day == today)
            .map(|(_, seconds)| *seconds)
            .unwrap_or(0);
        let goal_seconds = self.shared.config().daily_goal_minutes as i64 * 60;
        let mut streak = 0u32;
        if goal_seconds > 0 {
            let lookup = heatmap.iter().cloned().collect::<HashMap<NaiveDate, i64>>();
            let mut day = today;
            while lookup.get(&day).copied().unwrap_or(0) >= goal_seconds {
                streak += 1;
                day -= chrono::Duration::days(1);
            }
        }
        let steam_by_name = self.shared.snapshot().steam_appids;
        self.covers.by_name = steam_by_name.clone();
        {
            let mut seen = std::collections::HashSet::new();
            for session in &all {
                if let Some(appid) = crate::covers::appid_for_record(session, &steam_by_name) {
                    if seen.insert(appid.clone()) {
                        self.shared.ensure_cover(&appid);
                    }
                }
            }
        }
        // Games outside the Steam library get art from the store catalogue,
        // matched on the title only. A few per refresh keeps it quiet.
        let mut missing = 0usize;
        for session in &all {
            if missing >= 48 {
                break;
            }
            if crate::covers::appid_for_record(session, &steam_by_name).is_some() {
                continue;
            }
            let path = crate::covers::name_cache_path(&self.shared.paths.root, &session.game);
            if !path.exists() {
                self.shared.ensure_cover_for_title(&session.game);
                missing += 1;
            }
        }
        self.cache = DataCache {
            revision: self.shared.revision(),
            date: today,
            period,
            history,
            all,
            week,
            week_sessions,
            heatmap,
            store_totals,
            game_totals,
            previous_total,
            today_seconds,
            streak,
        };
    }

    fn ensure_fresh(&mut self) {
        if self.cache.revision != self.shared.revision() || self.cache.date != local_date(utcnow())
        {
            self.rebuild();
        }
    }

    fn show_window(&mut self, ctx: &egui::Context) {
        self.window_visible = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    }

    fn open_dashboard(&mut self, ctx: &egui::Context) {
        self.shared.reload_local();
        self.rebuild();
        self.screen = Screen::Home;
        self.show_window(ctx);
        log::info!("dashboard opened from local data");
    }

    fn handle_tray(&mut self, id: &str, ctx: &egui::Context) {
        match id {
            "open" => {
                self.open_dashboard(ctx);
            }
            "track" => {
                self.dialog = Some(Dialog::Track(TrackProcess::new(
                    self.shared.config().game_folders,
                )));
                self.show_window(ctx);
            }
            "sync" => {
                self.shared.sync.request_sync();
                self.status_message = "Syncing…".into();
            }
            "data" => {
                self.shared.open_data_folder();
            }
            "settings" => {
                self.shared.reload_local();
                self.rebuild();
                self.screen = Screen::Settings;
                self.show_window(ctx);
            }
            "remove" => {
                self.dialog = Some(Dialog::Remove(RemoveGames::new()));
                self.show_window(ctx);
            }
            "startup" => {
                let enabled = self.shared.toggle_startup();
                self.status_message = if enabled {
                    "Game Hours will start with Windows".into()
                } else {
                    "Start with Windows is off".into()
                };
            }
            "notifications" => {
                let enabled = self.shared.toggle_notifications();
                self.status_message = if enabled {
                    "Session notifications are on".into()
                } else {
                    "Session notifications are off".into()
                };
            }
            "quit" => {
                self.quit = true;
                self.shared
                    .stop
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ shell

    fn shell(&mut self, ui: &mut Ui) {
        // A save that failed stays on screen until the user dismisses it.
        if let Some(message) = crate::shared::take_save_error() {
            self.status_message = message;
        }
        egui::Panel::left("sidebar")
            .exact_size(SIDEBAR_W)
            .resizable(false)
            .frame(Frame::NONE.fill(sidebar()).inner_margin(Margin {
                left: GAP_LG as i8,
                right: GAP_LG as i8,
                top: GAP_LG as i8,
                bottom: GAP_MD as i8,
            }))
            .show(ui, |ui| self.sidebar(ui));

        egui::Panel::bottom("status")
            .exact_size(CONTROL_H + GAP_XS)
            .frame(
                Frame::NONE
                    .fill(bg())
                    .inner_margin(Margin::symmetric(PAGE_PAD as i8, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if self.status_message.is_empty() {
                        ui.label(mono_label(
                            format!(
                                "{} · {} TRACKED · SYNC {}",
                                count_label(self.cache.all.len(), "SESSION", "SESSIONS"),
                                self.shared.tracked_games().len(),
                                self.shared.sync_status().to_uppercase()
                            ),
                            8.0,
                        ));
                    } else {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(GAP_SM), Sense::hover());
                        ui.painter().circle_filled(rect.center(), 3.0, accent());
                        ui.label(
                            RichText::new(&self.status_message)
                                .font(mono(9.5))
                                .color(muted_color()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if quiet_button(ui, "Dismiss").clicked() {
                                self.status_message.clear();
                            }
                        });
                    }
                });
            });

        egui::CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(bg())
                    .inner_margin(Margin::symmetric(PAGE_PAD as i8, GAP_LG as i8)),
            )
            .show(ui, |ui| {
                paint_grid(ui);
                // Scroll areas report the clip rect as their width, which drops
                // the right margin, so clamp the page here. The width is still
                // the whole window minus the margins, not a fixed column.
                let page_width = page_content_width(ui.ctx().content_rect().width());
                ui.set_max_width(page_width);
                self.key_notice_card(ui);
                match self.screen {
                    Screen::Home => self.home(ui),
                    Screen::Sessions => self.sessions(ui),
                    Screen::Library => self.library(ui),
                    Screen::Settings => self.settings(ui),
                }
            });
    }

    /// The key is shown once, on the first run, with a copy button. After
    /// "I saved it" it is gone from the window for good.
    fn key_notice_card(&mut self, ui: &mut Ui) {
        let Some(key) = self.key_notice.clone() else {
            return;
        };
        let mut copy = false;
        let mut dismiss = false;
        card_frame()
            .stroke(Stroke::new(1.0_f32, accent()))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                section(ui, "Your key · shown once");
                ui.add_space(GAP_SM);
                ui.add(
                    egui::Label::new(
                        RichText::new(&key)
                            .font(mono_semibold(16.0))
                            .color(text_color()),
                    )
                    .selectable(true),
                );
                ui.add_space(GAP_SM);
                ui.label(
                    RichText::new(
                        "Type this key on gamehours.pages.dev to see your hours on your phone. It is shown only once, so keep it safe.",
                    )
                    .font(mono(9.5))
                    .color(muted_color()),
                );
                ui.add_space(GAP_MD);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Copy key").clicked() {
                        copy = true;
                    }
                    if quiet_button(ui, "I saved it").clicked() {
                        dismiss = true;
                    }
                });
            });
        if copy {
            ui.ctx().copy_text(key);
            self.status_message = "Key copied".into();
        }
        if dismiss {
            self.key_notice = None;
        }
        ui.add_space(GAP_LG);
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(GAP_XL + GAP_SM), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, RADIUS, accent_fill());
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "GH",
                mono_semibold(12.0),
                on_accent(),
            );
            ui.add_space(GAP_SM);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Game Hours")
                        .font(display_font(16.0))
                        .color(text_color()),
                );
                ui.label(mono_label("LOCAL · OFFLINE", 7.5));
            });
        });
        ui.add_space(GAP_XL);
        for (screen, label) in [
            (Screen::Home, "Home"),
            (Screen::Sessions, "Sessions"),
            (Screen::Library, "Library"),
            (Screen::Settings, "Settings"),
        ] {
            if nav_item(ui, label, self.screen == screen) {
                self.screen = screen;
                if screen == Screen::Sessions {
                    self.focus_search = false;
                }
            }
            ui.add_space(GAP_XS);
        }

        ui.add_space(GAP_XL);
        card_frame().show(ui, |ui| {
            ui.label(mono_label("THIS WEEK", 8.0));
            ui.add_space(GAP_SM);
            ui.label(
                RichText::new(fmt_duration(self.cache.week.total_seconds, false))
                    .font(mono_semibold(21.0))
                    .color(text_color()),
            );
            ui.add_space(GAP_XS);
            ui.label(
                RichText::new(&self.cache.week.label)
                    .font(mono(7.5))
                    .color(faint_color()),
            );
            ui.add_space(GAP_MD);
            mini_bars(ui, &self.cache.week.buckets);
            ui.add_space(GAP_SM);
            ui.label(mono_label(
                count_label(self.cache.week_sessions, "SESSION", "SESSIONS"),
                7.5,
            ));
        });

        let remaining = ui.available_height();
        if remaining > 96.0 {
            ui.add_space(remaining - 96.0);
        }
        ui.add_space(GAP_SM);
        let has_live = !self.shared.snapshot().live.is_empty();
        ui.horizontal(|ui| {
            live_dot(ui, has_live);
            ui.label(mono_label(
                if has_live { "PLAYING NOW" } else { "IDLE" },
                8.0,
            ));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(concat!("V", env!("CARGO_PKG_VERSION")))
                        .font(mono(7.5))
                        .color(faint_color()),
                );
            });
        });
        ui.add_space(GAP_SM);
        if quiet_button(ui, "Open data folder").clicked() {
            self.shared.open_data_folder();
        }
    }

    /// Screen title on the left, controls on the right. When the two do not
    /// fit side by side, the controls move to their own row, so no control is
    /// clipped or covered.
    fn page_header(&mut self, ui: &mut Ui, eyebrow: &str, title: &str, subtitle: &str) {
        let width = page_content_width(ui.ctx().content_rect().width());
        // The scroll clip is wider than the page. Build the header inside an
        // exact-width child so its right edge is the page margin, not the
        // window edge. This is what keeps Refresh whole at 1100 and 1280.
        ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(width);
            let stacked = match self.screen {
                Screen::Home => home_header_stacked(width),
                Screen::Sessions | Screen::Library => width < 900.0,
                Screen::Settings => width < 360.0,
            };
            if stacked {
                title_block(ui, eyebrow, title, subtitle);
                ui.add_space(GAP_MD);
                if self.screen == Screen::Home && home_controls_split(width) {
                    // Two rows at 640. The period controls keep their order, and
                    // Refresh stays a full button on the second row.
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(PAGE_PAD);
                            if quiet_button(ui, "Next").clicked() {
                                self.step_period(1);
                            }
                            ui.add_space(GAP_SM);
                            period_label(ui, &self.cache.period.label);
                            ui.add_space(GAP_SM);
                            if quiet_button(ui, "Previous").clicked() {
                                self.step_period(-1);
                            }
                        });
                    });
                    ui.add_space(GAP_XS);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(PAGE_PAD);
                            if quiet_button(ui, "Refresh").clicked() {
                                self.reload_data();
                            }
                            ui.add_space(GAP_SM);
                            self.period_selector(ui);
                        });
                    });
                } else {
                    // A plain row keeps the height at one control; the inner layout
                    // puts the controls on the right edge of that row.
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            self.header_controls(ui, true);
                        });
                    });
                }
            } else {
                ui.horizontal(|ui| {
                    title_block(ui, eyebrow, title, subtitle);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.header_controls(ui, true);
                    });
                });
            }
        });
    }

    /// Controls in reading order when `right_to_left` is false, and added
    /// last-to-first when it is true.
    fn header_controls(&mut self, ui: &mut Ui, right_to_left: bool) {
        if right_to_left {
            // The scroll clip is wider than the page; keep the last control on
            // the page margin instead of the window edge.
            ui.add_space(PAGE_PAD);
        }
        match self.screen {
            Screen::Home => {
                if right_to_left {
                    if quiet_button(ui, "Refresh").clicked() {
                        self.reload_data();
                    }
                    ui.add_space(GAP_SM);
                    self.period_selector(ui);
                    ui.add_space(GAP_SM);
                    if quiet_button(ui, "Next").clicked() {
                        self.step_period(1);
                    }
                    ui.add_space(GAP_SM);
                    period_label(ui, &self.cache.period.label);
                    ui.add_space(GAP_SM);
                    if quiet_button(ui, "Previous").clicked() {
                        self.step_period(-1);
                    }
                } else {
                    if quiet_button(ui, "Previous").clicked() {
                        self.step_period(-1);
                    }
                    ui.add_space(GAP_SM);
                    period_label(ui, &self.cache.period.label);
                    ui.add_space(GAP_SM);
                    if quiet_button(ui, "Next").clicked() {
                        self.step_period(1);
                    }
                    ui.add_space(GAP_SM);
                    self.period_selector(ui);
                    ui.add_space(GAP_SM);
                    if quiet_button(ui, "Refresh").clicked() {
                        self.reload_data();
                    }
                }
            }
            Screen::Sessions => {
                if primary_button(ui, "+ Add game").clicked() {
                    self.dialog = Some(Dialog::Track(TrackProcess::new(
                        self.shared.config().game_folders,
                    )));
                }
                ui.add_space(GAP_SM);
                let response = ui.add_sized(
                    [240.0, CONTROL_H],
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Search games or stores…")
                        .font(mono(9.5))
                        .text_color(text_color())
                        .margin(Margin::symmetric(GAP_MD as i8, 6)),
                );
                if self.focus_search {
                    response.request_focus();
                    self.focus_search = false;
                }
            }
            Screen::Library => {
                if primary_button(ui, "Rescan").clicked() {
                    self.scan_started = true;
                    self.shared.start_scan();
                }
                ui.add_space(GAP_SM);
                // Keep the row inside 640-wide pages; the search gets the room
                // that the three controls leave.
                let search_w = 240.0_f32.min((ui.available_width() - 190.0).max(160.0));
                ui.add_sized(
                    [search_w, CONTROL_H],
                    egui::TextEdit::singleline(&mut self.scan_search)
                        .hint_text("Search found games…")
                        .font(mono(9.5))
                        .text_color(text_color())
                        .margin(Margin::symmetric(GAP_MD as i8, 6)),
                );
                ui.add_space(GAP_SM);
                if quiet_button(ui, "Add game").clicked() {
                    self.dialog = Some(Dialog::Track(TrackProcess::new(
                        self.shared.config().game_folders,
                    )));
                }
            }
            Screen::Settings => {
                badge(ui, "Local only");
                ui.add_space(GAP_SM);
                badge(ui, concat!("v", env!("CARGO_PKG_VERSION")));
            }
        }
    }

    fn reload_data(&mut self) {
        self.shared.reload_local();
        self.rebuild();
        self.status_message = "Reloaded from local data".into();
    }

    fn step_period(&mut self, direction: i64) {
        self.anchor = shift_anchor(self.kind, self.anchor, direction);
        self.rebuild();
    }

    fn period_selector(&mut self, ui: &mut Ui) {
        let current = self.kind;
        let mut chosen = None;
        // Absolute placement so the three buttons keep this order inside any
        // parent layout (left-to-right or right-to-left).
        const PAD: f32 = 3.0;
        const GAP: f32 = 2.0;
        const BTN_W: f32 = 54.0;
        let width = PAD * 2.0 + BTN_W * 3.0 + GAP * 2.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, CONTROL_H), Sense::hover());
        ui.painter().rect(
            rect,
            RADIUS,
            panel_soft(),
            Stroke::new(1.0_f32, line()),
            StrokeKind::Inside,
        );
        let mut x = rect.left() + PAD;
        for kind in [PeriodKind::Weekly, PeriodKind::Monthly, PeriodKind::Yearly] {
            let selected = current == kind;
            let button = Rect::from_min_size(
                egui::pos2(x, rect.top() + PAD),
                Vec2::new(BTN_W, CONTROL_H - PAD * 2.0),
            );
            let mut slot = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(button)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            let response = slot.add_sized(
                button.size(),
                egui::Button::new(
                    RichText::new(kind.label())
                        .font(mono_medium(8.5))
                        .color(if selected { on_accent() } else { muted_color() }),
                )
                .fill(if selected {
                    accent_fill()
                } else {
                    Color32::TRANSPARENT
                })
                .stroke(Stroke::NONE)
                .corner_radius(RADIUS - 2.0),
            );
            if response.clicked() {
                chosen = Some(kind);
            }
            x += BTN_W + GAP;
        }
        if let Some(kind) = chosen {
            self.kind = kind;
            self.anchor = local_date(utcnow());
            self.rebuild();
        }
    }

    // ------------------------------------------------------------------- home

    fn home(&mut self, ui: &mut Ui) {
        let fold = ui.clip_rect().bottom();
        egui::ScrollArea::vertical()
            .id_salt("home-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // The scroll clip is wider than the page, so measure the page
                // from the window itself. This keeps the right margin exact and
                // puts the side column inside the content, not on the edge.
                let content_w = page_content_width(ui.ctx().content_rect().width());
                ui.set_width(content_w);
                self.page_header(
                    ui,
                    "HOME",
                    "Game Hours",
                    "Your games, in order of play time.",
                );
                ui.add_space(GAP_LG);
                self.totals_strip(ui);
                ui.add_space(GAP_LG);
                let games = self.cache.game_totals.clone();
                let live = self.shared.snapshot().live;
                let content_w = page_content_width(ui.ctx().content_rect().width());
                let wide = home_side_by_side(content_w);
                let grid_width = if wide {
                    (content_w - SIDE_COL - GAP_LG).max(320.0)
                } else {
                    content_w
                };
                let (cols, tile_w) = grid_layout(grid_width, games.len());
                let used = cols as f32 * tile_w + GAP_LG * (cols as f32 - 1.0);
                let page_left = ui.cursor().min.x;
                let top = ui.cursor().min.y;
                let games_height = games_section_height(cols, tile_w, games.len());
                let more_col = ((used - GAP_LG) / 2.0).max(240.0);
                let weekly_height = week_card_height()
                    + GAP_LG
                    + heatmap_card_height(more_col, self.cache.store_totals.len());
                let available = (fold - top).max(0.0);
                let compact =
                    wide && home_compact(content_w, available, games_height, weekly_height);
                ui.allocate_ui_with_layout(
                    Vec2::new(used, 0.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(used);
                        section_meta(ui, "Games", &count_label(games.len(), "title", "titles"));
                        ui.add_space(GAP_MD);
                        if games.is_empty() {
                            empty_state(
                                ui,
                                "No games yet",
                                "Start a game — it appears here with its poster.",
                            );
                        } else {
                            self.tile_grid(ui, &games, tile_w, cols);
                        }
                    },
                );
                let grid_bottom = ui.cursor().min.y;
                if compact {
                    // At 1280x800 the weekly cards do not fit under the games
                    // grid. Put them in the right column and move the live
                    // cards under the grid, so every card is whole on the
                    // first screen. Larger windows keep the usual layout.
                    let side_rect = Rect::from_min_size(
                        egui::pos2(page_left + content_w - SIDE_COL, top),
                        Vec2::new(SIDE_COL, available),
                    );
                    let mut side = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(side_rect)
                            .layout(Layout::top_down(Align::Min)),
                    );
                    side.set_width(SIDE_COL);
                    self.week_card(&mut side);
                    side.add_space(GAP_LG);
                    self.heatmap_card(&mut side);
                    let weekly_bottom = side.min_rect().bottom();

                    ui.add_space(GAP_SM);
                    let row_space = (fold - ui.cursor().min.y).max(0.0);
                    let live_h: f32 = 122.0;
                    let most_rows = (((row_space - 54.0) / 30.0).floor() as usize).clamp(1, 6);
                    let row_h = live_h.max(54.0 + 30.0 * most_rows as f32);
                    let row_col = ((used - GAP_LG) / 2.0).max(240.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.allocate_ui_with_layout(
                            Vec2::new(row_col, row_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(row_col);
                                self.now_card(ui, &live);
                            },
                        );
                        ui.add_space(GAP_LG);
                        ui.allocate_ui_with_layout(
                            Vec2::new(row_col, row_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(row_col);
                                self.top_games_card(ui, &games, most_rows);
                            },
                        );
                    });
                    let left_bottom = ui.cursor().min.y;
                    if weekly_bottom > left_bottom {
                        ui.allocate_space(Vec2::new(0.0, weekly_bottom - left_bottom));
                    }
                } else {
                    let mut side_bottom = grid_bottom;
                    if wide {
                        // Side column pinned to the page's right edge, so its cards
                        // end on the same line as the totals strip at every width.
                        let side_rect = Rect::from_min_size(
                            egui::pos2(page_left + content_w - SIDE_COL, top),
                            Vec2::new(SIDE_COL, 640.0),
                        );
                        let mut side = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(side_rect)
                                .layout(Layout::top_down(Align::Min)),
                        );
                        side.set_width(SIDE_COL);
                        // The side column fits the cards that the first screen can
                        // hold. Live is 122 px, the most-played card is 116 px plus
                        // 30 px a row. The rest of the rows stay out instead of
                        // being cut.
                        let side_space = (fold - top - 26.0).max(0.0);
                        let side_gap = GAP_SM;
                        let mut show_live = side_space >= 122.0 + side_gap + 116.0;
                        let mut most_space = if show_live {
                            side_space - 122.0 - side_gap
                        } else {
                            side_space
                        };
                        let mut most_limit =
                            (((most_space - 116.0) / 30.0).floor() as usize).clamp(1, 6);
                        // A live card and a single leaderboard row is a poor trade.
                        // At that size the leaderboard wins and the sidebar shows
                        // IDLE.
                        if show_live && most_limit < 2 {
                            show_live = false;
                            most_space = side_space;
                            most_limit =
                                (((most_space - 116.0) / 30.0).floor() as usize).clamp(1, 6);
                        }
                        self.side_cards(&mut side, &live, &games, most_limit, show_live);
                        side_bottom = side.min_rect().bottom();
                    } else {
                        // At 640 the side cards sit under the grid and use the full
                        // page width. No card can overlap the posters.
                        ui.add_space(GAP_LG);
                        self.side_cards(ui, &live, &games, 6, true);
                    }
                    // Start the weekly cards at the grid bottom, not below the
                    // taller side column. At 1920 one poster row leaves no gap.
                    ui.add_space(GAP_LG);
                    if home_more_columns(content_w) == 2 {
                        let more_gap = GAP_LG;
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.allocate_ui_with_layout(
                                Vec2::new(more_col, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(more_col);
                                    self.week_card(ui);
                                },
                            );
                            ui.add_space(more_gap);
                            ui.allocate_ui_with_layout(
                                Vec2::new(more_col, 0.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.set_width(more_col);
                                    self.heatmap_card(ui);
                                },
                            );
                        });
                    } else {
                        // Two 240 px cards cannot fit a 368 px page. Stack them.
                        self.week_card(ui);
                        ui.add_space(GAP_LG);
                        self.heatmap_card(ui);
                    }
                    if wide && side_bottom > ui.cursor().min.y {
                        ui.allocate_space(Vec2::new(0.0, side_bottom - ui.cursor().min.y));
                    }
                }
                ui.add_space(GAP_SM);
            });
    }

    fn totals_strip(&mut self, ui: &mut Ui) {
        let cells = [
            ("Today", self.cache.today_seconds, true),
            ("This week", self.cache.week.total_seconds, true),
            (
                self.cache.period.label.as_str(),
                self.cache.period.total_seconds,
                false,
            ),
            ("Sessions", self.cache.history.len() as i64, false),
        ];
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let width = ui.available_width();
            let notes = [
                format!("{} tracked", self.shared.tracked_games().len()),
                count_label(self.cache.week_sessions, "session", "sessions"),
                format!(
                    "{} active days · avg {}",
                    self.cache
                        .period
                        .buckets
                        .iter()
                        .filter(|b| b.seconds > 0)
                        .count(),
                    fmt_duration(self.cache.period.avg_per_day, false)
                ),
                count_label(self.cache.game_totals.len(), "title", "titles"),
            ];
            let cols = totals_columns(width);
            let gap = GAP_LG;
            let cell_w = ((width - gap * (cols as f32 - 1.0)) / cols as f32).max(100.0);
            for (row_index, row) in cells.chunks(cols).enumerate() {
                if row_index > 0 {
                    ui.add_space(GAP_SM);
                }
                ui.horizontal(|ui| {
                    // The explicit gaps below are the only gaps. The default item
                    // spacing would add 24 px and push the banner past the margin.
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (index, (label, seconds, primary)) in row.iter().enumerate() {
                        if index > 0 {
                            ui.add_space(gap);
                        }
                        // Exact width, so cells keep the same left edges even
                        // when one value is short.
                        let (cell_rect, _) =
                            ui.allocate_exact_size(Vec2::new(cell_w, 64.0), Sense::hover());
                        let mut cell = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(cell_rect)
                                .layout(Layout::top_down(Align::Min)),
                        );
                        cell.spacing_mut().item_spacing.y = 0.0;
                        cell.label(mono_label(label.to_uppercase(), 8.0));
                        cell.add_space(GAP_XS);
                        let text = if *label == "Sessions" {
                            seconds.to_string()
                        } else {
                            fmt_duration(*seconds, false)
                        };
                        cell.label(
                            RichText::new(text)
                                .font(mono_semibold(24.0))
                                .color(if *primary { accent() } else { text_color() }),
                        );
                        cell.add_space(GAP_XS);
                        let note_index = row_index * cols + index;
                        cell.add(
                            egui::Label::new(
                                RichText::new(notes[note_index].clone())
                                    .font(FontId::proportional(10.0))
                                    .color(faint_color()),
                            )
                            .truncate(),
                        );
                    }
                });
            }
        });
    }

    fn tile_grid(&mut self, ui: &mut Ui, games: &[(String, i64)], tile_w: f32, cols: usize) {
        let gap = GAP_LG;
        let mut index = 0;
        while index < games.len() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for _ in 0..cols {
                    let Some((name, seconds)) = games.get(index) else {
                        break;
                    };
                    self.tile(ui, tile_w, name, *seconds);
                    index += 1;
                }
            });
            ui.add_space(gap);
        }
    }

    fn tile(&mut self, ui: &mut Ui, width: f32, game: &str, seconds: i64) {
        let poster_h = poster_height(width);
        let total_h = poster_h + GAP_SM + TILE_NAME_H;
        ui.allocate_ui_with_layout(
            Vec2::new(width, total_h),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(width);
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(width, poster_h), Sense::click());
                if ui.is_rect_visible(rect) {
                    let texture = self.poster(ui.ctx(), game);
                    match texture {
                        Some(texture) => {
                            let uv = crop_uv(&texture, rect.width() / rect.height());
                            ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
                            ui.painter().rect_stroke(
                                rect,
                                GAP_XS,
                                Stroke::new(1.0_f32, line()),
                                StrokeKind::Inside,
                            );
                        }
                        None => placeholder(ui, rect, game, poster_h),
                    }
                    let label = fmt_duration(seconds, false);
                    let font = mono_semibold(10.0);
                    let text_w = ui
                        .painter()
                        .layout_no_wrap(label.clone(), font.clone(), accent())
                        .size()
                        .x;
                    let pill = Rect::from_min_size(
                        egui::pos2(rect.left() + GAP_SM, rect.bottom() - GAP_SM - 22.0),
                        Vec2::new(text_w + GAP_MD, 22.0),
                    );
                    ui.painter()
                        .rect_filled(pill, GAP_XS, with_alpha(bg(), 224));
                    ui.painter()
                        .text(pill.center(), Align2::CENTER_CENTER, label, font, accent());
                }
                ui.add_space(GAP_SM);
                let title_font = poster_title_font(ui, game, width);
                ui.add(
                    egui::Label::new(RichText::new(game).font(title_font).color(text_color()))
                        .truncate(),
                );
                if response.clicked() || crate::ui_theme::activated(ui, &response) {
                    self.search = game.to_string();
                    self.screen = Screen::Sessions;
                }
            },
        );
    }

    fn poster(&mut self, ctx: &egui::Context, game: &str) -> Option<egui::TextureHandle> {
        let root = self.shared.paths.root.clone();
        if let Some(appid) = self.covers.by_name.get(&game.to_lowercase()).cloned() {
            return cover_texture(ctx, &mut self.covers, &root, &appid);
        }
        title_texture(ctx, &mut self.covers, &root, game)
    }

    fn side_cards(
        &mut self,
        ui: &mut Ui,
        live: &[LiveSession],
        games: &[(String, i64)],
        limit: usize,
        show_live: bool,
    ) {
        section_meta(ui, "Live", "");
        ui.add_space(GAP_MD);
        if show_live {
            self.now_card(ui, live);
            ui.add_space(GAP_SM);
        }
        self.top_games_card(ui, games, limit);
    }

    fn now_card(&self, ui: &mut Ui, live: &[LiveSession]) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                live_dot(ui, !live.is_empty());
                ui.add_space(GAP_SM);
                ui.label(mono_label(
                    if live.is_empty() {
                        "IDLE"
                    } else {
                        "NOW PLAYING"
                    },
                    8.0,
                ));
            });
            ui.add_space(GAP_MD);
            let heading = live
                .first()
                .map(|session| session.game.as_str())
                .unwrap_or("No game running");
            ui.add(
                egui::Label::new(RichText::new(heading).font(display_font(16.0)).color(
                    if live.is_empty() {
                        muted_color()
                    } else {
                        text_color()
                    },
                ))
                .truncate(),
            );
            ui.add_space(GAP_SM);
            match live.first() {
                Some(session) => {
                    let elapsed = parse_iso(&session.start)
                        .map(|start| (utcnow() - start).num_seconds().max(0))
                        .unwrap_or(0);
                    ui.horizontal(|ui| {
                        badge(ui, &session.store);
                        ui.add_space(GAP_SM);
                        ui.label(
                            RichText::new(fmt_duration(elapsed, true))
                                .font(mono_semibold(12.0))
                                .color(accent()),
                        );
                    });
                }
                None => {
                    ui.label(
                        RichText::new("Detection runs in the background.")
                            .font(FontId::proportional(10.5))
                            .color(faint_color()),
                    );
                }
            }
            if live.len() > 1 {
                ui.add_space(GAP_SM);
                ui.label(mono_label(
                    format!("+ {} MORE RUNNING", live.len() - 1),
                    7.5,
                ));
            }
        });
    }

    fn top_games_card(&self, ui: &mut Ui, games: &[(String, i64)], limit: usize) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                section(ui, "Most played");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(mono_label(
                        self.cache.period.kind.label().to_uppercase(),
                        7.5,
                    ));
                });
            });
            ui.add_space(GAP_MD);
            if games.is_empty() {
                ui.label(mono_label("NOTHING YET", 8.0));
                return;
            }
            let max = games.first().map(|entry| entry.1).unwrap_or(1).max(1);
            for (name, seconds) in games.iter().take(limit) {
                kv_row(
                    ui,
                    20.0,
                    name,
                    FontId::proportional(11.5),
                    text_color(),
                    &fmt_duration(*seconds, false),
                    mono_semibold(10.0),
                    text_color(),
                );
                let fraction = *seconds as f32 / max as f32;
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
                ui.painter().rect_filled(rect, 1.0, with_alpha(line(), 160));
                let filled = Rect::from_min_size(
                    rect.min,
                    Vec2::new(rect.width() * fraction.clamp(0.0, 1.0), rect.height()),
                );
                ui.painter().rect_filled(filled, 1.0, accent());
                ui.add_space(GAP_SM);
            }
        });
    }

    fn week_card(&self, ui: &mut Ui) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                section(ui, "This week");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(fmt_duration(self.cache.week.total_seconds, false))
                            .font(mono_semibold(12.0))
                            .color(accent()),
                    );
                });
            });
            ui.add_space(GAP_MD);
            mini_bars(ui, &self.cache.week.buckets);
            bucket_labels(ui, &self.cache.week.buckets);
            ui.add_space(GAP_SM);
            let delta = self.cache.period.total_seconds - self.cache.previous_total;
            let delta_text = format!(
                "{} VS PREVIOUS",
                if delta >= 0 {
                    format!("+{}", fmt_duration(delta, false))
                } else {
                    format!("-{}", fmt_duration(-delta, false))
                }
            );
            kv_row(
                ui,
                14.0,
                &count_label(self.cache.week_sessions, "SESSION", "SESSIONS"),
                mono(7.5),
                muted_color(),
                &delta_text,
                mono(7.5),
                faint_color(),
            );
        });
    }

    fn heatmap_card(&self, ui: &mut Ui) {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section(ui, "Last 12 weeks");
            ui.add_space(GAP_MD);
            draw_heatmap(ui, &self.cache.heatmap);
            if !self.cache.store_totals.is_empty() {
                ui.add_space(GAP_MD);
                for (store, seconds) in self.cache.store_totals.iter().take(3) {
                    kv_row(
                        ui,
                        18.0,
                        store,
                        FontId::proportional(11.0),
                        muted_color(),
                        &fmt_duration(*seconds, false),
                        mono_semibold(9.5),
                        text_color(),
                    );
                }
            }
            ui.add_space(GAP_SM);
            ui.label(mono_label(
                format!(
                    "STREAK {} · GOAL {}M",
                    self.cache.streak,
                    self.shared.config().daily_goal_minutes
                ),
                7.5,
            ));
        });
    }

    // --------------------------------------------------------------- sessions

    fn sessions(&mut self, ui: &mut Ui) {
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) && !self.search.is_empty() {
            self.search.clear();
        }
        self.page_header(
            ui,
            "SESSIONS",
            "Session ledger",
            "Every tracked session — searchable, editable, stored locally.",
        );
        ui.add_space(GAP_LG);
        let needle = self.search.trim().to_lowercase();
        let filtered = self
            .cache
            .all
            .iter()
            .filter(|session| {
                needle.is_empty()
                    || session.game.to_lowercase().contains(&needle)
                    || session_store(session).to_lowercase().contains(&needle)
            })
            .collect::<Vec<_>>();
        let total_seconds = filtered.iter().map(|session| session.duration).sum::<i64>();
        let mut action = None;
        egui::ScrollArea::vertical()
            .id_salt("sessions-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(page_content_width(ui.ctx().content_rect().width()));
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        section(ui, "Session ledger");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(fmt_duration(total_seconds, false))
                                    .font(mono_semibold(11.0))
                                    .color(text_color()),
                            );
                            ui.add_space(GAP_SM);
                            ui.label(mono_label(
                                count_label(filtered.len(), "SESSION", "SESSIONS"),
                                8.0,
                            ));
                        });
                    });
                    ui.add_space(GAP_MD);
                    if filtered.is_empty() {
                        let note = if self.search.is_empty() {
                            "Start a game — it is recorded automatically."
                        } else {
                            "No session matches this search."
                        };
                        empty_state(ui, "No sessions found", note);
                    } else {
                        table_header(ui);
                        for session in filtered.iter().take(400) {
                            if let Some(next) =
                                session_row(ui, session, &mut self.covers, &self.shared.paths.root)
                            {
                                action = Some(next);
                            }
                        }
                        if filtered.len() > 400 {
                            ui.add_space(GAP_SM);
                            ui.label(mono_label(
                                format!("SHOWING 400 OF {}", filtered.len()),
                                7.5,
                            ));
                        }
                    }
                });
                ui.add_space(GAP_LG);
            });
        if let Some(action) = action {
            self.handle_row_action(action);
        }
    }

    // ---------------------------------------------------------------- library

    fn library(&mut self, ui: &mut Ui) {
        let state = self.shared.scan_snapshot();
        if state.results.is_empty() && !state.scanning && !self.scan_started {
            self.scan_started = true;
            self.shared.start_scan();
        }
        self.page_header(
            ui,
            "LIBRARY",
            "Games on this PC",
            "Every game the scan found, and where it lives. Switch one off to stop tracking it.",
        );
        ui.add_space(GAP_LG);
        let state = self.shared.scan_snapshot();
        let config = self.shared.config();
        let manual = self
            .shared
            .games
            .lock()
            .map(|games| games.normalized())
            .unwrap_or_default();
        let detected = self.shared.snapshot().detected;
        let needle = self.scan_search.trim().to_lowercase();
        let filtered = state
            .results
            .iter()
            .filter(|game| {
                needle.is_empty()
                    || game.name.to_lowercase().contains(&needle)
                    || game.store.to_lowercase().contains(&needle)
                    || game.source.to_lowercase().contains(&needle)
                    || game.install_dir.to_lowercase().contains(&needle)
            })
            .collect::<Vec<_>>();
        let tracked_count = state
            .results
            .iter()
            .filter(|game| crate::scan::is_tracked(game, &config, &manual, &detected))
            .count();
        let mut toggle: Option<(crate::scan::ScannedGame, bool)> = None;
        egui::ScrollArea::vertical()
            .id_salt("library-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(page_content_width(ui.ctx().content_rect().width()));
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        section(ui, "Found games");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(mono_label(
                                if state.scanning {
                                    state.status.clone()
                                } else {
                                    format!(
                                        "{} FOUND · {} TRACKED",
                                        state.results.len(),
                                        tracked_count
                                    )
                                },
                                8.0,
                            ));
                        });
                    });
                    ui.add_space(GAP_MD);
                    if state.scanning && state.results.is_empty() {
                        empty_state(
                            ui,
                            "Scanning this PC…",
                            "Checking Steam, Epic, GOG, Xbox, Ubisoft, EA, installed apps and game folders.",
                        );
                    } else if filtered.is_empty() {
                        let note = if state.results.is_empty() {
                            "No games found yet — click Rescan."
                        } else {
                            "Try a different search."
                        };
                        empty_state(ui, "No games found", note);
                    } else {
                        for game in filtered {
                            let mut tracked =
                                crate::scan::is_tracked(game, &config, &manual, &detected);
                            if library_row(ui, game, &mut tracked) {
                                toggle = Some((game.clone(), tracked));
                            }
                        }
                    }
                });
                ui.add_space(GAP_LG);
            });
        if let Some((game, on)) = toggle {
            self.shared.set_game_tracking(&game, on);
            self.status_message = format!(
                "{} is now {}",
                game.name,
                if on { "tracked" } else { "not tracked" }
            );
        }
    }

    // --------------------------------------------------------------- settings

    fn settings(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(page_content_width(ui.ctx().content_rect().width()));
                self.page_header(
                    ui,
                    "SETTINGS",
                    "Preferences",
                    "Detection, appearance and data. Nothing leaves this machine.",
                );
                ui.add_space(GAP_SM);
                let settings_w = page_content_width(ui.ctx().content_rect().width());
                if settings_w >= 720.0 {
                    // On a short window, put Titles in the first row. It then
                    // ends above the fold instead of being cut under System.
                    let short_page = ui.ctx().content_rect().height() < 720.0;
                    if short_page {
                        self.settings_pair(ui, Self::appearance_card, Self::titles_card);
                        self.settings_pair(ui, Self::stores_card, Self::system_card);
                    } else {
                        self.settings_pair(ui, Self::appearance_card, Self::stores_card);
                        self.settings_pair(ui, Self::system_card, Self::titles_card);
                    }
                    // The pair leaves extra space below the taller card.
                    // Pull the next row back so it starts 8 px below it, not
                    // 39 px. A blank strip at the first screen is worse than a
                    // row that continues below the fold.
                    ui.add_space(-31.0);
                    self.settings_pair(ui, Self::detection_card, Self::updates_card);
                } else {
                    // Titles sits high in the single-column view, so it is not
                    // left at the bottom edge behind the taller System card.
                    for card in [
                        Self::appearance_card as fn(&mut Self, &mut Ui),
                        Self::titles_card,
                        Self::stores_card,
                        Self::system_card,
                        Self::detection_card,
                        Self::advanced_detection_card,
                        Self::tracking_card,
                        Self::updates_card,
                    ] {
                        card(self, ui);
                        ui.add_space(GAP_MD);
                    }
                }
                ui.add_space(GAP_LG);
                if settings_w >= 720.0 {
                    self.settings_pair(ui, Self::advanced_detection_card, Self::tracking_card);
                }
                ui.add_space(GAP_LG);
                self.data_card(ui);
                ui.add_space(GAP_LG);
                self.left_out_card(ui);
                ui.add_space(GAP_LG);
                self.conflicts_card(ui);
                ui.add_space(GAP_XL);
            });
    }

    /// Two cards in one row. Both start on the same line, and the next row
    /// starts below the taller card, so no card is half a step out of place.
    fn settings_pair(
        &mut self,
        ui: &mut Ui,
        left: fn(&mut Self, &mut Ui),
        right: fn(&mut Self, &mut Ui),
    ) {
        let gap = GAP_LG;
        let column = ((ui.available_width() - gap) / 2.0).max(240.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                Vec2::new(column, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(column);
                    left(self, ui);
                },
            );
            ui.add_space(gap);
            ui.allocate_ui_with_layout(
                Vec2::new(column, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(column);
                    right(self, ui);
                },
            );
        });
        ui.add_space(GAP_SM);
    }

    fn appearance_card(&mut self, ui: &mut Ui) {
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "Appearance", Some("Theme"));
            let current = self.shared.config().theme_mode;
            if let Some(value) = crate::ui_theme::segmented(
                ui,
                &current,
                &[("system", "System"), ("dark", "Dark"), ("light", "Light")],
            ) {
                self.shared
                    .update_config(|config| config.theme_mode = value.clone());
                self.status_message = format!(
                    "Theme set to {}",
                    match value.as_str() {
                        "dark" => "dark",
                        "light" => "light",
                        _ => "system default",
                    }
                );
            }
            ui.add_space(GAP_MD);
            ui.label(
                RichText::new(
                    "Dark is the default. System follows your Windows light/dark setting.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
        });
    }

    fn system_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "System & alerts", Some("Windows"));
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
                self.status_message = if !changed {
                    "Start with Windows could not be changed".into()
                } else if startup {
                    if crate::autostart::temporary_location() {
                        "Start with Windows is on — move the exe to a permanent folder".into()
                    } else {
                        "Start with Windows is on".into()
                    }
                } else {
                    "Start with Windows is off".into()
                };
            }
            let mut minimized = config.enabled(Setting::StartMinimized);
            if setting_toggle(
                ui,
                "Start minimized",
                "Boot straight to the tray instead of the window.",
                &mut minimized,
            ) {
                self.shared
                    .update_config(|config| config.set_enabled(Setting::StartMinimized, minimized));
                self.status_message = if minimized {
                    "Start minimized is on".into()
                } else {
                    "Start minimized is off".into()
                };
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
                self.status_message = if notifications {
                    "Session notifications are on".into()
                } else {
                    "Session notifications are off".into()
                };
            }
            let mut goal = config.daily_goal_minutes > 0;
            if setting_toggle(
                ui,
                "Daily playtime goal",
                "Track a 2-hour daily goal in the week card.",
                &mut goal,
            ) {
                self.shared
                    .update_config(|config| config.daily_goal_minutes = if goal { 120 } else { 0 });
                self.status_message = if goal {
                    "Daily goal is 2 hours".into()
                } else {
                    "Daily goal is off".into()
                };
            }
        });
    }

    fn detection_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "Detection", Some("Core"));
            let mut all_games = config.enabled(Setting::DetectAllGames);
            if setting_toggle(
                ui,
                "Universal detection",
                "Find running games by process and window signatures, including repacks.",
                &mut all_games,
            ) {
                self.shared
                    .update_config(|config| config.set_enabled(Setting::DetectAllGames, all_games));
                self.status_message = if all_games {
                    "Universal detection is on".into()
                } else {
                    "Universal detection is off".into()
                };
            }
            let mut steam = config.enabled(Setting::DetectSteam);
            if setting_toggle(
                ui,
                "Steam library scan",
                "Add installed Steam and library-folder games automatically.",
                &mut steam,
            ) {
                self.shared
                    .update_config(|config| config.set_enabled(Setting::DetectSteam, steam));
                self.status_message = if steam {
                    "Steam detection is on".into()
                } else {
                    "Steam detection is off".into()
                };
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
            card_heading(ui, "Advanced detection", Some("Scan"));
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
                self.status_message = if aggressive {
                    "Aggressive detection is on".into()
                } else {
                    "Aggressive detection is off".into()
                };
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
                self.status_message = if all_disks {
                    "Disk scan is on — rescan the library".into()
                } else {
                    "Disk scan is off — rescan the library".into()
                };
            }
        });
    }

    /// What counts as playing time. A short pair card next to the scan card.
    fn tracking_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = GAP_XS;
            card_heading(ui, "Tracking", Some("Time"));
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
                self.status_message = if focus_only {
                    "Focus-only tracking is on".into()
                } else {
                    "Focus-only tracking is off".into()
                };
            }
            let mut idle_pause = config.idle_pause_seconds > 0;
            if setting_toggle(
                ui,
                "Pause when idle",
                "Stop counting after 5 minutes without keyboard or mouse input.",
                &mut idle_pause,
            ) {
                self.shared.update_config(|config| {
                    config.idle_pause_seconds = if idle_pause { 300 } else { 0 }
                });
                self.status_message = if idle_pause {
                    "Idle pause is on".into()
                } else {
                    "Idle pause is off".into()
                };
            }
        });
    }

    fn stores_card(&mut self, ui: &mut Ui) {
        let mut disabled = self.shared.config().disabled_stores;
        let mut changed = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "Stores", Some("Charts"));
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
                    if store_chip(ui, store, included).clicked() {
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
            self.status_message = "Store filters updated — charts refresh immediately".into();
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
            card_heading(ui, "Titles", Some("Hide / show"));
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
                ui.label(mono_label("NO TITLES YET", 8.0));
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
                    if quiet_button(ui, &label).clicked() {
                        self.titles_all = !self.titles_all;
                    }
                }
                if self.titles_all && total > 60 {
                    ui.add_space(GAP_SM);
                    ui.label(mono_label(format!("SHOWING 60 OF {total}"), 7.5));
                }
            }
        });
        if let Some((title, hidden)) = change {
            self.shared
                .update_config(|config| config.set_title_hidden(&title, hidden));
            self.status_message = format!(
                "{} is now {}",
                title,
                if hidden { "hidden" } else { "shown" }
            );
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
            card_heading(ui, "Left out", Some(&format!("{} programs", skipped.len())));
            ui.label(
                RichText::new(
                    "These programs are not games, so no list can show them. Each group is one rule reason; open a group to read its rows.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            if skipped.is_empty() {
                ui.label(mono_label("NONE SEEN YET", 8.0));
                return;
            }

            let total = skipped.len();
            if total > LEFT_OUT_LIMIT {
                ui.horizontal(|ui| {
                    if self.left_out_all {
                        ui.label(mono_label(format!("SHOWING ALL {total}"), 7.5));
                        if quiet_button(ui, "Show less").clicked() {
                            self.left_out_all = false;
                        }
                    } else {
                        ui.label(mono_label(
                            format!("SHOWING THE FIRST {LEFT_OUT_LIMIT} OF {total}"),
                            7.5,
                        ));
                        if quiet_button(ui, "Show all").clicked() {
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
                let header = format!("{marker}  {}  ·  {}", group.label(), rows.len());
                if ui.selectable_label(open, header).clicked() {
                    self.left_out_open[index] = !open;
                }
                if open {
                    let take = rows.len().min(remaining);
                    for item in crate::nongames::rows_newest_first(rows).take(take) {
                        kv_row(
                            ui,
                            22.0,
                            &item.name,
                            FontId::proportional(10.5),
                            muted_color(),
                            item.reason,
                            FontId::proportional(9.5),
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
                        ui.label(mono_label(note, 7.5));
                    }
                }
                ui.add_space(GAP_XS);
            }
        });
    }

    fn data_card(&mut self, ui: &mut Ui) {
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "Data & maintenance", Some("Local ledger"));
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(mono_label("STORAGE", 7.0));
                    ui.add_space(GAP_XS);
                    ui.label(
                        RichText::new(truncate(&self.shared.paths.root.display().to_string(), 72))
                            .font(mono(9.0))
                            .color(text_color()),
                    );
                    ui.add_space(GAP_XS);
                    ui.label(
                        RichText::new(format!(
                            "{} stored · {} games watched",
                            count_label(self.cache.all.len(), "session", "sessions"),
                            self.shared.tracked_games().len()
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
                    if primary_button(ui, "Open folder").clicked() {
                        self.shared.open_data_folder();
                    }
                });
            });
            ui.add_space(GAP_MD);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                if quiet_button(ui, "Scan for games").clicked() {
                    self.screen = Screen::Library;
                }
                if quiet_button(ui, "Remove game").clicked() {
                    self.dialog = Some(Dialog::Remove(RemoveGames::new()));
                }
                if quiet_button(ui, "Add game").clicked() {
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
                if quiet_button(ui, "Export JSON").clicked() {
                    let path = root.join(format!("sessions-export-{stamp}.json"));
                    self.status_message = match self.shared.sessions.export_json(&path) {
                        Ok(()) => format!("Exported to {}", path.display()),
                        Err(err) => format!("Export failed: {err}"),
                    };
                }
                if quiet_button(ui, "Export CSV").clicked() {
                    let path = root.join(format!("sessions-export-{stamp}.csv"));
                    self.status_message = match self.shared.sessions.export_csv(&path) {
                        Ok(()) => format!("Exported to {}", path.display()),
                        Err(err) => format!("Export failed: {err}"),
                    };
                }
                if quiet_button(ui, "Import JSON").clicked() {
                    let source = root.join("import.json");
                    if !source.exists() {
                        self.status_message = "Put an import.json in the data folder first".into();
                    } else {
                        match self.shared.sessions.import_json(&source) {
                            Ok(count) => {
                                let done = root.join(format!("import.done-{stamp}.json"));
                                let _ = std::fs::rename(&source, &done);
                                self.shared.bump();
                                self.rebuild();
                                self.shared.sync.request_push();
                                self.status_message =
                                    format!("Imported {count} session(s) from import.json");
                            }
                            Err(err) => self.status_message = format!("Import failed: {err}"),
                        }
                    }
                }
            });
            ui.add_space(GAP_MD);
            ui.label(
                RichText::new("sessions.json  ·  games.json  ·  config.json")
                    .font(mono(8.0))
                    .color(faint_color()),
            );
        });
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
                "Sync conflicts",
                Some(&format!("{} pending", conflicts.len())),
            );
            ui.label(
                RichText::new(
                    "This session was edited differently on two devices. Nothing was pushed yet — pick a version to resume sync.",
                )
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
                        .font(mono(9.0))
                        .color(muted_color()),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Theirs: {} · {} · {}",
                            session_range(&conflict.remote),
                            fmt_duration(conflict.remote.duration, false),
                            if conflict.remote.deleted { "deleted" } else { "kept" }
                        ))
                        .font(mono(9.0))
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
            if self.shared.resolve_conflict(&id, use_remote) {
                self.status_message = if use_remote {
                    "Kept the other device's version".into()
                } else {
                    "Kept this device's version".into()
                };
            }
        }
        if let Some(use_remote) = resolve_all {
            let count = self.shared.resolve_all_conflicts(use_remote);
            if count > 0 {
                self.status_message = format!("Resolved {count} conflict(s)");
            }
        }
    }

    fn updates_card(&mut self, ui: &mut Ui) {
        let status = self.shared.update_status();
        let info = self.shared.update_info();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "Updates", Some("GitHub"));
            ui.label(
                RichText::new(status)
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
            );
            ui.add_space(GAP_MD);
            ui.horizontal(|ui| {
                if quiet_button(ui, "Check now").clicked() {
                    self.shared.check_updates();
                }
                if let Some(info) = &info {
                    if primary_button(ui, format!("Install {}", info.version)).clicked() {
                        match self.shared.install_update() {
                            Ok(()) => {
                                self.shared.shutdown(Duration::from_millis(500));
                                std::process::exit(0);
                            }
                            Err(err) => self.status_message = err,
                        }
                    }
                }
            });
        });
    }

    fn handle_row_action(&mut self, action: RowAction) {
        match action {
            RowAction::Edit(session) => {
                self.dialog = Some(Dialog::Session(SessionEditor::new(&session)));
            }
            RowAction::Delete(session) => {
                self.dialog = Some(Dialog::Confirm(ConfirmDialog::new(
                    format!("Delete the {} session?", session.game),
                    PendingDelete::Session(session.id),
                )));
            }
        }
    }
}

impl eframe::App for GameHoursApp {
    // 0.38 calls `logic` before every pass and also while the window is hidden.
    // Tray polling and the show request must stay here, or a hidden window could
    // never be opened again.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.first_frame {
            self.first_frame = true;
            log::info!(
                "ui first frame {:?} at {:?}",
                ctx.content_rect().size(),
                ctx.pixels_per_point()
            );
        }
        let theme_mode = self.shared.config().theme_mode;
        if theme_mode != self.theme_mode
            || crate::ui_theme::resolve_light(&theme_mode) != crate::ui_theme::is_light()
        {
            crate::ui_theme::apply_theme(ctx, &theme_mode);
            self.theme_mode = theme_mode;
        }
        if self.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let show_request = self.shared.paths.root.join("show.request");
        if show_request.exists() {
            let _ = std::fs::remove_file(&show_request);
            self.open_dashboard(ctx);
        }
        if ctx.input(|input| input.viewport().close_requested()) {
            if self.tray.is_some() {
                log::info!("close requested; hiding to tray");
                self.window_visible = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            } else {
                log::info!("close requested; no tray, quitting");
            }
        }
        if self.tray.is_some()
            && matches!(ctx.input(|input| input.viewport().minimized), Some(true))
        {
            log::info!("minimized; hiding to tray");
            self.window_visible = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        let shared = self.shared.clone();
        let mut menu_events = Vec::new();
        let mut tray_clicked = false;
        if let Some(tray) = &mut self.tray {
            tray.refresh(&shared);
            menu_events = tray.poll_menu();
            tray_clicked = tray.poll_clicks();
        }
        for id in menu_events {
            self.handle_tray(&id, ctx);
        }
        if tray_clicked {
            self.open_dashboard(ctx);
        }
        let shortcuts = ctx.input(|input| {
            (
                input.modifiers.ctrl,
                input.key_pressed(egui::Key::Q),
                input.key_pressed(egui::Key::R),
                input.key_pressed(egui::Key::F),
                input.key_pressed(egui::Key::D),
                input.key_pressed(egui::Key::S),
                input.key_pressed(egui::Key::L),
            )
        });
        if shortcuts.0 {
            if shortcuts.1 {
                self.quit = true;
                self.shared
                    .stop
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            if shortcuts.2 {
                self.shared.reload_local();
                self.rebuild();
                self.status_message = "Reloaded from local data".into();
            }
            if shortcuts.3 {
                self.screen = Screen::Sessions;
                self.focus_search = true;
            }
            if shortcuts.4 {
                self.screen = Screen::Home;
            }
            if shortcuts.5 {
                self.screen = Screen::Settings;
            }
            if shortcuts.6 {
                self.screen = Screen::Library;
            }
        }
        self.ensure_fresh();
        let interval = if self.tray.is_some() && !self.window_visible {
            Duration::from_secs(2)
        } else {
            Duration::from_millis(500)
        };
        ctx.request_repaint_after(interval);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if self.quit {
            return;
        }
        let ctx = ui.ctx().clone();
        self.shell(ui);
        if let Some(mut dialog) = self.dialog.take() {
            let keep = dialog.show(&ctx, &self.shared);
            if keep {
                self.dialog = Some(dialog);
            }
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [
            bg().r() as f32 / 255.0,
            bg().g() as f32 / 255.0,
            bg().b() as f32 / 255.0,
            1.0,
        ]
    }
}

// ------------------------------------------------------------------- drawing

fn paint_grid(ui: &Ui) {
    let rect = ui.max_rect();
    let color = crate::ui_theme::grid_line();
    let step = 64.0;
    let painter = ui.painter();
    // Snap lines to physical pixels so they don't shimmer between repaints.
    let ppp = ui.ctx().pixels_per_point().max(1.0);
    let snap = |value: f32| (value * ppp).round() / ppp;
    let mut x = snap(rect.left());
    while x <= rect.right() {
        painter.line_segment(
            [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
            Stroke::new(1.0_f32, color),
        );
        x += step;
    }
    let mut y = snap(rect.top());
    while y <= rect.bottom() {
        painter.line_segment(
            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
            Stroke::new(1.0_f32, color),
        );
        y += step;
    }
}

/// Poster columns and the width each tile gets. The tiles fill the grid, so
/// the right edge matches the side column at every window width. A short last
/// row is avoided when two even rows fit at a readable poster size.
fn grid_layout(width: f32, count: usize) -> (usize, f32) {
    let fit = (((width + GAP_LG) / (TILE_MIN_W + GAP_LG)).floor() as usize).clamp(2, TILE_MAX_COLS);
    let mut cols = fit.min(count.max(2));
    if count > cols && count <= cols * 2 {
        let two_rows = count.div_ceil(2);
        if two_rows < cols {
            let tile = (width - GAP_LG * (two_rows as f32 - 1.0)) / two_rows as f32;
            if tile <= TILE_MAX_W {
                cols = two_rows;
            }
        }
    }
    let tile = ((width - GAP_LG * (cols as f32 - 1.0)) / cols as f32).clamp(TILE_MIN_W, TILE_MAX_W);
    (cols, tile)
}

/// The page width inside the sidebar. The scroll clip is wider than this, so
/// every screen uses the window width, not `available_width`.
fn page_content_width(screen_width: f32) -> f32 {
    (screen_width - SIDEBAR_W - PAGE_PAD * 2.0).max(320.0)
}

/// "1 SESSION", "2 SESSIONS": a count and its noun, singular at one.
fn count_label(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {plural}")
    }
}

/// The side column needs the poster grid beside it. At 640 it moves below the
/// grid, so the two never overlap.
fn home_side_by_side(width: f32) -> bool {
    width >= SIDE_COL + GAP_LG + 320.0
}

/// The games block: section label, gap, poster rows and the gap after each row.
fn games_section_height(cols: usize, tile_w: f32, count: usize) -> f32 {
    let rows = count.div_ceil(cols.max(1));
    let tile_h = poster_height(tile_w) + GAP_SM + TILE_NAME_H;
    14.0 + GAP_MD + rows as f32 * (tile_h + GAP_LG)
}

/// The "This week" card: card padding, header, bars, day letters and one row.
fn week_card_height() -> f32 {
    16.0 + 10.0 + GAP_MD + 28.0 + 14.0 + GAP_SM + 14.0 + 16.0
}

/// The "Last 12 weeks" card at a given width, with up to three store rows.
fn heatmap_card_height(width: f32, stores: usize) -> f32 {
    let cell = ((width - GAP_XS * 11.0) / 12.0).clamp(4.0, 26.0);
    let map = 7.0 * cell + GAP_XS * 6.0;
    let mut height = 16.0 + 10.0 + GAP_MD + map + GAP_SM + 10.0 + 16.0;
    if stores > 0 {
        height += GAP_MD + stores.min(3) as f32 * 18.0;
    }
    height
}

/// At 1280x800 the weekly cards do not fit under the games grid. Put them in
/// the side column and move the live cards under the grid. Larger windows keep
/// the usual layout; the 640 layout stacks and is unchanged.
fn home_compact(width: f32, available: f32, games_height: f32, weekly_height: f32) -> bool {
    (700.0..1100.0).contains(&width)
        && games_height + GAP_LG + weekly_height > available
        && games_height + GAP_SM + 122.0 <= available
}

/// A 1280-wide page cannot hold the title and all six controls on one line.
fn home_header_stacked(width: f32) -> bool {
    width < 1200.0
}

/// At 640 the six controls need two rows to keep Refresh whole.
fn home_controls_split(width: f32) -> bool {
    width < 620.0
}

/// Two cards side by side need real width; at 640 they stack.
fn home_more_columns(width: f32) -> usize {
    if width >= 520.0 {
        2
    } else {
        1
    }
}

/// Four totals in one row need real width; at 640 they make a 2 x 2 grid.
fn totals_columns(width: f32) -> usize {
    if width < 520.0 {
        2
    } else {
        4
    }
}

/// Shrink a poster title until it fits. It never cuts the title.
fn poster_title_font(ui: &Ui, text: &str, width: f32) -> FontId {
    let mut size = 12.5_f32;
    while size > 9.5 {
        let font = display_font(size);
        let text_w = ui
            .painter()
            .layout_no_wrap(text.to_string(), font.clone(), text_color())
            .size()
            .x;
        if text_w <= width {
            return font;
        }
        size -= 0.5;
    }
    display_font(9.5)
}

/// Screen title on the left. One width, so a long subtitle cannot push the
/// controls off the row.
fn title_block(ui: &mut Ui, eyebrow: &str, title: &str, subtitle: &str) {
    ui.vertical(|ui| {
        ui.set_max_width(560.0_f32.min(ui.available_width()));
        ui.label(
            RichText::new(eyebrow)
                .font(mono_medium(8.0))
                .color(accent()),
        );
        ui.add_space(GAP_XS);
        ui.label(
            RichText::new(title)
                .font(display_font(26.0))
                .color(text_color()),
        );
        ui.add_space(GAP_XS);
        ui.add(
            egui::Label::new(
                RichText::new(subtitle)
                    .font(FontId::proportional(11.0))
                    .color(muted_color()),
            )
            .wrap(),
        );
    });
}

/// The shown period, in a fixed slot, so Previous and Next always sit in the
/// same place.
fn period_label(ui: &mut Ui, label: &str) {
    ui.allocate_ui_with_layout(
        Vec2::new(148.0, CONTROL_H),
        Layout::centered_and_justified(egui::Direction::LeftToRight),
        |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(truncate(label, 20))
                        .font(mono_medium(9.0))
                        .color(text_color()),
                )
                .truncate(),
            );
        },
    );
}

fn poster_height(width: f32) -> f32 {
    (width * 4.0 / 3.0).round()
}

fn nav_item(ui: &mut Ui, label: &str, active: bool) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::click());
    let pressed = response.clicked() || crate::ui_theme::activated(ui, &response);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if active || response.hovered() {
            painter.rect_filled(
                rect,
                RADIUS,
                if active {
                    panel_soft()
                } else {
                    with_alpha(panel_soft(), 170)
                },
            );
        }
        if active {
            painter.rect_filled(
                Rect::from_min_size(
                    rect.left_top() + Vec2::new(0.0, GAP_MD),
                    Vec2::new(3.0, 16.0),
                ),
                1.0,
                accent(),
            );
        }
        painter.text(
            rect.left_center() + Vec2::new(GAP_MD, 0.0),
            Align2::LEFT_CENTER,
            label,
            display_font(13.0),
            if active { text_color() } else { muted_color() },
        );
    }
    pressed
}

fn mini_bars(ui: &mut Ui, buckets: &[Bucket]) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
    let max = buckets
        .iter()
        .map(|bucket| bucket.seconds)
        .max()
        .unwrap_or(0)
        .max(1);
    let slot = rect.width() / buckets.len().max(1) as f32;
    let today = local_date(utcnow());
    let painter = ui.painter();
    for (index, bucket) in buckets.iter().enumerate() {
        if bucket.seconds <= 0 {
            continue;
        }
        let height = (bucket.seconds as f32 / max as f32 * (rect.height() - 2.0)).max(2.0);
        let width = (slot * 0.55).clamp(2.0, 12.0);
        let x = rect.left() + index as f32 * slot + (slot - width) / 2.0;
        let bar = Rect::from_min_max(
            egui::pos2(x, rect.bottom() - height),
            egui::pos2(x + width, rect.bottom()),
        );
        let color = if bucket.day == today {
            if crate::ui_theme::is_light() {
                accent()
            } else {
                highlight()
            }
        } else {
            with_alpha(accent(), if crate::ui_theme::is_light() { 110 } else { 80 })
        };
        painter.rect_filled(bar, 2.0, color);
    }
}

/// Day letters under the week bars, on the same rhythm as the bars.
fn bucket_labels(ui: &mut Ui, buckets: &[Bucket]) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 14.0), Sense::hover());
    let slot = rect.width() / buckets.len().max(1) as f32;
    for (index, bucket) in buckets.iter().enumerate() {
        ui.painter().text(
            egui::pos2(
                rect.left() + index as f32 * slot + slot / 2.0,
                rect.center().y,
            ),
            Align2::CENTER_CENTER,
            truncate(&bucket.label, 2).to_uppercase(),
            mono(7.0),
            faint_color(),
        );
    }
}

/// Section label at the left, small count or unit at the right, on one fixed
/// height so two columns always start their content on the same line.
fn section_meta(ui: &mut Ui, left: &str, right: &str) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 14.0), Sense::hover());
    ui.painter().text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        left.to_uppercase(),
        mono_medium(8.5),
        muted_color(),
    );
    if !right.is_empty() {
        ui.painter().text(
            rect.right_center(),
            Align2::RIGHT_CENTER,
            right.to_uppercase(),
            mono_medium(8.5),
            faint_color(),
        );
    }
}

/// One line with a label at the left edge and a value whose right edge is the
/// same right edge as every card above and below it.
#[allow(clippy::too_many_arguments)]
fn kv_row(
    ui: &mut Ui,
    height: f32,
    left: &str,
    left_font: FontId,
    left_color: Color32,
    right: &str,
    right_font: FontId,
    right_color: Color32,
) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let right_w = ui
        .painter()
        .layout_no_wrap(right.to_string(), right_font.clone(), right_color)
        .size()
        .x;
    let left_text = fit_text(ui, left, &left_font, (width - right_w - GAP_MD).max(24.0));
    ui.painter().text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        left_text,
        left_font,
        left_color,
    );
    ui.painter().text(
        rect.right_center(),
        Align2::RIGHT_CENTER,
        right,
        right_font,
        right_color,
    );
}

/// Shortens text with an ellipsis until it fits in `max_width`.
fn fit_text(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> String {
    let painter = ui.painter();
    if painter
        .layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x
        <= max_width
    {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut next = out.clone();
        next.push(ch);
        let width = painter
            .layout_no_wrap(format!("{next}…"), font.clone(), Color32::WHITE)
            .size()
            .x;
        if width > max_width {
            break;
        }
        out = next;
    }
    format!("{}…", out.trim_end())
}

fn draw_heatmap(ui: &mut Ui, days: &[(NaiveDate, i64)]) {
    let cols = 12usize;
    let rows = 7usize;
    let gap = GAP_XS;
    let width = ui.available_width();
    let cell = ((width - gap * (cols as f32 - 1.0)) / cols as f32).clamp(4.0, 26.0);
    let height = rows as f32 * cell + gap * (rows as f32 - 1.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if days.is_empty() {
        return;
    }
    let max = days
        .iter()
        .map(|(_, seconds)| *seconds)
        .max()
        .unwrap_or(1)
        .max(1);
    let start = egui::pos2(rect.left(), rect.top());
    let today = local_date(utcnow());
    for (index, (day, seconds)) in days.iter().enumerate() {
        let column = index / rows;
        let row = index % rows;
        let min = egui::pos2(
            start.x + column as f32 * (cell + gap),
            start.y + row as f32 * (cell + gap),
        );
        let cell_rect = Rect::from_min_size(min, Vec2::splat(cell));
        let color = if *seconds <= 0 {
            panel_soft()
        } else {
            let intensity = (*seconds as f32 / max as f32).clamp(0.0, 1.0);
            with_alpha(accent(), (50.0 + intensity * 200.0) as u8)
        };
        ui.painter().rect_filled(cell_rect, 2.0, color);
        if *day == today {
            ui.painter().rect_stroke(
                cell_rect,
                2.0,
                Stroke::new(1.0_f32, accent()),
                StrokeKind::Inside,
            );
        }
    }
}

fn card_heading(ui: &mut Ui, label: &str, meta: Option<&str>) {
    ui.horizontal(|ui| {
        section(ui, label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(meta) = meta {
                ui.label(
                    RichText::new(meta.to_uppercase())
                        .font(mono(7.5))
                        .color(faint_color()),
                );
            }
        });
    });
    ui.add_space(GAP_SM);
}

/// One settings row: label and note on the left, control on the right, same
/// height everywhere.
fn setting_toggle(ui: &mut Ui, label: &str, note: &str, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let width = ui.available_width();
        ui.allocate_ui_with_layout(
            Vec2::new((width - 56.0).max(120.0), 34.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.add_space(GAP_XS);
                let text_w = (width - 56.0).max(120.0);
                let label_font = fit_proportional_font(ui, label, text_w, 12.0, 10.0);
                ui.add(
                    egui::Label::new(RichText::new(label).font(label_font).color(text_color()))
                        .truncate(),
                );
                if !note.is_empty() {
                    let note_font = fit_proportional_font(ui, note, text_w, 10.5, 8.5);
                    ui.add(
                        egui::Label::new(RichText::new(note).font(note_font).color(muted_color()))
                            .truncate(),
                    );
                }
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if switch(ui, value).changed() {
                changed = true;
            }
        });
    });
    changed
}

/// Shrink a proportional label until it fits. Used by the dense settings
/// rows, where a fixed row height must still show the whole note.
fn fit_proportional_font(ui: &Ui, text: &str, width: f32, start: f32, min: f32) -> FontId {
    let mut size = start;
    while size > min {
        let font = FontId::proportional(size);
        let text_w = ui
            .painter()
            .layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
            .size()
            .x;
        if text_w <= width {
            return font;
        }
        size -= 0.5;
    }
    FontId::proportional(min)
}

fn empty_state(ui: &mut Ui, heading: &str, note: &str) {
    soft_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical_centered(|ui| {
            ui.add_space(GAP_LG);
            ui.label(
                RichText::new(heading)
                    .font(display_font(15.0))
                    .color(text_color()),
            );
            ui.label(
                RichText::new(note)
                    .font(FontId::proportional(10.0))
                    .color(muted_color()),
            );
            ui.add_space(GAP_LG);
        });
    });
}

// -------------------------------------------------------------- table layout

const COL_STORE: f32 = 96.0;
const COL_STARTED: f32 = 132.0;
const COL_HOURS: f32 = 88.0;
const COL_ACTIONS: f32 = 92.0;

/// A fixed-width column. `allocate_ui_with_layout` shrinks to its content, so
/// the table builds every cell on an exact rect instead.
fn column_ui(ui: &mut Ui, width: f32, height: f32, layout: Layout, add: impl FnOnce(&mut Ui)) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    child.set_clip_rect(ui.clip_rect().intersect(rect));
    add(&mut child);
}

fn table_columns(total: f32) -> [f32; 5] {
    let game =
        (total - COL_STORE - COL_STARTED - COL_HOURS - COL_ACTIONS - GAP_SM * 4.0).max(180.0);
    [game, COL_STORE, COL_STARTED, COL_HOURS, COL_ACTIONS]
}

fn table_header(ui: &mut Ui) {
    let width = ui.available_width();
    if width < 620.0 {
        ui.horizontal(|ui| {
            ui.add_space(40.0);
            ui.label(mono_label("GAME", 7.5));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(mono_label("ACTIONS", 7.5));
            });
        });
        ui.add_space(GAP_SM);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
        ui.painter().rect_filled(rect, 0.0, line());
        ui.add_space(GAP_XS);
        return;
    }
    let [game, store, started, hours, actions] = table_columns(width);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        column_ui(ui, game, 22.0, Layout::left_to_right(Align::Center), |ui| {
            // The poster sits first in every row, so the header sits over the
            // name, not over the poster.
            ui.add_space(40.0);
            ui.label(mono_label("GAME", 7.5));
        });
        ui.add_space(GAP_SM);
        column_ui(
            ui,
            store,
            22.0,
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(mono_label("STORE", 7.5));
            },
        );
        ui.add_space(GAP_SM);
        column_ui(
            ui,
            started,
            22.0,
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(mono_label("STARTED", 7.5));
            },
        );
        ui.add_space(GAP_SM);
        column_ui(
            ui,
            hours,
            22.0,
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.label(mono_label("PLAYED", 7.5));
            },
        );
        ui.add_space(GAP_SM);
        column_ui(
            ui,
            actions,
            22.0,
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.label(mono_label("ACTIONS", 7.5));
            },
        );
    });
    ui.add_space(GAP_SM);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, line());
    ui.add_space(GAP_XS);
}

fn session_row(
    ui: &mut Ui,
    session: &Session,
    covers: &mut CoverCache,
    root: &std::path::Path,
) -> Option<RowAction> {
    let width = ui.available_width();
    if width < 620.0 {
        return session_row_compact(ui, session, covers, root);
    }
    let [game, store, started, hours, actions] = table_columns(width);
    let mut action = None;
    let (row_rect, row_response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW_H), Sense::hover());
    if row_response.hovered() {
        ui.painter()
            .rect_filled(row_rect, RADIUS - 2.0, with_alpha(panel_soft(), 90));
    }
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.spacing_mut().item_spacing.x = 0.0;
    {
        let ui = &mut row;
        column_ui(
            ui,
            game,
            ROW_H,
            Layout::left_to_right(Align::Center),
            |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(32.0, ROW_H - 8.0), Sense::hover());
                if ui.is_rect_visible(rect) {
                    let appid = crate::covers::appid_for_record(session, &covers.by_name);
                    let texture = match &appid {
                        Some(appid) => cover_texture(ui.ctx(), covers, root, appid),
                        None => title_texture(ui.ctx(), covers, root, &session.game),
                    };
                    match texture {
                        Some(texture) => {
                            let uv = crop_uv(&texture, rect.width() / rect.height());
                            ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
                            ui.painter().rect_stroke(
                                rect,
                                GAP_XS,
                                Stroke::new(1.0_f32, line()),
                                StrokeKind::Inside,
                            );
                        }
                        None => placeholder(ui, rect, &session.game, rect.height()),
                    }
                }
                ui.add_space(GAP_SM);
                ui.add(
                    egui::Label::new(
                        RichText::new(&session.game)
                            .font(display_font(12.5))
                            .color(text_color()),
                    )
                    .truncate(),
                );
            },
        );
        ui.add_space(GAP_SM);
        column_ui(
            ui,
            store,
            ROW_H,
            Layout::left_to_right(Align::Center),
            |ui| {
                badge(ui, &session_store(session));
            },
        );
        ui.add_space(GAP_SM);
        let started_text = parse_iso(&session.start)
            .map(|moment| local_naive(moment).format("%b %d · %H:%M").to_string())
            .unwrap_or_default();
        column_ui(
            ui,
            started,
            ROW_H,
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(started_text)
                            .font(mono(9.5))
                            .color(muted_color()),
                    )
                    .truncate(),
                );
            },
        );
        ui.add_space(GAP_SM);
        column_ui(
            ui,
            hours,
            ROW_H,
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.label(
                    RichText::new(fmt_duration(session.duration, false))
                        .font(mono_semibold(10.0))
                        .color(text_color()),
                );
            },
        );
        ui.add_space(GAP_SM);
        column_ui(
            ui,
            actions,
            ROW_H,
            Layout::right_to_left(Align::Center),
            |ui| {
                if text_action(ui, "DELETE", crate::ui_theme::bad()) {
                    action = Some(RowAction::Delete(session.clone()));
                }
                ui.add_space(GAP_SM);
                if text_action(ui, "EDIT", muted_color()) {
                    action = Some(RowAction::Edit(session.clone()));
                }
            },
        );
    }
    ui.painter().line_segment(
        [
            egui::pos2(row_rect.left(), row_rect.bottom()),
            egui::pos2(row_rect.right(), row_rect.bottom()),
        ],
        Stroke::new(1.0_f32, with_alpha(line(), 110)),
    );
    action
}

/// One session at 640: the poster and name on the top line, store, start and
/// played under it, and the two actions on the right. Every field stays.
fn session_row_compact(
    ui: &mut Ui,
    session: &Session,
    covers: &mut CoverCache,
    root: &std::path::Path,
) -> Option<RowAction> {
    let width = ui.available_width();
    let row_h = 64.0;
    let (row_rect, row_response) = ui.allocate_exact_size(Vec2::new(width, row_h), Sense::hover());
    if row_response.hovered() {
        ui.painter()
            .rect_filled(row_rect, RADIUS - 2.0, with_alpha(panel_soft(), 90));
    }
    let poster_rect = Rect::from_min_size(
        egui::pos2(row_rect.left(), row_rect.top() + 8.0),
        Vec2::new(32.0, 48.0),
    );
    if ui.is_rect_visible(poster_rect) {
        let appid = crate::covers::appid_for_record(session, &covers.by_name);
        let texture = match &appid {
            Some(appid) => cover_texture(ui.ctx(), covers, root, appid),
            None => title_texture(ui.ctx(), covers, root, &session.game),
        };
        match texture {
            Some(texture) => {
                let uv = crop_uv(&texture, poster_rect.width() / poster_rect.height());
                ui.painter()
                    .image(texture.id(), poster_rect, uv, Color32::WHITE);
                ui.painter().rect_stroke(
                    poster_rect,
                    GAP_XS,
                    Stroke::new(1.0_f32, line()),
                    StrokeKind::Inside,
                );
            }
            None => placeholder(ui, poster_rect, &session.game, poster_rect.height()),
        }
    }
    let text_left = poster_rect.right() + GAP_SM;
    let actions_w = 84.0;
    let text_w = (row_rect.right() - actions_w - GAP_SM - text_left).max(100.0);
    let name_font = poster_title_font(ui, &session.game, text_w);
    ui.painter().text(
        egui::pos2(text_left, row_rect.top() + 18.0),
        Align2::LEFT_CENTER,
        &session.game,
        name_font,
        text_color(),
    );
    let started_text = parse_iso(&session.start)
        .map(|moment| local_naive(moment).format("%b %d · %H:%M").to_string())
        .unwrap_or_default();
    let meta_rect = Rect::from_min_size(
        egui::pos2(text_left, row_rect.top() + 36.0),
        Vec2::new(text_w, 18.0),
    );
    let mut meta = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(meta_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    badge(&mut meta, &session_store(session));
    meta.add_space(GAP_SM);
    meta.label(
        RichText::new(started_text)
            .font(mono(8.5))
            .color(muted_color()),
    );
    meta.add_space(GAP_SM);
    meta.label(
        RichText::new(fmt_duration(session.duration, false))
            .font(mono_semibold(9.0))
            .color(text_color()),
    );
    let mut action = None;
    let actions_rect = Rect::from_min_size(
        egui::pos2(row_rect.right() - actions_w, row_rect.top() + 20.0),
        Vec2::new(actions_w, 24.0),
    );
    let mut actions = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(actions_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    if text_action(&mut actions, "DELETE", crate::ui_theme::bad()) {
        action = Some(RowAction::Delete(session.clone()));
    }
    actions.add_space(GAP_SM);
    if text_action(&mut actions, "EDIT", muted_color()) {
        action = Some(RowAction::Edit(session.clone()));
    }
    ui.painter().line_segment(
        [
            egui::pos2(row_rect.left(), row_rect.bottom()),
            egui::pos2(row_rect.right(), row_rect.bottom()),
        ],
        Stroke::new(1.0_f32, with_alpha(line(), 120)),
    );
    action
}

fn text_action(ui: &mut Ui, label: &str, color: Color32) -> bool {
    let font = mono_medium(8.0);
    let width = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), color)
        .size()
        .x;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            font,
            if response.hovered() {
                text_color()
            } else {
                color
            },
        );
    }
    response.clicked() || crate::ui_theme::activated(ui, &response)
}

fn library_row(ui: &mut Ui, game: &crate::scan::ScannedGame, tracked: &mut bool) -> bool {
    let mut changed = false;
    let (rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), LIB_ROW_H), Sense::hover());
    // Painted on fixed lines: name over location, so both rows of every entry
    // share one baseline and one left edge.
    let text_right = rect.right() - 56.0 - GAP_MD;
    let name_font = display_font(13.0);
    // One name column for every row, so every store badge starts at the same
    // x and the badges read down a clean line.
    let name_max = (text_right - rect.left() - 200.0).clamp(160.0, 300.0);
    let name = fit_text(ui, &game.name, &name_font, name_max);
    ui.painter().text(
        egui::pos2(rect.left(), rect.top() + 24.0),
        Align2::LEFT_CENTER,
        name,
        name_font,
        text_color(),
    );
    let badge_rect = Rect::from_min_size(
        egui::pos2(rect.left() + name_max + GAP_SM, rect.top() + 12.0),
        Vec2::new(140.0, 24.0),
    );
    let mut badge_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(badge_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    badge(&mut badge_ui, &game.store);
    let note = if game.running {
        format!("RUNNING NOW · {} · {}", game.source, game.install_dir)
    } else {
        format!("{} · {}", game.source, game.install_dir)
    };
    let note_font = mono(8.5);
    let note = fit_text(ui, &note, &note_font, text_right - rect.left());
    ui.painter().text(
        egui::pos2(rect.left(), rect.top() + 46.0),
        Align2::LEFT_CENTER,
        note,
        note_font,
        faint_color(),
    );
    let switch_rect = Rect::from_min_size(
        egui::pos2(rect.right() - 56.0, rect.top()),
        Vec2::new(56.0, LIB_ROW_H),
    );
    let mut switch_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(switch_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    if switch(&mut switch_ui, tracked).changed() {
        changed = true;
    }
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), rect.bottom()),
            egui::pos2(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0_f32, with_alpha(line(), 110)),
    );
    changed
}

// ------------------------------------------------------------------- posters

fn cover_texture(
    ctx: &egui::Context,
    covers: &mut CoverCache,
    root: &std::path::Path,
    appid: &str,
) -> Option<egui::TextureHandle> {
    let path = crate::covers::cache_path(root, appid);
    file_texture(ctx, covers, appid, &path)
}

fn title_texture(
    ctx: &egui::Context,
    covers: &mut CoverCache,
    root: &std::path::Path,
    title: &str,
) -> Option<egui::TextureHandle> {
    let path = crate::covers::name_cache_path(root, title);
    let key = format!("title-{}", crate::covers::title_key(title));
    file_texture(ctx, covers, &key, &path)
}

fn file_texture(
    ctx: &egui::Context,
    covers: &mut CoverCache,
    key: &str,
    path: &std::path::Path,
) -> Option<egui::TextureHandle> {
    if let Some(texture) = covers.textures.get(key) {
        return texture.clone();
    }
    if !path.exists() {
        return None;
    }
    let loaded = (|| -> Option<egui::TextureHandle> {
        let bytes = std::fs::read(path).ok()?;
        let image = image::load_from_memory(&bytes).ok()?;
        let rgba = image.to_rgba8();
        let (width, height) = rgba.dimensions();
        let color = egui::ColorImage::from_rgba_unmultiplied(
            [width as usize, height as usize],
            rgba.as_raw(),
        );
        Some(ctx.load_texture(format!("cover-{key}"), color, egui::TextureOptions::LINEAR))
    })();
    covers.textures.insert(key.to_string(), loaded.clone());
    loaded
}

/// Fill a fixed slot without stretching the art: take the middle crop.
fn crop_uv(texture: &egui::TextureHandle, slot_aspect: f32) -> Rect {
    let size = texture.resolution_vec2();
    let full = Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0));
    if size.x <= 0.0 || size.y <= 0.0 || slot_aspect <= 0.0 {
        return full;
    }
    let art_aspect = size.x / size.y;
    if art_aspect > slot_aspect {
        let width = (slot_aspect / art_aspect).clamp(0.0, 1.0);
        let left = (1.0 - width) / 2.0;
        Rect::from_min_max(egui::pos2(left, 0.0), egui::pos2(left + width, 1.0))
    } else {
        let height = (art_aspect / slot_aspect).clamp(0.0, 1.0);
        let top = (1.0 - height) / 2.0;
        Rect::from_min_max(egui::pos2(0.0, top), egui::pos2(1.0, top + height))
    }
}

fn initials(name: &str) -> String {
    let text: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect();
    if text.is_empty() {
        "?".into()
    } else {
        text.to_uppercase()
    }
}

/// A poster with no art: a plain card with the game's initials, so a missing
/// poster still looks deliberate.
fn placeholder(ui: &Ui, rect: Rect, game: &str, height: f32) {
    let painter = ui.painter();
    painter.rect_filled(rect, GAP_XS, panel_soft());
    painter.rect_stroke(
        rect,
        GAP_XS,
        Stroke::new(1.0_f32, line()),
        StrokeKind::Inside,
    );
    let font_size = (height * 0.17).clamp(8.0, 22.0);
    painter.text(
        rect.center() - Vec2::new(0.0, GAP_SM),
        Align2::CENTER_CENTER,
        initials(game),
        mono_semibold(font_size),
        faint_color(),
    );
    if height > 60.0 {
        let bar = Rect::from_min_size(
            egui::pos2(rect.left() + GAP_MD, rect.bottom() - GAP_MD - 2.0),
            Vec2::new((rect.width() - GAP_XL).max(8.0), 2.0),
        );
        painter.rect_filled(bar, 1.0, with_alpha(accent(), 120));
    }
}

fn session_range(session: &Session) -> String {
    let start = parse_iso(&session.start)
        .map(|moment| local_naive(moment).format("%b %d %H:%M").to_string())
        .unwrap_or_default();
    let end = parse_iso(&session.end)
        .map(|moment| local_naive(moment).format("%H:%M").to_string())
        .unwrap_or_default();
    format!("{start}–{end}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_texture_loads_cached_jpeg() {
        let dir = std::env::temp_dir().join(format!("gh-covers-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("covers")).expect("temp dir");
        let img = image::RgbaImage::from_pixel(4, 2, image::Rgba([200, 30, 30, 255]));
        let mut bytes = Vec::new();
        {
            let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut bytes);
            encoder.encode_image(&img).expect("encode jpeg");
        }
        std::fs::write(dir.join("covers/730.jpg"), &bytes).expect("write cover");
        let ctx = egui::Context::default();
        let mut covers = CoverCache::default();
        let texture = cover_texture(&ctx, &mut covers, &dir, "730");
        assert!(texture.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn home_at_640_has_no_cut_poster_title_or_sideways_scroll() {
        let page = page_content_width(640.0);
        assert!((page + SIDEBAR_W + PAGE_PAD * 2.0 - 640.0).abs() < 0.5);
        assert!(home_header_stacked(page));
        assert!(home_controls_split(page));
        assert!(!home_side_by_side(page));
        assert_eq!(home_more_columns(page), 1);
        assert_eq!(totals_columns(page), 2);
        let (cols, tile) = grid_layout(page, 12);
        assert_eq!(cols, 2);
        let used = cols as f32 * tile + GAP_LG * (cols as f32 - 1.0);
        assert!(used <= page + 1.0, "grid overflows: {used} > {page}");
        let titles = [
            "Counter-Strike 2",
            "Euro Truck Simulator 2",
            "Elden Ring",
            "Hades II",
            "Cyberpunk 2077",
            "Red Dead Redemption 2",
            "Terraria",
            "Hollow Knight",
            "Baldur's Gate 3",
            "Stardew Valley",
            "Factorio",
            "DOOM Eternal",
        ];
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                Vec2::new(640.0, 900.0),
            )),
            ..Default::default()
        };
        let mut cut = Vec::new();
        let ctx = egui::Context::default();
        crate::ui_theme::install_fonts(&ctx);
        let mut output = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                for title in titles {
                    let font = poster_title_font(ui, title, tile);
                    let width = ui
                        .painter()
                        .layout_no_wrap(title.to_string(), font, Color32::WHITE)
                        .size()
                        .x;
                    if width > tile + 0.5 {
                        cut.push(title);
                    }
                }
            });
        });
        // epaint 0.38 panics when a TexturesDelta is dropped unapplied. This test
        // has no renderer, so clear the delta instead of uploading it.
        output.textures_delta.clear();
        assert!(cut.is_empty(), "poster titles cut at 640: {cut:?}");
    }

    #[test]
    fn the_grid_fits_every_window() {
        for (width, count) in [
            (420.0_f32, 6usize),
            (532.0, 6),
            (704.0, 6),
            (712.0, 6),
            (1352.0, 6),
            (1992.0, 6),
            (712.0, 2),
        ] {
            let (cols, tile) = grid_layout(width, count);
            assert!((2..=TILE_MAX_COLS).contains(&cols), "columns: {cols}");
            assert!(
                (TILE_MIN_W..=TILE_MAX_W).contains(&tile),
                "tile size: {tile}"
            );
            let used = cols as f32 * tile + GAP_LG * (cols as f32 - 1.0);
            assert!(used <= width + 1.0, "tiles overflow: {used} > {width}");
        }
    }

    #[test]
    fn a_short_last_row_is_balanced_when_it_fits() {
        // Six games at 1280 would leave a row of two; three and three is even.
        assert_eq!(grid_layout(712.0, 6).0, 3);
        // Six games at 1920 fit in one row of six.
        assert_eq!(grid_layout(1352.0, 6).0, 6);
    }

    #[test]
    fn count_labels_use_the_singular_at_one() {
        assert_eq!(count_label(1, "SESSION", "SESSIONS"), "1 SESSION");
        assert_eq!(count_label(1, "title", "titles"), "1 title");
        assert_eq!(count_label(0, "SESSION", "SESSIONS"), "0 SESSIONS");
        assert_eq!(count_label(2, "title", "titles"), "2 titles");
    }

    #[test]
    fn home_compact_fits_every_card_at_1280x800() {
        let content = page_content_width(1280.0);
        let (cols, tile) = grid_layout(content - SIDE_COL - GAP_LG, 4);
        let used = cols as f32 * tile + GAP_LG * (cols as f32 - 1.0);
        let games = games_section_height(cols, tile, 4);
        let more_col = ((used - GAP_LG) / 2.0).max(240.0);
        let weekly = week_card_height() + GAP_LG + heatmap_card_height(more_col, 3);
        let available = 446.0;
        assert!(home_compact(content, available, games, weekly));
        let compact_weekly = week_card_height() + GAP_LG + heatmap_card_height(SIDE_COL, 3);
        assert!(compact_weekly <= available);
        assert!(games + GAP_SM + 122.0 <= available);
        // A larger window keeps the usual layout.
        let content = page_content_width(1440.0);
        let (cols, tile) = grid_layout(content - SIDE_COL - GAP_LG, 4);
        let used = cols as f32 * tile + GAP_LG * (cols as f32 - 1.0);
        let games = games_section_height(cols, tile, 4);
        let more_col = ((used - GAP_LG) / 2.0).max(240.0);
        let weekly = week_card_height() + GAP_LG + heatmap_card_height(more_col, 3);
        assert!(!home_compact(content, 565.0, games, weekly));
        // The 640 layout stacks and is unchanged.
        assert!(!home_compact(
            page_content_width(640.0),
            385.0,
            500.0,
            500.0
        ));
    }

    #[test]
    fn table_columns_fit_the_content_width() {
        for width in [
            1280.0_f32 - SIDEBAR_W - PAGE_PAD * 2.0 - 32.0,
            1920.0 - SIDEBAR_W - PAGE_PAD * 2.0 - 32.0,
        ] {
            let [game, store, started, hours, actions] = table_columns(width);
            let used = game + store + started + hours + actions + GAP_SM * 4.0;
            assert!(used <= width + 1.0, "columns overflow: {used} > {width}");
        }
    }

    #[test]
    fn posters_keep_three_by_four() {
        for width in [TILE_MIN_W, 160.0, 220.0] {
            let ratio = width / poster_height(width);
            assert!((ratio - 0.75).abs() < 0.02, "ratio {ratio}");
        }
    }

    #[test]
    fn placeholder_initials_are_one_or_two_letters() {
        assert_eq!(initials("Elden Ring"), "ER");
        assert_eq!(initials("Cyberpunk 2077"), "C2");
        assert_eq!(initials(""), "?");
    }
}
