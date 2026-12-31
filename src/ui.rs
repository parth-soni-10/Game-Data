use std::collections::HashMap;
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Frame, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::aggregate::{
    build_period, records_in_period, shift_anchor, Bucket, PeriodData, PeriodKind,
};
use crate::config::Setting;
use crate::detector::LiveSession;
use crate::dialogs::{
    AddGameDialog, ConfirmDialog, Dialog, FullImportDialog, ImportResultDialog, KeyQrDialog,
    KeyResetDialog, LibraryRenameDialog, PendingDelete, PlayniteImportDialog, ProfilesDialog,
    ReconcileDialog, RemoveGames, RenameGameDialog, RestoreBackupDialog, ReviewDialog,
    SessionEditor, SiblingDialog, SoftwareDialog, StartPlayingDialog, SuggestDialog, TrackProcess,
    TrackedAppsDialog, UpdateConfirmDialog, WhatsNewDialog, WrappedReadyDialog,
};
use crate::format::fmt_duration;
use crate::recap::{summarize, RecapSummary};
use crate::shared::{session_store, Shared};
use crate::store::Session;
use crate::timeutil::{local_date, local_naive, parse_iso, utcnow};
use crate::tray::TrayState;
use crate::ui_icons::paint_icon;
use crate::ui_theme::{
    accent, accent_fill, activated, badge, bg, blend, card_frame, display_font, equal_icon_buttons,
    faint_color, hero_panel, hover_bg, line, live_dot, mono, mono_label, mono_medium,
    mono_semibold, muted, muted_color, on_accent, panel, panel_soft, pill_button_width,
    primary_button, primary_icon_button, quiet_button, quiet_button_sized, quiet_icon_button,
    rail_fill, search_field, secondary_button, secondary_icon_button, section, section_icon,
    soft_frame, status_chip, store_chip, switch, switch_sized, text_color, text_field,
    tight_card_frame, truncate, with_alpha, CONTROL_H, GAP_LG, GAP_MD, GAP_SM, GAP_XL, GAP_XS,
    PILL, RADIUS, SWITCH_W,
};

mod home;
mod leaderboard;
mod library;
mod plan;
mod posters;
mod screenshots;
mod sessions;
mod settings;
#[cfg(test)]
mod tests;
mod track;
mod widgets;
mod wrapped;

use self::home::{home_controls_split, home_header_stacked};
use self::sessions::{SessionPeriod, SessionSort, SESSION_PAGE_SIZE};
use self::widgets::{
    count_label, fit_text, mini_bars, nav_item_count, page_content_width, paint_grid,
    period_navigator, title_block, PAGE_PAD, SIDEBAR_W,
};
use self::wrapped::WrappedUi;

/// What a native window close request should do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CloseRequestAction {
    Quit,
    HideToTray,
    QuitWithoutTray,
}

/// A quit request (Ctrl+Q or the Quit menu item) exits the process. The close
/// button (X) keeps hiding to the tray when a tray icon exists.
pub(super) fn close_request_action(
    quit_requested: bool,
    tray_available: bool,
) -> CloseRequestAction {
    if quit_requested {
        CloseRequestAction::Quit
    } else if tray_available {
        CloseRequestAction::HideToTray
    } else {
        CloseRequestAction::QuitWithoutTray
    }
}

/// The dashboard handles Ctrl+Q itself through the quit path. Clear egui's
/// built-in Ctrl+Q close shortcut so it cannot turn Quit into a close request
/// that the tray handler hides.
pub(super) fn disable_builtin_quit_shortcut(ctx: &egui::Context) {
    ctx.options_mut(|options| options.quit_shortcuts.clear());
}

/// Global shortcuts stay off while a dialog or text field owns the keyboard.
pub(super) fn shortcuts_allowed(dialog_open: bool, _wants_keyboard_input: bool) -> bool {
    // Ctrl combos never type text, so they stay live while a field has focus.
    !dialog_open
}

/// Escape clears a Sessions search only when no dialog is open.
pub(super) fn escape_clears_search(dialog_open: bool, search: &str) -> bool {
    !dialog_open && !search.is_empty()
}

pub(super) const KEY_NOTICE_HELP: &str =
    "Type this key on gamehours.pages.dev to see your hours on your phone. Keep it safe. You can copy it again in Settings → Web sign-in.";

const TRACKING_PILL_H: f32 = 30.0;
const TRACKING_PILL_RADIUS: f32 = TRACKING_PILL_H * 0.5;
const TRACKING_PILL_PAD_X: f32 = 12.0;
const TRACKING_PILL_DOT: f32 = 14.0;
const TRACKING_PILL_GAP: f32 = 8.0;

/// Tinted surface and accent border for the tracking-now badge. The fill sits
/// between the page and the panel, so the pill reads as one object in both
/// themes.
fn tracking_pill_colors_for(light: bool, palette: crate::ui_theme::Palette) -> (Color32, Color32) {
    let fill = blend(
        palette.panel,
        palette.accent,
        if light { 0.14 } else { 0.18 },
    );
    let border = with_alpha(palette.accent, if light { 140 } else { 120 });
    (fill, border)
}

fn tracking_pill_colors() -> (Color32, Color32) {
    tracking_pill_colors_for(crate::ui_theme::is_light(), crate::ui_theme::colors())
}

/// Darker indigo on light and lighter amber on dark keeps the 10 px label
/// above AA contrast on the tinted pill.
fn tracking_pill_label_color_for(light: bool, palette: crate::ui_theme::Palette) -> Color32 {
    blend(
        palette.accent,
        palette.text,
        if light { 0.35 } else { 0.20 },
    )
}

fn tracking_pill_label_color() -> Color32 {
    tracking_pill_label_color_for(crate::ui_theme::is_light(), crate::ui_theme::colors())
}

/// Split the tracking line before its trailing " · time today" suffix, so a
/// long game name truncates while today's total stays readable.
fn split_tracking_line(line: &str) -> (&str, &str) {
    match line.rsplit_once(" · ") {
        Some((head, _)) => (head, &line[head.len()..]),
        None => (line, ""),
    }
}

fn tracking_text_width(ui: &Ui, text: &str, font: &FontId) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    ui.painter()
        .layout_no_wrap(text.to_string(), font.clone(), text_color())
        .size()
        .x
}

/// One pill badge in the page header with the live dot, the tracking label and
/// the game line. The game name shortens with an ellipsis when space is tight;
/// the pill never grows past the page width.
fn tracking_now_pill(ui: &mut Ui, line: &str) -> egui::Response {
    let label = "TRACKING NOW";
    let label_font = mono_semibold(10.0);
    let body_font = mono(10.0);
    let max_width = ui.available_width().max(0.0);
    let label_w = tracking_text_width(ui, label, &label_font);
    let (head, suffix) = split_tracking_line(line);
    let suffix_w = tracking_text_width(ui, suffix, &body_font);
    let base = TRACKING_PILL_PAD_X * 2.0
        + TRACKING_PILL_DOT
        + TRACKING_PILL_GAP
        + label_w
        + TRACKING_PILL_GAP;
    let natural = base + tracking_text_width(ui, head, &body_font) + suffix_w;
    let width = natural.min(max_width);
    let head_max = (width - base - suffix_w).max(0.0);
    let head_shown = if head_max >= 4.0 {
        fit_text(ui, head, &body_font, head_max)
    } else {
        String::new()
    };
    let body = format!("{head_shown}{suffix}");
    let actual = (base + tracking_text_width(ui, &head_shown, &body_font) + suffix_w).min(width);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(actual, TRACKING_PILL_H), egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), line));
    if ui.is_rect_visible(rect) {
        let (fill, border) = tracking_pill_colors();
        let painter = ui.painter_at(rect);
        painter.rect(
            rect,
            TRACKING_PILL_RADIUS,
            fill,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
        let center_y = rect.center().y;
        let dot = egui::pos2(
            rect.left() + TRACKING_PILL_PAD_X + TRACKING_PILL_DOT * 0.5,
            center_y,
        );
        painter.circle_filled(dot, 6.0, with_alpha(accent(), 48));
        painter.circle_filled(dot, 3.4, accent());
        let label_x = rect.left() + TRACKING_PILL_PAD_X + TRACKING_PILL_DOT + TRACKING_PILL_GAP;
        painter.text(
            egui::pos2(label_x, center_y),
            Align2::LEFT_CENTER,
            label,
            label_font,
            tracking_pill_label_color(),
        );
        let body_x = label_x + label_w + TRACKING_PILL_GAP;
        painter.text(
            egui::pos2(body_x, center_y),
            Align2::LEFT_CENTER,
            body,
            body_font,
            text_color(),
        );
    }
    response
}

/// Copies the key and returns the error text when the clipboard fails.
pub(super) fn copy_key_with(
    key: &str,
    copy: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), String> {
    copy(key).map_err(|_| "Copy failed — try again".into())
}

/// Writes text to the system clipboard for copy actions (the key, detection
/// log). egui copies text without reporting a failure, so this calls the
/// clipboard crate directly and keeps its error.
pub(super) fn copy_key_to_clipboard(text: &str) -> Result<(), String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|err| err.to_string())?;
    clipboard
        .set_text(text.to_string())
        .map_err(|err| err.to_string())
}

/// The tray's storage label. Optional file/GitHub sync being off does
/// not make the app local-only: hours still upload to the private dashboard.
pub(crate) fn storage_status_label(status: &str) -> String {
    if status.trim().eq_ignore_ascii_case("Local only") {
        "LOCAL + DASHBOARD".into()
    } else {
        format!("SYNC {}", status.to_uppercase())
    }
}

