use std::collections::HashMap;
use std::time::Duration;

use chrono::NaiveDate;
use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, Rect, RichText, Sense, Vec2};

use crate::aggregate::{
    build_period, game_colors, records_in_period, shift_anchor, PeriodData, PeriodKind,
};
use crate::dialogs::{ConfirmDialog, Dialog, PendingDelete, RemoveGames, SessionEditor, SettingsDialog, TrackProcess};
use crate::format::{fmt_duration, fmt_hours_short};
use crate::shared::Shared;
use crate::store::Session;
use crate::timeutil::{local_date, utcnow};
use crate::tray::TrayState;
use crate::ui_theme::{
    accent, bg, card_frame, muted_color, ok, panel, panel_soft, section, stat_card, text_color,
    truncate, warn,
};

struct DataCache {
    revision: u64,
    period: PeriodData,
    colors: HashMap<String, Color32>,
    history: Vec<Session>,
}

impl Default for DataCache {
    fn default() -> Self {
        Self {
            revision: 0,
            period: build_period(&[], PeriodKind::Weekly, local_date(utcnow()), None),
            colors: HashMap::new(),
            history: Vec::new(),
        }
    }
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
        };
        app.rebuild();
        app.shared.sync.request_sync();
        if tray_missing {
            app.show_window(&cc.egui_ctx);
        } else if app.shared.config().start_minimized {
            // eframe/winit may still realize the native window on Windows;
            // explicitly hide it so startup is genuinely tray-first.
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        app
    }

    fn rebuild(&mut self) {
        let records = self.shared.included_sessions();
        let period = build_period(&records, self.kind, self.anchor, None);
        let history = records_in_period(&records, period.start, period.end);
        let colors = game_colors(&records);
        self.cache = DataCache {
            revision: self.shared.revision(),
            period,
            colors,
            history,
        };
    }

    fn ensure_fresh(&mut self) {
        if self.cache.revision != self.shared.revision() {
            self.rebuild();
        }
    }

    fn show_window(&mut self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    }

    fn handle_tray(&mut self, id: &str, ctx: &egui::Context) {
        match id {
            "open" => {
                self.show_window(ctx);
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
                self.dialog = Some(Dialog::Settings(SettingsDialog::new()));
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
                self.shared.stop.store(true, std::sync::atomic::Ordering::SeqCst);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            _ => {}
        }
    }

    fn top_panel(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top")
            .frame(
                egui::Frame::NONE
                    .fill(bg())
                    .inner_margin(egui::Margin::symmetric(20, 12)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Game Hours").size(24.0).strong());
                        ui.label(
                            RichText::new("Tracked automatically — nothing to start or stop")
                                .color(muted_color())
                                .size(11.0),
                        );
                        let path = truncate(
                            &format!("Local data: {}", self.shared.paths.root.display()),
                            78,
                        );
                        ui.label(RichText::new(path).color(muted_color()).size(9.0));
                    });
                    ui.add_space(18.0);
                    ui.label(RichText::new("Dashboard").size(15.0).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Settings").clicked() {
                            self.dialog = Some(Dialog::Settings(SettingsDialog::new()));
                        }
                        ui.label(
                            RichText::new(self.shared.sync_status())
                                .color(muted_color())
                                .size(10.0),
                        );
                    });
                });
            });
    }

    fn dashboard(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal(|ui| {
                for (kind, label) in [
                    (PeriodKind::Weekly, "Weekly"),
                    (PeriodKind::Monthly, "Monthly"),
                    (PeriodKind::Yearly, "Yearly"),
                ] {
                    if ui.selectable_label(self.kind == kind, label).clicked() {
                        self.kind = kind;
                        self.anchor = local_date(utcnow());
                        self.rebuild();
                    }
                }
                ui.add_space(8.0);
                if ui.button("‹").clicked() {
                    self.anchor = shift_anchor(self.kind, self.anchor, -1);
                    self.rebuild();
                }
                ui.label(RichText::new(&self.cache.period.label).size(13.0).strong());
                if ui.button("›").clicked() {
                    self.anchor = shift_anchor(self.kind, self.anchor, 1);
                    self.rebuild();
                }
            });
            ui.add_space(8.0);
            let period = &self.cache.period;
            let live = self.shared.snapshot().live;
            let longest_value = if period.longest_seconds > 0 {
                fmt_duration(period.longest_seconds, false)
            } else {
                "—".to_string()
            };
            let longest_note = if period.longest_game.is_empty() {
                "No sessions yet".to_string()
            } else {
                period.longest_game.clone()
            };
            let most_value = if period.most_played.is_empty() {
                "—".to_string()
            } else {
                period.most_played.clone()
            };
            let most_note = if period.most_played.is_empty() {
                "No sessions yet".to_string()
            } else {
                fmt_duration(period.most_played_seconds, false)
            };
            let width = (ui.available_width() - 4.0 * 12.0) / 5.0;
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(width, 96.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        stat_card(
                            ui,
                            "Total hours",
                            &fmt_duration(period.total_seconds, false),
                            &format!(
                                "{:.1} hours in this period",
                                period.total_seconds as f64 / 3600.0
                            ),
                            false,
                            text_color(),
                        );
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(width, 96.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        stat_card(
                            ui,
                            "Average per day",
                            &fmt_duration(period.avg_per_day, false),
                            "per day in this period",
                            false,
                            text_color(),
                        );
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(width, 96.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        stat_card(
                            ui,
                            "Longest session",
                            &longest_value,
                            &longest_note,
                            true,
                            warn(),
                        );
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(width, 96.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        stat_card(ui, "Most played", &most_value, &most_note, true, accent());
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(width, 96.0),
                    Layout::top_down(Align::Min),
                    |ui| {
                        card_frame().show(ui, |ui| {
                            ui.set_min_height(84.0);
                            let (label, note, accent) = if let Some(session) = live.first() {
                                let elapsed = crate::timeutil::parse_iso(&session.start)
                                    .map(|start| (utcnow() - start).num_seconds().max(0))
                                    .unwrap_or(0);
                                (
                                    format!("● {}", session.game),
                                    format!("{} elapsed", fmt_duration(elapsed, true)),
                                    ok(),
                                )
                            } else {
                                (
                                    "Nothing running".to_string(),
                                    "Tracking resumes automatically".to_string(),
                                    muted_color(),
                                )
                            };
                            ui.label(
                                RichText::new("CURRENTLY PLAYING")
                                    .color(muted_color())
                                    .size(10.0)
                                    .strong(),
                            );
                            ui.label(RichText::new(label).color(accent).size(17.0).strong());
                            ui.label(RichText::new(note).color(muted_color()).size(11.0));
                        });
                    },
                );
            });
            ui.add_space(10.0);
            ui.columns(2, |columns| {
                card_frame().show(&mut columns[0], |ui| {
                    section(ui, "Hours over time");
                    draw_hours_chart(ui, period, &self.cache.colors);
                });
                card_frame().show(&mut columns[1], |ui| {
                    section(ui, "Time per game");
                    draw_game_chart(ui, period, &self.cache.colors);
                });
            });
            ui.add_space(10.0);
            ui.columns(2, |columns| {
                card_frame().show(&mut columns[0], |ui| {
                    section(ui, "Per-game breakdown");
                    egui::ScrollArea::vertical()
                        .max_height(220.0)
                        .show(ui, |ui| {
                            egui::Grid::new("games-grid")
                                .num_columns(5)
                                .striped(true)
                                .spacing([10.0, 5.0])
                                .show(ui, |ui| {
                                    for header in ["GAME", "HOURS", "SESSIONS", "AVG", "%"] {
                                        ui.label(
                                            RichText::new(header)
                                                .color(muted_color())
                                                .size(9.0)
                                                .strong(),
                                        );
                                    }
                                    ui.end_row();
                                    for game in &period.games {
                                        let color = self
                                            .cache
                                            .colors
                                            .get(&game.game)
                                            .copied()
                                            .unwrap_or(accent());
                                        ui.label(
                                            RichText::new(format!("● {}", game.game)).color(color),
                                        );
                                        ui.label(fmt_duration(game.seconds, false));
                                        ui.label(game.sessions.to_string());
                                        ui.label(fmt_duration(game.avg_seconds, false));
                                        ui.label(format!("{:.0}%", game.percent));
                                        ui.end_row();
                                    }
                                });
                        });
                });
                card_frame().show(&mut columns[1], |ui| {
                    section(ui, "Session history");
                    egui::ScrollArea::vertical()
                        .max_height(220.0)
                        .show(ui, |ui| {
                            for session in self.cache.history.iter().take(300) {
                                ui.horizontal(|ui| {
                                    let start = crate::timeutil::parse_iso(&session.start)
                                        .map(|moment| {
                                            crate::timeutil::local_naive(moment)
                                                .format("%Y-%m-%d %H:%M")
                                                .to_string()
                                        })
                                        .unwrap_or_default();
                                    ui.label(
                                        RichText::new(start).color(muted_color()).size(10.0),
                                    );
                                    ui.label(RichText::new(&session.game).strong());
                                    ui.label(
                                        RichText::new(fmt_duration(session.duration, false))
                                            .color(muted_color())
                                            .size(10.0),
                                    );
                                    ui.with_layout(
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            if ui.small_button("Delete").clicked() {
                                                self.dialog = Some(Dialog::Confirm(
                                                    ConfirmDialog::new(
                                                        format!(
                                                            "Delete the {} session?",
                                                            session.game
                                                        ),
                                                        PendingDelete::Session(
                                                            session.id.clone(),
                                                        ),
                                                    ),
                                                ));
                                            }
                                            if ui.small_button("Edit").clicked() {
                                                self.dialog = Some(Dialog::Session(
                                                    SessionEditor::new(session),
                                                ));
                                            }
                                        },
                                    );
                                });
                            }
                            if self.cache.history.is_empty() {
                                ui.label(
                                    RichText::new("No sessions in this period")
                                        .color(muted_color()),
                                );
                            }
                        });
                });
            });
            ui.add_space(8.0);
            ui.label(RichText::new("Dashboard reads the local JSON ledger — it works offline. Internet is only used by optional sync.").color(muted_color()).size(10.0));
        });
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
        if ctx.input(|input| input.viewport().close_requested()) {
            log::info!("close requested; hiding to tray");
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        if matches!(ctx.input(|input| input.viewport().minimized), Some(true)) {
            log::info!("minimized; hiding to tray");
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
            self.show_window(ctx);
        }
        self.ensure_fresh();
        self.top_panel(ctx);
        if !self.status_message.is_empty() {
            egui::TopBottomPanel::bottom("status")
                .frame(
                    egui::Frame::NONE
                        .fill(panel())
                        .inner_margin(egui::Margin::symmetric(18, 6)),
                )
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(&self.status_message)
                            .color(muted_color())
                            .size(11.0),
                    );
                });
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(bg())
                    .inner_margin(egui::Margin::symmetric(18, 12)),
            )
            .show(ctx, |ui| self.dashboard(ui));
        if let Some(mut dialog) = self.dialog.take() {
            let keep = dialog.show(ctx, &self.shared);
            if keep {
                self.dialog = Some(dialog);
            }
        }
        ctx.request_repaint_after(Duration::from_millis(500));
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

