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
    accent, accent_fill, badge, bg, card_frame, display_font, faint_color, highlight,
    icon_button_sized, line, live_dot, mono, mono_label, mono_medium, mono_semibold, muted_color,
    on_accent, panel, panel_soft, primary_button, quiet_button, section, sidebar, soft_frame,
    store_chip, switch, text_color, truncate, with_alpha,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Dashboard,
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
            _ => Screen::Dashboard,
        };
        #[cfg(not(debug_assertions))]
        let initial_screen = Screen::Dashboard;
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
                Ok("track") => app.dialog = Some(Dialog::Track(TrackProcess::new())),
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
        for session in &history {
            *store_map.entry(session_store(session)).or_insert(0) += session.duration;
        }
        let mut store_totals = store_map.into_iter().collect::<Vec<_>>();
        store_totals.sort_by_key(|entry| std::cmp::Reverse(entry.1));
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
        self.screen = Screen::Dashboard;
        self.show_window(ctx);
        log::info!("dashboard opened from local data");
    }

    fn handle_tray(&mut self, id: &str, ctx: &egui::Context) {
        match id {
            "open" => {
                self.open_dashboard(ctx);
            }
            "track" => {
                self.dialog = Some(Dialog::Track(TrackProcess::new()));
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

    fn shell(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("sidebar")
            .exact_width(212.0)
            .resizable(false)
            .frame(Frame::NONE.fill(sidebar()).inner_margin(Margin {
                left: 14,
                right: 14,
                top: 16,
                bottom: 14,
            }))
            .show(ctx, |ui| self.sidebar(ui));

        if !self.status_message.is_empty() {
            let message = self.status_message.clone();
            egui::TopBottomPanel::bottom("status")
                .frame(
                    Frame::NONE
                        .fill(bg())
                        .inner_margin(Margin::symmetric(26, 7)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        ui.painter().circle_filled(rect.center(), 3.0, accent());
                        ui.label(RichText::new(&message).font(mono(9.5)).color(muted_color()));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if quiet_button(ui, "Dismiss").clicked() {
                                self.status_message.clear();
                            }
                        });
                    });
                });
        }

        egui::CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(bg())
                    .inner_margin(Margin::symmetric(26, 18)),
            )
            .show(ctx, |ui| {
                paint_grid(ui);
                match self.screen {
                    Screen::Dashboard => self.dashboard(ui),
                    Screen::Sessions => self.sessions(ui),
                    Screen::Library => self.library(ui),
                    Screen::Settings => self.settings(ui),
                }
            });
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, 9.0, accent_fill());
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "GH",
                mono_semibold(11.0),
                on_accent(),
            );
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Game Hours")
                        .font(display_font(16.0))
                        .color(text_color()),
                );
                ui.label(mono_label("LOCAL · OFFLINE", 7.5));
            });
        });
        ui.add_space(24.0);
        ui.label(mono_label("WORKSPACE", 8.0));
        ui.add_space(7.0);
        for (screen, label, index) in [
            (Screen::Dashboard, "Dashboard", "01"),
            (Screen::Sessions, "Sessions", "02"),
            (Screen::Library, "Library", "03"),
            (Screen::Settings, "Settings", "04"),
        ] {
            if nav_item(ui, label, index, self.screen == screen).clicked() {
                self.screen = screen;
            }
        }

        ui.add_space(22.0);
        card_frame().show(ui, |ui| {
            ui.label(mono_label("THIS WEEK", 8.0));
            ui.add_space(8.0);
            ui.label(
                RichText::new(fmt_duration(self.cache.week.total_seconds, false))
                    .font(mono_semibold(21.0))
                    .color(text_color()),
            );
            ui.label(
                RichText::new(&self.cache.week.label)
                    .font(mono(7.5))
                    .color(faint_color()),
            );
            ui.add_space(9.0);
            mini_bars(ui, &self.cache.week.buckets);
            ui.add_space(5.0);
            ui.label(mono_label(
                format!("{} SESSIONS", self.cache.week_sessions),
                7.5,
            ));
        });

        let remaining = ui.available_height();
        if remaining > 84.0 {
            ui.add_space(remaining - 84.0);
        }
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(8.0);
        let has_live = !self.shared.snapshot().live.is_empty();
        ui.horizontal(|ui| {
            live_dot(ui, has_live);
            ui.label(mono_label(
                truncate(&self.shared.sync_status().to_uppercase(), 30),
                8.0,
            ));
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if quiet_button(ui, "Data folder").clicked() {
                self.shared.open_data_folder();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(concat!("V", env!("CARGO_PKG_VERSION")))
                        .font(mono(7.5))
                        .color(faint_color()),
                );
            });
        });
    }

    fn dashboard_header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            title_block(
                ui,
                "OVERVIEW / TRACKED LOCALLY",
                "Dashboard",
                "Everything below is read from the local ledger.",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if quiet_button(ui, "Refresh")
                    .on_hover_text("Re-read local data")
                    .clicked()
                {
                    self.shared.reload_local();
                    self.rebuild();
                    self.status_message = "Dashboard reloaded from local data".into();
                }
                if quiet_button(ui, "Today").clicked() {
                    self.anchor = local_date(utcnow());
                    self.rebuild();
                }
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    // The header uses a right-to-left layout, so the first
                    // button added renders on the RIGHT of the label.
                    if icon_button_sized(ui, "›", 24.0, 14.0).clicked() {
                        self.anchor = shift_anchor(self.kind, self.anchor, 1);
                        self.rebuild();
                    }
                    ui.allocate_ui_with_layout(
                        Vec2::new(126.0, 24.0),
                        Layout::centered_and_justified(egui::Direction::LeftToRight),
                        |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(truncate(&self.cache.period.label, 22))
                                        .font(mono_medium(8.5))
                                        .color(text_color()),
                                )
                                .truncate(),
                            );
                        },
                    );
                    if icon_button_sized(ui, "‹", 24.0, 14.0).clicked() {
                        self.anchor = shift_anchor(self.kind, self.anchor, -1);
                        self.rebuild();
                    }
                });
                self.period_selector(ui);
            });
        });
    }

    fn period_selector(&mut self, ui: &mut Ui) {
        let current = self.kind;
        let mut chosen = None;
        Frame::NONE
            .fill(panel())
            .stroke(Stroke::new(1.0_f32, line()))
            .corner_radius(8.0_f32)
            .inner_margin(Margin::same(3))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for kind in [PeriodKind::Weekly, PeriodKind::Monthly, PeriodKind::Yearly] {
                        let label = kind.label();
                        let selected = current == kind;
                        let response = ui.add(
                            egui::Button::new(
                                RichText::new(label)
                                    .font(mono_medium(8.5))
                                    .color(if selected { on_accent() } else { muted_color() }),
                            )
                            .fill(if selected {
                                accent_fill()
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(Stroke::NONE)
                            .corner_radius(6.0_f32)
                            .min_size(Vec2::new(50.0, 22.0)),
                        );
                        if response.clicked() {
                            chosen = Some(kind);
                        }
                    }
                });
            });
        if let Some(kind) = chosen {
            self.kind = kind;
            self.anchor = local_date(utcnow());
            self.rebuild();
        }
    }

    fn dashboard(&mut self, ui: &mut Ui) {
        self.dashboard_header(ui);
        ui.add_space(16.0);
        egui::ScrollArea::vertical()
            .id_salt("dashboard-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let live = self.shared.snapshot().live;
                self.live_card(ui, &live);
                ui.add_space(12.0);
                self.metrics_row(ui);
                ui.add_space(12.0);

                let period = self.cache.period.clone();
                card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        section(ui, "Hours over time");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let peak = period
                                .buckets
                                .iter()
                                .map(|bucket| bucket.seconds)
                                .max()
                                .unwrap_or(0);
                            ui.label(mono_label(
                                format!("PEAK {}", fmt_duration(peak, false)),
                                7.5,
                            ));
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(&period.label)
                                    .font(mono(8.0))
                                    .color(faint_color()),
                            );
                        });
                    });
                    ui.add_space(14.0);
                    draw_hours_chart(ui, &period);
                });
                ui.add_space(12.0);
                self.stats_card(ui);
                ui.add_space(12.0);

                let history = &self.cache.history;
                let mut open_sessions = false;
                let mut action = None;
                card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        section(ui, "Recent sessions");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if quiet_button(ui, "View all →").clicked() {
                                open_sessions = true;
                            }
                        });
                    });
                    ui.add_space(10.0);
                    if history.is_empty() {
                        empty_state(
                            ui,
                            "No sessions in this period",
                            "Start a game — it is recorded automatically.",
                        );
                    } else {
                        table_header(ui);
                        action = session_rows(
                            ui,
                            history.iter(),
                            6,
                            &mut self.covers,
                            &self.shared.paths.root.clone(),
                        );
                    }
                });
                if open_sessions {
                    self.screen = Screen::Sessions;
                }
                if let Some(action) = action {
                    self.handle_row_action(action);
                }
                ui.add_space(10.0);
                ui.label(
                    RichText::new(
                        "Dashboard reads the local session database — it works offline. Internet is only used by optional sync.",
                    )
                    .font(FontId::proportional(10.5))
                    .color(faint_color()),
                );
                ui.add_space(18.0);
            });
    }

    fn stats_card(&mut self, ui: &mut Ui) {
        let goal_minutes = self.shared.config().daily_goal_minutes;
        let heatmap = self.cache.heatmap.clone();
        let stores = self.cache.store_totals.clone();
        let streak = self.cache.streak;
        let today_seconds = self.cache.today_seconds;
        let previous_total = self.cache.previous_total;
        let period_total = self.cache.period.total_seconds;
        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                section(ui, "Last 12 weeks");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if quiet_button(ui, "Copy summary").clicked() {
                        let summary = format!(
                            "Game Hours · {}\n{} played · {} sessions\nTop store: {}",
                            self.cache.period.label,
                            fmt_duration(period_total, false),
                            self.cache.history.len(),
                            stores.first().map(|(name, _)| name.as_str()).unwrap_or("—"),
                        );
                        ui.ctx().copy_text(summary);
                        self.status_message = "Summary copied to clipboard".into();
                    }
                });
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let heat_w = (ui.available_width() - 260.0).clamp(220.0, 360.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(heat_w, 10.0),
                    Layout::top_down(Align::Min),
                    |ui| draw_heatmap(ui, &heatmap),
                );
                ui.vertical(|ui| {
                    section(ui, "By store");
                    ui.add_space(4.0);
                    if stores.is_empty() {
                        ui.label(mono_label("NO SESSIONS", 8.0));
                    } else {
                        for (store, seconds) in stores.iter().take(4) {
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}",
                                    store,
                                    fmt_duration(*seconds, false)
                                ))
                                .font(mono(8.5))
                                .color(muted_color()),
                            );
                        }
                    }
                    ui.add_space(12.0);
                    section(ui, "Goal & streak");
                    ui.add_space(4.0);
                    if goal_minutes > 0 {
                        let goal_seconds = goal_minutes as i64 * 60;
                        let fraction = (today_seconds as f32 / goal_seconds as f32).clamp(0.0, 1.0);
                        ui.add(egui::ProgressBar::new(fraction).desired_width(190.0).text(
                            format!("{} / {}m", fmt_duration(today_seconds, false), goal_minutes),
                        ));
                        ui.label(
                            RichText::new(format!("{streak} day streak"))
                                .font(mono(8.5))
                                .color(muted_color()),
                        );
                    } else {
                        ui.label(mono_label("SET A DAILY GOAL IN SETTINGS", 7.5));
                    }
                    if previous_total > 0 {
                        ui.add_space(4.0);
                        let delta =
                            (period_total - previous_total) as f64 / previous_total as f64 * 100.0;
                        ui.label(
                            RichText::new(format!(
                                "{delta:+.0}% vs previous {}",
                                self.kind.label().to_lowercase()
                            ))
                            .font(mono(8.5))
                            .color(if delta >= 0.0 {
                                accent()
                            } else {
                                muted_color()
                            }),
                        );
                    }
                });
            });
        });
    }

    fn live_card(&self, ui: &mut Ui, live: &[LiveSession]) {
        card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                live_dot(ui, !live.is_empty());
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(if live.is_empty() {
                            "IDLE"
                        } else {
                            "NOW PLAYING"
                        })
                        .font(mono_medium(8.5))
                        .color(if live.is_empty() {
                            muted_color()
                        } else {
                            accent()
                        }),
                    );
                    let heading = live
                        .first()
                        .map(|session| session.game.as_str())
                        .unwrap_or("No game running");
                    ui.label(RichText::new(heading).font(display_font(18.0)).color(
                        if live.is_empty() {
                            muted_color()
                        } else {
                            text_color()
                        },
                    ));
                    if let Some(session) = live.first() {
                        ui.horizontal(|ui| {
                            badge(ui, &session.store);
                            let started = parse_iso(&session.start)
                                .map(|start| local_naive(start).format("%H:%M").to_string())
                                .unwrap_or_default();
                            ui.label(
                                RichText::new(format!("SINCE {started}"))
                                    .font(mono(8.0))
                                    .color(faint_color()),
                            );
                        });
                    } else {
                        ui.label(
                            RichText::new("Detection is active in the background.")
                                .font(FontId::proportional(10.5))
                                .color(faint_color()),
                        );
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(170.0, 44.0),
                        Layout::top_down(Align::Max),
                        |ui| {
                            if let Some(session) = live.first() {
                                let elapsed = parse_iso(&session.start)
                                    .map(|start| (utcnow() - start).num_seconds().max(0))
                                    .unwrap_or(0);
                                ui.label(
                                    RichText::new(fmt_duration(elapsed, true))
                                        .font(mono_semibold(21.0))
                                        .color(text_color()),
                                );
                                ui.label(
                                    RichText::new("SESSION ELAPSED")
                                        .font(mono(7.5))
                                        .color(faint_color()),
                                );
                            } else {
                                ui.label(
                                    RichText::new("TRACKING")
                                        .font(mono_semibold(12.0))
                                        .color(accent()),
                                );
                                ui.label(
                                    RichText::new("READY").font(mono(7.5)).color(faint_color()),
                                );
                            }
                        },
                    );
                });
            });
            if live.len() > 1 {
                ui.add_space(7.0);
                ui.label(mono_label(
                    format!("+ {} MORE SESSIONS RUNNING", live.len() - 1),
                    7.5,
                ));
            }
        });
    }

    fn metrics_row(&self, ui: &mut Ui) {
        let period = &self.cache.period;
        let active_days = period
            .buckets
            .iter()
            .filter(|bucket| bucket.seconds > 0)
            .count();
        let best = period.buckets.iter().max_by_key(|bucket| bucket.seconds);
        let best_value = best
            .map(|bucket| fmt_duration(bucket.seconds, false))
            .unwrap_or_else(|| "—".into());
        let best_note = best
            .filter(|bucket| bucket.seconds > 0)
            .map(|bucket| format!("peak · {}", bucket.day.format("%b %d")))
            .unwrap_or_else(|| "no sessions yet".into());
        let metrics = [
            (
                "Time played",
                fmt_duration(period.total_seconds, false),
                format!("{active_days} active days"),
                true,
            ),
            (
                "Sessions",
                self.cache.history.len().to_string(),
                "completed in this period".into(),
                false,
            ),
            (
                "Daily average",
                fmt_duration(period.avg_per_day, false),
                "per elapsed day".into(),
                false,
            ),
            ("Best day", best_value, best_note, false),
        ];
        let gap = 10.0;
        ui.spacing_mut().item_spacing.x = gap;
        let width = ((ui.available_width() - gap * 3.0) / 4.0).max(110.0);
        ui.horizontal(|ui| {
            for (label, value, note, primary) in metrics {
                ui.allocate_ui_with_layout(
                    Vec2::new(width, 92.0),
                    Layout::top_down(Align::Min),
                    |ui| metric_card(ui, label, &value, &note, primary),
                );
            }
        });
    }

    fn sessions_header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            title_block(
                ui,
                "LIBRARY / ALL RECORDS",
                "Sessions",
                "Every tracked session — searchable, editable, stored locally.",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "+ Add game").clicked() {
                    self.dialog = Some(Dialog::Track(TrackProcess::new()));
                }
                let response = ui.add_sized(
                    [232.0, 30.0],
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("Search games or stores…")
                        .font(mono(9.5))
                        .text_color(text_color())
                        .margin(Margin::symmetric(10, 6)),
                );
                if self.focus_search {
                    response.request_focus();
                    self.focus_search = false;
                }
            });
        });
    }

    fn sessions(&mut self, ui: &mut Ui) {
        if ui.input(|input| input.key_pressed(egui::Key::Escape)) && !self.search.is_empty() {
            self.search.clear();
        }
        self.sessions_header(ui);
        ui.add_space(16.0);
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
                ui.set_width(ui.available_width());
                card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        section(ui, "Session ledger");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(mono_label(
                                format!(
                                    "{} SESSIONS · {}",
                                    filtered.len(),
                                    fmt_duration(total_seconds, false)
                                ),
                                7.5,
                            ));
                        });
                    });
                    ui.add_space(10.0);
                    if filtered.is_empty() {
                        let note = if self.search.trim().is_empty() {
                            "Start a game — tracking happens automatically."
                        } else {
                            "Try a different game or store name."
                        };
                        empty_state(ui, "No sessions found", note);
                    } else {
                        table_header(ui);
                        action = session_rows(
                            ui,
                            filtered.iter().copied(),
                            400,
                            &mut self.covers,
                            &self.shared.paths.root.clone(),
                        );
                        if filtered.len() > 400 {
                            ui.add_space(8.0);
                            ui.label(mono_label(
                                format!(
                                    "SHOWING 400 OF {} — REFINE THE SEARCH TO SEE MORE",
                                    filtered.len()
                                ),
                                7.5,
                            ));
                        }
                    }
                });
            });
        if let Some(action) = action {
            self.handle_row_action(action);
        }
    }

    fn library(&mut self, ui: &mut Ui) {
        let state = self.shared.scan_snapshot();
        if state.results.is_empty() && !state.scanning && !self.scan_started {
            self.scan_started = true;
            self.shared.start_scan();
        }
        ui.horizontal(|ui| {
            title_block(
                ui,
                "LIBRARY / THIS PC",
                "Find games",
                "Scan this PC for installed games, then choose what to track.",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "Rescan").clicked() {
                    self.scan_started = true;
                    self.shared.start_scan();
                }
                ui.add_sized(
                    [232.0, 30.0],
                    egui::TextEdit::singleline(&mut self.scan_search)
                        .hint_text("Search found games…")
                        .font(mono(9.5))
                        .text_color(text_color())
                        .margin(Margin::symmetric(10, 6)),
                );
            });
        });
        ui.add_space(16.0);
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
        egui::ScrollArea::vertical()
            .id_salt("library-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    section(ui, "Installed games");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(mono_label(
                            if state.scanning {
                                state.status.clone()
                            } else {
                                format!("{} FOUND · {} TRACKED", state.results.len(), tracked_count)
                            },
                            8.0,
                        ));
                    });
                });
                ui.add_space(10.0);
                if state.scanning && state.results.is_empty() {
                    empty_state(
                        ui,
                        "Scanning this PC…",
                        "Checking Steam, folders and installed apps.",
                    );
                } else if filtered.is_empty() {
                    let note = if state.results.is_empty() {
                        "No games found yet — click Rescan."
                    } else {
                        "Try a different search."
                    };
                    empty_state(ui, "No games found", note);
                } else {
                    let mut toggle: Option<(crate::scan::ScannedGame, bool)> = None;
                    for game in filtered {
                        let mut tracked =
                            crate::scan::is_tracked(game, &config, &manual, &detected);
                        soft_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.set_max_width((ui.available_width() - 230.0).max(200.0));
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&game.name)
                                                .font(FontId::proportional(12.5))
                                                .color(text_color()),
                                        );
                                        badge(ui, &game.store);
                                        if game.running {
                                            badge(ui, "Running");
                                        }
                                    });
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {}",
                                            game.source,
                                            truncate(&game.install_dir, 72)
                                        ))
                                        .font(mono(8.5))
                                        .color(faint_color()),
                                    );
                                    if !game.exe_path.is_empty() {
                                        ui.label(
                                            RichText::new(truncate(&game.exe_path, 72))
                                                .font(mono(8.5))
                                                .color(faint_color()),
                                        );
                                    }
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(mono_label(
                                        if tracked { "TRACKING" } else { "OFF" },
                                        8.0,
                                    ));
                                    if switch(ui, &mut tracked).changed() {
                                        toggle = Some((game.clone(), tracked));
                                    }
                                });
                            });
                        });
                        ui.add_space(8.0);
                    }
                    if let Some((game, on)) = toggle {
                        self.shared.set_game_tracking(&game, on);
                        self.status_message = format!(
                            "{} is now {}",
                            game.name,
                            if on { "tracked" } else { "not tracked" }
                        );
                    }
                }
                ui.add_space(18.0);
            });
    }

    fn settings_header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            title_block(
                ui,
                "PREFERENCES / LOCAL ONLY",
                "Settings",
                "Detection, appearance and data. Nothing leaves this machine.",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(concat!("V", env!("CARGO_PKG_VERSION")))
                        .font(mono(8.0))
                        .color(faint_color()),
                );
                badge(ui, "Local only");
            });
        });
    }

    fn settings(&mut self, ui: &mut Ui) {
        self.settings_header(ui);
        ui.add_space(16.0);
        egui::ScrollArea::vertical()
            .id_salt("settings-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.columns(2, |columns| {
                    self.appearance_card(&mut columns[0]);
                    columns[0].add_space(12.0);
                    self.system_card(&mut columns[0]);
                    self.detection_card(&mut columns[1]);
                    columns[1].add_space(12.0);
                    self.stores_card(&mut columns[1]);
                });
                ui.add_space(12.0);
                self.data_card(ui);
                ui.add_space(12.0);
                self.conflicts_card(ui);
                ui.add_space(12.0);
                self.titles_card(ui);
                ui.add_space(12.0);
                self.updates_card(ui);
                ui.add_space(10.0);
                ui.label(
                    RichText::new(
                        "Game Hours keeps its session database, games.json and config.json in the folder above. No account, no cloud, no telemetry.",
                    )
                    .font(FontId::proportional(10.5))
                    .color(faint_color()),
                );
                ui.add_space(18.0);
            });
    }

    fn appearance_card(&mut self, ui: &mut Ui) {
        card_frame().show(ui, |ui| {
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
            ui.add_space(7.0);
            ui.label(
                RichText::new("System follows your Windows light/dark setting.")
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
            );
        });
    }

    fn system_card(&mut self, ui: &mut Ui) {
        let config = self.shared.config();
        card_frame().show(ui, |ui| {
            card_heading(ui, "System & alerts", Some("Windows"));
            let mut startup = crate::autostart::is_enabled();
            let startup_supported = crate::autostart::supported();
            if !startup_supported {
                startup = false;
            }
            if toggle_row(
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
                        "Start with Windows is on — move the exe to a permanent folder, this path is temporary"
                            .into()
                    } else {
                        "Start with Windows is on".into()
                    }
                } else {
                    "Start with Windows is off".into()
                };
            }
            ui.add_space(4.0);
            let mut minimized = config.start_minimized;
            if toggle_row(
                ui,
                "Start minimized",
                "Boot straight to the tray instead of the window.",
                &mut minimized,
            ) {
                self.shared
                    .update_config(|config| config.start_minimized = minimized);
                self.status_message = if minimized {
                    "Start minimized is on".into()
                } else {
                    "Start minimized is off".into()
                };
            }
            ui.add_space(4.0);
            let mut notifications = config.notifications;
            if toggle_row(
                ui,
                "Session notifications",
                "Show a Windows notification when a session starts or ends.",
                &mut notifications,
            ) {
                self.shared
                    .update_config(|config| config.notifications = notifications);
                self.status_message = if notifications {
                    "Session notifications are on".into()
                } else {
                    "Session notifications are off".into()
                };
            }
            ui.add_space(4.0);
            let mut goal = config.daily_goal_minutes > 0;
            if toggle_row(
                ui,
                "Daily playtime goal",
                "Track a 2-hour daily goal in the Stats card.",
                &mut goal,
            ) {
                self.shared.update_config(|config| {
                    config.daily_goal_minutes = if goal { 120 } else { 0 }
                });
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
        card_frame().show(ui, |ui| {
            card_heading(ui, "Detection", Some("Core"));
            let mut all_games = config.detect_all_games;
            if toggle_row(
                ui,
                "Universal detection",
                "Find running games by process and window signatures, including repacks.",
                &mut all_games,
            ) {
                self.shared
                    .update_config(|config| config.detect_all_games = all_games);
                self.status_message = if all_games {
                    "Universal detection is on".into()
                } else {
                    "Universal detection is off".into()
                };
            }
            ui.add_space(4.0);
            let mut steam = config.detect_steam;
            if toggle_row(
                ui,
                "Steam library scan",
                "Add installed Steam and library-folder games automatically.",
                &mut steam,
            ) {
                self.shared
                    .update_config(|config| config.detect_steam = steam);
                self.status_message = if steam {
                    "Steam detection is on".into()
                } else {
                    "Steam detection is off".into()
                };
            }
            ui.add_space(4.0);
            let mut aggressive = config.aggressive_detection;
            if toggle_row(
                ui,
                "Aggressive fallback",
                "Catch small, 2D and unusual games. Remove false positives from Settings → Data.",
                &mut aggressive,
            ) {
                self.shared
                    .update_config(|config| config.aggressive_detection = aggressive);
                self.status_message = if aggressive {
                    "Aggressive detection is on".into()
                } else {
                    "Aggressive detection is off".into()
                };
            }
            ui.add_space(4.0);
            let mut all_disks = config.scan_all_disks;
            if toggle_row(
                ui,
                "Scan every disk",
                "Look for plain game folders on each fixed disk during a library scan.",
                &mut all_disks,
            ) {
                self.shared
                    .update_config(|config| config.scan_all_disks = all_disks);
                self.status_message = if all_disks {
                    "Disk scan is on — rescan the library".into()
                } else {
                    "Disk scan is off — rescan the library".into()
                };
            }
            ui.add_space(4.0);
            let mut focus_only = config.count_only_focused;
            if toggle_row(
                ui,
                "Focus-only tracking",
                "Count a session only while the game is the foreground window.",
                &mut focus_only,
            ) {
                self.shared
                    .update_config(|config| config.count_only_focused = focus_only);
                self.status_message = if focus_only {
                    "Focus-only tracking is on".into()
                } else {
                    "Focus-only tracking is off".into()
                };
            }
            ui.add_space(4.0);
            let mut idle_pause = config.idle_pause_seconds > 0;
            if toggle_row(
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
        card_frame().show(ui, |ui| {
            card_heading(ui, "Stores / operators", Some("Charts"));
            ui.label(
                RichText::new(
                    "Turn a store off to stop tracking it and keep its sessions out of charts.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(9.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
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
            titles.push(game.name);
        }
        titles.sort_by_key(|title| title.to_lowercase());
        titles.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        // Hidden titles first, so bringing one back is easy to find.
        titles.sort_by_key(|title| !config.is_hidden_title(title));
        let total = titles.len();
        let mut change: Option<(String, bool)> = None;
        card_frame().show(ui, |ui| {
            card_heading(ui, "Titles", Some("Hide / show"));
            ui.label(
                RichText::new(
                    "Switch a title off to hide it from the charts and stop tracking it. Its sessions are kept.",
                )
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            ui.add_space(9.0);
            if titles.is_empty() {
                ui.label(mono_label("NO TITLES YET", 8.0));
            } else {
                for title in titles.iter().take(40) {
                    let mut shown = !config.is_hidden_title(title);
                    if toggle_row(ui, title, "", &mut shown) {
                        change = Some((title.clone(), !shown));
                    }
                }
                if total > 40 {
                    ui.label(mono_label(
                        format!("SHOWING 40 OF {total} TITLES"),
                        7.5,
                    ));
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

    fn data_card(&mut self, ui: &mut Ui) {
        card_frame().show(ui, |ui| {
            card_heading(ui, "Data & maintenance", Some("Local ledger"));
            ui.vertical(|ui| {
                ui.label(mono_label("STORAGE", 7.0));
                ui.label(
                    RichText::new(truncate(&self.shared.paths.root.display().to_string(), 72))
                        .font(mono(9.0))
                        .color(text_color()),
                );
                ui.label(
                    RichText::new(format!(
                        "{} sessions stored · {} games watched",
                        self.cache.all.len(),
                        self.shared.tracked_games().len()
                    ))
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
                );
                if let Ok(text) =
                    std::fs::read_to_string(self.shared.paths.root.join("non-games-removed.txt"))
                {
                    if let Some(first) = text.lines().next() {
                        ui.label(
                            RichText::new(first)
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                        );
                    }
                }
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, "Open folder").clicked() {
                    self.shared.open_data_folder();
                }
                if quiet_button(ui, "Scan for games").clicked() {
                    self.screen = Screen::Library;
                }
                if quiet_button(ui, "Remove game").clicked() {
                    self.dialog = Some(Dialog::Remove(RemoveGames::new()));
                }
                if quiet_button(ui, "Add game").clicked() {
                    self.dialog = Some(Dialog::Track(TrackProcess::new()));
                }
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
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
            ui.add_space(8.0);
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
        card_frame().show(ui, |ui| {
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
            ui.add_space(8.0);
            for conflict in &conflicts {
                soft_frame().show(ui, |ui| {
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
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if quiet_button(ui, "Keep mine").clicked() {
                            action = Some((conflict.id.clone(), false));
                        }
                        if primary_button(ui, "Use theirs").clicked() {
                            action = Some((conflict.id.clone(), true));
                        }
                    });
                });
                ui.add_space(8.0);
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
        card_frame().show(ui, |ui| {
            card_heading(ui, "Updates", Some("GitHub"));
            ui.label(
                RichText::new(status)
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
            );
            ui.add_space(8.0);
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
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.first_frame {
            self.first_frame = true;
            log::info!("ui first frame");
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
                self.screen = Screen::Dashboard;
            }
            if shortcuts.5 {
                self.screen = Screen::Settings;
            }
            if shortcuts.6 {
                self.screen = Screen::Library;
            }
        }
        self.ensure_fresh();
        self.shell(ctx);
        if let Some(mut dialog) = self.dialog.take() {
            let keep = dialog.show(ctx, &self.shared);
            if keep {
                self.dialog = Some(dialog);
            }
        }
        let interval = if self.tray.is_some() && !self.window_visible {
            Duration::from_secs(2)
        } else {
            Duration::from_millis(500)
        };
        ctx.request_repaint_after(interval);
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

fn title_block(ui: &mut Ui, eyebrow: &str, heading: &str, subtitle: &str) {
    ui.vertical(|ui| {
        ui.label(
            RichText::new(eyebrow)
                .font(mono_medium(8.0))
                .color(accent()),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new(heading)
                .font(display_font(30.0))
                .color(text_color()),
        );
        ui.label(
            RichText::new(subtitle)
                .font(FontId::proportional(11.0))
                .color(muted_color()),
        );
    });
}

fn nav_item(ui: &mut Ui, label: &str, index: &str, active: bool) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if active || response.hovered() {
            painter.rect_filled(
                rect,
                7.0,
                if active {
                    panel_soft()
                } else {
                    with_alpha(panel_soft(), 170)
                },
            );
        }
        if active {
            painter.rect_filled(
                Rect::from_min_size(rect.left_top() + Vec2::new(0.0, 9.0), Vec2::new(2.0, 16.0)),
                1.0,
                accent(),
            );
        }
        painter.text(
            rect.left_center() + Vec2::new(13.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            display_font(12.0),
            if active { text_color() } else { muted_color() },
        );
        painter.text(
            rect.right_center() + Vec2::new(-10.0, 0.0),
            Align2::RIGHT_CENTER,
            index,
            mono(8.0),
            if active { accent() } else { faint_color() },
        );
    }
    response
}

fn mini_bars(ui: &mut Ui, buckets: &[Bucket]) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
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

fn draw_heatmap(ui: &mut Ui, days: &[(NaiveDate, i64)]) {
    let cols = 12usize;
    let rows = 7usize;
    let gap = 3.0;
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
    ui.add_space(11.0);
}

fn metric_card(ui: &mut Ui, label: &str, value: &str, note: &str, primary: bool) {
    card_frame().show(ui, |ui| {
        ui.set_min_height(66.0);
        ui.label(
            RichText::new(label.to_uppercase())
                .font(mono_medium(8.0))
                .color(muted_color()),
        );
        ui.add_space(7.0);
        ui.label(
            RichText::new(value)
                .font(mono_semibold(21.0))
                .color(if primary { accent() } else { text_color() }),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new(note)
                .font(FontId::proportional(10.0))
                .color(muted_color()),
        );
    });
}

fn toggle_row(ui: &mut Ui, label: &str, description: &str, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width((ui.available_width() - 58.0).max(120.0));
            ui.label(
                RichText::new(label)
                    .font(display_font(12.0))
                    .color(text_color()),
            );
            ui.label(
                RichText::new(description)
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if switch(ui, value).changed() {
                changed = true;
            }
        });
    });
    changed
}

fn table_widths(total: f32) -> [f32; 5] {
    let store = 92.0;
    let date = 128.0;
    let played = 70.0;
    let actions = 88.0;
    let game = (total - store - date - played - actions - 32.0).max(160.0);
    [game, store, date, played, actions]
}

fn table_header(ui: &mut Ui) {
    let [game, store, date, played, actions] = table_widths(ui.available_width());
    ui.spacing_mut().item_spacing.x = 8.0;
    ui.horizontal(|ui| {
        header_cell(ui, game, "Game", false);
        header_cell(ui, store, "Store", false);
        header_cell(ui, date, "Started", false);
        header_cell(ui, played, "Played", true);
        header_cell(ui, actions, "", true);
    });
    ui.add_space(6.0);
}

fn header_cell(ui: &mut Ui, width: f32, label: &str, right: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
    let (pos, anchor) = if right {
        (
            rect.right_center() - Vec2::new(2.0, 0.0),
            Align2::RIGHT_CENTER,
        )
    } else {
        (rect.left_center(), Align2::LEFT_CENTER)
    };
    ui.painter().text(
        pos,
        anchor,
        label.to_uppercase(),
        mono_medium(8.0),
        faint_color(),
    );
}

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
    let size = texture.size_vec2();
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

fn session_range(session: &Session) -> String {
    let start = parse_iso(&session.start)
        .map(|moment| local_naive(moment).format("%b %d %H:%M").to_string())
        .unwrap_or_default();
    let end = parse_iso(&session.end)
        .map(|moment| local_naive(moment).format("%H:%M").to_string())
        .unwrap_or_default();
    format!("{start}–{end}")
}

fn session_rows<'a>(
    ui: &mut Ui,
    sessions: impl IntoIterator<Item = &'a Session>,
    limit: usize,
    covers: &mut CoverCache,
    root: &std::path::Path,
) -> Option<RowAction> {
    let [game, store, date, played, actions] = table_widths(ui.available_width());
    let mut action = None;
    for (index, session) in sessions.into_iter().take(limit).enumerate() {
        if index % 2 == 0 {
            let rect = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), 32.0));
            ui.painter()
                .rect_filled(rect, 6.0, with_alpha(panel_soft(), 90));
        }
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(game, 32.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_size(Vec2::new(game, 32.0));
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(48.0, 24.0), Sense::hover());
                    if ui.is_rect_visible(rect) {
                        let texture =
                            match crate::covers::appid_for_record(session, &covers.by_name) {
                                Some(appid) => cover_texture(ui.ctx(), covers, root, &appid),
                                None => title_texture(ui.ctx(), covers, root, &session.game),
                            };
                        match texture {
                            Some(texture) => {
                                let uv = crop_uv(&texture, rect.width() / rect.height());
                                ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
                            }
                            None => {
                                // No match: a plain box with the game's own initials.
                                ui.painter().rect_filled(rect, 3.0, panel_soft());
                                ui.painter().text(
                                    rect.center(),
                                    Align2::CENTER_CENTER,
                                    initials(&session.game),
                                    mono(7.0),
                                    faint_color(),
                                );
                            }
                        }
                    }
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&session.game)
                                .font(FontId::proportional(11.5))
                                .color(text_color()),
                        )
                        .truncate(),
                    );
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(store, 32.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_size(Vec2::new(store, 32.0));
                    badge(ui, &session_store(session));
                },
            );
            let started = parse_iso(&session.start)
                .map(|moment| local_naive(moment).format("%b %d · %H:%M").to_string())
                .unwrap_or_default();
            ui.allocate_ui_with_layout(
                Vec2::new(date, 32.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_size(Vec2::new(date, 32.0));
                    ui.label(RichText::new(started).font(mono(9.5)).color(muted_color()));
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(played, 32.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.set_min_size(Vec2::new(played, 32.0));
                    ui.label(
                        RichText::new(fmt_duration(session.duration, false))
                            .font(mono_medium(9.0))
                            .color(text_color()),
                    );
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(actions, 32.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.set_min_size(Vec2::new(actions, 32.0));
                    if text_action(ui, "DEL", crate::ui_theme::bad()) {
                        action = Some(RowAction::Delete(session.clone()));
                    }
                    if text_action(ui, "EDIT", faint_color()) {
                        action = Some(RowAction::Edit(session.clone()));
                    }
                },
            );
        });
        let y = ui.cursor().min.y;
        let rect = ui.max_rect();
        ui.painter().line_segment(
            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
            Stroke::new(1.0_f32, with_alpha(line(), 110)),
        );
    }
    action
}

fn text_action(ui: &mut Ui, label: &str, color: Color32) -> bool {
    let font = mono_medium(8.0);
    let width = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), color)
        .size()
        .x
        + 6.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::click());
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
    response.clicked()
}

fn empty_state(ui: &mut Ui, heading: &str, note: &str) {
    soft_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical_centered(|ui| {
            ui.add_space(16.0);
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
            ui.add_space(16.0);
        });
    });
}

fn draw_hours_chart(ui: &mut Ui, period: &PeriodData) {
    let (response, painter) =
        ui.allocate_painter(Vec2::new(ui.available_width(), 190.0), Sense::hover());
    let rect = response.rect;
    if period.total_seconds == 0 {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "No playtime in this period",
            display_font(13.0),
            muted_color(),
        );
        painter.text(
            rect.center() + Vec2::new(0.0, 18.0),
            Align2::CENTER_CENTER,
            "Start a game — it appears here automatically.",
            FontId::proportional(10.0),
            faint_color(),
        );
        return;
    }
    let chart = Rect::from_min_max(
        egui::pos2(rect.left() + 40.0, rect.top() + 16.0),
        egui::pos2(rect.right() - 6.0, rect.bottom() - 24.0),
    );
    let max_seconds = period
        .buckets
        .iter()
        .map(|bucket| bucket.seconds)
        .max()
        .unwrap_or(0)
        .max(1);
    let max_hours = max_seconds as f32 / 3600.0;

    for fraction in [0.0_f32, 0.5, 1.0] {
        let y = chart.bottom() - fraction * chart.height();
        painter.line_segment(
            [egui::pos2(chart.left(), y), egui::pos2(chart.right(), y)],
            Stroke::new(1.0_f32, with_alpha(line(), 130)),
        );
        let label = if fraction == 0.0 {
            "0h".to_string()
        } else {
            format!("{:.1}h", max_hours * fraction)
        };
        painter.text(
            egui::pos2(chart.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            label,
            mono(7.0),
            faint_color(),
        );
    }

    let count = period.buckets.len().max(1);
    let slot = chart.width() / count as f32;
    let bar_width = (slot * 0.58).clamp(2.0, 28.0);
    let pointer = ui.input(|input| input.pointer.hover_pos());
    let mut hovered_index = None;
    let mut bars = Vec::new();
    for (index, bucket) in period.buckets.iter().enumerate() {
        let x = chart.left() + index as f32 * slot + (slot - bar_width) / 2.0;
        let height = bucket.seconds as f32 / max_seconds as f32 * chart.height();
        let bar = Rect::from_min_max(
            egui::pos2(x, chart.bottom() - height),
            egui::pos2(x + bar_width, chart.bottom()),
        );
        let hovered = pointer
            .map(|position| {
                bar.expand2(Vec2::new((slot - bar_width) / 2.0 + 2.0, 4.0))
                    .contains(position)
            })
            .unwrap_or(false);
        if hovered {
            hovered_index = Some(index);
        }
        painter.rect_filled(
            bar,
            3.0,
            if hovered {
                text_color()
            } else if crate::ui_theme::is_light() {
                accent()
            } else {
                highlight()
            },
        );
        bars.push(bar);
        let show_label = match period.kind {
            PeriodKind::Weekly => true,
            PeriodKind::Monthly => count <= 10 || index % 5 == 0,
            PeriodKind::Yearly => true,
        };
        if show_label {
            let label = match period.kind {
                PeriodKind::Weekly => bucket
                    .label
                    .split_whitespace()
                    .next()
                    .unwrap_or(&bucket.label),
                _ => &bucket.label,
            };
            painter.text(
                egui::pos2(x + bar_width / 2.0, chart.bottom() + 6.0),
                Align2::CENTER_TOP,
                label,
                mono(7.0),
                faint_color(),
            );
        }
    }
    painter.line_segment(
        [chart.left_bottom(), chart.right_bottom()],
        Stroke::new(1.0_f32, line()),
    );

    if let Some(index) = hovered_index {
        let bucket = &period.buckets[index];
        let bar = bars[index];
        let width = 92.0;
        let height = 34.0;
        let mut x = bar.center().x - width / 2.0;
        x = x.clamp(chart.left(), chart.right() - width);
        let mut y = bar.top() - height - 6.0;
        if y < chart.top() {
            y = bar.bottom() + 6.0;
        }
        let tip = Rect::from_min_size(egui::pos2(x, y), Vec2::new(width, height));
        painter.rect_filled(tip, 6.0, panel_soft());
        painter.rect_stroke(tip, 6.0, Stroke::new(1.0_f32, accent()), StrokeKind::Inside);
        painter.text(
            egui::pos2(x + 9.0, y + 7.0),
            Align2::LEFT_TOP,
            fmt_duration(bucket.seconds, false),
            mono_semibold(9.0),
            text_color(),
        );
        painter.text(
            egui::pos2(x + 9.0, y + 20.0),
            Align2::LEFT_TOP,
            truncate(&bucket.label, 16),
            mono(7.0),
            muted_color(),
        );
    }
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
}
