use super::widgets::*;
use super::*;

pub(super) const LIB_ROW_H: f32 = 64.0;

pub(super) fn library_row(
    ui: &mut Ui,
    game: &crate::scan::ScannedGame,
    tracked: &mut bool,
) -> bool {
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
}
