use std::collections::{BTreeMap, HashMap};

use chrono::{Datelike, NaiveDate};
use eframe::egui;

use crate::aggregate::{
    build_period, daily_totals, records_in_period, shift_anchor, PeriodData, PeriodKind,
};
use crate::dialogs::{
    ConfirmDialog, Dialog, PendingDelete, RemoveGames, SessionEditor, TrackProcess,
};
use crate::shared::{session_store, Shared};
use crate::store::Session;
use crate::timeutil::{local_date, utcnow};
use crate::tray::TrayState;
use crate::ui_theme::GAP_XL;

/// One left bar, one content width, one column rhythm.
pub(crate) const SIDEBAR_W: f32 = 224.0;
pub(crate) const PAGE_PAD: f32 = GAP_XL;
/// Poster tiles keep a 3:4 shape at every window size and fill the width.
pub(crate) const TILE_MIN_W: f32 = 132.0;
pub(crate) const TILE_MAX_W: f32 = 260.0;
pub(crate) const TILE_MAX_COLS: usize = 10;
pub(crate) const TILE_NAME_H: f32 = 20.0;
pub(crate) const SIDE_COL: f32 = 280.0;
pub(crate) const ROW_H: f32 = 48.0;
pub(crate) const LIB_ROW_H: f32 = 64.0;
pub(crate) const LEFT_OUT_LIMIT: usize = 200;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    Home,
    Sessions,
    Library,
    Settings,
}

pub(crate) struct DataCache {
    pub(crate) revision: u64,
    pub(crate) date: NaiveDate,
    pub(crate) period: PeriodData,
    pub(crate) history: Vec<Session>,
    pub(crate) all: Vec<Session>,
    pub(crate) week: PeriodData,
    pub(crate) week_sessions: usize,
    pub(crate) heatmap: Vec<(NaiveDate, i64)>,
    pub(crate) store_totals: Vec<(String, i64)>,
    /// Play time per game in the shown period, longest first.
    pub(crate) game_totals: Vec<(String, i64)>,
    pub(crate) previous_total: i64,
    pub(crate) today_seconds: i64,
    pub(crate) streak: u32,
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

pub(crate) enum RowAction {
    Edit(Session),
    Delete(Session),
}

#[derive(Default)]
pub(crate) struct CoverCache {
    pub(crate) textures: HashMap<String, Option<egui::TextureHandle>>,
    pub(crate) by_name: HashMap<String, String>,
}

pub struct GameHoursApp {
    pub(crate) shared: std::sync::Arc<Shared>,
    pub(crate) kind: PeriodKind,
    pub(crate) anchor: NaiveDate,
    pub(crate) cache: DataCache,
    pub(crate) dialog: Option<Dialog>,
    pub(crate) tray: Option<TrayState>,
    pub(crate) quit: bool,
    pub(crate) status_message: String,
    pub(crate) first_frame: bool,
    pub(crate) theme_mode: String,
    pub(crate) screen: Screen,
    pub(crate) search: String,
    pub(crate) scan_search: String,
    pub(crate) scan_started: bool,
    pub(crate) focus_search: bool,
    pub(crate) window_visible: bool,
    pub(crate) covers: CoverCache,
    pub(crate) left_out_all: bool,
    pub(crate) left_out_open: [bool; 5],
    pub(crate) left_out_seeded: bool,
    pub(crate) titles_all: bool,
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
        let window_visible = tray_missing || !shared.config().start_minimized;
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
        } else if app.shared.config().start_minimized {
            // eframe/winit may still realize the native window on Windows;
            // explicitly hide it so startup is genuinely tray-first.
            app.window_visible = false;
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        app
    }

    pub(crate) fn rebuild(&mut self) {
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

    pub(crate) fn ensure_fresh(&mut self) {
        if self.cache.revision != self.shared.revision() || self.cache.date != local_date(utcnow())
        {
            self.rebuild();
        }
    }

    pub(crate) fn show_window(&mut self, ctx: &egui::Context) {
        self.window_visible = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    }

    pub(crate) fn open_dashboard(&mut self, ctx: &egui::Context) {
        self.shared.reload_local();
        self.rebuild();
        self.screen = Screen::Home;
        self.show_window(ctx);
        log::info!("dashboard opened from local data");
    }

    pub(crate) fn handle_tray(&mut self, id: &str, ctx: &egui::Context) {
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
}
