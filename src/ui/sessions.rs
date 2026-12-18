use super::posters::*;
use super::widgets::*;
use super::*;

use crate::aggregate::{period_bounds, PeriodKind};
use crate::timeutil::{local_midnight, next_local_midnight};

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

pub(super) fn action_width(ui: &Ui, label: &str) -> f32 {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SessionPeriod {
    All,
    Week,
    Month,
}

impl SessionPeriod {
    pub(super) const ALL: [SessionPeriod; 3] = [Self::All, Self::Week, Self::Month];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::All => "All dates",
            Self::Week => "This week",
            Self::Month => "This month",
        }
    }
}

/// One filter rule for the sessions ledger: the search text, the chosen game
/// and the date period all have to match.
pub(super) fn session_matches_filter(
    session: &Session,
    needle: &str,
    game: Option<&str>,
    period: SessionPeriod,
    today: NaiveDate,
) -> bool {
    if let Some(game) = game {
        if !session.game.eq_ignore_ascii_case(game) {
            return false;
        }
    }
    if !needle.is_empty() {
        let game_match = session.game.to_lowercase().contains(needle);
        let store_match = session_store(session).to_lowercase().contains(needle);
        if !game_match && !store_match {
            return false;
        }
    }
    match period {
        SessionPeriod::All => true,
        SessionPeriod::Week | SessionPeriod::Month => {
            let kind = if period == SessionPeriod::Week {
                PeriodKind::Weekly
            } else {
                PeriodKind::Monthly
            };
            let (start_day, end_day) = period_bounds(kind, today);
            let (Some(start), Some(end)) =
                (local_midnight(start_day), next_local_midnight(end_day))
            else {
                return false;
            };
            let (Some(session_start), Some(session_end)) = (session.start_dt(), session.end_dt())
            else {
                return false;
            };
            session_start < end && session_end > start
        }
    }
}

/// Distinct game names in the ledger, sorted for the filter list.
pub(super) fn session_games(sessions: &[Session]) -> Vec<String> {
    let mut games: Vec<String> = Vec::new();
    for session in sessions {
        let name = session.game.trim();
        if name.is_empty() {
            continue;
        }
        if !games
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(name))
        {
            games.push(name.to_string());
        }
    }
    games.sort_by_key(|name| name.to_lowercase());
    games
}

/// Widths for the two filter boxes inside the sessions card. They always fit
/// the card at 640 with the gap between them.
pub(super) fn session_filter_widths(available: f32) -> (f32, f32) {
    let gap = GAP_SM;
    let usable = (available - gap).max(180.0);
    let period_w = (usable * 0.45).clamp(112.0, 150.0);
    let game_w = (usable - period_w).clamp(96.0, 260.0);
    (game_w, period_w)
}

pub(super) const COMPACT_ROW_H: f32 = 72.0;

pub(super) struct CompactMetrics {
    pub poster: Rect,
    pub text_left: f32,
    pub text_width: f32,
    pub actions: Rect,
}

