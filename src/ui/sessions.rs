use super::posters::*;
use super::widgets::*;
use super::*;

use std::collections::BTreeMap;

use crate::aggregate::{period_bounds, PeriodKind};
use crate::timeutil::{local_midnight, next_local_midnight};

pub(super) const ROW_H: f32 = 48.0;

/// Rows drawn in one page. The rest stay one click away on Load more, so a
/// ledger with thousands of sessions stays fast.
pub(super) const SESSION_PAGE_SIZE: usize = 100;

pub(super) fn next_session_limit(current: usize) -> usize {
    current.saturating_add(SESSION_PAGE_SIZE)
}

// -------------------------------------------------------------- table layout

pub(super) const COL_STORE: f32 = 96.0;

pub(super) const COL_STARTED: f32 = 132.0;

pub(super) const COL_HOURS: f32 = 88.0;

/// Minimum space for the two action pills. Their measured width can reserve
/// more; the pills are always right-aligned inside this column.
pub(super) const COL_ACTIONS: f32 = 164.0;

/// Minimum game column width before the table layout is used. Below this the
/// compact row gives the name, store and times the full card width.
pub(super) const COL_GAME_MIN: f32 = 240.0;

pub(super) const ACTION_H: f32 = 26.0;
const ACTION_FONT_SIZE: f32 = 11.0;
/// Same idle gap as `shared::extras::SPLIT_GAP_SECONDS` (15 minutes).
const SPLIT_GAP: i64 = 900;

/// True when a session holds two or more recorded spans with an idle gap of
/// at least 15 minutes, so "Split at idle gap" can do something.
pub(super) fn session_has_idle_gap(session: &Session) -> bool {
    let Some(spans) = session.segment_spans() else {
        return false;
    };
    spans
        .windows(2)
        .any(|pair| (pair[1].0 - pair[0].1).num_seconds() >= SPLIT_GAP)
}

/// Sessions of one game that can be merged in the one-click merge panel.
pub(super) fn mergeable_games(sessions: &[Session]) -> Vec<(String, usize)> {
    rename_game_options(sessions)
        .into_iter()
        .filter(|(_, count)| *count >= 2)
        .collect()
}

/// Stable key for one session pick in the merge panel.
pub(super) fn merge_pair_key(game: &str) -> String {
    game.trim().to_lowercase()
}

/// Short label for one session in the merge dropdowns.
pub(super) fn merge_option_label(session: &Session) -> String {
    format!(
        "{} · {}",
        session_range(session),
        fmt_duration(session.duration, false)
    )
}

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
pub(super) fn actions_width(ui: &Ui) -> f32 {
    action_width(ui, "DELETE") + GAP_SM + action_width(ui, "EDIT")
}

/// Space reserved for the action column: the measured pills plus a little
/// slack, and never below `COL_ACTIONS`.
pub(super) fn table_actions_width(ui: &Ui) -> f32 {
    (actions_width(ui) + GAP_XS).ceil().max(COL_ACTIONS)
}

/// Table width at which the game column reaches `COL_GAME_MIN`.
pub(super) fn table_breakpoint(actions_col: f32) -> f32 {
    let actions = actions_col.max(COL_ACTIONS);
    COL_GAME_MIN + COL_STORE + COL_STARTED + COL_HOURS + actions + GAP_SM * 4.0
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SessionSort {
    Newest,
    Oldest,
    Longest,
    GameAZ,
}

impl SessionSort {
    pub(super) const ALL: [SessionSort; 4] =
        [Self::Newest, Self::Oldest, Self::Longest, Self::GameAZ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Newest => "Newest first",
            Self::Oldest => "Oldest first",
            Self::Longest => "Longest",
            Self::GameAZ => "Game A to Z",
        }
    }
}

/// Sort the filtered ledger. Ties fall back to later start, then session id,
/// so the order stays stable between frames.
pub(super) fn sort_sessions(sessions: &mut [&Session], sort: SessionSort) {
    sessions.sort_by(|a, b| match sort {
        SessionSort::Newest => b.start.cmp(&a.start).then_with(|| b.id.cmp(&a.id)),
        SessionSort::Oldest => a.start.cmp(&b.start).then_with(|| a.id.cmp(&b.id)),
        SessionSort::Longest => b
            .duration
            .cmp(&a.duration)
            .then_with(|| b.start.cmp(&a.start))
            .then_with(|| b.id.cmp(&a.id)),
        SessionSort::GameAZ => a
            .game
            .to_lowercase()
            .cmp(&b.game.to_lowercase())
            .then_with(|| a.game.cmp(&b.game))
            .then_with(|| b.start.cmp(&a.start))
            .then_with(|| b.id.cmp(&a.id)),
    });
}

/// Exact game names in the ledger with their session counts, sorted A to Z.
pub(super) fn rename_game_options(sessions: &[Session]) -> Vec<(String, usize)> {
    let mut options: Vec<(String, usize)> = Vec::new();
    for session in sessions {
        if session.deleted {
            continue;
        }
        let name = session.game.trim();
        if name.is_empty() {
            continue;
        }
        if let Some(entry) = options.iter_mut().find(|(game, _)| game == name) {
            entry.1 += 1;
        } else {
            options.push((name.to_string(), 1));
        }
    }
    options.sort_by(|a, b| {
        a.0.to_lowercase()
            .cmp(&b.0.to_lowercase())
            .then_with(|| a.0.cmp(&b.0))
    });
    options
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

/// The game a filtered sessions view is focused on: the exact game filter,
/// or a search text that names one game exactly (as a poster tile click does).
pub(super) fn focused_game<'a>(
    game_filter: Option<&str>,
    needle: &str,
    games: &'a [String],
) -> Option<&'a str> {
    if let Some(chosen) = game_filter {
        return games
            .iter()
            .find(|game| game.eq_ignore_ascii_case(chosen))
            .map(String::as_str);
    }
    let needle = needle.trim();
    if needle.is_empty() {
        return None;
    }
    games
        .iter()
        .find(|game| game.eq_ignore_ascii_case(needle))
        .map(String::as_str)
}

fn overlap_seconds(
    session: &Session,
    start: chrono::DateTime<chrono::Utc>,
    end: chrono::DateTime<chrono::Utc>,
) -> i64 {
    let (Some(session_start), Some(session_end)) = (session.start_dt(), session.end_dt()) else {
        return 0;
    };
    let from = session_start.max(start);
    let to = session_end.min(end);
    (to - from).num_seconds().max(0)
}