/// Tray storage label that respects local-only mode: when it is on, the app
/// has no dashboard upload, so the tray must not claim one.
pub(crate) fn storage_status_label_with(status: &str, local_only: bool) -> String {
    if local_only {
        "LOCAL ONLY".into()
    } else {
        storage_status_label(status)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Home,
    Leaderboard,
    Wrapped,
    Track,
    Sessions,
    Library,
    Plan,
    Settings,
}

/// Sidebar rows in display order. Leaderboard sits right below Recap.
const RECAP_NAV: [(Screen, &str, &str); 5] = [
    (Screen::Home, "Recap", "dashboard-square-02"),
    (Screen::Leaderboard, "Leaderboard", "chart-02"),
    (Screen::Wrapped, "Wrapped", "play-circle"),
    (Screen::Track, "Track", "timer-01"),
    (Screen::Sessions, "Sessions", "list-view"),
];

const LIBRARY_NAV: [(Screen, &str, &str); 3] = [
    (Screen::Library, "Library", "library"),
    (Screen::Plan, "Plan", "checkmark-badge-01"),
    (Screen::Settings, "Settings", "settings-02"),
];

const UNDO_TOAST_SECONDS: u64 = 6;
const UPDATE_TOAST_SECONDS: u64 = 12;
const SUGGEST_TOAST_SECONDS: u64 = 6;
/// Suggest pill size, matching the website pill: 36 px high, 0.9rem side pad,
/// 1 px border, and fully rounded ends.
const SUGGEST_PILL_H: f32 = 36.0;
const SUGGEST_PILL_PAD: f32 = 14.4;
const SIDEBAR_FOOTER_H: f32 = 196.0;
const SIDEBAR_FOOTER_STACKED_H: f32 = 232.0;

fn suggest_pill_size(text_width: f32) -> Vec2 {
    Vec2::new(
        (text_width + SUGGEST_PILL_PAD * 2.0 + 2.0).ceil(),
        SUGGEST_PILL_H,
    )
}

fn suggest_pill_offset() -> [f32; 2] {
    [-GAP_MD, -GAP_MD]
}

/// Extra bottom space inside a main scroll area so the last line of text can
/// scroll above the fixed Suggest pill. The pill sits GAP_MD above the window
/// bottom and is SUGGEST_PILL_H tall, and every main scroll viewport ends
/// GAP_SM above the pill, so no card passes under it at any scroll position.
fn main_bottom_inset() -> f32 {
    GAP_MD + SUGGEST_PILL_H + GAP_SM
}

/// Under this inner sidebar height the rail uses its compact layout, so the
/// whole nav (Settings included) and the whole This week card show above the
/// footer at 1280x800 and 1600x900 windows.
fn sidebar_compact(available_height: f32) -> bool {
    available_height < 900.0
}

fn suggest_toast_offset() -> [f32; 2] {
    [-GAP_MD, -(GAP_MD + SUGGEST_PILL_H + GAP_SM)]
}

/// Sidebar search pill geometry. The icon, label and keycap sit in one centered
/// row with equal side padding and equal gaps. A narrow pill shortens the label
/// before the keycap loses its padding.
const SIDEBAR_SEARCH_ICON: f32 = 15.0;
const SIDEBAR_SEARCH_GAP: f32 = 8.0;
const SIDEBAR_SEARCH_PAD_MIN: f32 = 12.0;
const SIDEBAR_SEARCH_CAP_H: f32 = 20.0;
const SIDEBAR_SEARCH_CAP_PAD_X: f32 = 7.0;
const SIDEBAR_SEARCH_CAP_MIN_W: f32 = 36.0;

#[derive(Clone, Copy, Debug)]
struct SidebarSearchLayout {
    icon: Rect,
    text_left: f32,
    text_room: f32,
    cap: Rect,
}

fn sidebar_search_cap_width(cap_text_width: f32) -> f32 {
    (cap_text_width + SIDEBAR_SEARCH_CAP_PAD_X * 2.0).max(SIDEBAR_SEARCH_CAP_MIN_W)
}

fn sidebar_search_layout(rect: Rect, text_width: f32, cap_text_width: f32) -> SidebarSearchLayout {
    let cap_w = sidebar_search_cap_width(cap_text_width);
    let content = SIDEBAR_SEARCH_ICON + SIDEBAR_SEARCH_GAP * 2.0 + text_width + cap_w;
    let (pad, gap, text_room) = if content + SIDEBAR_SEARCH_PAD_MIN * 2.0 <= rect.width() {
        (
            (rect.width() - content) / 2.0,
            SIDEBAR_SEARCH_GAP,
            text_width,
        )
    } else {
        let free =
            (rect.width() - SIDEBAR_SEARCH_PAD_MIN * 2.0 - SIDEBAR_SEARCH_ICON - cap_w).max(0.0);
        let min_gap = GAP_XS.min(free / 2.0);
        let gap = ((free - text_width) / 2.0).clamp(min_gap, SIDEBAR_SEARCH_GAP);
        (SIDEBAR_SEARCH_PAD_MIN, gap, (free - gap * 2.0).max(0.0))
    };
    let icon = Rect::from_center_size(
        egui::pos2(
            rect.left() + pad + SIDEBAR_SEARCH_ICON / 2.0,
            rect.center().y,
        ),
        Vec2::splat(SIDEBAR_SEARCH_ICON),
    );
    let cap = Rect::from_min_size(
        egui::pos2(
            rect.right() - pad - cap_w,
            rect.center().y - SIDEBAR_SEARCH_CAP_H / 2.0,
        ),
        Vec2::new(cap_w, SIDEBAR_SEARCH_CAP_H),
    );
    SidebarSearchLayout {
        icon,
        text_left: icon.right() + gap,
        text_room,
        cap,
    }
}

enum UndoKind {
    Session(String),
    AppRule(crate::apprules::AppRule),
    AppSessions(Vec<String>),
}

struct UndoToast {
    kind: UndoKind,
    message: String,
    until: Instant,
}

/// Sidebar and tray label for the tracked-apps list.
pub(crate) const TRACKED_APPS_LABEL: &str = "Tracked apps";

struct UpdateToast {
    message: String,
    until: Instant,
    held_since: Option<Instant>,
}

struct DataCache {
    revision: u64,
    date: NaiveDate,
    period: PeriodData,
    all: Vec<Session>,
    week: PeriodData,
    week_sessions: usize,
    recap: RecapSummary,
}

impl Default for DataCache {
    fn default() -> Self {
        let today = local_date(utcnow());
        Self {
            revision: 0,
            date: today,
            period: build_period(&[], PeriodKind::Weekly, today, None),
            all: Vec::new(),
            week: build_period(&[], PeriodKind::Weekly, today, None),
            week_sessions: 0,
            recap: RecapSummary::default(),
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
    notice: Option<String>,
    break_note: Option<String>,
    long_session_prompt: Option<crate::shared::LongSessionPrompt>,
    key_hidden: bool,
    first_frame: bool,
    theme_mode: String,
    snow: crate::snow::Snow,
    screen: Screen,
    search: String,
    settings_search: String,
    scan_search: String,
    scan_started: bool,
    focus_search: bool,
    window_visible: bool,
    covers: posters::CoverCache,
    app_icon: Option<egui::TextureHandle>,
    left_out_all: bool,
    left_out_open: [bool; 5],
    left_out_seeded: bool,
    titles_all: bool,
    key_notice: Option<String>,
    track_game: String,
    track_error: String,
    username_input: String,
    username_synced: String,
    hotkey_pause_input: String,
    hotkey_screenshot_input: String,
    length_query: String,
    length_note: String,
    plan_input: String,
    username_error: String,
    discard_recovered_confirm: bool,
    session_game: Option<String>,
    session_period: SessionPeriod,
    session_sort: SessionSort,
    session_limit: usize,
    session_page_key: String,
    undo_toast: Option<UndoToast>,
    dismissed_update: Option<String>,
    update_toast: Option<UpdateToast>,
    suggest_toast_until: Option<Instant>,
    suggest_form_closed: bool,
    window_path: std::path::PathBuf,
    whats_new_path: std::path::PathBuf,
    whats_new_checked: bool,
    wrapped_notice_path: std::path::PathBuf,
    wrapped_notice_checked: bool,
    window_saved: crate::window_state::WindowState,
    last_window: Option<crate::window_state::WindowState>,
    last_saved_window: Option<crate::window_state::WindowState>,
    geometry_checked: bool,
    geometry_enabled: bool,
    monitor_max: Option<egui::Vec2>,
    window_dirty_at: Option<Instant>,
    overlay_shown: bool,
    wrapped: WrappedUi,
}

impl GameHoursApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        shared: std::sync::Arc<Shared>,
        tray: Option<TrayState>,
        start_minimized: bool,
    ) -> Self {
        let theme_mode = shared.config().theme_mode;
        let winter_theme = shared.config().winter_theme;
        let cached_username = shared.config().leaderboard_username;
        let pause_hotkey =
            crate::hotkey::shortcut_label(&shared.config(), crate::hotkey::Slot::Pause);
        let screenshot_hotkey =
            crate::hotkey::shortcut_label(&shared.config(), crate::hotkey::Slot::Screenshot);
        crate::ui_theme::set_high_contrast(shared.config().high_contrast);
        crate::ui_theme::set_reduce_motion(shared.config().reduce_motion);
        crate::ui_theme::set_colorblind_charts(shared.config().colorblind_charts);
        crate::ui_theme::apply_theme(
            &cc.egui_ctx,
            &theme_mode,
            crate::ui_theme::winter_now(winter_theme),
        );
        crate::ui_theme::set_graph_color_hex(&shared.config().graph_color);
        let tray_missing = tray.is_none();
        #[cfg(debug_assertions)]
        let initial_screen = match std::env::var("GAMEHOURS_START_SCREEN").as_deref() {
            Ok("leaderboard") => Screen::Leaderboard,
            Ok("wrapped") => Screen::Wrapped,
            Ok("track") => Screen::Track,
            Ok("sessions") => Screen::Sessions,
            Ok("library") => Screen::Library,
            Ok("settings") => Screen::Settings,
            _ => Screen::Home,
        };
        #[cfg(not(debug_assertions))]
        let initial_screen = Screen::Home;
        let key_notice = shared.upload.take_new_key();
        let window_visible = tray_missing || !start_minimized || key_notice.is_some();
        let window_path = shared.paths.window_file();
        let whats_new_path = shared.paths.whats_new_file();
        let wrapped_notice_path = shared.paths.wrapped_notice_file();
        let window_saved = crate::window_state::load(&window_path);
        #[cfg(debug_assertions)]
        let geometry_enabled = std::env::var_os("GAMEHOURS_SIZE").is_none();
        #[cfg(not(debug_assertions))]
        let geometry_enabled = true;
        let startup_notice = shared.startup_health_notice();
        let compatibility = crate::compat::compatibility_notice();
        let notice = match (compatibility, startup_notice) {
            (Some(a), Some(b)) => Some(format!("{a} {b}")),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let mut app = Self {
            shared,
            kind: PeriodKind::Weekly,
            anchor: local_date(utcnow()),
            cache: DataCache::default(),
            dialog: None,
            tray,
            quit: false,
            notice,
            break_note: None,
            long_session_prompt: None,
            key_hidden: true,
            first_frame: false,
            theme_mode,
            snow: crate::snow::Snow::default(),
            screen: initial_screen,
            search: String::new(),
            settings_search: String::new(),
            scan_search: String::new(),
            scan_started: false,
            focus_search: false,
            window_visible,
            covers: posters::CoverCache::default(),
            app_icon: None,
            left_out_all: false,
            left_out_open: [false; 5],
            left_out_seeded: false,
            titles_all: false,
            key_notice,
            track_game: String::new(),
            track_error: String::new(),
            username_input: cached_username.clone(),
            username_synced: cached_username,
            hotkey_pause_input: pause_hotkey,
            hotkey_screenshot_input: screenshot_hotkey,
            length_query: String::new(),
            length_note: String::new(),
            plan_input: String::new(),
            username_error: String::new(),
            discard_recovered_confirm: false,
            session_game: None,
            session_period: SessionPeriod::All,
            session_sort: SessionSort::Newest,
            session_limit: SESSION_PAGE_SIZE,
            session_page_key: String::new(),
            undo_toast: None,
            dismissed_update: None,
            update_toast: None,
            suggest_toast_until: None,
            suggest_form_closed: false,
            window_path,
            whats_new_path,
            whats_new_checked: false,
            wrapped_notice_path,
            wrapped_notice_checked: false,
            window_saved,
            last_window: None,
            last_saved_window: None,
            geometry_checked: !geometry_enabled,
            geometry_enabled,
            monitor_max: None,
            window_dirty_at: None,
            overlay_shown: false,
            wrapped: WrappedUi::default(),
        };
        // Debug-only screenshot hook: GAMEHOURS_PERIOD=monthly|yearly
        #[cfg(debug_assertions)]
        match std::env::var("GAMEHOURS_PERIOD").as_deref() {
            Ok("monthly") => app.kind = PeriodKind::Monthly,
            Ok("yearly") => app.kind = PeriodKind::Yearly,
            _ => {}
        }
        app.rebuild();
        #[cfg(debug_assertions)]
        if matches!(initial_screen, Screen::Wrapped) {
            app.wrapped_open();
        }
        // Debug-only screenshot hook: GAMEHOURS_DIALOG=track|remove|edit|confirm
        #[cfg(debug_assertions)]
        {
            match std::env::var("GAMEHOURS_DIALOG").as_deref() {
                Ok("track") => {
                    app.dialog = Some(Dialog::Track(TrackProcess::new(
                        app.shared.config().game_folders,
                    )))
                }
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
                Ok("review") => {
                    if let Some(session) = app.cache.all.first() {
                        app.dialog = Some(Dialog::Review(ReviewDialog::new(session)));
                    }
                }
                Ok("tracked") => {
                    app.dialog = Some(Dialog::TrackedApps(TrackedAppsDialog::new()));
                }
                Ok("addgame") => app.dialog = Some(Dialog::AddGame(AddGameDialog::new())),
                Ok("startplaying") => {
                    app.dialog = Some(Dialog::StartPlaying(StartPlayingDialog::new()))
                }
                Ok("qr") => {
                    let key = app.shared.upload.key().to_string();
                    app.dialog = Some(Dialog::KeyQr(KeyQrDialog::new(&key)));
                }
                Ok("whatsnew") => {
                    let build = crate::updater::app_version();
                    if let Some(notes) = crate::whats_new::current_notes(&build) {
                        app.dialog = Some(Dialog::WhatsNew(WhatsNewDialog::new(build, notes)));
                    }
                }
                _ => {}
            }
            // Debug-only screenshot hook: GAMEHOURS_FOLDER=<path>
            if let (Ok(folder), Some(Dialog::Track(track))) =
                (std::env::var("GAMEHOURS_FOLDER"), app.dialog.as_mut())
            {
                track.folder_path = folder;
            }
        }
        app.shared.sync.request_sync();
        if tray_missing {
            app.show_window(&cc.egui_ctx);
        } else if start_minimized && app.key_notice.is_none() {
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
        let previous_anchor = shift_anchor(self.kind, self.anchor, -1);
        let previous_total = build_period(&all, self.kind, previous_anchor, None).total_seconds;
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
            if crate::covers::existing_cover_path(&self.shared.paths.root, &session.game).is_none()
            {
                self.shared.ensure_cover_for_title(&session.game);
                missing += 1;
            }
        }
        let recap = summarize(&history, &period, previous_total);
        for (game, _) in history
            .iter()
            .map(|session| (session.game.clone(), ()))
            .collect::<std::collections::BTreeMap<_, _>>()
        {
            if self.shared.poster_choice(&game).is_some() {
                self.shared.ensure_poster_files(&game);
            }
        }
        self.cache = DataCache {
            revision: self.shared.revision(),
            date: today,
            period,
            all,
            week,
            week_sessions,
            recap,
        };
    }

    fn ensure_fresh(&mut self) {
        if self.cache.revision != self.shared.revision() || self.cache.date != local_date(utcnow())
        {
            self.rebuild();
        }
    }

    fn persist_window_state_now(&mut self) {
        if !self.geometry_enabled {
            return;
        }
        if let Some(state) = self.last_window {
            self.window_saved = state;
            if self.last_saved_window != Some(state) {
                crate::window_state::save(&self.window_path, &state);
                self.last_saved_window = Some(state);
            }
        }
        self.window_dirty_at = None;
    }

    fn update_window_geometry(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        let current = current_window_state(ctx);
        if !self.geometry_checked && self.window_visible {
            if let Some(current) = current {
                let monitors = crate::window_state::native_monitors(frame);
                if !monitors.is_empty() {
                    let width = monitors
                        .iter()
                        .map(egui::Rect::width)
                        .fold(0.0_f32, f32::max);
                    let height = monitors
                        .iter()
                        .map(egui::Rect::height)
                        .fold(0.0_f32, f32::max);
                    if width > 0.0 && height > 0.0 {
                        self.monitor_max = Some(egui::Vec2::new(width, height));
                    }
                }
                let clamped = crate::window_state::clamp_to_monitors(self.window_saved, &monitors);
                self.window_saved = clamped;
                if clamped.maximized {
                    if !current.maximized {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
                    }
                } else {
                    if let Some(position) = clamped.position() {
                        let moved = current
                            .position()
                            .map(|old| (old - position).length())
                            .unwrap_or(0.0);
                        if moved > 1.0 {
                            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(position));
                        }
                    }
                    let size = clamped.size();
                    if (current.width - size.x).abs() > 1.0 || (current.height - size.y).abs() > 1.0
                    {
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                    }
                }
                self.geometry_checked = true;
            }
        }
        if let Some(current) = current {
            // Another program or the window manager can force the window
            // larger than the monitor. Ask for the monitor size before the
            // next frame is drawn at such a large size.
            if let Some(ceiling) = self.monitor_max {
                if let Some(size) = crate::window_state::limit_live_size(
                    egui::Vec2::new(current.width, current.height),
                    ceiling,
                ) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                }
            }
            let merged = crate::window_state::merge_live(current, self.window_saved);
            if self.last_window != Some(merged) {
                self.last_window = Some(merged);
                self.window_dirty_at = Some(Instant::now() + Duration::from_millis(600));
            }
            if let Some(due) = self.window_dirty_at {
                if Instant::now() >= due {
                    self.persist_window_state_now();
                }
            }
        }
    }

    /// One short line in the page header while a game is being tracked.
    fn tracking_now_line(&self) -> Option<String> {
        let live = self.shared.snapshot().live;
        if live.is_empty() {
            return self
                .shared
                .is_tracking_paused()
                .then(|| "Tracking paused".to_string());
        }
        let now = utcnow();
        let today = local_date(now);
        let saved = self.shared.today_playtime_seconds(today);
        let live_today = live
            .iter()
            .map(|session| crate::tray::live_seconds_today(&session.start, today, now))
            .sum::<i64>();
        crate::tray::tracking_now_text(&live, saved + live_today, now)
    }

    fn show_undo_toast(&mut self, ctx: &egui::Context) {
        let Some(toast) = &self.undo_toast else {
            return;
        };
        let remaining = toast.until.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            self.undo_toast = None;
            return;
        }
        ctx.request_repaint_after(remaining.min(Duration::from_millis(200)));
        let message = toast.message.clone();
        let width = (ctx.content_rect().width() - 32.0).clamp(220.0, 480.0);
        let mut undo = false;
        let mut dismiss = false;
        let mut open_tracked = false;
        egui::Area::new(egui::Id::unique("gh-undo-toast"))
            .anchor(Align2::CENTER_BOTTOM, [0.0, -GAP_LG])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(panel())
                    .stroke(Stroke::new(1.0_f32, line()))
                    .corner_radius(RADIUS)
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(width);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(message)
                                        .font(FontId::proportional(11.5))
                                        .color(text_color()),
                                )
                                .truncate(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if quiet_button(ui, "Undo").clicked() {
                                    undo = true;
                                }
                                if quiet_button(ui, "Dismiss").clicked() {
                                    dismiss = true;
                                }
                                if quiet_button(ui, TRACKED_APPS_LABEL).clicked() {
                                    open_tracked = true;
                                }
                            });
                        });
                    });
            });
        if undo {
            let restored = match self.undo_toast.as_ref().map(|toast| &toast.kind) {
                Some(UndoKind::Session(id)) => self.shared.undo_delete_session(id),
                Some(UndoKind::AppRule(rule)) => {
                    self.shared.undo_app_rule(rule);
                    true
                }
                Some(UndoKind::AppSessions(ids)) => self.shared.restore_app_sessions(ids) > 0,
                None => false,
            };
            if !restored {
                self.notice = Some("Could not restore this change".into());
            }
            self.undo_toast = None;
        } else if dismiss {
            self.undo_toast = None;
        } else if open_tracked {
            self.undo_toast = None;
            self.shared.reload_local();
            self.rebuild();
            self.dialog = Some(Dialog::TrackedApps(TrackedAppsDialog::new()));
            self.show_window(ctx);
        }
    }

    fn show_window(&mut self, ctx: &egui::Context) {
        let saved = self.window_saved;
        self.show_window_with(ctx, saved);
    }

    /// Open from the tray. The tray always shows the dashboard maximized,
    /// like the maximize button, and keeps the last normal size and position
    /// so Restore and the saved-size guard still use the real values.
    fn show_window_from_tray(&mut self, ctx: &egui::Context) {
        let saved = crate::window_state::tray_open(self.window_saved);
        self.window_saved = saved;
        self.show_window_with(ctx, saved);
    }

    fn show_window_with(&mut self, ctx: &egui::Context, saved: crate::window_state::WindowState) {
        self.window_visible = true;
        send_show_window_commands(ctx, saved);
    }

    /// Open the what's-new dialog once when the running build is newer than
    /// the last build the user closed it for. It waits until the dashboard
    /// window is open and no game is running, so it never pulls focus from a
    /// game. A build with no real notes gets no dialog.
    fn maybe_show_whats_new(&mut self) {
        if self.whats_new_checked || !self.window_visible || self.dialog.is_some() {
            return;
        }
        if self.shared.snapshot().game_running {
            return;
        }
        self.whats_new_checked = true;
        let build = crate::updater::app_version();
        let last_seen = crate::whats_new::load_seen(&self.whats_new_path);
        if let Some(notes) = crate::whats_new::pending_notes(&build, last_seen.as_deref()) {
            self.dialog = Some(Dialog::WhatsNew(WhatsNewDialog::new(build, notes)));
        }
    }

    /// Offer the Wrapped story once per app build and wrap year, on app open
    /// from any screen. It waits for the dashboard window, no other dialog and
    /// no running game, so it never pulls focus from a game. A player with no
    /// real wrapped data gets no popup.
    fn maybe_show_wrapped_ready(&mut self) {
        if self.wrapped_notice_checked || !self.window_visible || self.dialog.is_some() {
            return;
        }
        if self.shared.snapshot().game_running {
            return;
        }
        self.wrapped_notice_checked = true;
        let build = crate::updater::app_version();
        let last_seen = crate::wrapped_notice::load_seen(&self.wrapped_notice_path);
        let story = crate::wrapped_story::build_story_2026(&self.cache.all);
        if crate::wrapped_notice::should_show(
            &build,
            crate::wrapped::WRAPPED_YEAR,
            last_seen.as_deref(),
            story.is_some(),
        ) {
            if let Some(story) = story {
                self.dialog = Some(Dialog::WrappedReady(WrappedReadyDialog::from_story(&story)));
            }
        }
    }

    fn open_dashboard(&mut self, ctx: &egui::Context, from_tray: bool) {
        self.shared.reload_local();
        self.shared.upload.request_rules();
        self.rebuild();
        self.screen = Screen::Home;
        if from_tray {
            self.show_window_from_tray(ctx);
        } else {
            self.show_window(ctx);
        }
        log::info!("dashboard opened from local data");
    }

    fn handle_tray(&mut self, id: &str, ctx: &egui::Context) {
        match id {
            "open" => {
                self.open_dashboard(ctx, true);
            }
            "track" => {
                self.dialog = Some(Dialog::Track(TrackProcess::new(
                    self.shared.config().game_folders,
                )));
                self.show_window_from_tray(ctx);
            }
            "sync" => {
                self.shared.sync.request_sync();
            }
            "data" => {
                self.shared.open_data_folder();
            }
            "settings" => {
                self.shared.reload_local();
                self.rebuild();
                self.screen = Screen::Settings;
                self.show_window_from_tray(ctx);
            }
            "remove" => {
                self.dialog = Some(Dialog::Remove(RemoveGames::new()));
                self.show_window_from_tray(ctx);
            }
            "tracked" => {
                self.shared.reload_local();
                self.rebuild();
                self.dialog = Some(Dialog::TrackedApps(TrackedAppsDialog::new()));
                self.show_window_from_tray(ctx);
            }
            "start_playing" => {
                self.dialog = Some(Dialog::StartPlaying(StartPlayingDialog::new()));
                self.show_window_from_tray(ctx);
            }
            "startup" => {
                let _ = self.shared.toggle_startup();
            }
            "notifications" => {
                let _ = self.shared.toggle_notifications();
            }
            "quit" => self.request_quit(ctx),
            _ => {}
        }
    }

    /// End the process on purpose: stop the tracker, save the window state and
    /// ask the window to close without the tray hide path.
    fn request_quit(&mut self, ctx: &egui::Context) {
        self.persist_window_state_now();
        self.quit = true;
        self.shared
            .stop
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.shared.shutdown(Duration::from_millis(800));
        log::info!("quit requested; closing window");
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    // ------------------------------------------------------------------ shell

    fn shell(&mut self, ui: &mut Ui) {
        // A save that failed stays on screen until the user dismisses it.
        if let Some(message) = crate::shared::take_save_error() {
            self.notice = Some(message);
        }
        sidebar_panel(ui, |ui| self.sidebar(ui));
        main_panel(ui, |ui| {
            live_counter_bar(self, ui);
            self.notice_card(ui);
            self.break_note_card(ui);
            self.long_session_card(ui);
            self.first_run_tip_card(ui);
            self.key_notice_card(ui);
            match self.screen {
                Screen::Home => self.home(ui),
                Screen::Leaderboard => self.leaderboard(ui),
                Screen::Wrapped => self.wrapped_screen(ui),
                Screen::Track => self.track(ui),
                Screen::Sessions => self.sessions(ui),
                Screen::Library => self.library(ui),
                Screen::Plan => self.plan(ui),
                Screen::Settings => self.settings(ui),
            }
        });
    }

    /// Dismissible error note at the top of the page, for failures that have
    /// no dialog or inline field of their own.
    fn notice_card(&mut self, ui: &mut Ui) {
        let Some(message) = self.notice.clone() else {
            return;
        };
        let mut dismiss = false;
        card_frame()
            .stroke(Stroke::new(1.0_f32, crate::ui_theme::bad()))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    section_icon(ui, "alert-circle", "Notice");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if quiet_button(ui, "Dismiss").clicked() {
                            dismiss = true;
                        }
                    });
                });
                ui.add_space(GAP_XS);
                ui.add(
                    egui::Label::new(
                        RichText::new(&message)
                            .font(FontId::proportional(11.5))
                            .color(text_color()),
                    )
                    .wrap(),
                );
            });
        ui.add_space(GAP_MD);
        if dismiss {
            self.notice = None;
        }
    }

    /// One-click check after a long session with no input: count all, trim
    /// the idle part, or discard it.
    fn long_session_card(&mut self, ui: &mut Ui) {
        let Some(prompt) = self.long_session_prompt.clone() else {
            return;
        };
        let mut choice = None;
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_icon(ui, "clock-01", "Long session check");
            ui.add_space(GAP_XS);
            ui.add(
                egui::Label::new(
                    RichText::new(format!(
                        "{} ran for {} with {} of measured input. Count all, trim the idle part, or discard it?",
                        prompt.game,
                        fmt_duration(prompt.duration, false),
                        fmt_duration(prompt.active_seconds, false)
                    ))
                    .font(FontId::proportional(11.5))
                    .color(text_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_SM);
            ui.horizontal_wrapped(|ui| {
                if primary_button(ui, "Count all").clicked() {
                    choice = Some(crate::shared::LongSessionChoice::CountAll);
                }
                if secondary_button(ui, "Trim idle part").clicked() {
                    choice = Some(crate::shared::LongSessionChoice::TrimIdle);
                }
                if quiet_button(ui, "Discard").clicked() {
                    choice = Some(crate::shared::LongSessionChoice::Discard);
                }
            });
        });
        ui.add_space(GAP_MD);
        if let Some(choice) = choice {
            let ok = self.shared.resolve_long_session(&prompt, choice);
            let label = match choice {
                crate::shared::LongSessionChoice::CountAll => "Kept the full session.",
                crate::shared::LongSessionChoice::TrimIdle => "Trimmed the idle part.",
                crate::shared::LongSessionChoice::Discard => "Discarded the session.",
            };
            self.notice = Some(if ok {
                label.into()
            } else {
                "The session was already gone.".into()
            });
            self.long_session_prompt = None;
            self.reload_data();
        }
    }

    /// Gentle note after a long session, when that setting is on.
    fn break_note_card(&mut self, ui: &mut Ui) {
        let Some(message) = self.break_note.clone() else {
            return;
        };
        let mut dismiss = false;
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                section_icon(ui, "coffee-01", "Short break");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if quiet_button(ui, "Dismiss").clicked() {
                        dismiss = true;
                    }
                });
            });
            ui.add_space(GAP_XS);
            ui.add(
                egui::Label::new(
                    RichText::new(&message)
                        .font(FontId::proportional(11.5))
                        .color(text_color()),
                )
                .wrap(),
            );
        });
        ui.add_space(GAP_MD);
        if dismiss {
            self.break_note = None;
        }
    }

    /// One-time first-run tip: the tray, the pause switch and the privacy note.
    fn first_run_tip_card(&mut self, ui: &mut Ui) {
        if self.shared.config().first_run_tip_seen {
            return;
        }
        let mut seen = false;
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                section_icon(ui, "information-circle", "First run");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if quiet_button(ui, "Got it").clicked() {
                        seen = true;
                    }
                });
            });
            ui.add_space(GAP_XS);
            ui.label(
                RichText::new(
                    "Game Hours lives in the system tray. Pause tracking from the tray or with Ctrl+Alt+P, and your data stays on this PC; see Privacy in the app and on the website.",
                )
                .font(FontId::proportional(11.5))
                .color(text_color()),
            );
        });
        ui.add_space(GAP_MD);
        if seen {
            self.shared
                .update_config(|config| config.first_run_tip_seen = true);
        }
    }

    /// Shows the available update on Home and Settings until the user updates
    /// or dismisses it for this session.
    fn update_banner(&mut self, ui: &mut Ui) {
        if !crate::notify::delivery_allowed(crate::notify::do_not_disturb()) {
            return;
        }
        let Some(info) = self.shared.update_info() else {
            return;
        };
        if self.dismissed_update.as_deref() == Some(info.version.as_str()) {
            return;
        }
        let note = self.shared.update_auto_note(&info, utcnow());
        let mut update_now = false;
        let mut notes = false;
        let mut dismiss = false;
        card_frame()
            .stroke(Stroke::new(1.0_f32, accent()))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    section_icon(ui, "system-update-01", "Update available");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("v{}", info.version))
                                .font(mono(10.0))
                                .color(accent()),
                        );
                    });
                });
                ui.add_space(GAP_XS);
                ui.label(
                    RichText::new(format!(
                        "Game Hours {} is ready. Update when you are not in a game.",
                        info.version
                    ))
                    .font(FontId::proportional(11.5))
                    .color(text_color()),
                );
                ui.label(
                    RichText::new(note)
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
                ui.add_space(GAP_SM);
                ui.horizontal_wrapped(|ui| {
                    if primary_button(ui, "Update now").clicked() {
                        update_now = true;
                    }
                    if secondary_button(ui, "Release notes").clicked() {
                        notes = true;
                    }
                    if quiet_button(ui, "Dismiss").clicked() {
                        dismiss = true;
                    }
                });
            });
        if update_now {
            self.dialog = Some(Dialog::Update(UpdateConfirmDialog::new(
                info.version.clone(),
            )));
        }
        if notes {
            if let Err(err) = self.shared.open_release_notes() {
                self.notice = Some(err);
            }
        }
        if dismiss {
            self.dismissed_update = Some(info.version.clone());
        }
        ui.add_space(GAP_MD);
    }

    /// Brief plain note after an update restarted the app.
    fn show_update_toast(&mut self, ctx: &egui::Context) {
        if crate::notify::do_not_disturb() {
            if let Some(toast) = self.update_toast.as_mut() {
                if toast.held_since.is_none() {
                    toast.held_since = Some(Instant::now());
                }
                ctx.request_repaint_after(Duration::from_millis(500));
            }
            return;
        }
        if let Some(toast) = self.update_toast.as_mut() {
            if let Some(since) = toast.held_since.take() {
                toast.until += since.elapsed();
            }
        }
        let Some(toast) = &self.update_toast else {
            return;
        };
        let remaining = toast.until.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            self.update_toast = None;
            return;
        }
        ctx.request_repaint_after(remaining.min(Duration::from_millis(200)));
        let message = toast.message.clone();
        let width = (ctx.content_rect().width() - 32.0).clamp(240.0, 460.0);
        let y_offset = if self.undo_toast.is_some() {
            -(GAP_LG + 56.0)
        } else {
            -GAP_LG
        };
        let mut dismiss = false;
        egui::Area::new(egui::Id::unique("gh-update-toast"))
            .anchor(Align2::CENTER_BOTTOM, [0.0, y_offset])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(panel())
                    .stroke(Stroke::new(1.0_f32, accent()))
                    .corner_radius(RADIUS)
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(width);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&message)
                                        .font(FontId::proportional(11.5))
                                        .color(text_color()),
                                )
                                .wrap(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if quiet_button(ui, "Dismiss").clicked() {
                                    dismiss = true;
                                }
                            });
                        });
                    });
            });
        if dismiss {
            self.update_toast = None;
        }
    }

    /// The key is shown on the first run, with a copy button. After "I saved
    /// it" the card closes, and the key stays available in Settings.
    fn key_notice_card(&mut self, ui: &mut Ui) {
        let Some(key) = self.key_notice.clone() else {
            return;
        };
        let mut copy = false;
        let mut show_qr = false;
        let mut dismiss = false;
        card_frame()
            .stroke(Stroke::new(1.0_f32, accent()))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                section(ui, "Your key · web sign-in");
                ui.add_space(GAP_SM);
                ui.add(
                    egui::Label::new(
                        RichText::new(&key)
                            .font(mono_semibold(16.0))
                            .color(text_color()),
                    )
                    .selectable(true),
                );
                ui.add_space(GAP_SM);
                ui.label(
                    RichText::new(KEY_NOTICE_HELP)
                        .font(mono(10.0))
                        .color(muted_color()),
                );
                ui.add_space(GAP_MD);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Copy key").clicked() {
                        copy = true;
                    }
                    if quiet_button(ui, "Show QR").clicked() {
                        show_qr = true;
                    }
                    if quiet_button(ui, "I saved it").clicked() {
                        dismiss = true;
                    }
                });
            });
        if copy {
            if let Err(message) = copy_key_with(&key, copy_key_to_clipboard) {
                self.notice = Some(message);
            }
        }
        if show_qr {
            self.dialog = Some(Dialog::KeyQr(KeyQrDialog::new(&key)));
        }
        if dismiss {
            self.key_notice = None;
        }
        ui.add_space(GAP_LG);
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.set_width(ui.available_width());
        let version = crate::updater::app_version();
        let footer_h = sidebar_footer_height(ui, &version);
        let available = ui.available_height();
        let scroll_h = (available - footer_h).max(120.0);
        let compact = sidebar_compact(available);
        let goal_minutes = self.shared.config().daily_goal_minutes;
        let today_seconds = if goal_minutes > 0 {
            let now = utcnow();
            let today = local_date(now);
            let saved = self.shared.today_playtime_seconds(today);
            let live = self.shared.snapshot().live;
            let live_today = live
                .iter()
                .map(|session| crate::tray::live_seconds_today(&session.start, today, now))
                .sum::<i64>();
            saved + live_today
        } else {
            0
        };
        let session_count = count_label(self.cache.all.len(), "", "").trim().to_string();
        // Same count as the Library page's TRACKED ON THIS PC label: the
        // sidebar badge and the page read the scan results with one helper.
        let library_count = {
            let config = self.shared.config();
            let manual = self
                .shared
                .games
                .lock()
                .map(|games| games.normalized())
                .unwrap_or_default();
            let detected = self.shared.snapshot().detected;
            let results = self.shared.scan_snapshot().results;
            library::library_nav_count(library::library_tracked_count(
                &results, &config, &manual, &detected,
            ))
        };
        let tracked_apps = self.shared.tracked_apps().len().to_string();
        let week_buckets = self.cache.week.buckets.clone();
        let profile_name = crate::profiles::current_name_for_root(&self.shared.paths.root);
        let rail = SidebarRail {
            compact,
            screen: self.screen,
            profile_name: &profile_name,
            session_count: &session_count,
            library_count: &library_count,
            tracked_apps: &tracked_apps,
            week_sessions: self.cache.week_sessions,
            week_seconds: self.cache.week.total_seconds,
            week_label: &self.cache.week.label,
            week_buckets: &week_buckets,
            goal: if goal_minutes > 0 {
                Some(SidebarGoal {
                    today_seconds,
                    goal_minutes,
                })
            } else {
                None
            },
        };
        let mut rail_out = SidebarRailOut::default();
        let mut app_icon = self.app_icon.take();
        egui::ScrollArea::vertical()
            .id_salt("sidebar-scroll")
            .max_height(scroll_h)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                rail_out = sidebar_rail(ui, &rail, &mut app_icon);
            });
        self.app_icon = app_icon;
        if rail_out.open_search {
            self.screen = Screen::Sessions;
            self.focus_search = true;
        }
        if rail_out.open_tracked {
            self.dialog = Some(Dialog::TrackedApps(TrackedAppsDialog::new()));
        }
        if rail_out.open_profiles {
            self.dialog = Some(Dialog::Profiles(ProfilesDialog::new(
                crate::profiles::current_name_for_root(&self.shared.paths.root),
            )));
        }
        if let Some(screen) = rail_out.next_screen {
            if self.screen == Screen::Wrapped && screen != Screen::Wrapped {
                self.wrapped.pause();
            }
            self.screen = screen;
            if screen == Screen::Sessions {
                self.focus_search = false;
            }
            if screen == Screen::Leaderboard {
                self.shared.refresh_leaderboard();
            }
            if screen == Screen::Wrapped {
                self.wrapped_open();
            }
        }

        let has_key = self.shared.web_dashboard_url().is_some();
        let has_live = !self.shared.snapshot().live.is_empty();
        let mut open_data = false;
        let mut toggle_theme = false;
        let mut open_web = false;
        sidebar_footer(
            ui,
            has_key,
            has_live,
            &version,
            &mut open_data,
            &mut toggle_theme,
            &mut open_web,
        );
        if open_data {
            self.shared.open_data_folder();
        }
        if open_web {
            if let Err(err) = self.shared.open_web_dashboard() {
                log::warn!("could not open web dashboard: {err}");
                self.notice = Some(format!("Could not open the web dashboard: {err}"));
            }
        }
        if toggle_theme {
            let next = if crate::ui_theme::is_light() {
                "dark"
            } else {
                "light"
            };
            self.shared
                .update_config(|config| config.theme_mode = next.to_string());
            self.theme_mode = next.to_string();
        }
    }

    /// Screen title on the left, controls on the right. When the two do not
    /// fit side by side, the controls move to their own row, so no control is
    /// clipped or covered.
    fn page_header(&mut self, ui: &mut Ui, eyebrow: &str, title: &str, subtitle: &str) {
        let width = page_content_width(ui.ctx().content_rect().width());
        // The scroll clip is wider than the page. Build the header inside an
        // exact-width child so its right edge is the page margin, not the
        // window edge. This is what keeps Refresh whole at 1100 and 1280.
        ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(width);
            let stacked = match self.screen {
                Screen::Home => home_header_stacked(width),
                Screen::Wrapped => width < 520.0,
                Screen::Track => width < 560.0,
                Screen::Sessions | Screen::Library | Screen::Plan => width < 900.0,
                Screen::Settings | Screen::Leaderboard => width < 360.0,
            };
            if stacked {
                title_block(ui, eyebrow, title, subtitle);
                ui.add_space(GAP_MD);
                if self.screen == Screen::Home && home_controls_split(width) {
                    // Two rows on small windows: period stepper on one row,
                    // period tabs and Refresh on the next.
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let (prev, next) = period_navigator(ui, &self.cache.period.label);
                            if prev {
                                self.step_period(-1);
                            }
                            if next {
                                self.step_period(1);
                            }
                        });
                    });
                    ui.add_space(GAP_SM);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if secondary_icon_button(ui, "refresh-01", "Refresh").clicked() {
                                self.reload_data();
                            }
                            ui.add_space(GAP_SM);
                            self.period_selector(ui);
                        });
                    });
                } else {
                    // A plain row keeps the height at one control; the inner layout
                    // puts the controls on the right edge of that row.
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            self.header_controls(ui, true);
                        });
                    });
                }
            } else {
                ui.horizontal(|ui| {
                    title_block(ui, eyebrow, title, subtitle);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.header_controls(ui, true);
                    });
                });
            }
            if let Some(line) = self.tracking_now_line() {
                ui.add_space(GAP_SM);
                tracking_now_pill(ui, &line);
            }
        });
    }

    /// Controls in reading order when `right_to_left` is false, and added
    /// last-to-first when it is true.
    fn header_controls(&mut self, ui: &mut Ui, right_to_left: bool) {
        match self.screen {
            Screen::Home => {
                if right_to_left {
                    if secondary_icon_button(ui, "refresh-01", "Refresh").clicked() {
                        self.reload_data();
                    }
                    ui.add_space(GAP_SM);
                    self.period_selector(ui);
                    ui.add_space(GAP_SM);
                    let (prev, next) = period_navigator(ui, &self.cache.period.label);
                    if prev {
                        self.step_period(-1);
                    }
                    if next {
                        self.step_period(1);
                    }
                } else {
                    let (prev, next) = period_navigator(ui, &self.cache.period.label);
                    if prev {
                        self.step_period(-1);
                    }
                    if next {
                        self.step_period(1);
                    }
                    ui.add_space(GAP_SM);
                    self.period_selector(ui);
                    ui.add_space(GAP_SM);
                    if secondary_icon_button(ui, "refresh-01", "Refresh").clicked() {
                        self.reload_data();
                    }
                }
            }
            Screen::Track => {
                badge(ui, "Manual start / stop");
            }
            Screen::Sessions => {
                let add_w = pill_button_width(ui, Some("add-01"), "Add game");
                let search_w = 240.0_f32.min((ui.available_width() - add_w - GAP_SM).max(120.0));
                if primary_icon_button(ui, "add-01", "Add game").clicked() {
                    self.dialog = Some(Dialog::Track(TrackProcess::new(
                        self.shared.config().game_folders,
                    )));
                }
                ui.add_space(GAP_SM);
                let response = search_field(
                    ui,
                    "sessions-search",
                    &mut self.search,
                    "Search sessions or stores…",
                    search_w,
                    CONTROL_H,
                );
                if self.focus_search {
                    response.request_focus();
                    self.focus_search = false;
                }
            }
            Screen::Library => {
                let rescan_w = pill_button_width(ui, Some("refresh-01"), "Rescan");
                let add_w = pill_button_width(ui, Some("add-01"), "Add game");
                // Keep the row inside 640-wide pages; the search gets the room
                // that the three controls leave.
                let search_w = 260.0_f32
                    .min((ui.available_width() - rescan_w - add_w - GAP_SM * 2.0).max(100.0));
                if primary_icon_button(ui, "refresh-01", "Rescan").clicked() {
                    self.scan_started = true;
                    self.shared.start_scan();
                }
                ui.add_space(GAP_SM);
                search_field(
                    ui,
                    "library-search",
                    &mut self.scan_search,
                    "Search found games…",
                    search_w,
                    CONTROL_H,
                );
                ui.add_space(GAP_SM);
                if quiet_icon_button(ui, "add-01", "Add game").clicked() {
                    self.dialog = Some(Dialog::Track(TrackProcess::new(
                        self.shared.config().game_folders,
                    )));
                }
            }
            Screen::Leaderboard => {
                if secondary_icon_button(ui, "refresh-01", "Refresh").clicked() {
                    self.shared.refresh_leaderboard();
                }
            }
            Screen::Plan => {
                badge(ui, "Local data");
            }
            Screen::Wrapped => {
                badge(ui, "Local data");
            }
            Screen::Settings => {
                badge(ui, "Local data");
                ui.add_space(GAP_SM);
                badge(ui, &format!("v{}", crate::updater::app_version()));
            }
        }
    }

    fn reload_data(&mut self) {
        self.shared.reload_local();
        self.rebuild();
    }

    fn step_period(&mut self, direction: i64) {
        self.anchor = shift_anchor(self.kind, self.anchor, direction);
        self.rebuild();
    }

    fn period_selector(&mut self, ui: &mut Ui) {
        let current = self.kind;
        let mut chosen = None;
        // Absolute placement so the three buttons keep this order inside any
        // parent layout (left-to-right or right-to-left). The pills are painted
        // by hand: the theme's 34 px interactive height would make an egui
        // Button taller than its 28 px slot and push it to the bottom edge.
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(period_selector_width(), CONTROL_H),
            Sense::hover(),
        );
        ui.painter().rect(
            rect,
            PILL,
            panel_soft(),
            Stroke::new(1.0_f32, line()),
            StrokeKind::Inside,
        );
        let font = FontId::new(11.5, egui::FontFamily::Proportional);
        for (kind, button) in [PeriodKind::Weekly, PeriodKind::Monthly, PeriodKind::Yearly]
            .into_iter()
            .zip(period_button_rects(rect))
        {
            let selected = current == kind;
            let response = ui.interact(
                button,
                ui.make_persistent_id(("period-tab", kind.label())),
                Sense::click(),
            );
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::Button,
                    ui.is_enabled(),
                    selected,
                    kind.label(),
                )
            });
            let keyboard = crate::ui_theme::activated(ui, &response);
            if ui.is_rect_visible(button) {
                let active = response.hovered() || response.has_focus();
                let fill = if selected {
                    if response.hovered() {
                        hover_bg()
                    } else {
                        panel()
                    }
                } else if response.hovered() {
                    hover_bg()
                } else {
                    Color32::TRANSPARENT
                };
                let stroke = if response.has_focus() || (active && !selected) {
                    Stroke::new(1.0_f32, accent())
                } else if selected {
                    Stroke::new(1.0_f32, line())
                } else {
                    Stroke::NONE
                };
                ui.painter().rect(
                    button,
                    button.height() * 0.5,
                    fill,
                    stroke,
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    button.center(),
                    Align2::CENTER_CENTER,
                    kind.label(),
                    font.clone(),
                    if selected {
                        text_color()
                    } else {
                        muted_color()
                    },
                );
            }
            if response.clicked() || keyboard {
                chosen = Some(kind);
            }
        }
        if let Some(kind) = chosen {
            self.kind = kind;
            self.anchor = local_date(utcnow());
            self.rebuild();
        }
    }
}