/// Fixed places in the compact row: poster, text column and action pair never
/// overlap, even in the card at the 640 px minimum window.
pub(super) fn compact_row_metrics(row: Rect) -> CompactMetrics {
    let poster = Rect::from_min_size(
        egui::pos2(row.left(), row.top() + 12.0),
        Vec2::new(32.0, 48.0),
    );
    let text_left = poster.right() + GAP_SM;
    let actions = Rect::from_min_size(
        egui::pos2(row.right() - COL_ACTIONS, row.center().y - ACTION_H * 0.5),
        Vec2::new(COL_ACTIONS, ACTION_H),
    );
    let text_width = (actions.left() - GAP_SM - text_left).max(0.0);
    CompactMetrics {
        poster,
        text_left,
        text_width,
        actions,
    }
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

/// One session at 640: the poster and name on the top line, the store badge
/// under it, then start and played time, and the two actions on the right.
/// Text stays clipped inside its own column, so it never runs over a pill.
pub(super) fn session_row_compact(
    ui: &mut Ui,
    session: &Session,
    covers: &mut CoverCache,
    root: &std::path::Path,
) -> Option<RowAction> {
    let width = ui.available_width();
    let (row_rect, row_response) =
        ui.allocate_exact_size(Vec2::new(width, COMPACT_ROW_H), Sense::hover());
    if row_response.hovered() {
        ui.painter()
            .rect_filled(row_rect, RADIUS - 2.0, with_alpha(panel_soft(), 90));
    }
    let metrics = compact_row_metrics(row_rect);
    let poster_rect = metrics.poster;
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
    let text_rect = Rect::from_min_size(
        egui::pos2(metrics.text_left, row_rect.top() + 6.0),
        Vec2::new(metrics.text_width, COMPACT_ROW_H - 10.0),
    );
    let text_clip = ui.clip_rect().intersect(text_rect);
    let name_font = poster_title_font(ui, &session.game, metrics.text_width);
    let name = fit_text(ui, &session.game, &name_font, metrics.text_width);
    ui.painter().with_clip_rect(text_clip).text(
        egui::pos2(metrics.text_left, row_rect.top() + 17.0),
        Align2::LEFT_CENTER,
        name,
        name_font,
        text_color(),
    );
    let badge_rect = Rect::from_min_size(
        egui::pos2(metrics.text_left, row_rect.top() + 26.0),
        Vec2::new(metrics.text_width, 18.0),
    );
    let mut meta = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(badge_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    meta.set_clip_rect(ui.clip_rect().intersect(badge_rect));
    badge(&mut meta, &session_store(session));
    let started_text = parse_iso(&session.start)
        .map(|moment| local_naive(moment).format("%b %d · %H:%M").to_string())
        .unwrap_or_default();
    let duration_text = fmt_duration(session.duration, false);
    let duration_font = mono_semibold(9.0);
    let duration_w = ui
        .painter()
        .layout_no_wrap(duration_text.clone(), duration_font.clone(), text_color())
        .size()
        .x;
    let started_max = (metrics.text_width - duration_w - GAP_SM).max(20.0);
    let started_font = mono(8.5);
    let started = fit_text(ui, &started_text, &started_font, started_max);
    let line_y = row_rect.top() + 55.0;
    let painter = ui.painter().with_clip_rect(text_clip);
    painter.text(
        egui::pos2(metrics.text_left, line_y),
        Align2::LEFT_CENTER,
        started,
        started_font,
        muted_color(),
    );
    painter.text(
        egui::pos2(metrics.text_left + metrics.text_width, line_y),
        Align2::RIGHT_CENTER,
        duration_text,
        duration_font,
        text_color(),
    );
    let mut action = None;
    let mut actions = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(metrics.actions)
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
        let games = session_games(&self.cache.all);
        let mut game_filter = self.session_game.clone();
        if let Some(selected) = &game_filter {
            if !games.iter().any(|game| game.eq_ignore_ascii_case(selected)) {
                game_filter = None;
                self.session_game = None;
            }
        }
        let needle = self.search.trim().to_lowercase();
        let period = self.session_period;
        let today = local_date(utcnow());
        let filtered = self
            .cache
            .all
            .iter()
            .filter(|session| {
                session_matches_filter(session, &needle, game_filter.as_deref(), period, today)
            })
            .collect::<Vec<_>>();
        let total_seconds = filtered.iter().map(|session| session.duration).sum::<i64>();
        let filters_active =
            !self.search.is_empty() || game_filter.is_some() || period != SessionPeriod::All;
        let mut action = None;
        let mut chosen_game: Option<Option<String>> = None;
        let mut chosen_period: Option<SessionPeriod> = None;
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
                    ui.add_space(GAP_SM);
                    let (game_w, period_w) = session_filter_widths(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP_SM;
                        let game_label = game_filter.clone().unwrap_or_else(|| "All games".into());
                        egui::ComboBox::from_id_salt("sessions-game-filter")
                            .width(game_w)
                            .selected_text(
                                RichText::new(truncate(&game_label, 24))
                                    .font(FontId::proportional(10.5)),
                            )
                            .show_ui(ui, |ui| {
                                let mut pick: Option<Option<String>> = None;
                                if ui
                                    .selectable_label(game_filter.is_none(), "All games")
                                    .clicked()
                                {
                                    pick = Some(None);
                                }
                                for game in &games {
                                    if pick.is_some() {
                                        break;
                                    }
                                    let selected = game_filter
                                        .as_deref()
                                        .map(|chosen| chosen.eq_ignore_ascii_case(game))
                                        .unwrap_or(false);
                                    if ui.selectable_label(selected, game).clicked() {
                                        pick = Some(Some(game.clone()));
                                    }
                                }
                                if pick.is_some() {
                                    chosen_game = pick;
                                }
                            });
                        egui::ComboBox::from_id_salt("sessions-period-filter")
                            .width(period_w)
                            .selected_text(
                                RichText::new(period.label()).font(FontId::proportional(10.5)),
                            )
                            .show_ui(ui, |ui| {
                                for option in SessionPeriod::ALL {
                                    if ui
                                        .selectable_label(period == option, option.label())
                                        .clicked()
                                    {
                                        chosen_period = Some(option);
                                    }
                                }
                            });
                    });
                    ui.add_space(GAP_MD);
                    if filtered.is_empty() {
                        let note = if filters_active {
                            "No session matches these filters."
                        } else {
                            "Start a game — it is recorded automatically."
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
        if let Some(pick) = chosen_game {
            self.session_game = pick;
        }
        if let Some(pick) = chosen_period {
            self.session_period = pick;
        }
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
