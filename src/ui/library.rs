use super::posters::*;
use super::sessions::{icon_action, text_action};
use super::widgets::*;
use super::*;

pub(super) const LIB_ROW_H: f32 = 64.0;
const LIB_ACTION_W: f32 = 288.0;
const LIB_POSTER_W: f32 = 32.0;
const LIB_POSTER_H: f32 = 48.0;
const LIB_POSTER_TOP: f32 = 8.0;

pub(super) struct LibraryRowMetrics {
    pub poster: Rect,
    pub text_left: f32,
    pub name_max: f32,
    pub badge: Rect,
    pub switch: Rect,
}

/// Fixed places in a Library row: poster, text column, store badge and the
/// track switch never overlap, even in the card at the 640 px minimum window.
pub(super) fn library_row_metrics(rect: Rect, wide: bool) -> LibraryRowMetrics {
    let poster = Rect::from_min_size(
        egui::pos2(rect.left(), rect.top() + LIB_POSTER_TOP),
        Vec2::new(LIB_POSTER_W, LIB_POSTER_H),
    );
    let text_left = poster.right() + GAP_SM;
    let text_right = if wide {
        rect.right() - 56.0 - GAP_MD - LIB_ACTION_W
    } else {
        rect.right() - 56.0 - GAP_MD
    };
    let badge_w = 140.0;
    let name_max = (text_right - text_left - badge_w - GAP_SM).clamp(60.0, 300.0);
    let badge = Rect::from_min_size(
        egui::pos2(text_left + name_max + GAP_SM, rect.top() + 12.0),
        Vec2::new(badge_w, 24.0),
    );
    let switch = Rect::from_min_size(
        egui::pos2(rect.right() - 56.0, rect.top()),
        Vec2::new(56.0, LIB_ROW_H),
    );
    LibraryRowMetrics {
        poster,
        text_left,
        name_max,
        badge,
        switch,
    }
}

pub(super) enum LibraryAction {
    None,
    Toggle(bool),
    Rename,
    UseSuggestion(String),
    Ignore,
    Delete,
}

/// One Library row view: the scanned game plus the real Steam match to offer
/// as "did you mean" when its cover lookup found nothing.
pub(super) struct LibraryEntry<'a> {
    pub game: &'a crate::scan::ScannedGame,
    pub suggestion: Option<(String, String)>,
}