const PERIOD_PAD: f32 = 3.0;
const PERIOD_GAP: f32 = 2.0;
const PERIOD_BTN_W: f32 = 58.0;

fn period_selector_width() -> f32 {
    PERIOD_PAD * 2.0 + PERIOD_BTN_W * 3.0 + PERIOD_GAP * 2.0
}

/// The three period tab rects inside the outer pill, each inset by 3 px on
/// every side with a 2 px gap between them.
fn period_button_rects(outer: Rect) -> [Rect; 3] {
    let mut rects = [Rect::from_min_size(outer.min, Vec2::ZERO); 3];
    let mut x = outer.left() + PERIOD_PAD;
    for rect in &mut rects {
        *rect = Rect::from_min_size(
            egui::pos2(x, outer.top() + PERIOD_PAD),
            Vec2::new(PERIOD_BTN_W, outer.height() - PERIOD_PAD * 2.0),
        );
        x += PERIOD_BTN_W + PERIOD_GAP;
    }
    rects
}

/// Real key state shown in the bottom sidebar profile row. A linked key
/// opens the web dashboard; with no key the row points to Settings.
fn sidebar_key_state(has_key: bool) -> (&'static str, &'static str) {
    if has_key {
        ("Account key", "Linked to web dashboard")
    } else {
        ("Account key", "No key yet — check Settings")
    }
}

