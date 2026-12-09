use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use chrono::NaiveDate;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Layout, Rect, RichText, Sense, Stroke, Vec2,
};

use crate::aggregate::{
    build_period, game_colors, records_in_period, shift_anchor, GameTotal, PeriodData, PeriodKind,
};
use crate::dialogs::{
    Dialog, DiscoverDialog, GameEditor, ListEditor, ManualEditor, PickEditor, ProfileView,
    RemoveGames, SessionEditor, SettingsDialog, ShareDialog, SteamImport, TrackProcess, WrappedView,
};
use crate::format::{fmt_duration, fmt_hours_short};
use crate::library::{
    rating_stars, shelf_stats, status_label, status_order, tracked_stats, Game, ShelfList, ShelfStats,
    TrackedStat,
};
use crate::shared::Shared;
use crate::store::Session;
use crate::timeutil::{local_date, utcnow};
use crate::tray::TrayState;
use crate::ui_images::ImageCache;
use crate::ui_theme::{
    accent, accent_button, bg, card_frame, initials, line, muted_color, ok, panel, panel_soft,
    placeholder_color, section, stat_card, text_color, truncate, warn,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Dashboard,
    Shelf,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShelfSort {
    Status,
    Name,
    Updated,
    Rating,
    Hours,
    Released,
}

struct DataCache {
    revision: u64,
    records: Vec<Session>,
    games: Vec<Game>,
    lists: Vec<ShelfList>,
    period: PeriodData,
    colors: HashMap<String, Color32>,
    history: Vec<Session>,
    stats: ShelfStats,
    tracked: HashMap<String, TrackedStat>,
}

impl Default for DataCache {
    fn default() -> Self {
        Self {
            revision: 0,
            records: Vec::new(),
            games: Vec::new(),
            lists: Vec::new(),
            period: build_period(&[], PeriodKind::Weekly, local_date(utcnow()), None),
            colors: HashMap::new(),
            history: Vec::new(),
            stats: ShelfStats::default(),
            tracked: HashMap::new(),
        }
    }
}

struct ShelfState {
    status: Option<String>,
    list_id: Option<String>,
    favorites: bool,
    search: String,
    sort: ShelfSort,
    selected: Option<String>,
}

impl Default for ShelfState {
    fn default() -> Self {
        Self {
            status: None,
            list_id: None,
            favorites: false,
            search: String::new(),
            sort: ShelfSort::Status,
            selected: None,
        }
    }
}

enum ShelfAction {
    Edit(String),
    Log(String),
    SetStatus(String, String),
    Remove(String),
    AddToList(String, String),
    OpenPage(String),
    CopyRecommendation(String),
}

pub struct GameHoursApp {
    shared: Arc<Shared>,
    view: View,
    kind: PeriodKind,
    anchor: NaiveDate,
    cache: DataCache,
    shelf: ShelfState,
    dialog: Option<Dialog>,
    covers: ImageCache,
    tray: Option<TrayState>,
    quit: bool,
    status_message: String,
    clipboard: Option<String>,
    first_frame: bool,
    theme_mode: String,
}

impl GameHoursApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        shared: Arc<Shared>,
        tray: Option<TrayState>,
    ) -> Self {
        let theme_mode = shared.config().theme_mode;
        crate::ui_theme::apply_theme(&cc.egui_ctx, &theme_mode);
        let covers = ImageCache::new(&shared.paths.covers_dir());
        let tray_missing = tray.is_none();
        let mut app = Self {
            shared,
            view: View::Dashboard,
            kind: PeriodKind::Weekly,
            anchor: local_date(utcnow()),
            cache: DataCache::default(),
            shelf: ShelfState::default(),
            dialog: None,
            covers,
            tray,
            quit: false,
            status_message: String::new(),
            clipboard: None,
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
        let snapshot = self.shared.snapshot();
        let records = self.shared.included_sessions();
        let games = self.shared.games();
        let lists = self.shared.lists();
        let live_names = snapshot
            .live
            .iter()
            .map(|session| session.game.clone())
            .collect::<Vec<_>>();
        let period = build_period(&records, self.kind, self.anchor, None);
        let history = records_in_period(&records, period.start, period.end);
        let colors = game_colors(&records);
        let stats = shelf_stats(&games, &records, &live_names);
        let tracked = tracked_stats(&records);
        self.cache = DataCache {
            revision: self.shared.revision(),
            records,
            games,
            lists,
            period,
            colors,
            history,
            stats,
            tracked,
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
                self.view = View::Dashboard;
                self.show_window(ctx);
            }
            "shelf" => {
                self.view = View::Shelf;
                self.show_window(ctx);
            }
            "pick" => {
                self.dialog = Some(Dialog::Pick(PickEditor::new()));
                self.show_window(ctx);
            }
            "log" => {
                self.dialog = Some(Dialog::Manual(ManualEditor::new(String::new())));
                self.show_window(ctx);
            }
            "track" => {
                self.dialog = Some(Dialog::Track(TrackProcess::new()));
                self.show_window(ctx);
            }
            "month" => {
                self.dialog = Some(Dialog::Wrapped(WrappedView::new(crate::dialogs::RecapMode::Month)));
                self.show_window(ctx);
            }
            "year" => {
                self.dialog = Some(Dialog::Wrapped(WrappedView::new(crate::dialogs::RecapMode::Year)));
                self.show_window(ctx);
            }
            "share" => {
                self.dialog = Some(Dialog::Share(ShareDialog::new()));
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
                        ui.label(RichText::new("Tracked automatically — nothing to start or stop").color(muted_color()).size(11.0));
                        let path = truncate(&format!("Local data: {}", self.shared.paths.root.display()), 78);
                        ui.label(RichText::new(path).color(muted_color()).size(9.0));
                    });
                    ui.add_space(18.0);
                    if ui.selectable_label(self.view == View::Dashboard, "Dashboard").clicked() {
                        self.view = View::Dashboard;
                    }
                    if ui.selectable_label(self.view == View::Shelf, "Game Shelf").clicked() {
                        self.view = View::Shelf;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Year in review").clicked() {
                            self.dialog = Some(Dialog::Wrapped(WrappedView::new(crate::dialogs::RecapMode::Year)));
                        }
                        if ui.button("Month wrapped").clicked() {
                            self.dialog = Some(Dialog::Wrapped(WrappedView::new(crate::dialogs::RecapMode::Month)));
                        }
                        if ui.button("Log session").clicked() {
                            self.dialog = Some(Dialog::Manual(ManualEditor::new(String::new())));
                        }
                        if ui.add(accent_button("Pick for me")).clicked() {
                            self.dialog = Some(Dialog::Pick(PickEditor::new()));
                        }
                        if ui.button("Settings").clicked() {
                            self.dialog = Some(Dialog::Settings(SettingsDialog::new()));
                        }
                        if ui.button("Share").clicked() {
                            self.dialog = Some(Dialog::Share(ShareDialog::new()));
                        }
                        ui.label(RichText::new(self.shared.sync_status()).color(muted_color()).size(10.0));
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
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Player card").clicked() {
                        self.dialog = Some(Dialog::Profile(ProfileView::new()));
                    }
                    if ui.button("Game shelf").clicked() {
                        self.view = View::Shelf;
                    }
                });
            });
            ui.add_space(8.0);
            let period = &self.cache.period;
            let live = &self.shared.snapshot().live;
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
                ui.allocate_ui_with_layout(Vec2::new(width, 96.0), Layout::top_down(Align::Min), |ui| {
                    stat_card(
                        ui,
                        "Total hours",
                        &fmt_duration(period.total_seconds, false),
                        &format!("{:.1} hours in this period", period.total_seconds as f64 / 3600.0),
                        false,
                        text_color(),
                    );
                });
                ui.allocate_ui_with_layout(Vec2::new(width, 96.0), Layout::top_down(Align::Min), |ui| {
                    stat_card(ui, "Average per day", &fmt_duration(period.avg_per_day, false), "per day in this period", false, text_color());
                });
                ui.allocate_ui_with_layout(Vec2::new(width, 96.0), Layout::top_down(Align::Min), |ui| {
                    stat_card(
                        ui,
                        "Longest session",
                        &longest_value,
                        &longest_note,
                        true,
                        warn(),
                    );
                });
                ui.allocate_ui_with_layout(Vec2::new(width, 96.0), Layout::top_down(Align::Min), |ui| {
                    stat_card(
                        ui,
                        "Most played",
                        &most_value,
                        &most_note,
                        true,
                        accent(),
                    );
                });
                ui.allocate_ui_with_layout(Vec2::new(width, 96.0), Layout::top_down(Align::Min), |ui| {
                    card_frame().show(ui, |ui| {
                        ui.set_min_height(84.0);
                        let (label, note, accent) = if let Some(session) = live.first() {
                            let elapsed = crate::timeutil::parse_iso(&session.start)
                                .map(|start| (utcnow() - start).num_seconds().max(0))
                                .unwrap_or(0);
                            (format!("● {}", session.game), format!("{} elapsed", fmt_duration(elapsed, true)), ok())
                        } else {
                            ("Nothing running".to_string(), "Tracking resumes automatically".to_string(), muted_color())
                        };
                        ui.label(RichText::new("CURRENTLY PLAYING").color(muted_color()).size(10.0).strong());
                        ui.label(RichText::new(label).color(accent).size(17.0).strong());
                        ui.label(RichText::new(note).color(muted_color()).size(11.0));
                    });
                });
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
                    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        egui::Grid::new("games-grid").num_columns(5).striped(true).spacing([10.0, 5.0]).show(ui, |ui| {
                            for header in ["GAME", "HOURS", "SESSIONS", "AVG", "%"] {
                                ui.label(RichText::new(header).color(muted_color()).size(9.0).strong());
                            }
                            ui.end_row();
                            for game in &period.games {
                                let color = self.cache.colors.get(&game.game).copied().unwrap_or(accent());
                                ui.label(RichText::new(format!("● {}", game.game)).color(color));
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
                    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        for session in self.cache.history.iter().take(300) {
                            ui.horizontal(|ui| {
                                let start = crate::timeutil::parse_iso(&session.start)
                                    .map(|moment| crate::timeutil::local_naive(moment).format("%Y-%m-%d %H:%M").to_string())
                                    .unwrap_or_default();
                                ui.label(RichText::new(start).color(muted_color()).size(10.0));
                                ui.label(RichText::new(&session.game).strong());
                                ui.label(RichText::new(fmt_duration(session.duration, false)).color(muted_color()).size(10.0));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Delete").clicked() {
                                        self.dialog = Some(Dialog::Confirm(crate::dialogs::ConfirmDialog::new(
                                            format!("Delete the {} session?", session.game),
                                            crate::dialogs::PendingDelete::Session(session.id.clone()),
                                        )));
                                    }
                                    if ui.small_button("Edit").clicked() {
                                        self.dialog = Some(Dialog::Session(SessionEditor::new(session)));
                                    }
                                });
                            });
                        }
                        if self.cache.history.is_empty() {
                            ui.label(RichText::new("No sessions in this period").color(muted_color()));
                        }
                    });
                });
            });
            ui.add_space(8.0);
            ui.label(RichText::new("Dashboard reads the local JSON ledger — it works offline. Internet is only used by optional sync, Steam Store search and cover downloads.").color(muted_color()).size(10.0));
        });
    }

    fn shelf(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        egui::SidePanel::left("shelf-side")
            .resizable(false)
            .exact_width(220.0)
            .frame(egui::Frame::NONE.fill(bg()).inner_margin(egui::Margin::symmetric(12, 12)))
            .show_inside(ui, |ui| {
                section(ui, "Shelves");
                if ui.selectable_label(self.shelf.status.is_none() && self.shelf.list_id.is_none() && !self.shelf.favorites, format!("All games   {}", self.cache.stats.total)).clicked() {
                    self.shelf.status = None;
                    self.shelf.list_id = None;
                    self.shelf.favorites = false;
                }
                for (key, label) in crate::library::STATUSES {
                    let count = self.cache.stats.by_status.get(key).copied().unwrap_or(0);
                    if ui.selectable_label(self.shelf.status.as_deref() == Some(key), format!("{label}   {count}")).clicked() {
                        self.shelf.status = Some(key.to_string());
                        self.shelf.list_id = None;
                        self.shelf.favorites = false;
                    }
                }
                if ui.selectable_label(self.shelf.favorites, format!("★ Favourites   {}", self.cache.stats.favorites)).clicked() {
                    self.shelf.favorites = true;
                    self.shelf.status = None;
                    self.shelf.list_id = None;
                }
                ui.add_space(10.0);
                section(ui, "My lists");
                for list in &self.cache.lists {
                    if ui.selectable_label(self.shelf.list_id.as_deref() == Some(list.id.as_str()), format!("{}   {}", list.name, list.entries.len())).clicked() {
                        self.shelf.list_id = Some(list.id.clone());
                        self.shelf.status = None;
                        self.shelf.favorites = false;
                    }
                }
                ui.horizontal(|ui| {
                    if ui.small_button("New").clicked() {
                        self.dialog = Some(Dialog::List(ListEditor::new(None)));
                    }
                    if let Some(list) = self.shelf.list_id.as_ref().and_then(|id| self.cache.lists.iter().find(|list| &list.id == id)).cloned() {
                        if ui.small_button("Edit").clicked() {
                            self.dialog = Some(Dialog::List(ListEditor::new(Some(list.clone()))));
                        }
                        if ui.small_button("Delete").clicked() {
                            self.dialog = Some(Dialog::Confirm(crate::dialogs::ConfirmDialog::new(
                                format!("Delete the list “{}”?", list.name),
                                crate::dialogs::PendingDelete::List(list.id),
                            )));
                        }
                    }
                });
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(bg()).inner_margin(egui::Margin::symmetric(12, 12)))
            .show_inside(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui.add(accent_button("Pick for me")).clicked() {
                        self.dialog = Some(Dialog::Pick(PickEditor::new()));
                    }
                    if ui.button("Add game").clicked() {
                        self.dialog = Some(Dialog::Game(GameEditor::new(None)));
                    }
                    if ui.button("Track process").clicked() {
                        self.dialog = Some(Dialog::Track(TrackProcess::new()));
                    }
                    if ui.button("Import Steam").clicked() {
                        self.dialog = Some(Dialog::Steam(SteamImport::new(&self.shared)));
                    }
                    if ui.button("Discover").clicked() {
                        self.dialog = Some(Dialog::Discover(DiscoverDialog::new()));
                    }
                    if ui.button("Month wrapped").clicked() {
                        self.dialog = Some(Dialog::Wrapped(WrappedView::new(crate::dialogs::RecapMode::Month)));
                    }
                    if ui.button("Year in review").clicked() {
                        self.dialog = Some(Dialog::Wrapped(WrappedView::new(crate::dialogs::RecapMode::Year)));
                    }
                    if ui.button("Share").clicked() {
                        self.dialog = Some(Dialog::Share(ShareDialog::new()));
                    }
                    if ui.button("Player card").clicked() {
                        self.dialog = Some(Dialog::Profile(ProfileView::new()));
                    }
                    if ui.button("Export").clicked() {
                        crate::dialogs::export_shelf(&self.shared);
                    }
                    if ui.button("Import").clicked() {
                        crate::dialogs::import_shelf(&self.shared);
                        self.rebuild();
                    }
                    if ui.button("Data folder").clicked() {
                        self.shared.open_data_folder();
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.shelf.search).hint_text("Search your shelf…").desired_width(220.0));
                    egui::ComboBox::from_id_salt("shelf-sort")
                        .selected_text(match self.shelf.sort {
                            ShelfSort::Status => "Status",
                            ShelfSort::Name => "Name",
                            ShelfSort::Updated => "Recently updated",
                            ShelfSort::Rating => "Rating",
                            ShelfSort::Hours => "Hours tracked",
                            ShelfSort::Released => "Release date",
                        })
                        .show_ui(ui, |ui| {
                            for (sort, label) in [
                                (ShelfSort::Status, "Status"),
                                (ShelfSort::Name, "Name"),
                                (ShelfSort::Updated, "Recently updated"),
                                (ShelfSort::Rating, "Rating"),
                                (ShelfSort::Hours, "Hours tracked"),
                                (ShelfSort::Released, "Release date"),
                            ] {
                                ui.selectable_value(&mut self.shelf.sort, sort, label);
                            }
                        });
                    ui.checkbox(&mut self.shelf.favorites, "Favourites only");
                    ui.label(RichText::new(format!("{} games · {}", self.filtered_games().len(), fmt_duration(self.cache.stats.total_tracked_seconds, false))).color(muted_color()).size(11.0));
                });
                let filtered = self.filtered_games();
                let is_empty = filtered.is_empty();
                let lists_for_menu = self.cache.lists.clone();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for game in filtered {
                            let selected = self.shelf.selected.as_deref() == Some(game.id.as_str());
                            let response = self.shelf_card(ui, &game, selected);
                            if response.clicked() {
                                self.shelf.selected = Some(game.id.clone());
                            }
                            if response.double_clicked() {
                                self.dialog = Some(Dialog::Game(GameEditor::new(Some(game.clone()))));
                            }
                            response.context_menu(|ui| {
                                ui.menu_button("Set status", |ui| {
                                    for (key, label) in crate::library::STATUSES {
                                        if ui.button(label).clicked() {
                                            action = Some(ShelfAction::SetStatus(game.id.clone(), key.to_string()));
                                            ui.close_menu();
                                        }
                                    }
                                });
                                if ui.button("Edit / rate…").clicked() {
                                    action = Some(ShelfAction::Edit(game.id.clone()));
                                    ui.close_menu();
                                }
                                if ui.button("Log a session…").clicked() {
                                    action = Some(ShelfAction::Log(game.name.clone()));
                                    ui.close_menu();
                                }
                                if ui.button("Copy recommendation").clicked() {
                                    action = Some(ShelfAction::CopyRecommendation(game.id.clone()));
                                    ui.close_menu();
                                }
                                if !lists_for_menu.is_empty() {
                                    ui.menu_button("Add to list", |ui| {
                                        for list in &lists_for_menu {
                                            if ui.button(&list.name).clicked() {
                                                action = Some(ShelfAction::AddToList(list.id.clone(), game.id.clone()));
                                                ui.close_menu();
                                            }
                                        }
                                    });
                                }
                                if !game.steam_appid.is_empty() {
                                    if ui.button("Open Steam page").clicked() {
                                        action = Some(ShelfAction::OpenPage(game.steam_appid.clone()));
                                        ui.close_menu();
                                    }
                                }
                                if ui.button("Remove from shelf").clicked() {
                                    action = Some(ShelfAction::Remove(game.id.clone()));
                                    ui.close_menu();
                                }
                            });
                        }
                    });
                    if is_empty {
                        ui.label(RichText::new("No games on this shelf yet. Add one, import Steam, or start a game and let detection do it.").color(muted_color()));
                    }
                });
                ui.separator();
                if let Some(game) = self.selected_game() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&game.name).size(16.0).strong());
                        ui.label(RichText::new(status_label(&game.status)).color(muted_color()));
                        ui.label(RichText::new(rating_stars(game.rating)).color(warn()));
                        if let Some(stats) = self.cache.tracked.get(&game.name) {
                            ui.label(RichText::new(fmt_duration(stats.seconds, false)).color(muted_color()));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("Remove").clicked() {
                                action = Some(ShelfAction::Remove(game.id.clone()));
                            }
                            if !self.cache.lists.is_empty() {
                                egui::ComboBox::from_id_salt("quick-list").selected_text("Add to list…").show_ui(ui, |ui| {
                                    for list in &self.cache.lists {
                                        if ui.button(&list.name).clicked() {
                                            action = Some(ShelfAction::AddToList(list.id.clone(), game.id.clone()));
                                        }
                                    }
                                });
                            }
                            if ui.small_button("Log session").clicked() {
                                action = Some(ShelfAction::Log(game.name.clone()));
                            }
                            if ui.small_button("Edit / rate").clicked() {
                                action = Some(ShelfAction::Edit(game.id.clone()));
                            }
                        });
                    });
                    if !game.verdict.is_empty() {
                        ui.label(RichText::new(format!("“{}”", game.verdict)).color(accent()));
                    }
                    if !game.review.is_empty() {
                        let review = truncate(&game.review, 240);
                        ui.label(RichText::new(review).color(muted_color()).size(11.0));
                    }
                } else {
                    ui.label(RichText::new("Select a game to see its verdict and notes.").color(muted_color()).size(11.0));
                }
            });
        if let Some(action) = action {
            self.apply_shelf_action(action);
        }
    }

    fn shelf_card(&mut self, ui: &mut egui::Ui, game: &Game, selected: bool) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::new(166.0, 248.0), Sense::click());
        let painter = ui.painter();
        let fill = if response.hovered() { panel_soft() } else { panel() };
        painter.rect_filled(rect, 14.0_f32, fill);
        if selected {
            painter.rect_stroke(rect, 14.0_f32, Stroke::new(1.5_f32, accent()), egui::StrokeKind::Inside);
        } else {
            painter.rect_stroke(rect, 14.0_f32, Stroke::new(1.0_f32, line()), egui::StrokeKind::Inside);
        }
        let cover_rect = Rect::from_min_size(rect.min + egui::vec2(8.0, 8.0), Vec2::new(150.0, 184.0));
        let cover_url = game.cover_url().unwrap_or_default();
        if let Some(texture) = self.covers.texture(ui.ctx(), &cover_url, &game.name) {
            painter.image(
                texture.id(),
                cover_rect,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            painter.rect_filled(cover_rect, 10.0_f32, placeholder_color(&game.name));
            painter.text(
                cover_rect.center(),
                Align2::CENTER_CENTER,
                initials(&game.name),
                FontId::proportional(28.0),
                text_color(),
            );
        }
        let running = self.shared.snapshot().live.iter().any(|session| session.game.eq_ignore_ascii_case(&game.name));
        let status = if running { "● Playing now".to_string() } else { status_label(&game.status).to_string() };
        let stars = if game.rating > 0.0 { rating_stars(game.rating) } else { "unrated".into() };
        let hours = self.cache.tracked.get(&game.name).map(|stats| fmt_duration(stats.seconds, false)).unwrap_or_else(|| "no hours yet".into());
        let star = if game.favorite { "★ " } else { "" };
        painter.text(
            rect.min + egui::vec2(9.0, 198.0),
            Align2::LEFT_TOP,
            truncate(&format!("{star}{}", game.name), 19),
            FontId::proportional(13.0),
            text_color(),
        );
        painter.text(
            rect.min + egui::vec2(9.0, 216.0),
            Align2::LEFT_TOP,
            truncate(&format!("{status} · {stars}"), 21),
            FontId::proportional(10.0),
            if running { ok() } else { muted_color() },
        );
        painter.text(
            rect.min + egui::vec2(9.0, 232.0),
            Align2::LEFT_TOP,
            hours,
            FontId::proportional(10.0),
            muted_color(),
        );
        let mut tooltip = format!("{}\n{}", game.name, status_label(&game.status));
        if !game.genres.is_empty() {
            tooltip.push_str(&format!("\n{}", game.genres.join(", ")));
        }
        if !game.verdict.is_empty() {
            tooltip.push_str(&format!("\n“{}”", game.verdict));
        }
        if !game.review.is_empty() {
            tooltip.push_str(&format!("\n{}", truncate(&game.review, 280)));
        }
        response.on_hover_text(tooltip)
    }

    fn filtered_games(&self) -> Vec<Game> {
        let mut games = self.cache.games.clone();
        if let Some(list_id) = &self.shelf.list_id {
            if let Some(list) = self.cache.lists.iter().find(|list| &list.id == list_id) {
                let ids = list.entries.iter().map(|entry| entry.game_id.as_str()).collect::<std::collections::HashSet<_>>();
                games.retain(|game| ids.contains(game.id.as_str()));
            }
        }
        if let Some(status) = &self.shelf.status {
            games.retain(|game| &game.status == status);
        }
        if self.shelf.favorites {
            games.retain(|game| game.favorite);
        }
        let query = self.shelf.search.trim().to_lowercase();
        if !query.is_empty() {
            games.retain(|game| {
                game.name.to_lowercase().contains(&query)
                    || game.genres.iter().any(|genre| genre.to_lowercase().contains(&query))
                    || game.tags.iter().any(|tag| tag.to_lowercase().contains(&query))
                    || game.verdict.to_lowercase().contains(&query)
                    || game.review.to_lowercase().contains(&query)
            });
        }
        match self.shelf.sort {
            ShelfSort::Name => games.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            ShelfSort::Updated => games.sort_by(|a, b| b.updated.cmp(&a.updated)),
            ShelfSort::Rating => games.sort_by(|a, b| b.rating.partial_cmp(&a.rating).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.name.cmp(&b.name))),
            ShelfSort::Hours => games.sort_by(|a, b| {
                let a_hours = self.cache.tracked.get(&a.name).map(|stats| stats.seconds).unwrap_or(0);
                let b_hours = self.cache.tracked.get(&b.name).map(|stats| stats.seconds).unwrap_or(0);
                b_hours.cmp(&a_hours)
            }),
            ShelfSort::Released => games.sort_by(|a, b| b.released.cmp(&a.released)),
            ShelfSort::Status => games.sort_by(|a, b| status_order(&a.status).cmp(&status_order(&b.status)).then_with(|| a.name.cmp(&b.name))),
        }
        games
    }

    fn selected_game(&self) -> Option<Game> {
        self.shelf
            .selected
            .as_ref()
            .and_then(|id| self.cache.games.iter().find(|game| &game.id == id).cloned())
    }

    fn apply_shelf_action(&mut self, action: ShelfAction) {
        match action {
            ShelfAction::Edit(id) => {
                if let Some(game) = self.shared.library.get(&id) {
                    self.dialog = Some(Dialog::Game(GameEditor::new(Some(game))));
                }
            }
            ShelfAction::Log(name) => {
                self.dialog = Some(Dialog::Manual(ManualEditor::new(name)));
            }
            ShelfAction::SetStatus(id, status) => {
                self.shared.set_status(&id, &status);
            }
            ShelfAction::Remove(id) => {
                self.dialog = Some(Dialog::Confirm(crate::dialogs::ConfirmDialog::new(
                    "Remove this game from the shelf? Tracked sessions are kept.",
                    crate::dialogs::PendingDelete::Game(id),
                )));
            }
            ShelfAction::AddToList(list, game) => {
                self.shared.add_to_list(&list, &game);
            }
            ShelfAction::OpenPage(appid) => {
                let _ = open::that(crate::steamstore::store_page(&appid));
            }
            ShelfAction::CopyRecommendation(id) => {
                if let Some(game) = self.shared.library.get(&id) {
                    let mut text = format!("{} — {} on my Game Hours shelf", game.name, if game.rating > 0.0 { rating_stars(game.rating) } else { "unrated".into() });
                    if !game.verdict.is_empty() {
                        text.push_str(&format!("\nVerdict: {}", game.verdict));
                    }
                    if !game.review.is_empty() && !game.review_spoiler {
                        text.push_str(&format!("\n{}", truncate(&game.review, 600)));
                    }
                    if !game.steam_appid.is_empty() {
                        text.push_str(&format!("\n{}", crate::steamstore::store_page(&game.steam_appid)));
                    }
                    self.status_message = "Recommendation copied — paste it anywhere.".into();
                    self.clipboard = Some(text);
                }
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
        self.covers.poll(ctx);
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
            self.view = View::Dashboard;
            self.show_window(ctx);
        }
        self.ensure_fresh();
        self.top_panel(ctx);
        if !self.status_message.is_empty() {
            egui::TopBottomPanel::bottom("status")
                .frame(egui::Frame::NONE.fill(panel()).inner_margin(egui::Margin::symmetric(18, 6)))
                .show(ctx, |ui| {
                    ui.label(RichText::new(&self.status_message).color(muted_color()).size(11.0));
                });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(bg()).inner_margin(egui::Margin::symmetric(18, 12)))
            .show(ctx, |ui| match self.view {
                View::Dashboard => self.dashboard(ui),
                View::Shelf => self.shelf(ui),
            });
        if let Some(mut dialog) = self.dialog.take() {
            let keep = dialog.show(ctx, &self.shared, &mut self.covers);
            if keep {
                self.dialog = Some(dialog);
            }
        }
        if let Some(text) = self.clipboard.take() {
            ctx.copy_text(text);
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [bg().r() as f32 / 255.0, bg().g() as f32 / 255.0, bg().b() as f32 / 255.0, 1.0]
    }
}

fn draw_hours_chart(ui: &mut egui::Ui, period: &PeriodData, colors: &HashMap<String, Color32>) {
    let (response, painter) = ui.allocate_painter(Vec2::new(ui.available_width(), 240.0), Sense::hover());
    let rect = response.rect;
    painter.rect_filled(rect, 0.0_f32, panel());
    if period.total_seconds == 0 {
        painter.text(rect.center(), Align2::CENTER_CENTER, "No sessions in this period", FontId::proportional(12.0), muted_color());
        return;
    }
    let chart = Rect::from_min_max(egui::pos2(rect.left() + 44.0, rect.top() + 12.0), egui::pos2(rect.right() - 12.0, rect.bottom() - 28.0));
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
    painter.text(egui::pos2(rect.left() + 6.0, chart.top()), Align2::LEFT_TOP, format!("{max_hours:.1}h"), FontId::proportional(9.0), muted_color());
    painter.text(egui::pos2(rect.left() + 6.0, chart.bottom()), Align2::LEFT_BOTTOM, "0h", FontId::proportional(9.0), muted_color());
}

fn draw_game_chart(ui: &mut egui::Ui, period: &PeriodData, colors: &HashMap<String, Color32>) {
    let (response, painter) = ui.allocate_painter(Vec2::new(ui.available_width(), 240.0), Sense::hover());
    let rect = response.rect;
    painter.rect_filled(rect, 0.0_f32, panel());
    let rows = period.games.iter().filter(|game| game.seconds > 0).take(7).collect::<Vec<_>>();
    if rows.is_empty() {
        painter.text(rect.center(), Align2::CENTER_CENTER, "Nothing tracked yet", FontId::proportional(12.0), muted_color());
        return;
    }
    let max = rows.iter().map(|game| game.seconds).max().unwrap_or(1) as f32;
    let left = rect.left() + 104.0;
    let right = rect.right() - 60.0;
    let top = rect.top() + 14.0;
    let row_height = 26.0;
    for (index, game) in rows.iter().enumerate() {
        let y = top + index as f32 * row_height;
        painter.text(egui::pos2(rect.left() + 8.0, y), Align2::LEFT_TOP, truncate(&game.game, 15), FontId::proportional(10.0), text_color());
        let width = (game.seconds as f32 / max * (right - left)).max(5.0);
        painter.rect_filled(Rect::from_min_size(egui::pos2(left, y + 3.0), Vec2::new(right - left, 12.0)), 6.0, panel_soft());
        painter.rect_filled(Rect::from_min_size(egui::pos2(left, y + 3.0), Vec2::new(width, 12.0)), 6.0, colors.get(&game.game).copied().unwrap_or(accent()));
        painter.text(egui::pos2(right + 6.0, y), Align2::LEFT_TOP, fmt_hours_short(game.seconds), FontId::proportional(9.0), muted_color());
    }
}

pub fn _unused(_: GameTotal, _: &ShelfList, _: &ShelfStats, _: &Session) {}
