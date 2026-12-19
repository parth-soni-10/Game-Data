use super::sessions::text_action;
use super::widgets::*;
use super::*;

pub(super) const LIB_ROW_H: f32 = 64.0;
const LIB_ACTION_W: f32 = 252.0;

pub(super) enum LibraryAction {
    None,
    Toggle(bool),
    Ignore,
    Delete,
}

pub(super) fn library_row(
    ui: &mut Ui,
    game: &crate::scan::ScannedGame,
    tracked: &mut bool,
) -> LibraryAction {
    let mut action = LibraryAction::None;
    let wide = ui.available_width() >= 840.0;
    let row_h = if wide { LIB_ROW_H } else { LIB_ROW_H + 34.0 };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::hover());
    // Painted on fixed lines: name over location, so both rows of every entry
    // share one baseline and one left edge.
    let text_right = if wide {
        rect.right() - 56.0 - GAP_MD - LIB_ACTION_W
    } else {
        rect.right() - 56.0 - GAP_MD
    };
    let name_font = display_font(13.0);
    // One name column for every row, so every store badge starts at the same
    // x and the badges read down a clean line.
    let name_max = (text_right - rect.left() - 200.0).clamp(110.0, 300.0);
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
        crate::ui_theme::bad(),
    ) {
        action = LibraryAction::Delete;
    }
    if text_action(
        &mut actions_ui,
        "eye-off",
        "THIS IS NOT A GAME",
        muted_color(),
    ) {
        action = LibraryAction::Ignore;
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
        let detected = self.shared.snapshot().detected;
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
                        for game in filtered {
                            let mut tracked =
                                crate::scan::is_tracked(game, &config, &manual, &detected);
                            match library_row(ui, game, &mut tracked) {
                                LibraryAction::Toggle(on) => toggle = Some((game.clone(), on)),
                                LibraryAction::Ignore => ignore = Some(game.clone()),
                                LibraryAction::Delete => delete = Some(game.clone()),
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
    }
}