/// True when the Open data folder button and the full version label cannot
/// share one sidebar row.
fn sidebar_data_row_stacked(ui: &Ui, version: &str) -> bool {
    let label = format!("V{version}");
    let button_w = pill_button_width(ui, Some("folder-01"), "Open data folder");
    let version_w = ui
        .painter()
        .layout_no_wrap(label, mono(10.0), faint_color())
        .size()
        .x;
    button_w + GAP_SM + version_w > ui.available_width()
}

/// Space the sidebar footer needs, including the extra line when the version
/// label moves below the Open data folder button.
fn sidebar_footer_height(ui: &Ui, version: &str) -> f32 {
    if sidebar_data_row_stacked(ui, version) {
        SIDEBAR_FOOTER_STACKED_H
    } else {
        SIDEBAR_FOOTER_H
    }
}

/// Open data folder button and the full build label. If both do not fit on
/// one line, the version gets its own line.
fn sidebar_data_row(ui: &mut Ui, version: &str) -> bool {
    let label = format!("V{version}");
    let mut open_data = false;
    if sidebar_data_row_stacked(ui, version) {
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), 68.0),
            Layout::bottom_up(Align::Min),
            |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 18.0),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        ui.label(RichText::new(&label).font(mono(10.0)).color(faint_color()));
                    },
                );
                ui.add_space(GAP_XS);
                if quiet_icon_button(ui, "folder-01", "Open data folder").clicked() {
                    open_data = true;
                }
            },
        );
    } else {
        ui.horizontal(|ui| {
            if quiet_icon_button(ui, "folder-01", "Open data folder").clicked() {
                open_data = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(&label).font(mono(10.0)).color(faint_color()));
            });
        });
    }
    open_data
}