/// Compact at-a-glance numbers for one game at the top of the Sessions view.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct GameSummary {
    pub game: String,
    pub total_seconds: i64,
    pub week_seconds: i64,
    pub month_seconds: i64,
    pub last_played: Option<String>,
    pub sessions: usize,
}

pub(super) fn game_summary(game: &str, sessions: &[Session], today: NaiveDate) -> GameSummary {
    let matching = sessions
        .iter()
        .filter(|session| !session.deleted && session.game.eq_ignore_ascii_case(game))
        .collect::<Vec<_>>();
    let total_seconds = matching
        .iter()
        .map(|session| session.duration.max(0))
        .sum::<i64>();
    let bounds = |kind: PeriodKind| {
        let (start_day, end_day) = period_bounds(kind, today);
        match (local_midnight(start_day), next_local_midnight(end_day)) {
            (Some(start), Some(end)) => Some((start, end)),
            _ => None,
        }
    };
    let week = bounds(PeriodKind::Weekly);
    let month = bounds(PeriodKind::Monthly);
    let week_seconds = week
        .map(|(start, end)| {
            matching
                .iter()
                .map(|session| overlap_seconds(session, start, end))
                .sum::<i64>()
        })
        .unwrap_or(0);
    let month_seconds = month
        .map(|(start, end)| {
            matching
                .iter()
                .map(|session| overlap_seconds(session, start, end))
                .sum::<i64>()
        })
        .unwrap_or(0);
    let last_played = matching
        .iter()
        .filter_map(|session| session.end_dt())
        .max()
        .map(|moment| local_naive(moment).format("%b %d, %Y · %H:%M").to_string());
    GameSummary {
        game: game.to_string(),
        total_seconds,
        week_seconds,
        month_seconds,
        last_played,
        sessions: matching.len(),
    }
}

fn save_playtime_display(save: &crate::save_playtime::SavePlaytime) -> (String, String) {
    match save {
        crate::save_playtime::SavePlaytime::Checked { seconds, source } => (
            fmt_duration(*seconds, false),
            format!("In-game save read from {source}"),
        ),
        crate::save_playtime::SavePlaytime::NotChecked { reason } => {
            ("not checked".into(), format!("Reason: {reason}"))
        }
    }
}

fn game_summary_card(
    ui: &mut Ui,
    summary: &GameSummary,
    poster: Option<&egui::TextureHandle>,
    icon: Option<&egui::TextureHandle>,
    save_playtime: Option<&crate::save_playtime::SavePlaytime>,
) -> bool {
    let mut back = false;
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(56.0, 76.0), Sense::hover());
            match poster {
                Some(texture) => {
                    let uv = crop_uv(texture, rect.width() / rect.height());
                    ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
                }
                None => placeholder_with_icon(ui, rect, &summary.game, 76.0, icon),
            }
            ui.add_space(GAP_SM);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    section_icon(ui, "game-controller-02", "Game summary");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if secondary_button(ui, "Back to Home").clicked() {
                            back = true;
                        }
                    });
                });
                ui.label(
                    RichText::new(&summary.game)
                        .font(display_font(16.0))
                        .color(text_color()),
                );
                ui.add_space(GAP_XS);
                let mut save_detail = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(GAP_MD, GAP_XS);
                    let mut stats = vec![
                        ("Total", fmt_duration(summary.total_seconds, false)),
                        ("This week", fmt_duration(summary.week_seconds, false)),
                        ("This month", fmt_duration(summary.month_seconds, false)),
                        (
                            "Last played",
                            summary.last_played.clone().unwrap_or_else(|| "—".into()),
                        ),
                        (
                            "Sessions",
                            count_label(summary.sessions, "SESSION", "SESSIONS"),
                        ),
                    ];
                    if let Some(save) = save_playtime {
                        stats[0].0 = "Tracked total";
                        let (value, detail) = save_playtime_display(save);
                        stats.push(("In-game save", value));
                        save_detail = Some(detail);
                    }
                    for (label, value) in stats {
                        ui.vertical(|ui| {
                            ui.label(mono_label(label.to_uppercase(), 10.0));
                            ui.label(
                                RichText::new(value)
                                    .font(mono_semibold(10.5))
                                    .color(text_color()),
                            );
                        });
                    }
                });
                if let Some(detail) = save_detail {
                    ui.add(
                        egui::Label::new(
                            RichText::new(detail)
                                .font(FontId::proportional(10.0))
                                .color(muted_color()),
                        )
                        .wrap(),
                    );
                }
            });
        });
    });
    back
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
pub(super) fn compact_row_metrics(row: Rect, actions_col: f32) -> CompactMetrics {
    let actions_col = actions_col.max(1.0);
    let poster = Rect::from_min_size(
        egui::pos2(row.left(), row.top() + (COMPACT_ROW_H - 40.0) * 0.5),
        Vec2::new(26.0, 40.0),
    );
    // A tighter poster gap keeps the full date visible in the 288 px card
    // after the micro-type floor went up to 10 px.
    let text_left = poster.right() + GAP_XS;
    let actions = Rect::from_min_size(
        egui::pos2(row.right() - actions_col, row.center().y - ACTION_H * 0.5),
        Vec2::new(actions_col, ACTION_H),
    );
    let text_width = (actions.left() - GAP_SM - text_left).max(0.0);
    CompactMetrics {
        poster,
        text_left,
        text_width,
        actions,
    }
}

/// Exact cell rectangles shared by the table header and every table row.
pub(super) struct TableRects {
    pub game: Rect,
    pub store: Rect,
    pub started: Rect,
    pub hours: Rect,
    pub actions: Rect,
}

pub(super) fn table_columns(total: f32, actions_col: f32) -> [f32; 5] {
    let actions = actions_col.max(COL_ACTIONS);
    let fixed = COL_STORE + COL_STARTED + COL_HOURS + actions + GAP_SM * 4.0;
    let game = (total - fixed).max(COL_GAME_MIN);
    [game, COL_STORE, COL_STARTED, COL_HOURS, actions]
}

pub(super) fn table_column_rects(row: Rect, actions_col: f32) -> TableRects {
    let [game, store, started, hours, actions] = table_columns(row.width(), actions_col);
    let mut x = row.left();
    let mut next = |width: f32| {
        let rect = Rect::from_min_size(egui::pos2(x, row.top()), Vec2::new(width, row.height()));
        x += width + GAP_SM;
        rect
    };
    let game_rect = next(game);
    let store_rect = next(store);
    let started_rect = next(started);
    let hours_rect = next(hours);
    let actions_rect = next(actions);
    TableRects {
        game: game_rect,
        store: store_rect,
        started: started_rect,
        hours: hours_rect,
        actions: actions_rect,
    }
}