fn draw_hours_chart(ui: &mut egui::Ui, period: &PeriodData, colors: &HashMap<String, Color32>) {
    let (response, painter) =
        ui.allocate_painter(Vec2::new(ui.available_width(), 240.0), Sense::hover());
    let rect = response.rect;
    painter.rect_filled(rect, 0.0_f32, panel());
    if period.total_seconds == 0 {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "No sessions in this period",
            FontId::proportional(12.0),
            muted_color(),
        );
        return;
    }
    let chart = Rect::from_min_max(
        egui::pos2(rect.left() + 44.0, rect.top() + 12.0),
        egui::pos2(rect.right() - 12.0, rect.bottom() - 28.0),
    );
    let total_by_bucket = period
        .buckets
        .iter()
        .map(|bucket| bucket.seconds_by_game.values().sum::<i64>())
        .collect::<Vec<_>>();
    let max_hours = total_by_bucket.iter().copied().max().unwrap_or(1) as f32 / 3600.0;
    let max_hours = max_hours.max(0.1);
    let count = period.buckets.len().max(1);
    let slot = chart.width() / count as f32;
    let bar_width = (slot * 0.72).max(2.0);
    for (index, bucket) in period.buckets.iter().enumerate() {
        let x = chart.left() + index as f32 * slot + (slot - bar_width) / 2.0;
        let mut bottom = chart.bottom();
        for game in &period.games {
            let seconds = bucket.seconds_by_game.get(&game.game).copied().unwrap_or(0);
            if seconds <= 0 {
                continue;
            }
            let height = seconds as f32 / 3600.0 / max_hours * chart.height();
            let top = bottom - height;
            painter.rect_filled(
                Rect::from_min_max(egui::pos2(x, top), egui::pos2(x + bar_width, bottom)),
                2.0,
                colors.get(&game.game).copied().unwrap_or(accent()),
            );
            bottom = top;
        }
        let show_label = count <= 16 || index % 2 == 0;
        if show_label {
            painter.text(
                egui::pos2(x + bar_width / 2.0, chart.bottom() + 6.0),
                Align2::CENTER_TOP,
                &bucket.label,
                FontId::proportional(9.0),
                muted_color(),
            );
        }
    }
    painter.text(
        egui::pos2(rect.left() + 6.0, chart.top()),
        Align2::LEFT_TOP,
        format!("{max_hours:.1}h"),
        FontId::proportional(9.0),
        muted_color(),
    );
    painter.text(
        egui::pos2(rect.left() + 6.0, chart.bottom()),
        Align2::LEFT_BOTTOM,
        "0h",
        FontId::proportional(9.0),
        muted_color(),
    );
}