/// Bottom sidebar footer: profile row, Open data folder, full build label,
/// theme switch and Open Web Dashboard. Returns the painted footer rect.
fn sidebar_footer(
    ui: &mut Ui,
    has_key: bool,
    has_live: bool,
    version: &str,
    open_data: &mut bool,
    toggle_theme: &mut bool,
    open_web: &mut bool,
) -> Rect {
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        ui.set_width(ui.available_width());
        sidebar_profile_row(ui, has_key, has_live);
        ui.add_space(GAP_SM);
        if sidebar_data_row(ui, version) {
            *open_data = true;
        }
        ui.add_space(GAP_SM);
        let light_now = crate::ui_theme::is_light();
        let label = if light_now {
            "Switch to dark theme"
        } else {
            "Switch to light theme"
        };
        let response = theme_toggle_button(ui, light_now, label);
        if response.clicked() || crate::ui_theme::activated(ui, &response) {
            *toggle_theme = true;
        }
        ui.add_space(GAP_XS);
        let response = web_dashboard_button(ui, has_key, "Open Web Dashboard");
        if has_key && (response.clicked() || crate::ui_theme::activated(ui, &response)) {
            *open_web = true;
        }
    })
    .response
    .rect
}

/// Bottom sidebar row: round brand avatar, account key state and live status.
fn sidebar_profile_row(ui: &mut Ui, has_key: bool, has_live: bool) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 46.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    painter.line_segment(
        [
            egui::pos2(rect.left(), rect.top()),
            egui::pos2(rect.right(), rect.top()),
        ],
        Stroke::new(1.0_f32, line()),
    );
    let avatar = Rect::from_center_size(
        egui::pos2(rect.left() + 15.0, rect.center().y + 2.0),
        Vec2::splat(30.0),
    );
    painter.circle_filled(avatar.center(), 15.0, accent());
    painter.text(
        avatar.center(),
        Align2::CENTER_CENTER,
        "GH",
        mono_semibold(9.5),
        on_accent(),
    );
    let status_text = if has_live { "PLAYING NOW" } else { "IDLE" };
    let status_font = mono_medium(8.0);
    let status_w = painter
        .layout_no_wrap(status_text.to_string(), status_font.clone(), faint_color())
        .size()
        .x;
    painter.text(
        egui::pos2(rect.right() - 2.0, rect.center().y),
        Align2::RIGHT_CENTER,
        status_text,
        status_font,
        if has_live { accent() } else { faint_color() },
    );
    let dot = egui::pos2(rect.right() - 2.0 - status_w - 8.0, rect.center().y);
    if has_live {
        painter.circle_filled(dot, 4.0, with_alpha(accent(), 48));
        painter.circle_filled(dot, 2.2, accent());
    } else {
        painter.circle_stroke(dot, 2.2, Stroke::new(1.0_f32, muted_color()));
    }
    let (title, state) = sidebar_key_state(has_key);
    let text_left = rect.left() + 38.0;
    let max_w = (dot.x - 10.0 - text_left).max(40.0);
    let title_font = FontId::proportional(12.0);
    let title_text = fit_text(ui, title, &title_font, max_w);
    painter.text(
        egui::pos2(text_left, rect.center().y - 6.0),
        Align2::LEFT_CENTER,
        title_text,
        title_font,
        text_color(),
    );
    let state_font = FontId::proportional(10.0);
    let state_text = fit_text(ui, state, &state_font, max_w);
    painter.text(
        egui::pos2(text_left, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        state_text,
        state_font,
        muted_color(),
    );
}

