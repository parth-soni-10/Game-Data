use std::collections::{BTreeMap, BTreeSet};

use super::posters::*;
use super::sessions::{action_width, icon_action, text_action, ACTION_H};
use super::settings::card_heading;
use super::widgets::*;
use super::*;
use crate::ui_theme::danger_icon_button;

pub(super) const LIB_ROW_H: f32 = 64.0;
pub(super) const LIB_ROW_EXTRA_H: f32 = 34.0;
const LIB_ACTION_W: f32 = 380.0;
const LIB_POSTER_W: f32 = 32.0;
const LIB_POSTER_H: f32 = 48.0;
const LIB_POSTER_TOP: f32 = 8.0;

/// Sort order for the Library list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum LibrarySort {
    #[default]
    Name,
    PlayTime,
    LastPlayed,
}

impl LibrarySort {
    pub(super) const ALL: [LibrarySort; 3] = [Self::Name, Self::PlayTime, Self::LastPlayed];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Name => "Name A to Z",
            Self::PlayTime => "Most play time",
            Self::LastPlayed => "Last played",
        }
    }
}

/// Play time and last session date for one game name (lowercase key).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct LibraryGameStats {
    pub seconds: i64,
    pub last_played: Option<String>,
}

pub(super) fn library_stats(sessions: &[Session]) -> BTreeMap<String, LibraryGameStats> {
    let mut stats: BTreeMap<String, LibraryGameStats> = BTreeMap::new();
    for session in sessions {
        if session.deleted {
            continue;
        }
        let key = session.game.trim().to_lowercase();
        if key.is_empty() {
            continue;
        }
        let entry = stats.entry(key).or_default();
        entry.seconds += session.duration.max(0);
        let when = if session.end.trim().is_empty() {
            &session.start
        } else {
            &session.end
        };
        if !when.trim().is_empty()
            && entry
                .last_played
                .as_deref()
                .map(|current| when.as_str() > current)
                .unwrap_or(true)
        {
            entry.last_played = Some(when.clone());
        }
    }
    stats
}

/// Order Library games by the chosen sort. A game with no saved session sorts
/// last for play time and last played, then by name so the order is stable.
pub(super) fn sort_library<'a>(
    mut games: Vec<&'a crate::scan::ScannedGame>,
    stats: &BTreeMap<String, LibraryGameStats>,
    sort: LibrarySort,
) -> Vec<&'a crate::scan::ScannedGame> {
    games.sort_by(|a, b| {
        let left = stats.get(&a.name.trim().to_lowercase());
        let right = stats.get(&b.name.trim().to_lowercase());
        let by_name = a
            .name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.exe_path.cmp(&b.exe_path));
        match sort {
            LibrarySort::Name => by_name,
            LibrarySort::PlayTime => right
                .map(|item| item.seconds)
                .unwrap_or(0)
                .cmp(&left.map(|item| item.seconds).unwrap_or(0))
                .then_with(|| by_name),
            LibrarySort::LastPlayed => right
                .and_then(|item| item.last_played.as_deref())
                .cmp(&left.and_then(|item| item.last_played.as_deref()))
                .then_with(|| by_name),
        }
    });
    games
}

/// One merged card per game title: keep the first row but list every store
/// that owns a copy of the same title, so two store copies show both badges.
pub(super) fn merged_store_badges(
    games: &[&crate::scan::ScannedGame],
) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for game in games {
        let key = game.name.trim().to_lowercase();
        if key.is_empty() {
            continue;
        }
        let stores = out.entry(key).or_default();
        let store = if game.store.trim().is_empty() {
            "Other".to_string()
        } else {
            game.store.trim().to_string()
        };
        if !stores.iter().any(|item| item.eq_ignore_ascii_case(&store)) {
            stores.push(store);
        }
    }
    for stores in out.values_mut() {
        stores.sort_by_key(|store| store.to_lowercase());
    }
    out
}

/// One game row filter for the Library: empty fields match everything.
pub(super) fn library_matches_filter(
    game: &crate::scan::ScannedGame,
    extras: &crate::extras::Extras,
    details: Option<&crate::details::GameDetails>,
    filter: &crate::extras::LibraryView,
) -> bool {
    let name_key = game.name.trim().to_lowercase();
    if !filter.store.trim().is_empty() && !game.store.eq_ignore_ascii_case(filter.store.trim()) {
        return false;
    }
    if !filter.genre.trim().is_empty() {
        let wanted = filter.genre.trim().to_lowercase();
        let matches = details.is_some_and(|item| {
            item.genres
                .iter()
                .any(|genre| genre.to_lowercase().contains(&wanted))
        });
        if !matches {
            return false;
        }
    }
    if !filter.year.trim().is_empty() {
        let wanted = filter.year.trim();
        let release = details.map(|item| item.release_label()).unwrap_or_default();
        if !release.starts_with(wanted) {
            return false;
        }
    }
    if !filter.length.trim().is_empty() {
        let wanted = filter.length.trim().to_lowercase();
        let expected = extras
            .backlog
            .get(&name_key)
            .map(|plan| plan.expected_hours)
            .unwrap_or(0.0);
        let matches = match wanted.as_str() {
            "known" => expected > 0.0,
            "unknown" => expected <= 0.0,
            "short" => expected > 0.0 && expected <= 10.0,
            "medium" => expected > 10.0 && expected <= 30.0,
            "long" => expected > 30.0,
            other => other
                .parse::<f64>()
                .ok()
                .is_some_and(|max| expected > 0.0 && expected <= max),
        };
        if !matches {
            return false;
        }
    }
    if !filter.status.trim().is_empty() {
        let wanted = filter.status.trim().to_lowercase();
        let status = extras
            .backlog
            .get(&name_key)
            .map(|plan| plan.status.as_str())
            .unwrap_or("not in backlog");
        if status != wanted {
            return false;
        }
    }
    true
}

/// Stable key for one Library row in bulk selection.
pub(super) fn library_game_key(game: &crate::scan::ScannedGame) -> String {
    format!(
        "{}\u{1f}{}",
        game.name.trim().to_lowercase(),
        game.exe_path.trim().to_lowercase()
    )
}

#[derive(Clone, Debug, Default)]
pub(super) struct LibraryUiState {
    pub sort: LibrarySort,
    pub bulk: bool,
    pub selected: BTreeSet<String>,
    pub confirm_bulk_delete: bool,
    pub shelf_name: String,
    pub shelf_inputs: BTreeMap<String, String>,
    pub tier_game: String,
    pub tier_target: String,
    pub launch_pick: String,
    pub filter: crate::extras::LibraryView,
    pub view_name: String,
    pub bulk_tag: String,
    pub bulk_shelf: String,
}

pub(super) const LIBRARY_UI_ID: &str = "gamehours-library-ui";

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
    Hide,
    Select(bool),
}

/// One Library row view: the scanned game plus the real Steam match to offer
/// as "did you mean" when its cover lookup found nothing.
pub(super) struct LibraryEntry<'a> {
    pub game: &'a crate::scan::ScannedGame,
    pub suggestion: Option<(String, String)>,
}

/// Bulk-mode view options for one Library row.
#[derive(Clone, Debug, Default)]
pub(super) struct LibraryRowOptions {
    pub bulk: bool,
    pub selected: bool,
    /// Old hours before Game Hours, shown apart with the date they are from.
    pub imported_before_label: String,
    /// Platform tags recorded for this game.
    pub platforms: Vec<String>,
    pub stores: Vec<String>,
}

