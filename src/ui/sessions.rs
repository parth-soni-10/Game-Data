use super::posters::*;
use super::widgets::*;
use super::*;

pub(super) const ROW_H: f32 = 48.0;

// -------------------------------------------------------------- table layout

pub(super) const COL_STORE: f32 = 96.0;

pub(super) const COL_STARTED: f32 = 132.0;

pub(super) const COL_HOURS: f32 = 88.0;

pub(super) const COL_ACTIONS: f32 = 164.0;

const ACTION_H: f32 = 26.0;
const ACTION_FONT_SIZE: f32 = 10.0;

/// Below this table width the compact row is used, so the five fixed columns
/// and the action pair never overflow.
pub(super) const TABLE_BREAKPOINT: f32 =
    180.0 + COL_STORE + COL_STARTED + COL_HOURS + COL_ACTIONS + GAP_SM * 4.0;

fn action_width(ui: &Ui, label: &str) -> f32 {
    let font = FontId::new(ACTION_FONT_SIZE, egui::FontFamily::Proportional);
    let text_w = ui
        .painter()
        .layout_no_wrap(label.to_string(), font, text_color())
        .size()
        .x;
    text_w + 16.0 + 5.0 + 20.0
}

/// Width of both session action pills and the gap between them.
#[cfg(test)]
pub(super) fn actions_width(ui: &Ui) -> f32 {
    action_width(ui, "DELETE") + GAP_SM + action_width(ui, "EDIT")
}

pub(super) enum RowAction {
    Edit(Session),
    Delete(Session),
}

/// A fixed-width column. `allocate_ui_with_layout` shrinks to its content, so
/// the table builds every cell on an exact rect instead.
pub(super) fn column_ui(
    ui: &mut Ui,
    width: f32,
    height: f32,
    layout: Layout,
    add: impl FnOnce(&mut Ui),
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    child.set_clip_rect(ui.clip_rect().intersect(rect));
    add(&mut child);
}

pub(super) fn table_columns(total: f32) -> [f32; 5] {
    let game =
        (total - COL_STORE - COL_STARTED - COL_HOURS - COL_ACTIONS - GAP_SM * 4.0).max(180.0);
    [game, COL_STORE, COL_STARTED, COL_HOURS, COL_ACTIONS]
}

pub(super) fn table_header(ui: &mut Ui) {
    let width = ui.available_width();
    if width < TABLE_BREAKPOINT {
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

pub(super) fn session_row(
    ui: &mut Ui,
    session: &Session,
    covers: &mut CoverCache,
    root: &std::path::Path,
) -> Option<RowAction> {
    let width = ui.available_width();
    if width < TABLE_BREAKPOINT {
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
                if text_action(ui, "trash", "DELETE", crate::ui_theme::bad()) {
                    action = Some(RowAction::Delete(session.clone()));
                }
                ui.add_space(GAP_SM);
                if text_action(ui, "edit-02", "EDIT", muted_color()) {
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
pub(super) fn session_row_compact(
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
    let actions_w = COL_ACTIONS;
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
        egui::pos2(
            row_rect.right() - actions_w,
            row_rect.center().y - ACTION_H * 0.5,
        ),
        Vec2::new(actions_w, ACTION_H),
    );
    let mut actions = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(actions_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    if text_action(&mut actions, "trash", "DELETE", crate::ui_theme::bad()) {
        action = Some(RowAction::Delete(session.clone()));
    }
    actions.add_space(GAP_SM);
    if text_action(&mut actions, "edit-02", "EDIT", muted_color()) {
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

pub(super) fn text_action(ui: &mut Ui, icon_name: &str, label: &str, color: Color32) -> bool {
    let font = FontId::new(ACTION_FONT_SIZE, egui::FontFamily::Proportional);
    let width = action_width(ui, label);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ACTION_H), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let active = response.hovered() || response.has_focus();
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect(
            rect,
            ACTION_H * 0.5,
            if active { hover_bg() } else { panel() },
            Stroke::new(
                1.0_f32,
                if response.has_focus() {
                    accent()
                } else if active {
                    with_alpha(line(), 255)
                } else {
                    line()
                },
            ),
            StrokeKind::Inside,
        );
        paint_icon(
            ui,
            Rect::from_center_size(
                egui::pos2(rect.left() + 14.0, rect.center().y),
                Vec2::splat(12.0),
            ),
            icon_name,
            if active { text_color() } else { color },
        );
        painter.text(
            egui::pos2(rect.left() + 25.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            if active { text_color() } else { color },
        );
    }
    response.clicked() || crate::ui_theme::activated(ui, &response)
}

pub(super) fn session_range(session: &Session) -> String {
    let start = parse_iso(&session.start)
        .map(|moment| local_naive(moment).format("%b %d %H:%M").to_string())
        .unwrap_or_default();
    let end = parse_iso(&session.end)
        .map(|moment| local_naive(moment).format("%H:%M").to_string())
        .unwrap_or_default();
    format!("{start}–{end}")
}

impl GameHoursApp {
    // --------------------------------------------------------------- sessions

    pub(super) fn sessions(&mut self, ui: &mut Ui) {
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
                        section_icon(ui, "list-view", "Session ledger");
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
                        empty_state(ui, "search-01", "No sessions found", note);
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