/// Sidebar button that opens the web dashboard already signed in with this
/// account's key. It matches the theme switch row and keeps a keyboard focus
/// label. With no key it is shown disabled.
fn web_dashboard_button(ui: &mut Ui, enabled: bool, label: &str) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(width, 32.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled() && enabled, label)
    });
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let active = enabled && (response.hovered() || response.has_focus());
        painter.rect(
            rect,
            RADIUS,
            if active { hover_bg() } else { panel() },
            Stroke::new(1.0_f32, if active { accent() } else { line() }),
            StrokeKind::Inside,
        );
        let ink = if !enabled {
            faint_color()
        } else if active {
            text_color()
        } else {
            muted_color()
        };
        let icon_rect = Rect::from_center_size(
            egui::pos2(rect.left() + 18.0, rect.center().y),
            Vec2::splat(15.0),
        );
        paint_icon(ui, icon_rect, "dashboard-square-02", ink);
        painter.text(
            egui::pos2(rect.left() + 34.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::new(11.5, egui::FontFamily::Proportional),
            ink,
        );
        painter.text(
            egui::pos2(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            "WEB",
            mono_medium(10.0),
            faint_color(),
        );
    }
    response
}

/// Sidebar theme switch: sun or moon glyph plus a plain label. Clicking it
/// flips between the light and dark palettes and saves the choice.
fn theme_toggle_button(ui: &mut Ui, light_now: bool, label: &str) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let active = response.hovered() || response.has_focus();
        painter.rect(
            rect,
            RADIUS,
            if active { hover_bg() } else { panel() },
            Stroke::new(1.0_f32, if active { accent() } else { line() }),
            StrokeKind::Inside,
        );
        let ink = if active { text_color() } else { muted_color() };
        let center = egui::pos2(rect.left() + 18.0, rect.center().y);
        if light_now {
            // Moon: crescent cut from the button fill.
            painter.circle_filled(center, 5.6, ink);
            painter.circle_filled(
                center + Vec2::new(2.8, -1.9),
                5.0,
                if active { hover_bg() } else { panel() },
            );
        } else {
            painter.circle_filled(center, 3.0, ink);
            for step in 0..8 {
                let angle = step as f32 * std::f32::consts::TAU / 8.0;
                let dir = Vec2::new(angle.cos(), angle.sin());
                painter.line_segment(
                    [center + dir * 5.0, center + dir * 7.0],
                    Stroke::new(1.3_f32, ink),
                );
            }
        }
        painter.text(
            egui::pos2(rect.left() + 34.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::new(11.5, egui::FontFamily::Proportional),
            ink,
        );
        let chip = if light_now { "LIGHT" } else { "DARK" };
        painter.text(
            egui::pos2(rect.right() - 10.0, rect.center().y),
            Align2::RIGHT_CENTER,
            chip,
            mono_medium(10.0),
            faint_color(),
        );
    }
    response
}