pub(super) fn library_row(
    ui: &mut Ui,
    entry: &LibraryEntry,
    running: bool,
    tracked: &mut bool,
    poster: Option<&egui::TextureHandle>,
    icon: Option<&egui::TextureHandle>,
) -> LibraryAction {
    let game = entry.game;
    let mut action = LibraryAction::None;
    let wide = ui.available_width() >= 840.0;
    let row_h = if wide { LIB_ROW_H } else { LIB_ROW_H + 34.0 };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::hover());
    // Painted on fixed lines: name over location, so both rows of every entry
    // share one baseline and one left edge.
    let metrics = library_row_metrics(rect, wide);
    if ui.is_rect_visible(metrics.poster) {
        match poster {
            Some(texture) => {
                let uv = crop_uv(texture, metrics.poster.width() / metrics.poster.height());
                ui.painter()
                    .image(texture.id(), metrics.poster, uv, Color32::WHITE);
                ui.painter().rect_stroke(
                    metrics.poster,
                    GAP_XS,
                    Stroke::new(1.0_f32, line()),
                    StrokeKind::Inside,
                );
            }
            None => placeholder_with_icon(
                ui,
                metrics.poster,
                &game.name,
                metrics.poster.height(),
                icon,
            ),
        }
    }
    let text_left = metrics.text_left;
    let name_font = display_font(13.0);
    // One name column for every row, so every store badge starts at the same
    // x and the badges read down a clean line.
    let name = fit_text(ui, &game.name, &name_font, metrics.name_max);
    ui.painter().text(
        egui::pos2(text_left, rect.top() + 24.0),
        Align2::LEFT_CENTER,
        name,
        name_font,
        text_color(),
    );
    let mut badge_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(metrics.badge)
            .layout(Layout::left_to_right(Align::Center)),
    );
    badge(&mut badge_ui, &game.store);
    let note = if running {
        format!("RUNNING NOW · {} · {}", game.source, game.install_dir)
    } else {
        format!("{} · {}", game.source, game.install_dir)
    };
    let note_font = mono(10.0);
    let note_right = if wide {
        metrics.badge.right() + GAP_SM
    } else {
        rect.right() - 56.0 - GAP_MD
    };
    let note = fit_text(ui, &note, &note_font, note_right - text_left);
    let mut suggestion_shown = false;
    if poster.is_none() {
        if let Some((suggested, appid)) = &entry.suggestion {
            let label = format!("Did you mean {suggested}?");
            let max_w = (note_right - text_left).max(40.0);
            let shown = fit_text(ui, &label, &note_font, max_w);
            let text_w = ui
                .painter()
                .layout_no_wrap(shown.clone(), note_font.clone(), accent())
                .size()
                .x;
            let hit = Rect::from_min_size(
                egui::pos2(text_left, rect.top() + 38.0),
                Vec2::new(text_w.max(16.0), 16.0),
            );
            let response = ui.interact(
                hit,
                ui.make_persistent_id(("did-you-mean", &game.name, &game.install_dir)),
                Sense::click(),
            );
            response.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    ui.is_enabled(),
                    format!("Use suggested name {suggested} (Steam app {appid})"),
                )
            });
            let active = response.hovered() || response.has_focus();
            ui.painter().text(
                egui::pos2(text_left, hit.center().y),
                Align2::LEFT_CENTER,
                shown,
                note_font.clone(),
                if active { text_color() } else { accent() },
            );
            if active {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if response.clicked() || crate::ui_theme::activated(ui, &response) {
                action = LibraryAction::UseSuggestion(suggested.clone());
            }
            response.on_hover_text(format!("Steam app {appid}"));
            suggestion_shown = true;
        }
    }
    if !suggestion_shown {
        ui.painter().text(
            egui::pos2(text_left, rect.top() + 46.0),
            Align2::LEFT_CENTER,
            note,
            note_font,
            faint_color(),
        );
    }
    let mut switch_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(metrics.switch)
            .layout(Layout::right_to_left(Align::Center)),
    );
    if switch(&mut switch_ui, &format!("Track {}", game.name), tracked).changed() {
        action = LibraryAction::Toggle(*tracked);
    }
    // One "This is not a game" button and a Delete from library action on
    // every app row. On a narrow window they sit on their own line.
    let actions_rect = if wide {
        Rect::from_min_size(
            egui::pos2(
                rect.right() - 56.0 - GAP_MD - LIB_ACTION_W,
                rect.top() + 20.0,
            ),
            Vec2::new(LIB_ACTION_W, 24.0),
        )
    } else {
        // Both labels use the full row width at 640, so the pair never runs
        // past the left edge of the card.
        Rect::from_min_size(
            egui::pos2(rect.left(), rect.top() + LIB_ROW_H),
            Vec2::new(rect.width().max(120.0), 28.0),
        )
    };
    let mut actions_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(actions_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    actions_ui.spacing_mut().item_spacing.x = GAP_SM;
    if text_action(
        &mut actions_ui,
        "trash",
        "DELETE FROM LIBRARY",
        "DELETE FROM LIBRARY",
        crate::ui_theme::bad(),
    ) {
        action = LibraryAction::Delete;
    }
    if text_action(
        &mut actions_ui,
        "eye-off",
        "THIS IS NOT A GAME",
        "THIS IS NOT A GAME",
        muted_color(),
    ) {
        action = LibraryAction::Ignore;
    }
    if icon_action(
        &mut actions_ui,
        "edit-02",
        &format!("RENAME GAME: {}", game.name),
        muted_color(),
    ) {
        action = LibraryAction::Rename;
    }
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), rect.bottom()),
            egui::pos2(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0_f32, with_alpha(line(), 110)),
    );
    action
}

impl GameHoursApp {
    // ---------------------------------------------------------------- library