/// Paints one bounded cell: the text is shortened to the cell width and the
/// painter is clipped to the cell, so it can never reach a neighbouring column.
fn paint_cell_text(ui: &Ui, rect: Rect, text: &str, font: FontId, color: Color32, align: Align2) {
    if rect.width() <= 1.0 || !ui.is_rect_visible(rect) {
        return;
    }
    let fitted = fit_text(ui, text, &font, rect.width());
    let pos = if align == Align2::RIGHT_CENTER {
        egui::pos2(rect.right(), rect.center().y)
    } else {
        egui::pos2(rect.left(), rect.center().y)
    };
    ui.painter()
        .with_clip_rect(ui.clip_rect().intersect(rect))
        .text(pos, align, fitted, font, color);
}

/// Store badge shortened to the store column; long store names end in an
/// ellipsis instead of spilling into the started column.
fn paint_store_badge(ui: &mut Ui, rect: Rect, store: &str) {
    if rect.width() <= 1.0 {
        return;
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.set_clip_rect(ui.clip_rect().intersect(rect));
    let label = store.to_uppercase();
    let font = FontId::new(10.0, egui::FontFamily::Proportional);
    let fitted = fit_text(ui, &label, &font, (rect.width() - 30.0).max(12.0));
    let _ = badge(&mut child, &fitted);
}

/// Full local date and time for screen-reader labels on a session row.
fn session_accessible_when(session: &Session) -> String {
    parse_iso(&session.start)
        .map(|moment| local_naive(moment).format("%b %d, %Y %H:%M").to_string())
        .unwrap_or_else(|| session.start.clone())
}

/// One spoken line for a session row: game, store, date and time, duration.
pub(super) fn session_row_accessible(session: &Session) -> String {
    let base = format!(
        "{} · {} · {} · {}",
        session.game,
        session_store(session),
        session_accessible_when(session),
        fmt_duration(session.duration, false)
    );
    let base = match session.active_seconds() {
        Some(active) => format!("{base}, Active input {}", fmt_duration(active, false)),
        None => base,
    };
    if session.is_streamed() {
        match session.stream_client() {
            Some(client) => format!("{base}, Streamed via {}", client.label()),
            None => format!("{base}, Streamed"),
        }
    } else {
        base
    }
}

/// Spoken labels for the two row actions, each with the game and its date.
pub(super) fn session_action_labels(session: &Session) -> (String, String) {
    let when = session_accessible_when(session);
    (
        format!("Edit {} on {}", session.game, when),
        format!("Delete {} on {}", session.game, when),
    )
}

/// Right-aligned EDIT/DELETE pills, clipped to their reserved column.
fn row_actions(ui: &mut Ui, rect: Rect, session: &Session) -> Option<RowAction> {
    let mut actions = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    actions.set_clip_rect(ui.clip_rect().intersect(rect));
    let (edit_label, delete_label) = session_action_labels(session);
    let mut action = None;
    if text_action(
        &mut actions,
        "trash",
        "DELETE",
        &delete_label,
        crate::ui_theme::bad(),
    ) {
        action = Some(RowAction::Delete(session.clone()));
    }
    actions.add_space(GAP_SM);
    if text_action(&mut actions, "edit-02", "EDIT", &edit_label, muted_color()) {
        action = Some(RowAction::Edit(session.clone()));
    }
    action
}

/// Inline note editor and merge panel state, kept in egui temp memory so the
/// Sessions page needs no new app fields.
#[derive(Clone, Debug, Default)]
pub(super) struct SessionsUiState {
    pub note_id: Option<String>,
    pub note_game: String,
    pub note_text: String,
    pub note_tags: String,
    pub merge_open: bool,
    pub picks: BTreeMap<String, (String, String)>,
    pub tools_open: bool,
    pub tool_pick: Option<String>,
}

const SESSIONS_UI_ID: &str = "gamehours-sessions-ui";

/// Default pair for a game's merge dropdowns: the two newest sessions.
pub(super) fn default_merge_pair(sessions: &[Session]) -> Option<(String, String)> {
    let mut sorted: Vec<&Session> = sessions.iter().filter(|s| !s.deleted).collect();
    if sorted.len() < 2 {
        return None;
    }
    sorted.sort_by(|a, b| b.start.cmp(&a.start).then_with(|| b.id.cmp(&a.id)));
    Some((sorted[0].id.clone(), sorted[1].id.clone()))
}

pub(super) fn table_header(ui: &mut Ui) {
    let actions_col = table_actions_width(ui);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::hover());
    let font = mono_medium(10.0);
    let color = muted_color();
    if width < table_breakpoint(actions_col) {
        let actions_x = (rect.right() - actions_col).max(rect.left());
        let game_rect = Rect::from_min_max(
            egui::pos2(rect.left() + 40.0, rect.top()),
            egui::pos2((actions_x - GAP_SM).max(rect.left() + 40.0), rect.bottom()),
        );
        paint_cell_text(
            ui,
            game_rect,
            "GAME",
            font.clone(),
            color,
            Align2::LEFT_CENTER,
        );
        let actions_rect = Rect::from_min_max(
            egui::pos2(actions_x, rect.top()),
            egui::pos2(rect.right(), rect.bottom()),
        );
        paint_cell_text(
            ui,
            actions_rect,
            "ACTIONS",
            font,
            color,
            Align2::RIGHT_CENTER,
        );
    } else {
        let cols = table_column_rects(rect, actions_col);
        let game_rect = Rect::from_min_max(
            egui::pos2(cols.game.left() + 40.0, rect.top()),
            egui::pos2(cols.game.right(), rect.bottom()),
        );
        paint_cell_text(
            ui,
            game_rect,
            "GAME",
            font.clone(),
            color,
            Align2::LEFT_CENTER,
        );
        paint_cell_text(
            ui,
            cols.store,
            "STORE",
            font.clone(),
            color,
            Align2::LEFT_CENTER,
        );
        paint_cell_text(
            ui,
            cols.started,
            "STARTED",
            font.clone(),
            color,
            Align2::LEFT_CENTER,
        );
        paint_cell_text(
            ui,
            cols.hours,
            "RECORDED",
            font.clone(),
            color,
            Align2::RIGHT_CENTER,
        );
        paint_cell_text(
            ui,
            cols.actions,
            "ACTIONS",
            font,
            color,
            Align2::RIGHT_CENTER,
        );
    }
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
    let actions_col = table_actions_width(ui);
    let width = ui.available_width();
    if width < table_breakpoint(actions_col) {
        return session_row_compact(ui, session, covers, root);
    }
    let (row_rect, row_response) = ui.allocate_exact_size(Vec2::new(width, ROW_H), Sense::hover());
    row_response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Label,
            ui.is_enabled(),
            session_row_accessible(session),
        )
    });
    if row_response.hovered() {
        ui.painter()
            .rect_filled(row_rect, RADIUS - 2.0, with_alpha(panel_soft(), 90));
    }
    let cols = table_column_rects(row_rect, actions_col);
    let poster_rect = Rect::from_min_size(
        egui::pos2(cols.game.left(), cols.game.top() + 4.0),
        Vec2::new(32.0, ROW_H - 8.0),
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
            None => {
                let icon = cached_icon_texture(ui.ctx(), covers, root, &session.game);
                placeholder_with_icon(
                    ui,
                    poster_rect,
                    &session.game,
                    poster_rect.height(),
                    icon.as_ref(),
                )
            }
        }
    }
    let name_rect = Rect::from_min_max(
        egui::pos2(poster_rect.right() + GAP_SM, cols.game.top()),
        egui::pos2(cols.game.right(), cols.game.bottom()),
    );
    let tags = session.tags();
    let stream_label = if session.is_streamed() {
        Some(match session.stream_client() {
            Some(client) => format!("Streamed · {}", client.label()),
            None => "Streamed".to_string(),
        })
    } else {
        None
    };
    let detail = match (&stream_label, tags.is_empty()) {
        (Some(label), true) => Some(label.clone()),
        (Some(label), false) => Some(format!("{label} · Tags: {}", tags.join(", "))),
        (None, false) => Some(format!("Tags: {}", tags.join(", "))),
        (None, true) => None,
    };
    match detail {
        None => paint_cell_text(
            ui,
            name_rect,
            &session.game,
            display_font(12.5),
            text_color(),
            Align2::LEFT_CENTER,
        ),
        Some(detail) => {
            paint_cell_text(
                ui,
                Rect::from_min_max(
                    name_rect.min,
                    egui::pos2(name_rect.right(), name_rect.center().y),
                ),
                &session.game,
                display_font(12.5),
                text_color(),
                Align2::LEFT_CENTER,
            );
            paint_cell_text(
                ui,
                Rect::from_min_max(
                    egui::pos2(name_rect.left(), name_rect.center().y),
                    name_rect.max,
                ),
                &detail,
                mono(8.0),
                faint_color(),
                Align2::LEFT_CENTER,
            );
        }
    }
    paint_store_badge(ui, cols.store, &session_store(session));
    let started_text = parse_iso(&session.start)
        .map(|moment| local_naive(moment).format("%b %d · %H:%M").to_string())
        .unwrap_or_default();
    paint_cell_text(
        ui,
        cols.started,
        &started_text,
        mono(10.0),
        muted_color(),
        Align2::LEFT_CENTER,
    );
    match session.active_seconds() {
        Some(active) => {
            let hours_center = cols.hours.center();
            paint_cell_text(
                ui,
                Rect::from_center_size(
                    egui::pos2(hours_center.x, hours_center.y - 7.0),
                    Vec2::new(cols.hours.width(), 18.0),
                ),
                &fmt_duration(session.duration, false),
                mono_semibold(10.0),
                text_color(),
                Align2::RIGHT_CENTER,
            );
            paint_cell_text(
                ui,
                Rect::from_center_size(
                    egui::pos2(hours_center.x, hours_center.y + 7.0),
                    Vec2::new(cols.hours.width(), 16.0),
                ),
                &format!("Active {}", fmt_duration(active, false)),
                mono(7.5),
                faint_color(),
                Align2::RIGHT_CENTER,
            );
        }
        None => paint_cell_text(
            ui,
            cols.hours,
            &fmt_duration(session.duration, false),
            mono_semibold(10.0),
            text_color(),
            Align2::RIGHT_CENTER,
        ),
    }
    let action = row_actions(ui, cols.actions, session);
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
    let actions_col = table_actions_width(ui);
    let width = ui.available_width();
    let (row_rect, row_response) =
        ui.allocate_exact_size(Vec2::new(width, COMPACT_ROW_H), Sense::hover());
    row_response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Label,
            ui.is_enabled(),
            session_row_accessible(session),
        )
    });
    if row_response.hovered() {
        ui.painter()
            .rect_filled(row_rect, RADIUS - 2.0, with_alpha(panel_soft(), 90));
    }
    let metrics = compact_row_metrics(row_rect, actions_col);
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
            None => {
                let icon = cached_icon_texture(ui.ctx(), covers, root, &session.game);
                placeholder_with_icon(
                    ui,
                    poster_rect,
                    &session.game,
                    poster_rect.height(),
                    icon.as_ref(),
                )
            }
        }
    }
    let text_rect = Rect::from_min_size(
        egui::pos2(metrics.text_left, row_rect.top() + 6.0),
        Vec2::new(metrics.text_width, COMPACT_ROW_H - 10.0),
    );
    let text_clip = ui.clip_rect().intersect(text_rect);
    let started_text = parse_iso(&session.start)
        .map(|moment| local_naive(moment).format("%b %d · %H:%M").to_string())
        .unwrap_or_default();
    let duration_text = fmt_duration(session.duration, false);
    let duration_font = mono_semibold(10.0);
    let duration_w = ui
        .painter()
        .layout_no_wrap(duration_text.clone(), duration_font.clone(), text_color())
        .size()
        .x;
    let started_font = mono(10.0);
    let started_full_w = ui
        .painter()
        .layout_no_wrap(started_text.clone(), started_font.clone(), muted_color())
        .size()
        .x;
    // The date column gets the whole text width when the date and duration fit
    // together at 640 px. On a narrower card the duration moves up beside the
    // name so the date still shows in full without an ellipsis.
    let time_on_one_line = started_full_w + GAP_SM + duration_w <= metrics.text_width + 0.01;
    let name_max = if time_on_one_line {
        metrics.text_width
    } else {
        (metrics.text_width - duration_w - GAP_SM).max(20.0)
    };
    let name_font = poster_title_font(ui, &session.game, name_max);
    let name = fit_text(ui, &session.game, &name_font, name_max);
    ui.painter().with_clip_rect(text_clip).text(
        egui::pos2(metrics.text_left, row_rect.top() + 17.0),
        Align2::LEFT_CENTER,
        name.as_str(),
        name_font,
        text_color(),
    );
    if !time_on_one_line {
        ui.painter().with_clip_rect(text_clip).text(
            egui::pos2(
                metrics.text_left + metrics.text_width,
                row_rect.top() + 17.0,
            ),
            Align2::RIGHT_CENTER,
            duration_text.as_str(),
            duration_font.clone(),
            text_color(),
        );
    }
    let badge_rect = Rect::from_min_size(
        egui::pos2(metrics.text_left, row_rect.top() + 26.0),
        Vec2::new(metrics.text_width, crate::ui_theme::BADGE_HEIGHT),
    );
    paint_store_badge(ui, badge_rect, &session_store(session));
    let started_max = if time_on_one_line {
        (metrics.text_width - duration_w - GAP_SM).max(20.0)
    } else {
        metrics.text_width
    };
    let started = fit_text(ui, &started_text, &started_font, started_max);
    let line_y = row_rect.top() + 55.0;
    let painter = ui.painter().with_clip_rect(text_clip);
    painter.text(
        egui::pos2(metrics.text_left, line_y),
        Align2::LEFT_CENTER,
        started.as_str(),
        started_font,
        muted_color(),
    );
    if time_on_one_line {
        painter.text(
            egui::pos2(metrics.text_left + metrics.text_width, line_y),
            Align2::RIGHT_CENTER,
            duration_text,
            duration_font,
            text_color(),
        );
    }
    if name != session.game || started != started_text || !time_on_one_line {
        let name_rect = Rect::from_min_size(
            egui::pos2(metrics.text_left, row_rect.top() + 6.0),
            Vec2::new(metrics.text_width, 24.0),
        );
        let hover = format!("{}\n{}", session.game, session_row_accessible(session));
        ui.interact(
            name_rect,
            ui.scope_id().with(("compact-name", &session.id)),
            Sense::hover(),
        )
        .on_hover_text(hover);
    }
    if !started_text.is_empty() {
        let date_rect = Rect::from_min_size(
            egui::pos2(metrics.text_left, line_y - 8.0),
            Vec2::new(started_full_w.min(metrics.text_width), 16.0),
        );
        ui.interact(
            date_rect,
            ui.scope_id().with(("compact-date", &session.id)),
            Sense::hover(),
        )
        .on_hover_text(&started_text);
    }
    let action = row_actions(ui, metrics.actions, session);
    ui.painter().line_segment(
        [
            egui::pos2(row_rect.left(), row_rect.bottom()),
            egui::pos2(row_rect.right(), row_rect.bottom()),
        ],
        Stroke::new(1.0_f32, with_alpha(line(), 120)),
    );
    action
}