impl eframe::App for GameHoursApp {
    // 0.38 calls `logic` before every pass and also while the window is hidden.
    // Tray polling and the show request must stay here, or a hidden window could
    // never be opened again.
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if !self.first_frame {
            self.first_frame = true;
            log::info!(
                "ui first frame {:?} at {:?}",
                ctx.content_rect().size(),
                ctx.pixels_per_point()
            );
        }
        let app_config = self.shared.config();
        let theme_mode = app_config.theme_mode;
        let winter = crate::ui_theme::winter_now(app_config.winter_theme);
        if theme_mode != self.theme_mode
            || crate::ui_theme::resolve_light(&theme_mode) != crate::ui_theme::is_light()
            || winter != crate::ui_theme::is_winter()
            || app_config.high_contrast != crate::ui_theme::high_contrast()
            || app_config.reduce_motion != crate::ui_theme::reduce_motion()
            || app_config.colorblind_charts != crate::ui_theme::colorblind_charts()
        {
            crate::ui_theme::set_high_contrast(app_config.high_contrast);
            crate::ui_theme::set_reduce_motion(app_config.reduce_motion);
            crate::ui_theme::set_colorblind_charts(app_config.colorblind_charts);
            crate::ui_theme::apply_theme(ctx, &theme_mode, winter);
            self.theme_mode = theme_mode;
        }
        crate::ui_theme::set_graph_color_hex(&app_config.graph_color);
        if let Some(message) = self.shared.take_account_message() {
            self.notice = Some(message);
        }
        if let Some(note) = self.shared.take_break_note() {
            self.break_note = Some(note);
        }
        if let Some(prompt) = self.shared.take_long_session_prompt() {
            self.long_session_prompt = Some(prompt);
        }
        let scale = app_config.ui_scale.clamp(0.8, 1.5);
        if (ctx.zoom_factor() - scale).abs() > 0.001 {
            ctx.set_zoom_factor(scale);
        }
        // Keep the username field in step with the cached account state that
        // arrives from the account endpoint and each upload answer.
        if app_config.leaderboard_username != self.username_synced {
            if self.username_input == self.username_synced || self.username_input.trim().is_empty()
            {
                self.username_input = app_config.leaderboard_username.clone();
            }
            self.username_synced = app_config.leaderboard_username.clone();
        }
        if self.geometry_enabled {
            self.update_window_geometry(ctx, frame);
        }
        if self.shared.update_quit_pending() && self.shared.tracking_idle_for_close() {
            self.shared.take_update_quit();
            self.request_quit(ctx);
            return;
        }
        if self.window_visible
            && self.update_toast.is_none()
            && !self.shared.update_quit_pending()
            && crate::notify::delivery_allowed(crate::notify::do_not_disturb())
        {
            if let Some(message) = self.shared.take_update_restart_note() {
                self.update_toast = Some(UpdateToast {
                    message,
                    until: Instant::now() + Duration::from_secs(UPDATE_TOAST_SECONDS),
                    held_since: None,
                });
            }
        }
        if ctx.input(|input| input.viewport().close_requested()) {
            self.persist_window_state_now();
            match close_request_action(self.quit, self.tray.is_some()) {
                CloseRequestAction::Quit => {
                    log::info!("close requested; quitting");
                    self.shared.shutdown(Duration::from_millis(800));
                    self.quit = true;
                    return;
                }
                CloseRequestAction::HideToTray => {
                    log::info!("close requested; hiding to tray");
                    self.window_visible = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
                CloseRequestAction::QuitWithoutTray => {
                    log::info!("close requested; no tray, quitting");
                    self.shared.shutdown(Duration::from_millis(800));
                    self.quit = true;
                    return;
                }
            }
        }
        if self.quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let show_request = self.shared.paths.root.join("show.request");
        if show_request.exists() {
            let _ = std::fs::remove_file(&show_request);
            self.open_dashboard(ctx, false);
        }
        if self.tray.is_some()
            && matches!(ctx.input(|input| input.viewport().minimized), Some(true))
        {
            log::info!("minimized; hiding to tray");
            self.persist_window_state_now();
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
            self.open_dashboard(ctx, true);
        }
        let shortcuts_enabled =
            shortcuts_allowed(self.dialog.is_some(), ctx.egui_wants_keyboard_input());
        let quit_shortcut = egui::KeyboardShortcut::new(egui::Modifiers::CTRL, egui::Key::Q);
        let quit_pressed = ctx.input_mut(|input| input.consume_shortcut(&quit_shortcut));
        if quit_pressed && shortcuts_enabled {
            self.request_quit(ctx);
            return;
        }
        let shortcuts = ctx.input(|input| {
            (
                input.modifiers.ctrl,
                input.key_pressed(egui::Key::R),
                input.key_pressed(egui::Key::F),
                input.key_pressed(egui::Key::D),
                input.key_pressed(egui::Key::S),
                input.key_pressed(egui::Key::L),
            )
        });
        if shortcuts.0 && shortcuts_enabled {
            if shortcuts.1 {
                self.reload_data();
            }
            if shortcuts.2 {
                self.screen = Screen::Sessions;
                self.focus_search = true;
            }
            if shortcuts.3 {
                self.screen = Screen::Home;
            }
            if shortcuts.4 {
                self.screen = Screen::Settings;
            }
            if shortcuts.5 {
                self.screen = Screen::Library;
            }
        }
        self.ensure_fresh();
        sync_overlay(self, ctx);
        if self.screen == Screen::Wrapped {
            self.wrapped.advance();
            self.wrapped.poll_export();
            self.wrapped_shortcuts(ctx);
            if self.wrapped.playing {
                ctx.request_repaint_after(Duration::from_millis(16));
            } else if self.wrapped.export.is_some() {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        let interval = if self.shared.config().overlay_enabled {
            // The overlay keeps showing live seconds even when the main window
            // is hidden in the tray or low-memory tray mode is on.
            Duration::from_millis(500)
        } else {
            home::hidden_repaint_interval(
                self.tray.is_some() && !self.window_visible,
                self.shared.config().low_memory_tray,
            )
        };
        ctx.request_repaint_after(interval);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        if self.quit {
            return;
        }
        let ctx = ui.ctx().clone();
        if !self.window_visible
            && self.tray.is_some()
            && self.dialog.is_none()
            && self.shared.config().low_memory_tray
        {
            return;
        }
        self.shell(ui);
        self.snow.paint(&ctx, crate::ui_theme::is_winter());
        self.maybe_show_whats_new();
        self.maybe_show_wrapped_ready();
        // A closed unknown app asks whether detection was right. The question
        // stays in memory until it can open in our own window after play, so
        // it never takes focus from a running game.
        if self.dialog.is_none() && !self.shared.snapshot().game_running {
            if let Some(question) = self.shared.take_unknown_app() {
                self.dialog = Some(Dialog::Review(ReviewDialog::for_unknown(question)));
                self.show_window(&ctx);
            }
        }
        // A finished session asks for its optional review. The prompt waits
        // until no other dialog is open, so it never replaces an editor.
        if self.dialog.is_none() {
            if let Some(id) = self.shared.take_pending_review() {
                if let Some(session) = self.cache.all.iter().find(|record| record.id == id) {
                    self.dialog = Some(Dialog::Review(ReviewDialog::new(session)));
                    self.show_window(&ctx);
                }
            }
        }
        if let Some(mut dialog) = self.dialog.take() {
            let keep = dialog.show(&ctx, &self.shared);
            if keep {
                self.dialog = Some(dialog);
            } else {
                if let Some(build) = dialog.whats_new_closed() {
                    if let Err(err) = crate::whats_new::record_seen(&self.whats_new_path, build) {
                        log::warn!("could not save the seen build: {err}");
                    }
                }
                if let Some(open_wrapped) = dialog.wrapped_ready_closed() {
                    let build = crate::updater::app_version();
                    let key = crate::wrapped_notice::key(&build, crate::wrapped::WRAPPED_YEAR);
                    if let Err(err) =
                        crate::wrapped_notice::record_seen(&self.wrapped_notice_path, &key)
                    {
                        log::warn!("could not save the wrapped notice: {err}");
                    }
                    if open_wrapped {
                        self.wrapped_open();
                    }
                }
                if dialog.suggest_form_closed() {
                    self.suggest_form_closed = true;
                }
                if dialog.suggest_sent() {
                    self.suggest_toast_until =
                        Some(Instant::now() + Duration::from_secs(SUGGEST_TOAST_SECONDS));
                }
            }
        }
        if self.dialog.is_none() {
            if let Some(suggestion) = self.shared.take_sibling_suggestion() {
                self.dialog = Some(Dialog::Siblings(SiblingDialog::new(suggestion)));
            }
        }
        if let Some(session) = self.shared.take_deleted_session() {
            self.undo_toast = Some(UndoToast {
                kind: UndoKind::Session(session.id.clone()),
                message: format!("Deleted {}", truncate(&session.game, 26)),
                until: Instant::now() + Duration::from_secs(UNDO_TOAST_SECONDS),
            });
        }
        if let Some(undo) = self.shared.take_app_undo() {
            let (kind, message) = match undo {
                crate::shared::AppUndo::NotAGame { rule, name } => (
                    UndoKind::AppRule(rule),
                    format!("{} is not a game", truncate(&name, 30)),
                ),
                crate::shared::AppUndo::DeletedSessions { ids, name } => {
                    let count = ids.len();
                    let word = if count == 1 { "session" } else { "sessions" };
                    (
                        UndoKind::AppSessions(ids),
                        format!("Deleted {count} {word} for {}", truncate(&name, 24)),
                    )
                }
            };
            self.undo_toast = Some(UndoToast {
                kind,
                message,
                until: Instant::now() + Duration::from_secs(UNDO_TOAST_SECONDS),
            });
        }
        self.show_undo_toast(&ctx);
        self.show_update_toast(&ctx);
        self.show_suggest_pill(&ctx);
        self.show_suggest_toast(&ctx);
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

/// Heading, detail line and whether a game is running for the top live counter bar.
fn live_counter_view(
    live: &[LiveSession],
    saved_today: i64,
    now: chrono::DateTime<chrono::Utc>,
) -> (String, String, bool) {
    let today = local_date(now);
    let live_today = live
        .iter()
        .map(|session| crate::tray::live_seconds_today(&session.start, today, now))
        .sum::<i64>();
    let today_total = saved_today.max(0) + live_today;
    match live.first() {
        Some(first) => {
            let elapsed = live_session_elapsed(&first.start, now);
            let heading = if live.len() > 1 {
                format!("{} +{}", first.game, live.len() - 1)
            } else {
                first.game.clone()
            };
            let detail = format!(
                "{} this session · {} today",
                fmt_duration(elapsed, true),
                fmt_duration(today_total, false)
            );
            (heading, detail, true)
        }
        None => (
            "No game running".into(),
            format!("{} today", fmt_duration(today_total, false)),
            false,
        ),
    }
}

fn live_session_elapsed(start: &str, now: chrono::DateTime<chrono::Utc>) -> i64 {
    parse_iso(start)
        .map(|started| (now - started).num_seconds().max(0))
        .unwrap_or(0)
}

/// In-play counters at the top of every screen while a game runs, from the
/// real live snapshot. The tray tooltip carries the same numbers.
fn live_counter_bar(app: &mut GameHoursApp, ui: &mut Ui) {
    let live = app.shared.snapshot().live;
    if live.is_empty() {
        return;
    }
    let now = utcnow();
    let today = local_date(now);
    let saved = app.shared.today_playtime_seconds(today);
    let (heading, detail, running) = live_counter_view(&live, saved, now);
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            live_dot(ui, running);
            ui.label(
                RichText::new(if running { "IN PLAY" } else { "IDLE" })
                    .font(mono_medium(8.0))
                    .color(if running { accent() } else { muted_color() }),
            );
            ui.label(
                RichText::new(heading)
                    .font(display_font(14.0))
                    .color(text_color()),
            );
            ui.label(RichText::new(detail).font(mono(9.0)).color(muted_color()));
        });
    });
    ui.add_space(GAP_MD);
}

/// The optional always-on-top in-play overlay window. It draws over windowed
/// and borderless games. Exclusive full-screen games need DLL injection or
/// admin hooks, which the app does not use.
fn sync_overlay(app: &mut GameHoursApp, ctx: &egui::Context) {
    let id = egui::ViewportId::from_hash_of("gamehours-overlay");
    if !app.shared.config().overlay_enabled {
        if app.overlay_shown {
            ctx.send_viewport_cmd_to(id, egui::ViewportCommand::Close);
            app.overlay_shown = false;
        }
        return;
    }
    app.overlay_shown = true;
    let live = app.shared.snapshot().live;
    let now = utcnow();
    let today = local_date(now);
    let saved = app.shared.today_playtime_seconds(today);
    let (heading, detail, running) = crate::overlay::overlay_view(&live, saved, now);
    let builder = crate::overlay::window_builder();
    ctx.show_viewport_immediate(id, builder, |ctx, _class| {
        egui::CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(with_alpha(panel(), 238))
                    .stroke(Stroke::new(1.0_f32, line()))
                    .corner_radius(RADIUS)
                    .inner_margin(Margin::symmetric(14, 10)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(if running { "NOW PLAYING" } else { "GAME HOURS" })
                        .font(mono_medium(7.5))
                        .color(if running { accent() } else { faint_color() }),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(&heading)
                            .font(display_font(16.0))
                            .color(text_color()),
                    )
                    .truncate(),
                );
                ui.add(
                    egui::Label::new(RichText::new(&detail).font(mono(9.0)).color(muted_color()))
                        .truncate(),
                );
            });
    });
}

/// What the sidebar rail shows at a glance.
struct SidebarRail<'a> {
    compact: bool,
    screen: Screen,
    profile_name: &'a str,
    session_count: &'a str,
    library_count: &'a str,
    tracked_apps: &'a str,
    week_sessions: usize,
    week_seconds: i64,
    week_label: &'a str,
    week_buckets: &'a [Bucket],
    goal: Option<SidebarGoal>,
}

/// Daily goal state for the This week card.
#[derive(Clone, Copy)]
struct SidebarGoal {
    today_seconds: i64,
    goal_minutes: u64,
}

/// Actions a click on the sidebar rail can request.
#[derive(Default)]
struct SidebarRailOut {
    open_search: bool,
    next_screen: Option<Screen>,
    open_tracked: bool,
    open_profiles: bool,
}

/// Label under the brand: the active shared PC profile and the quick switcher.
fn profile_switcher_label(name: &str) -> String {
    format!("{} · Switch profile", name.trim())
}