    pub(super) fn library(&mut self, ui: &mut Ui) {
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
        let snapshot = self.shared.snapshot();
        let live = snapshot.live;
        let detected = snapshot.detected;
        let needle = self.scan_search.trim().to_lowercase();
        let visible = state
            .results
            .iter()
            .filter(|game| {
                !config.is_app_ignored(&game.name, &game.exe_path, &game.install_dir)
                    && !config.is_app_removed(&game.name, &game.exe_path, &game.install_dir)
            })
            .collect::<Vec<_>>();
        let filtered = visible
            .iter()
            .copied()
            .filter(|game| {
                needle.is_empty()
                    || game.name.to_lowercase().contains(&needle)
                    || game.store.to_lowercase().contains(&needle)
                    || game.source.to_lowercase().contains(&needle)
                    || game.install_dir.to_lowercase().contains(&needle)
            })
            .collect::<Vec<_>>();
        let tracked_count = visible
            .iter()
            .filter(|game| crate::scan::is_tracked(game, &config, &manual, &detected))
            .count();
        let mut toggle: Option<(crate::scan::ScannedGame, bool)> = None;
        let mut ignore: Option<crate::scan::ScannedGame> = None;
        let mut delete: Option<crate::scan::ScannedGame> = None;
        let mut rename: Option<crate::scan::ScannedGame> = None;
        let mut use_suggestion: Option<(crate::scan::ScannedGame, String)> = None;
        let mut rescan = false;
        let mut add_game = false;
        let mut clear_search = false;
        egui::ScrollArea::vertical()
            .id_salt("library-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(page_content_width(ui.ctx().content_rect().width()));
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        section_icon(ui, "library", "Found games");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let scan_failed = state.status.starts_with("Scan failed");
                            ui.label(mono_label(
                                if state.scanning || scan_failed {
                                    state.status.clone()
                                } else {
                                    format!(
                                        "{} FOUND · {} TRACKED",
                                        visible.len(),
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
                            "radar-01",
                            "Scanning this PC…",
                            "Checking Steam, Epic, GOG, Xbox, Ubisoft, EA, installed apps and game folders.",
                        );
                    } else if filtered.is_empty() {
                        let note = if state.results.is_empty() {
                            if state.status.starts_with("Scan failed") {
                                "The scan could not start. Click Rescan."
                            } else {
                                "No games found yet — click Rescan."
                            }
                        } else {
                            "Try a different search."
                        };
                        empty_state(ui, "search-01", "No games found", note);
                        ui.vertical_centered(|ui| {
                            ui.horizontal(|ui| {
                                if state.results.is_empty() {
                                    if primary_button(ui, "Rescan").clicked() {
                                        rescan = true;
                                    }
                                    if secondary_button(ui, "Add game").clicked() {
                                        add_game = true;
                                    }
                                } else if secondary_button(ui, "Clear search").clicked() {
                                    clear_search = true;
                                }
                            });
                        });
                    } else {
                        for scan_game in filtered {
                            let mut tracked =
                                crate::scan::is_tracked(scan_game, &config, &manual, &detected);
                            let game = scan_game;
                            let running =
                                crate::scan::is_running_now(game, &live, &detected);
                            let poster = self.library_poster(ui.ctx(), game);
                            let icon = self.library_icon(ui.ctx(), game);
                            let suggestion = self.shared.cover_suggestion(&game.name);
                            let entry = LibraryEntry { game, suggestion };
                            let game = &entry;
                            match library_row(
                                ui,
                                game,
                                running,
                                &mut tracked,
                                poster.as_ref(),
                                icon.as_ref(),
                            ) {
                                LibraryAction::Toggle(on) => {
                                    toggle = Some((scan_game.clone(), on))
                                }
                                LibraryAction::Rename => rename = Some(scan_game.clone()),
                                LibraryAction::UseSuggestion(name) => {
                                    use_suggestion = Some((scan_game.clone(), name))
                                }
                                LibraryAction::Ignore => ignore = Some(scan_game.clone()),
                                LibraryAction::Delete => delete = Some(scan_game.clone()),
                                LibraryAction::None => {}
                            }
                        }
                    }
                });
                ui.add_space(GAP_LG);
            });
        if rescan {
            self.scan_started = true;
            self.shared.start_scan();
            self.status_message = "Scanning for games…".into();
        }
        if add_game {
            self.dialog = Some(Dialog::Track(TrackProcess::new(
                self.shared.config().game_folders,
            )));
        }
        if clear_search {
            self.scan_search.clear();
        }
        if let Some((game, on)) = toggle {
            self.shared.set_game_tracking(&game, on);
            self.status_message = format!(
                "{} is now {}",
                game.name,
                if on { "tracked" } else { "not tracked" }
            );
        }
        if let Some(game) = ignore {
            self.shared
                .mark_not_a_game(&game.name, &game.exe_path, &game.install_dir);
            self.status_message = format!("{} is marked not a game — undo in Settings", game.name);
        }
        if let Some(game) = delete {
            self.dialog = Some(Dialog::Confirm(ConfirmDialog::new(
                format!(
                    "Delete {} and all of its sessions for good? This cannot be undone.",
                    game.name
                ),
                PendingDelete::App {
                    name: game.name.clone(),
                    exe_path: game.exe_path.clone(),
                    install_dir: game.install_dir.clone(),
                },
            )));
        }
        if let Some(game) = rename {
            self.dialog = Some(Dialog::RenameLibrary(LibraryRenameDialog::new(game)));
        }
        if let Some((game, name)) = use_suggestion {
            match self.shared.rename_library_game(&game, &name) {
                Ok(_) => self.status_message = format!("Renamed to {name}. Looking up its cover."),
                Err(err) => self.status_message = err,
            }
        }
    }
}