pub(super) fn library_row(
    ui: &mut Ui,
    entry: &LibraryEntry,
    running: bool,
    tracked: &mut bool,
    poster: Option<&egui::TextureHandle>,
    icon: Option<&egui::TextureHandle>,
    opts: LibraryRowOptions,
) -> LibraryAction {
    let LibraryRowOptions {
        bulk,
        selected,
        imported_before_label,
        platforms,
        stores,
    } = opts;
    let game = entry.game;
    let mut action = LibraryAction::None;
    let wide = ui.available_width() >= 840.0;
    let row_h = if wide {
        LIB_ROW_H
    } else {
        LIB_ROW_H + LIB_ROW_EXTRA_H
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::hover());
    if selected {
        ui.painter()
            .rect_filled(rect, RADIUS - 2.0, with_alpha(accent(), 16));
    }
    if bulk {
        let cb_rect = Rect::from_center_size(
            egui::pos2(rect.left() + 13.0, rect.top() + LIB_ROW_H * 0.5),
            Vec2::splat(18.0),
        );
        let mut checked = selected;
        let response = ui.put(cb_rect, egui::Checkbox::without_text(&mut checked));
        if response.changed() {
            action = LibraryAction::Select(checked);
        }
        response.on_hover_text(format!("Select {}", game.name));
    }
    let row_rect = if bulk {
        Rect::from_min_max(egui::pos2(rect.left() + 26.0, rect.top()), rect.max)
    } else {
        rect
    };
    // Painted on fixed lines: name over location, so both rows of every entry
    // share one baseline and one left edge.
    let metrics = library_row_metrics(row_rect, wide);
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
    let shown_stores = if stores.is_empty() {
        vec![game.store.clone()]
    } else {
        stores.clone()
    };
    for store in shown_stores.iter().take(3) {
        badge(&mut badge_ui, store);
    }
    let note = if running {
        format!("RUNNING NOW · {} · {}", game.source, game.install_dir)
    } else {
        format!("{} · {}", game.source, game.install_dir)
    };
    let mut extra_note = String::new();
    if !imported_before_label.is_empty() {
        extra_note.push_str(&format!(" · {imported_before_label}"));
    }
    if !platforms.is_empty() {
        extra_note.push_str(&format!(" · {}", platforms.join(", ")));
    }
    let note = if extra_note.is_empty() {
        note
    } else {
        format!("{note}{extra_note}")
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
    // One "This is not a game" button and a Delete from library action on
    // every app row. On a narrow window they sit on their own line.
    let actions_rect = if wide {
        Rect::from_min_size(
            egui::pos2(
                rect.right() - 56.0 - GAP_MD - LIB_ACTION_W,
                rect.top() + (LIB_ROW_H - ACTION_H) * 0.5,
            ),
            Vec2::new(LIB_ACTION_W, ACTION_H),
        )
    } else {
        // Both labels use the full row width at 640, so the pair never runs
        // past the left edge of the card. The action line is centred in the
        // extra strip under the game details.
        Rect::from_min_size(
            egui::pos2(
                rect.left(),
                rect.top() + LIB_ROW_H + (LIB_ROW_EXTRA_H - ACTION_H) * 0.5,
            ),
            Vec2::new(rect.width().max(120.0), ACTION_H),
        )
    };
    // On a narrow row, keep the switch on the action line when all five
    // controls fit there so they share one height and one centre line. Very
    // narrow cards keep the switch in its own top-right cell.
    let all_action_w = pill_button_width(ui, None, "Hide")
        + ACTION_H
        + action_width(ui, "THIS IS NOT A GAME")
        + action_width(ui, "DELETE FROM LIBRARY")
        + SWITCH_W
        + GAP_SM * 4.0;
    let switch_in_actions = !wide && all_action_w <= actions_rect.width();
    let track_label = format!("Track {}", game.name);
    if !switch_in_actions {
        let mut switch_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(metrics.switch)
                .layout(Layout::right_to_left(Align::Center)),
        );
        if switch_sized(&mut switch_ui, &track_label, tracked, ACTION_H).changed() {
            action = LibraryAction::Toggle(*tracked);
        }
    }
    let mut actions_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(actions_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    actions_ui.spacing_mut().item_spacing.x = GAP_SM;
    if switch_in_actions && switch_sized(&mut actions_ui, &track_label, tracked, ACTION_H).changed()
    {
        action = LibraryAction::Toggle(*tracked);
    }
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
    if quiet_button_sized(&mut actions_ui, "Hide", ACTION_H).clicked() {
        action = LibraryAction::Hide;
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

/// Count labels for the Library page and sidebar. `found_on_pc` counts games
/// the scan found on this PC; `tracked_on_pc` counts the ones still tracked.
/// The sidebar badge shows the same `tracked_on_pc` number, so the badge and
/// the page always agree for the same data.
pub(super) fn library_counts_label(found_on_pc: usize, tracked_on_pc: usize) -> String {
    format!("{found_on_pc} FOUND ON THIS PC · {tracked_on_pc} TRACKED ON THIS PC")
}

/// Sidebar badge for the tracked games the Library page lists. It takes the
/// page's `TRACKED ON THIS PC` count, so the two numbers cannot disagree.
pub(super) fn library_nav_count(tracked_on_pc: usize) -> String {
    format!("{tracked_on_pc} TRACKED")
}

/// Scan-found games the Library page lists: ignored apps, removed apps,
/// hidden titles and private titles are left out.
pub(super) fn library_visible<'a>(
    results: &'a [crate::scan::ScannedGame],
    config: &crate::config::Config,
) -> Vec<&'a crate::scan::ScannedGame> {
    results
        .iter()
        .filter(|game| {
            !config.is_app_ignored(&game.name, &game.exe_path, &game.install_dir)
                && !config.is_app_removed(&game.name, &game.exe_path, &game.install_dir)
                && !config.is_hidden_title(&game.name)
                && !config.is_game_private(&game.name)
        })
        .collect()
}

/// Tracked games the Library page lists (scan results on this PC). The page's
/// `TRACKED ON THIS PC` count and the sidebar badge both come from here, so
/// the two numbers always agree. `manual` holds the tracked game-name
/// mappings and `detected` the running apps the detector found.
pub(super) fn library_tracked_count(
    results: &[crate::scan::ScannedGame],
    config: &crate::config::Config,
    manual: &BTreeMap<String, String>,
    detected: &[crate::gamedetect::AutoGame],
) -> usize {
    library_visible(results, config)
        .into_iter()
        .filter(|game| crate::scan::is_tracked(game, config, manual, detected))
        .count()
}

/// True when the Library card header has room for the heading and the full
/// counts line on one row. Narrow windows stack the line under the heading so
/// no count is clipped.
pub(super) fn library_counts_inline(
    card_width: f32,
    counts_width: f32,
    heading_width: f32,
) -> bool {
    counts_width + heading_width + GAP_SM <= card_width
}

/// Drag grip for a play-order row: six painted dots, so the handle never
/// needs a glyph the bundled fonts do not have.
pub(super) fn drag_grip(ui: &mut Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(12.0, 16.0), Sense::click_and_drag());
    let response = response.on_hover_text("Drag to reorder");
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        for col in [-2.5_f32, 2.5] {
            for row in [-4.0_f32, 0.0, 4.0] {
                painter.circle_filled(rect.center() + Vec2::new(col, row), 1.3, faint_color());
            }
        }
    }
    response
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
        // Only games whose process runs now, not the 15-minute recent list.
        let running_games = snapshot.detected_running;
        let needle = self.scan_search.trim().to_lowercase();
        let stats = library_stats(&self.cache.all);
        let extras_for_filter = self.shared.extras_snapshot();
        let library_id = ui.make_persistent_id(LIBRARY_UI_ID);
        let mut lib_state = ui
            .data(|data| data.get_temp::<LibraryUiState>(library_id))
            .unwrap_or_default();
        let visible = library_visible(&state.results, &config);
        let mut filtered = visible
            .iter()
            .copied()
            .filter(|game| {
                let details = self.shared.game_details(&game.name);
                library_matches_filter(
                    game,
                    &extras_for_filter,
                    details.as_ref(),
                    &lib_state.filter,
                ) && (needle.is_empty()
                    || game.name.to_lowercase().contains(&needle)
                    || game.store.to_lowercase().contains(&needle)
                    || game.source.to_lowercase().contains(&needle)
                    || game.install_dir.to_lowercase().contains(&needle))
            })
            .collect::<Vec<_>>();
        filtered = sort_library(filtered, &stats, lib_state.sort);
        let merged_badges = merged_store_badges(&filtered);
        let mut seen_titles = std::collections::BTreeSet::new();
        filtered.retain(|game| seen_titles.insert(game.name.trim().to_lowercase()));
        let all_visible_keys: Vec<String> =
            filtered.iter().map(|game| library_game_key(game)).collect();
        let selected_games = |state: &LibraryUiState| -> Vec<crate::scan::ScannedGame> {
            visible
                .iter()
                .filter(|game| state.selected.contains(&library_game_key(game)))
                .map(|game| (*game).clone())
                .collect()
        };
        let tracked_count = library_tracked_count(&state.results, &config, &manual, &detected);
        let mut toggle: Option<(crate::scan::ScannedGame, bool)> = None;
        let mut ignore: Option<crate::scan::ScannedGame> = None;
        let mut delete: Option<crate::scan::ScannedGame> = None;
        let mut rename: Option<crate::scan::ScannedGame> = None;
        let mut use_suggestion: Option<(crate::scan::ScannedGame, String)> = None;
        let mut rescan = false;
        let mut add_game = false;
        let mut clear_search = false;
        let mut hide_game: Option<crate::scan::ScannedGame> = None;
        let mut bulk_toggle = false;
        let mut bulk_select_all = false;
        let mut bulk_clear = false;
        let mut bulk_mark = false;
        let mut bulk_delete_confirm = false;
        let mut bulk_delete_now = false;
        let mut bulk_cancel_delete = false;
        let mut bulk_tag_now = false;
        let mut bulk_shelf_now = false;
        let mut chosen_library_sort: Option<LibrarySort> = None;
        egui::ScrollArea::vertical()
            .id_salt("library-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(page_content_width(ui.ctx().content_rect().width()));
                card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let scan_failed = state.status.starts_with("Scan failed");
                    let counts = if state.scanning || scan_failed {
                        state.status.clone()
                    } else {
                        library_counts_label(visible.len(), tracked_count)
                    };
                    let counts_width = ui
                        .painter()
                        .layout_no_wrap(counts.clone(), mono_medium(8.0), muted_color())
                        .size()
                        .x;
                    let heading_width = 15.0
                        + 6.0
                        + ui.painter()
                            .layout_no_wrap("FOUND GAMES".into(), mono_medium(10.0), muted_color())
                            .size()
                            .x;
                    if library_counts_inline(ui.available_width(), counts_width, heading_width) {
                        ui.horizontal(|ui| {
                            section_icon(ui, "library", "Found games");
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(mono_label(counts, 8.0));
                            });
                        });
                    } else {
                        section_icon(ui, "library", "Found games");
                        ui.add_space(GAP_XS);
                        ui.add(egui::Label::new(mono_label(counts, 8.0)).wrap());
                    }
                    ui.add_space(GAP_SM);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP_SM;
                        egui::ComboBox::from_id_salt("library-sort")
                            .width(150.0)
                            .selected_text(
                                RichText::new(lib_state.sort.label())
                                    .font(FontId::proportional(10.5)),
                            )
                            .show_ui(ui, |ui| {
                                for option in LibrarySort::ALL {
                                    if ui
                                        .selectable_label(lib_state.sort == option, option.label())
                                        .clicked()
                                    {
                                        chosen_library_sort = Some(option);
                                    }
                                }
                            });
                        if secondary_button(
                            ui,
                            if lib_state.bulk { "Done selecting" } else { "Select" },
                        )
                        .clicked()
                        {
                            bulk_toggle = true;
                        }
                        if lib_state.bulk {
                            let count = selected_games(&lib_state).len();
                            ui.label(mono_label(format!("{count} SELECTED"), 8.0));
                            if quiet_button(ui, "Select all shown").clicked() {
                                bulk_select_all = true;
                            }
                            if count > 0 && quiet_button(ui, "Clear").clicked() {
                                bulk_clear = true;
                            }
                            if count > 0
                                && secondary_icon_button(
                                    ui,
                                    "eye-off",
                                    &format!("Mark {count} not a game"),
                                )
                                .clicked()
                            {
                                bulk_mark = true;
                            }
                            if count > 0
                                && danger_icon_button(
                                    ui,
                                    "trash",
                                    &format!("Delete {count} from library"),
                                )
                                .clicked()
                            {
                                bulk_delete_confirm = true;
                            }
                            if count > 0 {
                                text_field(ui, "lib-bulk-tag", &mut lib_state.bulk_tag, "Tag / platform", 110.0, 28.0);
                                if secondary_button(ui, "Tag selected").clicked() {
                                    bulk_tag_now = true;
                                }
                                text_field(ui, "lib-bulk-shelf", &mut lib_state.bulk_shelf, "Shelf name", 110.0, 28.0);
                                if secondary_button(ui, "Move to shelf").clicked() {
                                    bulk_shelf_now = true;
                                }
                            }
                        }
                    });
                    ui.add_space(GAP_XS);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP_SM, GAP_SM);
                        if secondary_button(ui, "Refresh metadata").clicked() {
                            let names: Vec<String> = visible.iter().map(|game| game.name.clone()).collect();
                            self.shared.start_metadata_refresh(names);
                        }
                        if let Some((done, total, message)) = self.shared.metadata_refresh_status() {
                            ui.label(mono_label(format!("{done}/{total} · {message}"), 8.0));
                        }
                    });
                    ui.add_space(GAP_XS);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(GAP_XS, GAP_XS);
                        ui.label(mono_label("FILTERS", 8.0));
                        text_field(ui, "lib-filter-store", &mut lib_state.filter.store, "Store", 90.0, 28.0);
                        text_field(ui, "lib-filter-genre", &mut lib_state.filter.genre, "Genre", 90.0, 28.0);
                        text_field(ui, "lib-filter-year", &mut lib_state.filter.year, "Year", 60.0, 28.0);
                        text_field(ui, "lib-filter-length", &mut lib_state.filter.length, "Length h/short", 95.0, 28.0);
                        text_field(ui, "lib-filter-status", &mut lib_state.filter.status, "Status", 85.0, 28.0);
                        text_field(ui, "lib-view-name", &mut lib_state.view_name, "View name", 110.0, 28.0);
                        if secondary_button(ui, "Save view").clicked() {
                            let mut view = lib_state.filter.clone();
                            view.name = lib_state.view_name.clone();
                            let mut saved = false;
                            self.shared.update_extras(|extras| {
                                saved = extras.save_library_view(view);
                            });
                            if saved {
                                lib_state.view_name.clear();
                            }
                        }
                    });
                    let saved_views = self.shared.extras_snapshot().library_views;
                    if !saved_views.is_empty() {
                        let mut apply_view: Option<crate::extras::LibraryView> = None;
                        let mut remove_view: Option<String> = None;
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(GAP_XS, GAP_XS);
                            ui.label(mono_label("SAVED VIEWS", 8.0));
                            for view in saved_views.iter().take(8) {
                                if secondary_button(ui, &view.name).clicked() {
                                    apply_view = Some(view.clone());
                                }
                                if secondary_icon_button(ui, "trash", &format!("Remove view {}", view.name)).clicked() {
                                    remove_view = Some(view.name.clone());
                                }
                            }
                        });
                        if let Some(view) = apply_view {
                            lib_state.filter = view;
                        }
                        if let Some(name) = remove_view {
                            self.shared.update_extras(|extras| {
                                extras.remove_library_view(&name);
                            });
                        }
                    }
                    if lib_state.bulk && lib_state.confirm_bulk_delete {
                        let count = selected_games(&lib_state).len();
                        ui.add_space(GAP_SM);
                        Frame::NONE
                            .fill(with_alpha(crate::ui_theme::bad(), 20))
                            .stroke(Stroke::new(
                                1.0_f32,
                                with_alpha(crate::ui_theme::bad(), 110),
                            ))
                            .corner_radius(RADIUS)
                            .inner_margin(Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "Delete {count} selected games and all their sessions for good? This cannot be undone."
                                        ))
                                        .font(FontId::proportional(11.0))
                                        .color(text_color()),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(GAP_XS);
                                ui.horizontal_wrapped(|ui| {
                                    if danger_icon_button(ui, "trash", &format!("Delete {count}"))
                                        .clicked()
                                    {
                                        bulk_delete_now = true;
                                    }
                                    if secondary_button(ui, "Cancel").clicked() {
                                        bulk_cancel_delete = true;
                                    }
                                });
                            });
                    }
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
                        let extras = self.shared.extras_snapshot();
                        for scan_game in filtered {
                            let mut tracked =
                                crate::scan::is_tracked(scan_game, &config, &manual, &detected);
                            let game = scan_game;
                            let running =
                                crate::scan::is_running_now(game, &live, &running_games);
                            let poster = self.library_poster(ui.ctx(), game);
                            let icon = self.library_icon(ui.ctx(), game);
                            let suggestion = self.shared.cover_suggestion(&game.name);
                            let entry = LibraryEntry { game, suggestion };
                            let game = &entry;
                            let row_key = library_game_key(scan_game);
                            let selected = lib_state.selected.contains(&row_key);
                            match library_row(
                                ui,
                                game,
                                running,
                                &mut tracked,
                                poster.as_ref(),
                                icon.as_ref(),
                                LibraryRowOptions {
                                    bulk: lib_state.bulk,
                                    selected,
                                    imported_before_label: extras
                                        .before_game_label(&scan_game.name)
                                        .unwrap_or_default(),
                                    platforms: extras.platforms_for(&scan_game.name),
                                    stores: merged_badges
                                        .get(&scan_game.name.trim().to_lowercase())
                                        .cloned()
                                        .unwrap_or_default(),
                                },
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
                                LibraryAction::Hide => hide_game = Some(scan_game.clone()),
                                LibraryAction::Select(on) => {
                                    if on {
                                        lib_state.selected.insert(row_key);
                                    } else {
                                        lib_state.selected.remove(&row_key);
                                    }
                                }
                                LibraryAction::None => {}
                            }
                        }
                    }
                });
                ui.add_space(GAP_LG);
                self.play_order_card(ui);
                ui.add_space(GAP_LG);
                self.launcher_card(ui, &mut lib_state, &state.results);
                ui.add_space(GAP_LG);
                self.shelves_card(ui, &mut lib_state);
                ui.add_space(GAP_LG);
            });
        if let Some(sort) = chosen_library_sort {
            lib_state.sort = sort;
        }
        if bulk_toggle {
            lib_state.bulk = !lib_state.bulk;
            lib_state.selected.clear();
            lib_state.confirm_bulk_delete = false;
        }
        if bulk_select_all {
            for key in &all_visible_keys {
                lib_state.selected.insert(key.clone());
            }
        }
        if bulk_clear {
            lib_state.selected.clear();
            lib_state.confirm_bulk_delete = false;
        }
        if bulk_delete_confirm {
            lib_state.confirm_bulk_delete = true;
        }
        if bulk_cancel_delete {
            lib_state.confirm_bulk_delete = false;
        }
        if bulk_mark {
            let picked = selected_games(&lib_state);
            for game in &picked {
                self.shared
                    .mark_not_a_game(&game.name, &game.exe_path, &game.install_dir);
            }
            self.notice = Some(format!(
                "Marked {} {} not a game.",
                picked.len(),
                if picked.len() == 1 { "app" } else { "apps" }
            ));
            lib_state.selected.clear();
            lib_state.bulk = false;
            lib_state.confirm_bulk_delete = false;
        }
        if bulk_tag_now {
            let picked = selected_games(&lib_state);
            let tag = lib_state.bulk_tag.trim().to_string();
            let platform = crate::extras::PLATFORMS
                .iter()
                .find(|item| item.eq_ignore_ascii_case(&tag))
                .map(|item| (*item).to_string())
                .unwrap_or_else(|| "Other".to_string());
            if !tag.is_empty() {
                for game in &picked {
                    let name = game.name.clone();
                    let value = platform.clone();
                    self.shared.update_extras(|extras| {
                        extras.set_tag(&name, &value);
                    });
                }
                self.notice = Some(format!("Tagged {} selected game(s).", picked.len()));
            } else {
                self.notice = Some(
                    "Type a platform tag first (Steam, Epic, GOG, Console, Emulator or Other)."
                        .into(),
                );
            }
        }
        if bulk_shelf_now {
            let picked = selected_games(&lib_state);
            let shelf_name = lib_state.bulk_shelf.trim().to_string();
            let shelf_id = self
                .shared
                .extras_snapshot()
                .shelves
                .iter()
                .find(|shelf| shelf.name.eq_ignore_ascii_case(&shelf_name))
                .map(|shelf| shelf.id.clone());
            if let Some(id) = shelf_id {
                let mut moved = 0usize;
                for game in &picked {
                    let name = game.name.clone();
                    let mut ok = false;
                    self.shared.update_extras(|extras| {
                        ok = extras.add_to_shelf(&id, &name).is_ok();
                    });
                    if ok {
                        moved += 1;
                    }
                }
                self.notice = Some(format!("Moved {moved} selected game(s) to {shelf_name}."));
            } else {
                self.notice = Some(
                    "No shelf has that exact name. Create it under Shelves & tier list first."
                        .into(),
                );
            }
        }
        if bulk_delete_now {
            let picked = selected_games(&lib_state);
            for game in &picked {
                self.shared
                    .delete_app(&game.name, &game.exe_path, &game.install_dir);
            }
            self.notice = Some(format!(
                "Deleted {} {} and their sessions.",
                picked.len(),
                if picked.len() == 1 { "game" } else { "games" }
            ));
            lib_state.selected.clear();
            lib_state.bulk = false;
            lib_state.confirm_bulk_delete = false;
        }
        if let Some(game) = hide_game {
            let name = game.name.clone();
            self.shared
                .update_config(|config| config.set_title_hidden(&name, true));
            self.notice = Some(format!(
                "Hidden {name} from the library. Its sessions are kept. Restore it in Settings."
            ));
        }
        ui.data_mut(|data| data.insert_temp(library_id, lib_state));
        if rescan {
            self.scan_started = true;
            self.shared.start_scan();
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
        }
        if let Some(game) = ignore {
            self.shared
                .mark_not_a_game(&game.name, &game.exe_path, &game.install_dir);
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
            if let Err(err) = self.shared.rename_library_game(&game, &name) {
                self.notice = Some(err);
            }
        }
    }

    /// Plan queue and saved play-history order. Rows reorder by dragging the
    /// handle or with the Up/Down buttons; the order is saved in play_order.json.
    fn play_order_card(&mut self, ui: &mut Ui) {
        #[derive(Clone, Copy)]
        struct PlayOrderDrag {
            list: u8,
            from: usize,
        }
        fn tiny_button(ui: &mut Ui, label: &str) -> bool {
            ui.add(
                egui::Button::new(RichText::new(label).font(mono(8.0)).color(muted_color()))
                    .frame(false),
            )
            .clicked()
        }
        #[allow(clippy::too_many_arguments)]
        fn order_row(
            ui: &mut Ui,
            list_id: u8,
            index: usize,
            len: usize,
            name: &str,
            drag: &mut Option<PlayOrderDrag>,
            target: &mut Option<(u8, usize, usize)>,
            removable: bool,
        ) -> (bool, bool, bool) {
            let mut up = false;
            let mut down = false;
            let mut removed = false;
            let response = ui.horizontal(|ui| {
                let handle = drag_grip(ui);
                if handle.drag_started() {
                    *drag = Some(PlayOrderDrag {
                        list: list_id,
                        from: index,
                    });
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(name)
                            .font(FontId::proportional(11.0))
                            .color(text_color()),
                    )
                    .truncate(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if removable && tiny_button(ui, "Remove") {
                        removed = true;
                    }
                    if index + 1 < len && tiny_button(ui, "Down") {
                        down = true;
                    }
                    if index > 0 && tiny_button(ui, "Up") {
                        up = true;
                    }
                });
            });
            let rect = response.response.rect;
            let active = drag
                .as_ref()
                .map(|current| current.list == list_id)
                .unwrap_or(false);
            if active {
                if let Some(pointer) = ui.ctx().pointer_interact_pos() {
                    if rect.contains(pointer) {
                        if let Some(current) = drag.as_ref() {
                            if current.from != index {
                                *target = Some((list_id, current.from, index));
                            }
                        }
                        ui.painter()
                            .rect_filled(rect, RADIUS, with_alpha(accent(), 16));
                    }
                }
            }
            (up, down, removed)
        }

        let mut order = self.shared.play_order();
        let played = crate::playorder::played_games(&self.cache.all);
        let history = crate::playorder::ordered_history(&order, &played);
        let drag_id = ui.make_persistent_id("play-order-drag");
        let mut drag: Option<PlayOrderDrag> = ui.data(|data| data.get_temp(drag_id));
        let mut target: Option<(u8, usize, usize)> = None;
        let mut move_plan: Option<(usize, usize)> = None;
        let mut remove_plan: Option<usize> = None;
        let mut move_history: Option<(usize, usize)> = None;
        let mut add_plan = false;
        let history_snapshot = history.clone();
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "list-view", "Play order", Some("Plan & history"));
            ui.label(mono_label("PLAN QUEUE", 8.0));
            if order.plan.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new("The plan queue is empty. Add games you plan to play next.")
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    )
                    .wrap(),
                );
            } else {
                for (index, name) in order.plan.clone().iter().enumerate() {
                    let (up, down, removed) = order_row(
                        ui,
                        0,
                        index,
                        order.plan.len(),
                        name,
                        &mut drag,
                        &mut target,
                        true,
                    );
                    if up && index > 0 {
                        move_plan = Some((index, index - 1));
                    } else if down && index + 1 < order.plan.len() {
                        move_plan = Some((index, index + 1));
                    } else if removed {
                        remove_plan = Some(index);
                    }
                }
            }
            ui.add_space(GAP_XS);
            ui.horizontal_wrapped(|ui| {
                text_field(
                    ui,
                    "plan-add",
                    &mut self.plan_input,
                    "Add a game to the plan",
                    200.0,
                    32.0,
                );
                if secondary_button(ui, "Add to plan").clicked() {
                    add_plan = true;
                }
            });
            ui.add_space(GAP_SM);
            ui.label(mono_label("PLAY HISTORY ORDER", 8.0));
            if history_snapshot.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "No played games yet. Games appear here after their first session.",
                        )
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                    )
                    .wrap(),
                );
            } else {
                for (index, name) in history_snapshot.iter().enumerate() {
                    let (up, down, _) = order_row(
                        ui,
                        1,
                        index,
                        history_snapshot.len(),
                        name,
                        &mut drag,
                        &mut target,
                        false,
                    );
                    if up && index > 0 {
                        move_history = Some((index, index - 1));
                    } else if down && index + 1 < history_snapshot.len() {
                        move_history = Some((index, index + 1));
                    }
                }
            }
            ui.data_mut(|data| data.insert_temp(drag_id, drag));
            if let Some((list, from, to)) = target.take() {
                if list == 0 {
                    move_plan = Some((from, to));
                } else {
                    move_history = Some((from, to));
                }
            }
            if ui.input(|input| input.pointer.any_released()) {
                ui.data_mut(|data| data.insert_temp(drag_id, Option::<PlayOrderDrag>::None));
            }
        });
        let mut save = false;
        if let Some((from, to)) = move_plan {
            save |= crate::playorder::move_item(&mut order.plan, from, to);
        }
        if let Some(index) = remove_plan {
            if index < order.plan.len() {
                order.plan.remove(index);
                save = true;
            }
        }
        if add_plan {
            let name = self.plan_input.clone();
            if crate::playorder::add_plan_item(&mut order, &name) {
                self.plan_input.clear();
                save = true;
            } else if !name.trim().is_empty() {
                self.notice = Some(format!("{name} is already in the plan queue."));
            }
        }
        if let Some((from, to)) = move_history {
            let mut next = history;
            if crate::playorder::move_item(&mut next, from, to) {
                order.history = next;
                save = true;
            }
        }
        if save {
            if let Err(err) = self.shared.save_play_order(&order) {
                self.notice = Some(err);
            }
        }
    }

    /// Game launcher, favourites and real metadata lookup. The target is a
    /// scanned installed game; launching uses its real executable or Steam id.
    fn launcher_card(
        &mut self,
        ui: &mut Ui,
        state: &mut LibraryUiState,
        results: &[crate::scan::ScannedGame],
    ) {
        let extras = self.shared.extras_snapshot();
        let key = |game: &crate::scan::ScannedGame| format!("{}\u{1f}{}", game.name, game.exe_path);
        let selected = results
            .iter()
            .find(|game| key(game) == state.launch_pick)
            .or_else(|| results.first())
            .cloned();
        let mut launch_now = false;
        let mut details_now = false;
        let mut toggle_favourite = false;
        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "library", "Launcher & favourites", Some("Installed games"));
            ui.add(
                egui::Label::new(
                    RichText::new("Launch an installed game from the Library scan, keep favourites, and look up real IGDB or Steam details through the existing poster endpoint. Nothing is launched or fetched until you click.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_SM);
            if results.is_empty() {
                ui.label(
                    RichText::new("No installed games are listed yet. Wait for the Library scan or click Rescan.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
            } else if let Some(game) = &selected {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP_SM;
                    egui::ComboBox::from_id_salt("launcher-game-pick")
                        .width(240.0)
                        .selected_text(
                            RichText::new(format!("{} ({})", game.name, game.store))
                                .font(FontId::proportional(10.5)),
                        )
                        .show_ui(ui, |ui| {
                            for item in results.iter().take(300) {
                                let item_key = key(item);
                                if ui
                                    .selectable_label(
                                        state.launch_pick == item_key,
                                        format!("{} ({})", item.name, item.store),
                                    )
                                    .clicked()
                                {
                                    state.launch_pick = item_key;
                                }
                            }
                        });
                });
                let is_favourite = extras.is_favourite(&game.name);
                let metadata = self.shared.game_details(&game.name);
                ui.add_space(GAP_XS);
                let meta_line = match (&metadata, is_favourite) {
                    (Some(details), true) => format!(
                        "Favourite · {} · {}",
                        details.source_label(),
                        details.release_label()
                    ),
                    (Some(details), false) => format!(
                        "{} · {}",
                        details.source_label(),
                        details.release_label()
                    ),
                    (None, true) => "Favourite · metadata not looked up yet".into(),
                    (None, false) => "Metadata not looked up yet".into(),
                };
                ui.label(
                    RichText::new(format!("{} — {}", game.name, meta_line.trim_end_matches(" · ")))
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
                ui.add_space(GAP_XS);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP_SM;
                    if primary_button(ui, "Launch").clicked() {
                        launch_now = true;
                    }
                    if secondary_button(ui, "Details & metadata").clicked() {
                        details_now = true;
                    }
                    if secondary_button(
                        ui,
                        if is_favourite { "Unfavourite" } else { "Favourite" },
                    )
                    .clicked()
                    {
                        toggle_favourite = true;
                    }
                });
            }
            if !extras.favourites.is_empty() {
                ui.add_space(GAP_SM);
                ui.label(mono_label(
                    format!("FAVOURITES · {}", extras.favourites.len()),
                    8.0,
                ));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP_XS;
                    for name in &extras.favourites {
                        ui.label(
                            RichText::new(name)
                                .font(FontId::proportional(10.5))
                                .color(text_color()),
                        );
                    }
                });
            }
        });
        if toggle_favourite {
            if let Some(game) = &selected {
                let name = game.name.clone();
                let next = !extras.is_favourite(&name);
                self.shared.update_extras(|extras| {
                    extras.set_favourite(&name, next);
                });
            }
        }
        if launch_now {
            if let Some(game) = &selected {
                self.notice = Some(match crate::launcher::launch(game) {
                    Ok(message) => message,
                    Err(err) => err,
                });
            }
        }
        if details_now {
            if let Some(game) = &selected {
                self.dialog = Some(Dialog::GameDetails(crate::dialogs::GameDetailsDialog::new(
                    &self.shared,
                    game.clone(),
                )));
            }
        }
    }

    /// Custom shelves and tier ranking. Games move by dragging the handle or
    /// with the Up/Down buttons; everything saves in extras.json.
    fn shelves_card(&mut self, ui: &mut Ui, state: &mut LibraryUiState) {
        #[derive(Clone, Debug, PartialEq)]
        struct ShelfDrag {
            shelf: String,
            from: usize,
        }
        #[derive(Clone, Debug, PartialEq)]
        struct TierDrag {
            row: String,
            from: usize,
        }
        fn tiny(ui: &mut Ui, label: &str) -> bool {
            ui.add(
                egui::Button::new(RichText::new(label).font(mono(8.0)).color(muted_color()))
                    .frame(false),
            )
            .clicked()
        }
        let extras = self.shared.extras_snapshot();
        let mut create_shelf = false;
        let mut delete_shelf: Option<String> = None;
        let mut add_game: Option<(String, String)> = None;
        let mut remove_game: Option<(String, String)> = None;
        let mut shelf_move: Option<(String, usize, usize)> = None;
        let mut tier_assign: Option<(String, String)> = None;
        let mut tier_unassign: Option<String> = None;
        let mut tier_move: Option<(String, usize, usize)> = None;
        let mut tier_row_move: Option<(usize, usize)> = None;
        let shelf_drag_id = ui.make_persistent_id("shelf-game-drag");
        let mut shelf_drag: Option<ShelfDrag> = ui.data(|data| data.get_temp(shelf_drag_id));
        let tier_drag_id = ui.make_persistent_id("tier-game-drag");
        let mut tier_drag: Option<TierDrag> = ui.data(|data| data.get_temp(tier_drag_id));

        tight_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            card_heading(ui, "list-view", "Shelves & tier list", Some("Drag to reorder"));
            ui.add(
                egui::Label::new(
                    RichText::new("Custom shelves and a tier ranking of your games. Drag the handle or use Up/Down. Saved in extras.json and shown on your web profile.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_SM);
            ui.label(mono_label("SHELVES", 8.0));
            if extras.shelves.is_empty() {
                ui.label(
                    RichText::new("No shelves yet. Create a named shelf, then add games to it.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
            }
            for shelf in &extras.shelves {
                ui.add_space(GAP_XS);
                soft_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&shelf.name)
                                .font(FontId::proportional(11.5))
                                .color(text_color()),
                        );
                        ui.label(mono_label(format!("{} GAMES", shelf.games.len()), 8.0));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if tiny(ui, "Delete") {
                                delete_shelf = Some(shelf.id.clone());
                            }
                        });
                    });
                    for (index, game) in shelf.games.iter().enumerate() {
                        let response = ui.horizontal(|ui| {
                            let handle = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new("::").font(mono(9.0)).color(faint_color()),
                                    )
                                    .sense(Sense::click_and_drag()),
                                )
                                .on_hover_text("Drag to reorder");
                            if handle.drag_started() {
                                shelf_drag = Some(ShelfDrag {
                                    shelf: shelf.id.clone(),
                                    from: index,
                                });
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(game)
                                        .font(FontId::proportional(11.0))
                                        .color(text_color()),
                                )
                                .truncate(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if tiny(ui, "Remove") {
                                    remove_game = Some((shelf.id.clone(), game.clone()));
                                }
                                if index + 1 < shelf.games.len() && tiny(ui, "Down") {
                                    shelf_move = Some((shelf.id.clone(), index, index + 1));
                                }
                                if index > 0 && tiny(ui, "Up") {
                                    shelf_move = Some((shelf.id.clone(), index, index - 1));
                                }
                            });
                        });
                        let rect = response.response.rect;
                        if shelf_drag
                            .as_ref()
                            .map(|drag| drag.shelf == shelf.id)
                            .unwrap_or(false)
                        {
                            if let Some(pointer) = ui.ctx().pointer_interact_pos() {
                                if rect.contains(pointer) {
                                    if let Some(drag) = shelf_drag.as_ref() {
                                        if drag.from != index {
                                            shelf_move =
                                                Some((shelf.id.clone(), drag.from, index));
                                        }
                                    }
                                    ui.painter()
                                        .rect_filled(rect, RADIUS, with_alpha(accent(), 16));
                                }
                            }
                        }
                    }
                    ui.add_space(GAP_XS);
                    let input = state.shelf_inputs.entry(shelf.id.clone()).or_default();
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP_SM;
                        text_field(
                            ui,
                            &format!("shelf-add-{}", shelf.id),
                            input,
                            "Add a game to this shelf",
                            170.0,
                            30.0,
                        );
                        if secondary_button(ui, "Add").clicked() && !input.trim().is_empty() {
                            add_game = Some((shelf.id.clone(), input.trim().to_string()));
                        }
                    });
                });
            }
            ui.horizontal_wrapped(|ui| {
                text_field(
                    ui,
                    "shelf-name",
                    &mut state.shelf_name,
                    "New shelf name",
                    180.0,
                    32.0,
                );
                if secondary_button(ui, "Create shelf").clicked() {
                    create_shelf = true;
                }
            });
            ui.add_space(GAP_SM);
            ui.label(mono_label("TIER LIST (DRAG GAMES BETWEEN TIERS)", 8.0));
            for (row_index, row) in extras.tiers.rows.iter().enumerate() {
                ui.add_space(GAP_XS);
                let row_frame = soft_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&row.label)
                                .font(mono_medium(11.0))
                                .color(accent()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if row_index + 1 < extras.tiers.rows.len() && tiny(ui, "Down") {
                                tier_row_move = Some((row_index, row_index + 1));
                            }
                            if row_index > 0 && tiny(ui, "Up") {
                                tier_row_move = Some((row_index, row_index - 1));
                            }
                        });
                    });
                    if row.games.is_empty() {
                        ui.label(
                            RichText::new("No games in this tier yet.")
                                .font(FontId::proportional(10.0))
                                .color(faint_color()),
                        );
                    }
                    for (index, game) in row.games.iter().enumerate() {
                        let response = ui.horizontal(|ui| {
                            let handle = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new("::").font(mono(9.0)).color(faint_color()),
                                    )
                                    .sense(Sense::click_and_drag()),
                                )
                                .on_hover_text("Drag to another tier or position");
                            if handle.drag_started() {
                                tier_drag = Some(TierDrag {
                                    row: row.id.clone(),
                                    from: index,
                                });
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(game)
                                        .font(FontId::proportional(11.0))
                                        .color(text_color()),
                                )
                                .truncate(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if tiny(ui, "Unrank") {
                                    tier_unassign = Some(game.clone());
                                }
                                if index + 1 < row.games.len() && tiny(ui, "Down") {
                                    tier_move = Some((row.id.clone(), index, index + 1));
                                }
                                if index > 0 && tiny(ui, "Up") {
                                    tier_move = Some((row.id.clone(), index, index - 1));
                                }
                            });
                        });
                        let rect = response.response.rect;
                        if tier_drag.is_some() {
                            if let Some(pointer) = ui.ctx().pointer_interact_pos() {
                                if rect.contains(pointer) {
                                    tier_assign = Some((game.clone(), row.id.clone()));
                                    ui.painter()
                                        .rect_filled(rect, RADIUS, with_alpha(accent(), 16));
                                }
                            }
                        }
                    }
                });
                // Dropping on the row background moves the dragged game into this tier.
                if tier_drag.is_some() {
                    let rect = row_frame.response.rect;
                    if let Some(pointer) = ui.ctx().pointer_interact_pos() {
                        if rect.contains(pointer) {
                            if let Some(drag) = tier_drag.as_ref() {
                                if drag.row != row.id {
                                    if let Some(trailing) = extras
                                        .tiers
                                        .rows
                                        .iter()
                                        .find(|candidate| candidate.id == drag.row)
                                        .and_then(|candidate| candidate.games.get(drag.from))
                                    {
                                        tier_assign = Some((trailing.clone(), row.id.clone()));
                                    }
                                }
                            }
                            ui.painter()
                                .rect_stroke(rect, RADIUS, Stroke::new(1.0_f32, accent()), StrokeKind::Inside);
                        }
                    }
                }
            }
            if !extras.tiers.unranked.is_empty() {
                ui.add_space(GAP_XS);
                ui.label(mono_label("UNRANKED", 8.0));
                for game in &extras.tiers.unranked {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(game)
                                .font(FontId::proportional(11.0))
                                .color(muted_color()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if tiny(ui, "Remove") {
                                tier_unassign = Some(game.clone());
                            }
                        });
                    });
                }
            }
            ui.add_space(GAP_XS);
            let target_label = extras
                .tiers
                .rows
                .iter()
                .find(|row| row.id == state.tier_target)
                .map(|row| row.label.clone())
                .unwrap_or_else(|| extras.tiers.rows.first().map(|row| row.label.clone()).unwrap_or_default());
            ui.horizontal_wrapped(|ui| {
                text_field(
                    ui,
                    "tier-game",
                    &mut state.tier_game,
                    "Game to place in a tier",
                    170.0,
                    30.0,
                );
                egui::ComboBox::from_id_salt("tier-row-pick")
                    .selected_text(target_label)
                    .show_ui(ui, |ui| {
                        for row in &extras.tiers.rows {
                            if ui
                                .selectable_label(state.tier_target == row.id, &row.label)
                                .clicked()
                            {
                                state.tier_target = row.id.clone();
                            }
                        }
                    });
                if secondary_button(ui, "Place").clicked() && !state.tier_game.trim().is_empty() {
                    let row_id = if extras.tiers.rows.iter().any(|row| row.id == state.tier_target) {
                        state.tier_target.clone()
                    } else {
                        extras.tiers.rows.first().map(|row| row.id.clone()).unwrap_or_default()
                    };
                    tier_assign = Some((state.tier_game.trim().to_string(), row_id));
                }
            });
            ui.data_mut(|data| data.insert_temp(shelf_drag_id, shelf_drag));
            ui.data_mut(|data| data.insert_temp(tier_drag_id, tier_drag));
            if ui.input(|input| input.pointer.any_released()) {
                ui.data_mut(|data| {
                    data.insert_temp(shelf_drag_id, Option::<ShelfDrag>::None);
                    data.insert_temp(tier_drag_id, Option::<TierDrag>::None);
                });
                // A release over a shelf/tier row already queued the move.
            }
        });

        if shelf_move.is_none() && tier_assign.is_none() {
            // Nothing queued for drag.
        }
        let mut changed = false;
        if create_shelf {
            let name = state.shelf_name.clone();
            let mut created = false;
            self.shared.update_extras(|extras| {
                created = extras.create_shelf(&name).is_some();
            });
            if created {
                state.shelf_name.clear();
                changed = true;
            } else if !name.trim().is_empty() {
                self.notice = Some("Shelf names must be unique and not blank.".into());
            }
        }
        if let Some(id) = delete_shelf {
            self.shared.update_extras(|extras| {
                extras.delete_shelf(&id);
            });
            state.shelf_inputs.remove(&id);
            changed = true;
        }
        if let Some((shelf, game)) = add_game {
            let mut error = None;
            self.shared.update_extras(|extras| {
                if let Err(reason) = extras.add_to_shelf(&shelf, &game) {
                    error = Some(reason.to_string());
                }
            });
            if let Some(reason) = error {
                self.notice = Some(reason);
            } else {
                state.shelf_inputs.remove(&shelf);
                changed = true;
            }
        }
        if let Some((shelf, game)) = remove_game {
            self.shared.update_extras(|extras| {
                extras.remove_from_shelf(&shelf, &game);
            });
            changed = true;
        }
        if let Some((shelf, from, to)) = shelf_move {
            self.shared.update_extras(|extras| {
                extras.reorder_shelf(&shelf, from, to);
            });
            changed = true;
        }
        if let Some((game, row)) = tier_assign {
            self.shared.update_extras(|extras| {
                extras.tiers.assign(&game, &row);
            });
            if state.tier_game.trim().eq_ignore_ascii_case(game.trim()) {
                state.tier_game.clear();
            }
            changed = true;
        }
        if let Some(game) = tier_unassign {
            self.shared.update_extras(|extras| {
                extras.tiers.unassign(&game);
            });
            changed = true;
        }
        if let Some((row, from, to)) = tier_move {
            self.shared.update_extras(|extras| {
                extras.tiers.reorder_row_games(Some(&row), from, to);
            });
            changed = true;
        }
        if let Some((from, to)) = tier_row_move {
            self.shared.update_extras(|extras| {
                extras.tiers.reorder_rows(from, to);
            });
            changed = true;
        }
        let _ = changed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan_game(name: &str, exe: &str) -> crate::scan::ScannedGame {
        crate::scan::ScannedGame {
            name: name.into(),
            store: "Steam".into(),
            source: "Steam",
            install_dir: r"C:\Games".into(),
            exe_path: exe.into(),
            appid: None,
            kind: crate::scan::ScanKind::Steam,
            running: false,
        }
    }

    fn saved(id: &str, game: &str, start: &str, end: &str, duration: i64) -> Session {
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
    fn library_stats_use_real_sessions_and_skip_deleted_ones() {
        let mut deleted = saved(
            "d",
            "Elden Ring",
            "2026-12-20T10:00:00Z",
            "2026-12-25T10:00:00Z",
            9999,
        );
        deleted.deleted = true;
        let stats = library_stats(&[
            saved(
                "a",
                "Hades II",
                "2026-12-20T10:00:00Z",
                "2026-12-20T11:00:00Z",
                3600,
            ),
            saved(
                "b",
                "Hades II",
                "2026-12-22T10:00:00Z",
                "2026-12-22T11:30:00Z",
                5400,
            ),
            deleted,
        ]);
        let hades = stats.get("hades ii").expect("hades stats");
        assert_eq!(hades.seconds, 9000);
        assert_eq!(hades.last_played.as_deref(), Some("2026-12-22T11:30:00Z"));
        assert!(!stats.contains_key("elden ring"));
    }

    #[test]
    fn library_sort_orders_by_name_time_and_last_played_with_missing_last() {
        let owned = [
            scan_game("Celeste", r"C:\Games\Celeste\celeste.exe"),
            scan_game("Hades II", r"C:\Games\Hades II\hades2.exe"),
            scan_game("Elden Ring", r"C:\Games\Elden Ring\eldenring.exe"),
        ];
        let games: Vec<&crate::scan::ScannedGame> = owned.iter().collect();
        let stats = library_stats(&[
            saved(
                "a",
                "Celeste",
                "2026-12-20T10:00:00Z",
                "2026-12-20T11:00:00Z",
                7200,
            ),
            saved(
                "b",
                "Hades II",
                "2026-12-22T10:00:00Z",
                "2026-12-22T11:00:00Z",
                3600,
            ),
        ]);
        let names = |sort| -> Vec<String> {
            sort_library(games.clone(), &stats, sort)
                .iter()
                .map(|game| game.name.clone())
                .collect()
        };
        assert_eq!(
            names(LibrarySort::Name),
            ["Celeste", "Elden Ring", "Hades II"]
        );
        assert_eq!(
            names(LibrarySort::PlayTime),
            ["Celeste", "Hades II", "Elden Ring"]
        );
        assert_eq!(
            names(LibrarySort::LastPlayed),
            ["Hades II", "Celeste", "Elden Ring"]
        );
    }

    #[test]
    fn library_bulk_keys_stay_separate_for_the_same_title_in_two_folders() {
        let one = scan_game("BatteryHub", r"C:\A\BatteryHub.exe");
        let two = scan_game("BatteryHub", r"D:\B\BatteryHub.exe");
        assert_ne!(library_game_key(&one), library_game_key(&two));
        assert_eq!(
            library_game_key(&one),
            library_game_key(&scan_game("  batteryhub ", r"c:\a\batteryhub.exe"))
        );
    }
    #[test]
    fn filters_match_store_genre_year_length_and_status() {
        let mut game = scan_game("Hades II", r"C:\Games\Hades II\hades2.exe");
        game.store = "Steam".into();
        let mut extras = crate::extras::Extras::default();
        let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        extras.add_backlog("Hades II", 18.0, day);
        extras.set_backlog_status("Hades II", "playing", day);
        let details = crate::details::GameDetails {
            name: "Hades II".into(),
            year: Some(2024),
            genres: vec!["Role-playing (RPG)".into()],
            first_release_date: None,
            ..Default::default()
        };
        let filter = |store: &str, genre: &str, year: &str, length: &str, status: &str| {
            crate::extras::LibraryView {
                name: "v".into(),
                store: store.into(),
                genre: genre.into(),
                year: year.into(),
                length: length.into(),
                status: status.into(),
            }
        };
        assert!(library_matches_filter(
            &game,
            &extras,
            Some(&details),
            &filter("steam", "rpg", "2024", "medium", "playing")
        ));
        assert!(library_matches_filter(
            &game,
            &extras,
            Some(&details),
            &filter("", "", "", "medium", "")
        ));
        assert!(!library_matches_filter(
            &game,
            &extras,
            Some(&details),
            &filter("", "", "", "short", "")
        ));
        assert!(!library_matches_filter(
            &game,
            &extras,
            Some(&details),
            &filter("epic", "", "", "", "")
        ));
        assert!(!library_matches_filter(
            &game,
            &extras,
            Some(&details),
            &filter("", "shooter", "", "", "")
        ));
        assert!(!library_matches_filter(
            &game,
            &extras,
            Some(&details),
            &filter("", "", "2020", "", "")
        ));
        assert!(!library_matches_filter(
            &game,
            &extras,
            Some(&details),
            &filter("", "", "", "", "finished")
        ));
        assert!(!library_matches_filter(
            &game,
            &extras,
            Some(&details),
            &filter("", "", "", "long", "")
        ));
        let empty = crate::extras::LibraryView::default();
        assert!(library_matches_filter(&game, &extras, None, &empty));
    }

    #[test]
    fn two_store_copies_share_one_card_with_both_store_badges() {
        let steam = scan_game("Hades II", r"C:\Steam\Hades II\hades2.exe");
        let mut epic = scan_game("hades ii", r"D:\Epic\Hades II\hades2.exe");
        epic.store = "Epic".into();
        let rows = [&steam, &epic];
        let badges = merged_store_badges(&rows);
        let stores = badges.get("hades ii").expect("merged");
        assert_eq!(stores, &vec!["Epic".to_string(), "Steam".to_string()]);
    }
}