/// Draws the scrolling part of the sidebar rail: brand, search pill, nav lists
/// and the This week card. `compact` tightens the gaps and nav rows so the rail
/// fits short windows; the mini bars only draw when they fit the card.
fn sidebar_rail(
    ui: &mut Ui,
    rail: &SidebarRail<'_>,
    app_icon: &mut Option<egui::TextureHandle>,
) -> SidebarRailOut {
    let compact = rail.compact;
    if compact {
        ui.spacing_mut().item_spacing.y = 2.0;
    }
    let mut open_search = false;
    let mut next_screen = None;
    let mut open_tracked = false;
    let mut open_profiles = false;
    let brand = ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
        let icon = posters::app_icon_texture(ui.ctx(), app_icon);
        if let Some(texture) = icon {
            let painter = ui.painter();
            painter.image(
                texture.id(),
                rect,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            let painter = ui.painter();
            painter.rect_filled(rect, 11.0, accent_fill());
            paint_icon(
                ui,
                Rect::from_center_size(rect.center(), Vec2::splat(19.0)),
                "gamepad-01",
                on_accent(),
            );
        }
        ui.add_space(GAP_SM);
        ui.vertical(|ui| {
            ui.label(
                RichText::new("Game Hours")
                    .font(display_font(15.0))
                    .color(text_color()),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(profile_switcher_label(rail.profile_name))
                        .font(FontId::proportional(10.0))
                        .color(muted_color()),
                )
                .truncate(),
            );
        });
    });
    let brand_response = ui.interact(
        brand.response.rect,
        ui.scope_id().with("profile-switcher"),
        Sense::click(),
    );
    brand_response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            ui.is_enabled(),
            format!("Switch profile. Current profile {}", rail.profile_name),
        )
    });
    let brand_response = brand_response.on_hover_text("Switch PC profile");
    if brand_response.clicked() || crate::ui_theme::activated(ui, &brand_response) {
        open_profiles = true;
    }
    if brand_response.has_focus() {
        ui.painter().rect_stroke(
            brand.response.rect.expand(4.0),
            10.0,
            Stroke::new(1.4_f32, accent()),
            StrokeKind::Inside,
        );
    }
    ui.add_space(if compact { GAP_XS } else { GAP_LG });

    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), CONTROL_H), Sense::click());
    let keyboard = crate::ui_theme::activated(ui, &response);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Search sessions")
    });
    if ui.is_rect_visible(rect) {
        // Keep drifting winter flakes out of the pill, so a flake
        // cannot sit on its edge like a status dot.
        crate::snow::keep_clear(ui, rect);
        let painter = ui.painter();
        painter.rect(
            rect,
            PILL,
            panel_soft(),
            Stroke::new(1.0_f32, with_alpha(line(), 190)),
            StrokeKind::Inside,
        );
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                PILL,
                Stroke::new(1.4_f32, accent()),
                StrokeKind::Inside,
            );
        }
        let label = "Search sessions…";
        let cap_label = "Ctrl F";
        let label_font = FontId::proportional(10.5);
        let cap_font = mono(10.0);
        let label_w = painter
            .layout_no_wrap(label.to_owned(), label_font.clone(), muted_color())
            .size()
            .x;
        let cap_w = painter
            .layout_no_wrap(cap_label.to_owned(), cap_font.clone(), faint_color())
            .size()
            .x;
        let layout = sidebar_search_layout(rect, label_w, cap_w);
        paint_icon(ui, layout.icon, "search-01", muted_color());
        painter.text(
            egui::pos2(layout.text_left, rect.center().y),
            Align2::LEFT_CENTER,
            crate::ui_theme::fit_label(ui, label, &label_font, layout.text_room),
            label_font,
            muted_color(),
        );
        let cap = layout.cap;
        let shadow = Rect::from_min_max(
            egui::pos2(cap.left(), cap.top() + 1.5),
            egui::pos2(cap.right(), cap.bottom() + 1.5),
        );
        painter.rect_filled(shadow, 6.0, with_alpha(line(), 110));
        painter.rect(
            cap,
            6.0,
            panel(),
            Stroke::new(1.0_f32, with_alpha(line(), 230)),
            StrokeKind::Inside,
        );
        painter.text(
            cap.center(),
            Align2::CENTER_CENTER,
            cap_label,
            cap_font,
            faint_color(),
        );
    }
    if response.clicked() || keyboard {
        open_search = true;
    }
    ui.add_space(if compact { GAP_XS } else { GAP_LG });

    section(ui, "Recap");
    ui.add_space(if compact { 1.0 } else { GAP_XS + 2.0 });
    for (screen, label, icon_name) in RECAP_NAV {
        let count = if screen == Screen::Sessions {
            Some(rail.session_count.to_string())
        } else {
            None
        };
        if nav_item_count(ui, label, icon_name, rail.screen == screen, count, compact) {
            next_screen = Some(screen);
        }
        ui.add_space(if compact { 0.0 } else { 2.0 });
    }

    ui.add_space(if compact { 2.0 } else { GAP_MD });
    section(ui, "Library");
    ui.add_space(if compact { 1.0 } else { GAP_XS + 2.0 });
    for (screen, label, icon_name) in LIBRARY_NAV {
        let count = if screen == Screen::Library {
            Some(rail.library_count.to_string())
        } else {
            None
        };
        if nav_item_count(ui, label, icon_name, rail.screen == screen, count, compact) {
            next_screen = Some(screen);
        }
        ui.add_space(if compact { 0.0 } else { 2.0 });
        if screen == Screen::Library {
            // Tracked apps opens as a dialog so it works in a
            // small window and closes with Escape.
            if nav_item_count(
                ui,
                TRACKED_APPS_LABEL,
                "list-view",
                false,
                Some(rail.tracked_apps.to_string()),
                compact,
            ) {
                open_tracked = true;
            }
            ui.add_space(if compact { 0.0 } else { 2.0 });
        }
    }

    ui.add_space(if compact { GAP_XS } else { GAP_LG });
    let card_pad = if compact { 4 } else { 14 };
    Frame::NONE
        .fill(panel())
        .stroke(Stroke::new(1.0_f32, line()))
        .corner_radius(16.0)
        .inner_margin(Margin::same(card_pad))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                section_icon(ui, "chart-02", "This week");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(count_label(rail.week_sessions, "session", "sessions"))
                            .font(FontId::proportional(10.0))
                            .color(muted_color()),
                    );
                });
            });
            ui.add_space(if compact { 1.0 } else { GAP_SM });
            ui.label(
                RichText::new(fmt_duration(rail.week_seconds, true))
                    .font(display_font(25.0))
                    .color(text_color()),
            );
            ui.add_space(if compact { 1.0 } else { 2.0 });
            ui.label(
                RichText::new(rail.week_label)
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
            );
            if let Some(goal) = rail.goal {
                let (pct, note, met) =
                    widgets::daily_goal_status(goal.today_seconds, goal.goal_minutes);
                ui.add_space(if compact { 2.0 } else { GAP_SM });
                ui.horizontal(|ui| {
                    ui.label(mono_label("DAILY GOAL", 10.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(note).font(mono(10.0)).color(if met {
                            accent()
                        } else {
                            muted_color()
                        }));
                    });
                });
                ui.add_space(if compact { 1.0 } else { 4.0 });
                widgets::goal_progress_bar(ui, pct, met);
                ui.add_space(if compact { 2.0 } else { GAP_SM });
                ui.label(
                    RichText::new(format!(
                        "{} of {} today",
                        fmt_duration(goal.today_seconds.max(0), false),
                        fmt_duration(goal.goal_minutes as i64 * 60, false)
                    ))
                    .font(FontId::proportional(10.0))
                    .color(muted_color()),
                );
            }
            // The mini bars are the one optional part of the card: draw them
            // only when the whole card still fits above the footer.
            let bars_gap = if compact { GAP_SM } else { GAP_MD };
            let item_gap = if compact { 2.0 } else { 8.0 };
            let bars_bottom = ui.cursor().top()
                + item_gap
                + bars_gap
                + widgets::MINI_BARS_H
                + card_pad as f32
                + 2.0;
            if bars_bottom <= ui.clip_rect().bottom() + 0.5 {
                ui.add_space(bars_gap);
                mini_bars(ui, rail.week_buckets);
            }
        });

    SidebarRailOut {
        open_search,
        next_screen,
        open_tracked,
        open_profiles,
    }
}

/// Draws the left sidebar rail and the hairline between the rail and the
/// main canvas. There is no bottom panel.
/// Draws the left sidebar rail and the hairline between the rail and the
/// main canvas. There is no bottom panel.
fn sidebar_panel(ui: &mut Ui, sidebar: impl FnOnce(&mut Ui)) {
    let side = egui::Panel::left("sidebar")
        .exact_size(SIDEBAR_W)
        .resizable(false)
        .frame(Frame::NONE.fill(rail_fill()).inner_margin(Margin {
            left: GAP_LG as i8,
            right: GAP_LG as i8,
            top: GAP_LG as i8,
            bottom: GAP_MD as i8,
        }))
        .show(ui, sidebar);
    let edge = side.response.rect.right();
    let full = ui.ctx().content_rect();
    ui.painter().line_segment(
        [
            egui::pos2(edge, full.top()),
            egui::pos2(edge, full.bottom()),
        ],
        Stroke::new(1.0_f32, line()),
    );
}

/// Draws the main canvas. It fills the full window height below the title
/// bar, with no bottom status strip.
fn main_panel(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    egui::CentralPanel::default()
        .frame(Frame::NONE.fill(bg()).inner_margin(Margin {
            left: PAGE_PAD as i8,
            right: PAGE_PAD as i8,
            top: GAP_LG as i8,
            bottom: main_bottom_inset() as i8,
        }))
        .show(ui, |ui| {
            paint_grid(ui);
            // Scroll areas report the clip rect as their width, which drops
            // the right margin, so clamp the page here. The width is still
            // the whole window minus the margins, not a fixed column.
            let page_width = page_content_width(ui.ctx().content_rect().width());
            ui.set_max_width(page_width);
            content(ui);
        });
}

impl GameHoursApp {
    /// Small bottom-right Suggest pill, like the website's. It is painted by
    /// hand so it keeps the pill shape, dark fill, white label and focus ring.
    fn show_suggest_pill(&mut self, ctx: &egui::Context) {
        // The website pill sits behind the dialog backdrop; hide it here while
        // any dialog is open so it can never cover or replace another dialog.
        if self.dialog.is_some() {
            return;
        }
        let font = display_font(13.0);
        let text_w = ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap("Suggest".to_owned(), font.clone(), on_accent())
                .size()
                .x
        });
        let size = suggest_pill_size(text_w);
        let mut clicked = false;
        egui::Area::new(egui::Id::unique("gh-suggest-pill"))
            .anchor(Align2::RIGHT_BOTTOM, suggest_pill_offset())
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Suggest")
                });
                if response.clicked() || activated(ui, &response) {
                    clicked = true;
                }
                if ui.is_rect_visible(rect) {
                    let painter = ui.painter();
                    let active = response.hovered() || response.has_focus();
                    let base = accent_fill();
                    let fill = if active {
                        blend(base, on_accent(), 0.12)
                    } else {
                        base
                    };
                    // Soft drop shadow: 0 2px 10px rgba(0, 0, 0, 0.12).
                    for (grow, alpha) in [(5.0_f32, 10_u8), (3.0, 14), (1.0, 18)] {
                        painter.rect_filled(
                            rect.translate(Vec2::new(0.0, 2.0)).expand(grow),
                            PILL + grow,
                            Color32::from_black_alpha(alpha),
                        );
                    }
                    painter.rect(
                        rect,
                        PILL,
                        fill,
                        Stroke::new(1.0_f32, blend(base, on_accent(), 0.16)),
                        StrokeKind::Inside,
                    );
                    if response.has_focus() {
                        let ring = rect.expand(3.0);
                        painter.rect_stroke(
                            ring,
                            ring.height() * 0.5,
                            Stroke::new(2.0_f32, accent()),
                            StrokeKind::Middle,
                        );
                    }
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "Suggest",
                        font.clone(),
                        on_accent(),
                    );
                }
            });
        if clicked {
            self.dialog = Some(Dialog::Suggest(SuggestDialog::new(
                self.suggest_form_closed,
            )));
        }
    }

    /// Success note after the Suggest dialog sends a note. It sits above the
    /// pill at the bottom-right and fades after six seconds, like the website.
    fn show_suggest_toast(&mut self, ctx: &egui::Context) {
        let Some(until) = self.suggest_toast_until else {
            return;
        };
        let remaining = until.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            self.suggest_toast_until = None;
            return;
        }
        ctx.request_repaint_after(remaining.min(Duration::from_millis(200)));
        egui::Area::new(egui::Id::unique("gh-suggest-toast"))
            .anchor(Align2::RIGHT_BOTTOM, suggest_toast_offset())
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::NONE
                    .fill(accent_fill())
                    .stroke(Stroke::new(
                        1.0_f32,
                        blend(accent_fill(), on_accent(), 0.16),
                    ))
                    .corner_radius(RADIUS)
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_max_width(320.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(crate::suggest::SUCCESS)
                                    .font(FontId::proportional(12.0))
                                    .color(on_accent()),
                            )
                            .wrap(),
                        );
                    });
            });
    }
}

impl Drop for GameHoursApp {
    fn drop(&mut self) {
        self.persist_window_state_now();
    }
}

/// The window's inner size and outer position in egui points. Minimized
/// windows are ignored so their odd rect never replaces the saved one.
/// Send the commands that show and focus the window. A maximized state
/// asks only for maximize, so the tray open never restores a saved small
/// size; the normal state brings back the saved size and position.
fn send_show_window_commands(ctx: &egui::Context, saved: crate::window_state::WindowState) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(saved.maximized));
    if !saved.maximized {
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(saved.size()));
        if let Some(position) = saved.position() {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(position));
        }
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
}

fn current_window_state(ctx: &egui::Context) -> Option<crate::window_state::WindowState> {
    ctx.input(|input| {
        let viewport = input.viewport();
        if viewport.minimized == Some(true) {
            return None;
        }
        let outer = viewport.outer_rect?;
        let inner = viewport.inner_rect?;
        crate::window_state::WindowState {
            width: inner.width(),
            height: inner.height(),
            x: Some(outer.min.x),
            y: Some(outer.min.y),
            maximized: viewport.maximized == Some(true),
        }
        .sanitized()
    })
}