fn draw_game_chart(ui: &mut egui::Ui, period: &PeriodData, colors: &HashMap<String, Color32>) {
    let (response, painter) =
        ui.allocate_painter(Vec2::new(ui.available_width(), 240.0), Sense::hover());
    let rect = response.rect;
    painter.rect_filled(rect, 0.0_f32, panel());
    let rows = period
        .games
        .iter()
        .filter(|game| game.seconds > 0)
        .take(7)
        .collect::<Vec<_>>();
    if rows.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Nothing tracked yet",
            FontId::proportional(12.0),
            muted_color(),
        );
        return;
    }
    let max = rows.iter().map(|game| game.seconds).max().unwrap_or(1) as f32;
    let left = rect.left() + 104.0;
    let right = rect.right() - 60.0;
    let top = rect.top() + 14.0;
    let row_height = 26.0;
    for (index, game) in rows.iter().enumerate() {
        let y = top + index as f32 * row_height;
        painter.text(
            egui::pos2(rect.left() + 8.0, y),
            Align2::LEFT_TOP,
            truncate(&game.game, 15),
            FontId::proportional(10.0),
            text_color(),
        );
        let width = (game.seconds as f32 / max * (right - left)).max(5.0);
        painter.rect_filled(
            Rect::from_min_size(egui::pos2(left, y + 3.0), Vec2::new(right - left, 12.0)),
            6.0,
            panel_soft(),
        );
        painter.rect_filled(
            Rect::from_min_size(egui::pos2(left, y + 3.0), Vec2::new(width, 12.0)),
            6.0,
            colors.get(&game.game).copied().unwrap_or(accent()),
        );
        painter.text(
            egui::pos2(right + 6.0, y),
            Align2::LEFT_TOP,
            fmt_hours_short(game.seconds),
            FontId::proportional(9.0),
            muted_color(),
        );
    }
}