pub(super) fn text_action(
    ui: &mut Ui,
    icon_name: &str,
    label: &str,
    accessible_label: &str,
    color: Color32,
) -> bool {
    let font = FontId::new(ACTION_FONT_SIZE, egui::FontFamily::Proportional);
    let width = action_width(ui, label);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ACTION_H), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), accessible_label)
    });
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

/// A square icon-only action button with the same look as `text_action`.
pub(super) fn icon_action(
    ui: &mut Ui,
    icon_name: &str,
    accessible_label: &str,
    color: Color32,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(ACTION_H), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), accessible_label)
    });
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
            Rect::from_center_size(rect.center(), Vec2::splat(12.0)),
            icon_name,
            if active { text_color() } else { color },
        );
    }
    let clicked = response.clicked() || crate::ui_theme::activated(ui, &response);
    response.on_hover_text(accessible_label);
    clicked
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

    fn save_playtime_for(&mut self, game: &str) -> crate::save_playtime::SavePlaytime {
        let now = Instant::now();
        if let Some((cached_game, cached_at, value)) = &self.save_playtime_cache {
            if cached_game.eq_ignore_ascii_case(game)
                && now.duration_since(*cached_at) < std::time::Duration::from_secs(15)
            {
                return value.clone();
            }
        }
        let locations = crate::save_playtime::SaveLocations::system();
        let value = crate::save_playtime::read_game_playtime(game, &locations);
        self.save_playtime_cache = Some((game.to_string(), now, value.clone()));
        value
    }

    pub(super) fn sessions(&mut self, ui: &mut Ui) {
        if ui.input(|input| input.key_pressed(egui::Key::Escape))
            && escape_clears_search(self.dialog.is_some(), &self.search)
        {
            self.search.clear();
        }
        self.page_header(
            ui,
            "SESSIONS",
            "Session ledger",
            "Every tracked session — searchable, editable, stored locally.",
        );
        ui.label(
            RichText::new("Recorded = full session time. Active input = time with keyboard or mouse input within the last minute. Both come from real input detection.")
                .font(FontId::proportional(10.5))
                .color(muted_color()),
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
        let focus = focused_game(game_filter.as_deref(), &needle, &games).map(str::to_string);
        let summary = focus
            .as_deref()
            .map(|game| game_summary(game, &self.cache.all, today));
        let save_playtime = if self.shared.config().save_playtime_enabled {
            focus.as_deref().map(|game| self.save_playtime_for(game))
        } else {
            None
        };
        let live_ids: std::collections::HashSet<String> = self
            .shared
            .snapshot()
            .live
            .into_iter()
            .map(|session| session.session_id)
            .collect();
        let poster = focus
            .as_deref()
            .and_then(|game| self.poster(ui.ctx(), game));
        let focus_exe = focus
            .as_deref()
            .map(|game| self.exe_for_game(game))
            .unwrap_or_default();
        let icon = focus
            .as_deref()
            .and_then(|game| self.icon_for_game(ui.ctx(), game, Some(&focus_exe), None));
        let sort = self.session_sort;
        let mut filtered = self
            .cache
            .all
            .iter()
            .filter(|session| {
                session_matches_filter(session, &needle, game_filter.as_deref(), period, today)
            })
            .collect::<Vec<_>>();
        sort_sessions(&mut filtered, sort);
        let page_key = format!(
            "{}\u{1f}{}\u{1f}{:?}\u{1f}{:?}",
            needle,
            game_filter.as_deref().unwrap_or(""),
            period,
            sort
        );
        if self.session_page_key != page_key {
            self.session_page_key = page_key;
            self.session_limit = SESSION_PAGE_SIZE;
        }
        let limit = self.session_limit.max(1);
        let rename_options = rename_game_options(&self.cache.all);
        let rename_initial = focus.clone().or_else(|| game_filter.clone());
        let total_seconds = filtered.iter().map(|session| session.duration).sum::<i64>();
        let filters_active =
            !self.search.is_empty() || game_filter.is_some() || period != SessionPeriod::All;
        let mut action = None;
        let mut chosen_game: Option<Option<String>> = None;
        let mut chosen_period: Option<SessionPeriod> = None;
        let mut chosen_sort: Option<SessionSort> = None;
        let mut load_more = false;
        let mut open_rename = false;
        let mut back_home = false;
        let mut clear_filters = false;
        let mut go_track = false;
        let mut open_library = false;
        let sessions_ui_id = ui.make_persistent_id(SESSIONS_UI_ID);
        let mut sstate = ui
            .data(|data| data.get_temp::<SessionsUiState>(sessions_ui_id))
            .unwrap_or_default();
        let mut merge_now: Option<(String, String)> = None;
        let mut note_save: Option<(String, String)> = None;
        let mut note_cancel = false;
        let mut review_now: Option<Session> = None;
        let mut split_now: Option<Session> = None;
        let tool_sessions: Vec<Session> = filtered.iter().map(|s| (*s).clone()).collect();
        egui::ScrollArea::vertical()
            .id_salt("sessions-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(page_content_width(ui.ctx().content_rect().width()));
                if let Some(summary) = &summary {
                    if game_summary_card(
                        ui,
                        summary,
                        poster.as_ref(),
                        icon.as_ref(),
                        save_playtime.as_ref(),
                    ) {
                        back_home = true;
                    }
                    ui.add_space(GAP_MD);
                    super::screenshots::gallery_card(
                        ui,
                        &summary.game,
                        &self.shared.paths.root,
                        &self.cache.all,
                        &live_ids,
                    );
                    ui.add_space(GAP_MD);
                }
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        section_icon(ui, "list-view", "Session ledger");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(fmt_duration(total_seconds, true))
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
                    ui.add_space(GAP_SM);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP_SM;
                        egui::ComboBox::from_id_salt("sessions-sort")
                            .width(150.0)
                            .selected_text(
                                RichText::new(sort.label()).font(FontId::proportional(10.5)),
                            )
                            .show_ui(ui, |ui| {
                                for option in SessionSort::ALL {
                                    if ui
                                        .selectable_label(sort == option, option.label())
                                        .clicked()
                                    {
                                        chosen_sort = Some(option);
                                    }
                                }
                            });
                        if secondary_button(ui, "Rename game").clicked() {
                            open_rename = true;
                        }
                        if secondary_button(
                            ui,
                            if sstate.merge_open { "Close merge" } else { "Merge sessions" },
                        )
                        .clicked()
                        {
                            sstate.merge_open = !sstate.merge_open;
                        }
                        if secondary_button(
                            ui,
                            if sstate.tools_open { "Close session tools" } else { "Rate, note or split" },
                        )
                        .clicked()
                        {
                            sstate.tools_open = !sstate.tools_open;
                        }
                    });
                    if sstate.tools_open {
                        ui.add_space(GAP_SM);
                        soft_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new("Pick any past session to rate how it felt, add a short note, or split it at an idle gap.")
                                    .font(FontId::proportional(10.5))
                                    .color(muted_color()),
                            );
                            ui.add_space(GAP_XS);
                            if tool_sessions.is_empty() {
                                ui.label(
                                    RichText::new("No saved sessions to pick.")
                                        .font(FontId::proportional(11.0))
                                        .color(muted_color()),
                                );
                            } else {
                                let pick = sstate
                                    .tool_pick
                                    .clone()
                                    .filter(|id| tool_sessions.iter().any(|s| &s.id == id))
                                    .unwrap_or_else(|| tool_sessions[0].id.clone());
                                let picked = tool_sessions
                                    .iter()
                                    .find(|s| s.id == pick)
                                    .cloned()
                                    .unwrap_or_else(|| tool_sessions[0].clone());
                                let picked_label = format!("{} — {}", picked.game, merge_option_label(&picked));
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = GAP_SM;
                                    egui::ComboBox::from_id_salt("session-tools-pick")
                                        .width(280.0)
                                        .selected_text(
                                            RichText::new(truncate(&picked_label, 42))
                                                .font(FontId::proportional(10.5)),
                                        )
                                        .show_ui(ui, |ui| {
                                            for option in &tool_sessions {
                                                let label = format!("{} — {}", option.game, merge_option_label(option));
                                                if ui
                                                    .selectable_label(option.id == picked.id, label)
                                                    .clicked()
                                                {
                                                    sstate.tool_pick = Some(option.id.clone());
                                                }
                                            }
                                        });
                                    if secondary_icon_button(ui, "star", "Rate how it felt").clicked() {
                                        review_now = Some(picked.clone());
                                    }
                                    if secondary_icon_button(ui, "edit-02", "Add note").clicked() {
                                        sstate.note_id = Some(picked.id.clone());
                                        sstate.note_game = picked.game.clone();
                                        sstate.note_text = self
                                            .shared
                                            .session_note(&picked.id)
                                            .unwrap_or_default();
                                        sstate.note_tags = self
                                            .shared
                                            .session_tags(&picked.id)
                                            .join(", ");
                                    }
                                    let can_split = session_has_idle_gap(&picked);
                                    if ui
                                        .add_enabled_ui(can_split, |ui| {
                                            secondary_icon_button(ui, "filter", "Split at idle gap")
                                        })
                                        .inner
                                        .clicked()
                                    {
                                        split_now = Some(picked.clone());
                                    }
                                    if !can_split {
                                        ui.label(
                                            RichText::new("No idle gap of 15+ minutes in this session.")
                                                .font(FontId::proportional(10.0))
                                                .color(faint_color()),
                                        );
                                    }
                                });
                            }
                        });
                    }
                    if sstate.note_id.is_some() {
                        ui.add_space(GAP_SM);
                        soft_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(format!("Note for {}", sstate.note_game))
                                    .font(FontId::proportional(11.0))
                                    .color(text_color()),
                            );
                            ui.add_space(GAP_XS);
                            let save_w = pill_button_width(ui, None, "Save note");
                            let field_w = (ui.available_width() - save_w - GAP_SM - 140.0).max(140.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = GAP_SM;
                                let response = text_field(
                                    ui,
                                    "session-note-field",
                                    &mut sstate.note_text,
                                    "Short note about this session",
                                    field_w,
                                    CONTROL_H,
                                );
                                if response.lost_focus()
                                    && ui.input(|input| input.key_pressed(egui::Key::Enter))
                                {
                                    if let Some(id) = sstate.note_id.clone() {
                                        note_save = Some((id, sstate.note_text.trim().to_string()));
                                    }
                                }
                                if primary_button(ui, "Save note").clicked() {
                                    if let Some(id) = sstate.note_id.clone() {
                                        note_save = Some((id, sstate.note_text.trim().to_string()));
                                    }
                                }
                                if secondary_button(ui, "Cancel").clicked() {
                                    note_cancel = true;
                                }
                            });
                            ui.add_space(GAP_XS);
                            text_field(
                                ui,
                                "session-tags-field",
                                &mut sstate.note_tags,
                                "Tags, comma separated (e.g. first run, with Sam)",
                                ui.available_width(),
                                CONTROL_H,
                            );
                        });
                    }
                    if sstate.merge_open {
                        ui.add_space(GAP_SM);
                        let groups = mergeable_games(&self.cache.all);
                        soft_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new("Merge two sessions of the same game into one. Play time is summed; the gap between them is not counted.")
                                    .font(FontId::proportional(10.5))
                                    .color(muted_color()),
                            );
                            if groups.is_empty() {
                                ui.add_space(GAP_XS);
                                ui.label(
                                    RichText::new("No game has two saved sessions yet.")
                                        .font(FontId::proportional(11.0))
                                        .color(muted_color()),
                                );
                            }
                            for (game, _) in &groups {
                                let options: Vec<&Session> = self
                                    .cache
                                    .all
                                    .iter()
                                    .filter(|s| !s.deleted && s.game.eq_ignore_ascii_case(game))
                                    .collect();
                                let key = merge_pair_key(game);
                                let game_sessions: Vec<Session> = self
                                    .cache
                                    .all
                                    .iter()
                                    .filter(|s| !s.deleted && s.game.eq_ignore_ascii_case(game))
                                    .cloned()
                                    .collect();
                                let default_pair = default_merge_pair(&game_sessions);
                                let (first, second) = sstate
                                    .picks
                                    .get(&key)
                                    .cloned()
                                    .or_else(|| default_pair.clone())
                                    .unwrap_or_default();
                                ui.add_space(GAP_SM);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = GAP_SM;
                                    ui.label(
                                        RichText::new(game)
                                            .font(FontId::proportional(11.5))
                                            .color(text_color()),
                                    );
                                    let mut pick_a = first.clone();
                                    let mut pick_b = second.clone();
                                    let label_for = |id: &str| -> String {
                                        options
                                            .iter()
                                            .find(|s| s.id == id)
                                            .map(|s| merge_option_label(s))
                                            .unwrap_or_else(|| "Pick a session".into())
                                    };
                                    egui::ComboBox::from_id_salt(("merge-a", &key))
                                        .width(190.0)
                                        .selected_text(RichText::new(truncate(&label_for(&pick_a), 26)).font(FontId::proportional(10.5)))
                                        .show_ui(ui, |ui| {
                                            for option in &options {
                                                if ui
                                                    .selectable_label(pick_a == option.id, merge_option_label(option))
                                                    .clicked()
                                                {
                                                    pick_a = option.id.clone();
                                                }
                                            }
                                        });
                                    egui::ComboBox::from_id_salt(("merge-b", &key))
                                        .width(190.0)
                                        .selected_text(RichText::new(truncate(&label_for(&pick_b), 26)).font(FontId::proportional(10.5)))
                                        .show_ui(ui, |ui| {
                                            for option in &options {
                                                if ui
                                                    .selectable_label(pick_b == option.id, merge_option_label(option))
                                                    .clicked()
                                                {
                                                    pick_b = option.id.clone();
                                                }
                                            }
                                        });
                                    sstate.picks.insert(key.clone(), (pick_a.clone(), pick_b.clone()));
                                    let can_merge = !pick_a.is_empty() && !pick_b.is_empty() && pick_a != pick_b;
                                    if ui
                                        .add_enabled_ui(can_merge, |ui| secondary_button(ui, "Merge"))
                                        .inner
                                        .clicked()
                                    {
                                        merge_now = Some((pick_a.clone(), pick_b.clone()));
                                    }
                                });
                            }
                        });
                    }
                    ui.add_space(GAP_MD);
                    if filtered.is_empty() {
                        if filters_active {
                            empty_state(
                                ui,
                                "search-01",
                                "No sessions match these filters",
                                "Change the search, game or dates — or clear the filters to see every session.",
                            );
                            ui.vertical_centered(|ui| {
                                if secondary_button(ui, "Clear filters").clicked() {
                                    clear_filters = true;
                                }
                            });
                        } else {
                            empty_state(
                                ui,
                                "game-controller-02",
                                "No sessions yet",
                                "Play a tracked game, start a manual session on Track, or add a game in Library and scan. Sessions appear here when they end.",
                            );
                            ui.vertical_centered(|ui| {
                                ui.horizontal(|ui| {
                                    if primary_button(ui, "Go to Track").clicked() {
                                        go_track = true;
                                    }
                                    if secondary_button(ui, "Open Library").clicked() {
                                        open_library = true;
                                    }
                                });
                            });
                        }
                    } else {
                        table_header(ui);
                        let shown = filtered.len().min(limit);
                        for session in filtered.iter().take(shown) {
                            let exe = crate::shared::session_exe_path(session);
                            let appid = crate::covers::appid_for_record(
                                session,
                                &self.covers.by_name,
                            );
                            self.shared.ensure_icon(
                                &session.game,
                                Some(&exe),
                                appid.as_deref(),
                            );
                            if !crate::icons::cache_path(&self.shared.paths.root, &session.game)
                                .exists()
                            {
                                ui.ctx().request_repaint_after(Duration::from_millis(600));
                            }
                            if let Some(next) =
                                session_row(ui, session, &mut self.covers, &self.shared.paths.root)
                            {
                                action = Some(next);
                            }
                        }
                        if filtered.len() > SESSION_PAGE_SIZE {
                            ui.add_space(GAP_SM);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = GAP_SM;
                                ui.label(mono_label(
                                    format!("SHOWING {shown} OF {}", filtered.len()),
                                    7.5,
                                ));
                                if shown < filtered.len()
                                    && secondary_button(ui, "Load more").clicked()
                                {
                                    load_more = true;
                                }
                            });
                        }
                    }
                });
                ui.add_space(GAP_LG);
            });
        ui.data_mut(|data| data.insert_temp(sessions_ui_id, sstate.clone()));
        if let Some((id, text)) = note_save {
            let tags: Vec<String> = sstate
                .note_tags
                .split(',')
                .map(str::trim)
                .filter(|tag| !tag.is_empty())
                .map(str::to_string)
                .collect();
            let note_changed = self.shared.set_session_note(&id, &text);
            let tags_changed = self.shared.set_session_tags(&id, &tags);
            if note_changed || tags_changed {
                self.notice = Some(if text.is_empty() && tags.is_empty() {
                    "Cleared the session note and tags.".into()
                } else {
                    "Saved the session note and tags.".into()
                });
            }
            sstate.note_id = None;
            sstate.note_text.clear();
            sstate.note_tags.clear();
        }
        if note_cancel {
            sstate.note_id = None;
            sstate.note_text.clear();
            sstate.note_tags.clear();
        }
        if let Some((a, b)) = merge_now {
            if let Some(id) = self.shared.merge_sessions(&[a, b]) {
                self.notice =
                    Some("Merged the two sessions into one. Short Undo is in the toast.".into());
                sstate.picks.clear();
                let _ = id;
            } else {
                self.notice = Some("Pick two different sessions of the same game.".into());
            }
        }
        if let Some(session) = review_now {
            self.dialog = Some(Dialog::Review(ReviewDialog::new(&session)));
        }
        if let Some(session) = split_now {
            match self.shared.split_session_at_gap(&session.id) {
                Some(_) => {
                    self.notice = Some(
                        "Split the session at its idle gap. Short Undo is in the toast.".into(),
                    );
                }
                None => {
                    self.notice =
                        Some("This session has no idle gap of 15 minutes or more.".into());
                }
            }
        }
        if let Some(pick) = chosen_game {
            self.session_game = pick;
        }
        if let Some(pick) = chosen_period {
            self.session_period = pick;
        }
        if let Some(pick) = chosen_sort {
            self.session_sort = pick;
        }
        if load_more {
            self.session_limit = next_session_limit(self.session_limit);
        }
        if open_rename {
            self.dialog = Some(Dialog::Rename(RenameGameDialog::new(
                rename_options,
                rename_initial,
            )));
        }
        if clear_filters {
            self.search.clear();
            self.session_game = None;
            self.session_period = SessionPeriod::All;
        }
        if back_home {
            self.search.clear();
            self.session_game = None;
            self.session_period = SessionPeriod::All;
            self.screen = Screen::Home;
        }
        if go_track {
            self.screen = Screen::Track;
        }
        if open_library {
            self.screen = Screen::Library;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn timed(id: &str, game: &str, start: &str, end: &str, duration: i64) -> Session {
        Session {
            id: id.into(),
            game: game.into(),
            start: start.into(),
            end: end.into(),
            duration,
            deleted: false,
            extra: serde_json::Map::new(),
        }
    }

    #[test]
    fn manual_notes_stay_and_the_ai_draft_button_is_gone() {
        let source = include_str!("sessions.rs");
        let production = source.split("#[cfg(test)]").next().unwrap_or(source);
        assert!(production.contains("Add note"));
        assert!(production.contains("Save note"));
        assert!(production.contains("session_note"));
        assert!(!production.contains("Draft note"));
        assert!(!production.contains("drafts::"));
    }

    #[test]
    fn only_sessions_with_a_real_idle_gap_can_be_split() {
        let plain = timed(
            "a",
            "Hades II",
            "2026-12-20T10:00:00Z",
            "2026-12-20T11:00:00Z",
            3600,
        );
        assert!(!session_has_idle_gap(&plain));
        let mut gapped = plain.clone();
        gapped.extra.insert(
            "segments".into(),
            serde_json::json!([
                {"start": "2026-12-20T10:00:00Z", "end": "2026-12-20T10:30:00Z"},
                {"start": "2026-12-20T11:00:00Z", "end": "2026-12-20T11:30:00Z"}
            ]),
        );
        assert!(session_has_idle_gap(&gapped));
        let mut short_gap = gapped.clone();
        short_gap.extra.insert(
            "segments".into(),
            serde_json::json!([
                {"start": "2026-12-20T10:00:00Z", "end": "2026-12-20T10:30:00Z"},
                {"start": "2026-12-20T10:35:00Z", "end": "2026-12-20T11:05:00Z"}
            ]),
        );
        assert!(!session_has_idle_gap(&short_gap));
    }

    #[test]
    fn merge_panel_lists_only_games_with_two_saved_sessions() {
        let rows = vec![
            timed(
                "a",
                "Hades II",
                "2026-12-20T10:00:00Z",
                "2026-12-20T11:00:00Z",
                3600,
            ),
            timed(
                "b",
                "Hades II",
                "2026-12-22T10:00:00Z",
                "2026-12-22T11:00:00Z",
                3600,
            ),
            timed(
                "c",
                "Celeste",
                "2026-12-21T10:00:00Z",
                "2026-12-21T11:00:00Z",
                3600,
            ),
            timed(
                "d",
                "Elden Ring",
                "2026-12-21T10:00:00Z",
                "2026-12-21T11:00:00Z",
                3600,
            ),
            timed(
                "e",
                "Elden Ring",
                "2026-12-21T12:00:00Z",
                "2026-12-21T13:00:00Z",
                3600,
            ),
        ];
        let games: Vec<String> = mergeable_games(&rows)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(games, ["Elden Ring", "Hades II"]);
        let hades: Vec<Session> = rows
            .iter()
            .filter(|row| row.game == "Hades II")
            .cloned()
            .collect();
        let (first, second) = default_merge_pair(&hades).expect("pair");
        assert_eq!(first, "b");
        assert_eq!(second, "a");
        assert_eq!(default_merge_pair(&hades[..1]), None);
        assert_eq!(merge_pair_key(" Hades II "), "hades ii");
    }

    #[test]
    fn save_playtime_card_labels_tracked_and_not_checked_separately() {
        let checked = crate::save_playtime::SavePlaytime::Checked {
            seconds: 3723,
            source: "Stardew Valley main save".into(),
        };
        let (value, detail) = save_playtime_display(&checked);
        assert_eq!(value, "1h 02m");
        assert!(detail.contains("In-game save read from"), "{detail}");

        let unchecked = crate::save_playtime::SavePlaytime::NotChecked {
            reason: "no proven save reader for this game".into(),
        };
        let (value, detail) = save_playtime_display(&unchecked);
        assert_eq!(value, "not checked");
        assert!(
            detail.contains("no proven save reader for this game"),
            "{detail}"
        );
    }
}
