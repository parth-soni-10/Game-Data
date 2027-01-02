use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use chrono::NaiveDateTime;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Frame, Layout, Margin, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};

use crate::format::fmt_duration;
use crate::fullbackup::FullImportPreview;
use crate::playnite::PlaynitePreview;
use crate::shared::{BackupEntry, Shared, SiblingSuggestion, TrackedApp, UnknownAppQuestion};
use crate::store::{ImportResult, Session};
use crate::timeutil::{format_iso, local_naive, local_to_utc, parse_iso, utcnow};
use crate::ui_icons::paint_icon;
use crate::ui_theme::*;

pub(crate) fn session_word(count: usize) -> &'static str {
    if count == 1 {
        "session"
    } else {
        "sessions"
    }
}

pub(crate) fn session_count(count: usize) -> String {
    format!("{count} {}", session_word(count))
}

pub(crate) fn hidden_apps_note(count: usize) -> String {
    if count == 1 {
        "1 installed or running app is left out — it is not a game.".into()
    } else {
        format!("{count} installed or running apps are left out — they are not games.")
    }
}

pub(crate) fn remove_confirm_prompt(name: &str) -> String {
    format!(
        "Remove “{name}” from tracked games? Past sessions stay, and this game will not be tracked again."
    )
}

// One dialog is open at a time, so keeping TrackProcess inline is fine.
#[allow(clippy::large_enum_variant)]
pub enum Dialog {
    Session(SessionEditor),
    Remove(RemoveGames),
    Track(TrackProcess),
    Review(ReviewDialog),
    Siblings(SiblingDialog),
    TrackedApps(TrackedAppsDialog),
    AddGame(AddGameDialog),
    StartPlaying(StartPlayingDialog),
    Confirm(ConfirmDialog),
    KeyQr(KeyQrDialog),
    Restore(RestoreBackupDialog),
    KeyReset(KeyResetDialog),
    Rename(RenameGameDialog),
    RenameLibrary(LibraryRenameDialog),
    Update(UpdateConfirmDialog),
    ImportResult(ImportResultDialog),
    FullImport(FullImportDialog),
    PlayniteImport(PlayniteImportDialog),
    Reconcile(ReconcileDialog),
    Software(SoftwareDialog),
    GameDetails(GameDetailsDialog),
    Suggest(SuggestDialog),
    WhatsNew(WhatsNewDialog),
    WrappedReady(WrappedReadyDialog),
    Profiles(ProfilesDialog),
}

#[derive(Clone, Default)]
struct PreviousFocus(Option<egui::Id>);

fn take_focus_pending(ctx: &egui::Context) -> bool {
    let key = egui::Id::unique("gh-dialog-focus-pending");
    ctx.data_mut(|data| {
        if data.get_temp::<bool>(key).unwrap_or(false) {
            data.insert_temp(key, false);
            true
        } else {
            false
        }
    })
}

fn finish_dialog(ctx: &egui::Context) {
    let previous = ctx.data_mut(|data| {
        data.insert_temp(egui::Id::unique("gh-dialog-active"), false);
        data.insert_temp(egui::Id::unique("gh-dialog-focus-pending"), false);
        data.remove_temp::<PreviousFocus>(egui::Id::unique("gh-dialog-previous-focus"))
    });
    if let Some(PreviousFocus(Some(id))) = previous {
        ctx.memory_mut(|memory| memory.request_focus(id));
    }
}

impl Dialog {
    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        // One dialog is open at a time. On the first frame, remember where
        // focus came from and mark the header close button as the initial
        // focus target; the Modal layer keeps Tab and clicks inside the dialog.
        let active_key = egui::Id::unique("gh-dialog-active");
        let active = ctx.data(|data| data.get_temp::<bool>(active_key).unwrap_or(false));
        if !active {
            let previous = ctx.memory(|memory| memory.focused());
            ctx.data_mut(|data| {
                data.insert_temp(active_key, true);
                data.insert_temp(egui::Id::unique("gh-dialog-focus-pending"), true);
                data.insert_temp(
                    egui::Id::unique("gh-dialog-previous-focus"),
                    PreviousFocus(previous),
                );
            });
        }
        // Escape closes every dialog, like the web alert dialog and the
        // Radix/Base UI behaviour the popups follow. Poster saving is the one
        // exception: closing mid-save would hide a result the user cannot see
        // until the write finishes.
        if ctx.input(|input| input.key_pressed(egui::Key::Escape))
            && !matches!(self, Self::Track(dialog) if dialog.poster_saving())
        {
            match self {
                Self::Session(dialog) => dialog.open = false,
                Self::Remove(dialog) => dialog.open = false,
                Self::Track(dialog) => dialog.open = false,
                Self::Review(dialog) => dialog.on_escape(shared),
                Self::Siblings(dialog) => dialog.open = false,
                Self::TrackedApps(dialog) => dialog.open = false,
                Self::AddGame(dialog) => dialog.open = false,
                Self::StartPlaying(dialog) => dialog.open = false,
                Self::Confirm(dialog) => dialog.open = false,
                Self::KeyQr(dialog) => dialog.open = false,
                Self::Restore(dialog) => dialog.open = false,
                Self::KeyReset(dialog) => dialog.open = false,
                Self::Rename(dialog) => dialog.open = false,
                Self::RenameLibrary(dialog) => dialog.open = false,
                Self::Update(dialog) => dialog.open = false,
                Self::ImportResult(dialog) => dialog.open = false,
                Self::FullImport(dialog) => dialog.open = false,
                Self::PlayniteImport(dialog) => dialog.open = false,
                Self::Reconcile(dialog) => dialog.open = false,
                Self::Software(dialog) => dialog.open = false,
                Self::GameDetails(dialog) => dialog.open = false,
                Self::Suggest(dialog) => dialog.open = false,
                Self::WhatsNew(dialog) => dialog.open = false,
                Self::WrappedReady(dialog) => dialog.open = false,
                Self::Profiles(dialog) => dialog.open = false,
            }
            finish_dialog(ctx);
            return false;
        }
        let keep = match self {
            Self::Session(dialog) => dialog.show(ctx, shared),
            Self::Remove(dialog) => dialog.show(ctx, shared),
            Self::Track(dialog) => dialog.show(ctx, shared),
            Self::Review(dialog) => dialog.show(ctx, shared),
            Self::Siblings(dialog) => dialog.show(ctx, shared),
            Self::TrackedApps(dialog) => dialog.show(ctx, shared),
            Self::AddGame(dialog) => dialog.show(ctx, shared),
            Self::StartPlaying(dialog) => dialog.show(ctx, shared),
            Self::Confirm(dialog) => dialog.show(ctx, shared),
            Self::KeyQr(dialog) => dialog.show(ctx),
            Self::Restore(dialog) => dialog.show(ctx, shared),
            Self::KeyReset(dialog) => dialog.show(ctx, shared),
            Self::Rename(dialog) => dialog.show(ctx, shared),
            Self::RenameLibrary(dialog) => dialog.show(ctx, shared),
            Self::Update(dialog) => dialog.show(ctx, shared),
            Self::ImportResult(dialog) => dialog.show(ctx),
            Self::FullImport(dialog) => dialog.show(ctx, shared),
            Self::PlayniteImport(dialog) => dialog.show(ctx, shared),
            Self::Reconcile(dialog) => dialog.show(ctx, shared),
            Self::Software(dialog) => dialog.show(ctx),
            Self::GameDetails(dialog) => dialog.show(ctx, shared),
            Self::Suggest(dialog) => dialog.show(ctx),
            Self::WhatsNew(dialog) => dialog.show(ctx),
            Self::WrappedReady(dialog) => dialog.show(ctx),
            Self::Profiles(dialog) => dialog.show(ctx, shared),
        };
        if !keep {
            finish_dialog(ctx);
        }
        keep
    }

    /// True after the Suggest dialog sent its note and closed.
    pub fn suggest_sent(&self) -> bool {
        matches!(self, Self::Suggest(dialog) if dialog.sent)
    }

    /// True after the suggestion form answered that it is closed.
    pub fn suggest_form_closed(&self) -> bool {
        matches!(self, Self::Suggest(dialog) if dialog.form_closed)
    }

    /// The build to record as seen after the what's-new dialog closed.
    pub fn whats_new_closed(&self) -> Option<&str> {
        match self {
            Self::WhatsNew(dialog) if !dialog.open => Some(dialog.build()),
            _ => None,
        }
    }

    /// After the wrapped-ready popup closed: Some(true) when the user chose
    /// "Open Wrapped", Some(false) for "Later", the close button or Escape.
    pub fn wrapped_ready_closed(&self) -> Option<bool> {
        match self {
            Self::WrappedReady(dialog) if !dialog.open => Some(dialog.open_wrapped()),
            _ => None,
        }
    }
}

/// One modal shell: borderless modal layer, our own header and the same
/// padding, radius and border as a card. `egui::Modal` blocks clicks and
/// keyboard focus to the page beneath it.
struct ModalShell {
    modal: egui::Modal,
    content_width: f32,
}

impl ModalShell {
    fn show<R>(self, ctx: &egui::Context, add: impl FnOnce(&mut Ui) -> R) -> R {
        let content_width = self.content_width;
        // Modal's default area is 400 px tall, which clips taller dialogs.
        // Give it the screen height (minus a small margin) as the initial
        // size; the area still shrinks to fit shorter contents, and tall
        // dialogs stay inside the window instead of spilling past it.
        let max_outer_h = (ctx.content_rect().height() - 24.0).max(160.0);
        let screen_w = ctx.content_rect().width();
        let body_w = modal_body_width(screen_w, content_width);
        let outer_w = (body_w + 44.0).min((screen_w - 24.0).max(180.0));
        let mut modal = self.modal;
        modal.area = modal
            .area
            .default_height(max_outer_h)
            .default_width(outer_w);
        modal
            .show(ctx, |ui| {
                // Modal's own layout spans the whole screen; clamp the dialog
                // body to the requested width so long rows wrap and stay on
                // screen at 640 px.
                ui.set_width(body_w);
                add(ui)
            })
            .inner
    }
}

/// Dialog body width inside the 22 px card margin and a 12 px screen
/// margin. A dialog wider than the window shrinks at 640 instead of clipping.
fn modal_body_width(screen_width: f32, requested_content: f32) -> f32 {
    let outer_cap = (screen_width - 24.0).max(180.0);
    requested_content.min((outer_cap - 44.0).max(120.0))
}

fn modal(title: &str, width: f32) -> ModalShell {
    let id = egui::Id::unique(("gh-modal", title));
    ModalShell {
        modal: egui::Modal::new(id)
            .backdrop_color(Color32::from_black_alpha(if is_light() { 64 } else { 128 }))
            .area(egui::Modal::default_area(id).default_width(width))
            .frame(
                Frame::NONE
                    .fill(panel())
                    .stroke(Stroke::new(1.0_f32, line()))
                    .corner_radius(crate::ui_theme::CARD_RADIUS)
                    .inner_margin(Margin::same(22))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 12],
                        blur: 40,
                        spread: 0,
                        color: Color32::from_black_alpha(if is_light() { 36 } else { 96 }),
                    }),
            ),
        content_width: (width - 40.0).max(120.0),
    }
}

fn modal_header(
    ui: &mut Ui,
    icon_name: &str,
    kicker: &str,
    title: &str,
    subtitle: &str,
    close: &mut bool,
) {
    modal_header_with_close(ui, icon_name, kicker, title, subtitle, Some(close));
}

fn modal_header_with_close(
    ui: &mut Ui,
    icon_name: &str,
    kicker: &str,
    title: &str,
    subtitle: &str,
    close: Option<&mut bool>,
) {
    ui.horizontal(|ui| {
        let (tile, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
        ui.painter().rect(
            tile,
            12.0,
            panel_soft(),
            Stroke::new(1.0_f32, line()),
            StrokeKind::Inside,
        );
        paint_icon(
            ui,
            Rect::from_center_size(tile.center(), Vec2::splat(18.0)),
            icon_name,
            muted_color(),
        );
        ui.add_space(GAP_SM);
        ui.vertical(|ui| {
            ui.label(
                RichText::new(kicker.to_uppercase())
                    .font(mono_medium(8.0))
                    .color(accent()),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(title)
                    .font(display_font(19.0))
                    .color(text_color()),
            );
        });
        if let Some(close) = close {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let response = close_button(ui);
                let clicked = response.clicked() || activated(ui, &response);
                if take_focus_pending(ui.ctx()) {
                    response.request_focus();
                }
                if clicked {
                    *close = false;
                }
            });
        }
    });
    if !subtitle.is_empty() {
        ui.add_space(GAP_SM);
        ui.add(
            egui::Label::new(
                RichText::new(subtitle)
                    .font(FontId::proportional(11.5))
                    .color(muted_color()),
            )
            .wrap(),
        );
    }
    ui.add_space(GAP_LG);
}

fn close_button(ui: &mut Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Close"));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let active = response.hovered() || response.has_focus();
        if active {
            painter.rect_filled(rect, 8.0, hover_bg());
        }
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                8.0,
                Stroke::new(1.3_f32, accent()),
                StrokeKind::Inside,
            );
        }
        paint_icon(
            ui,
            Rect::from_center_size(rect.center(), Vec2::splat(15.0)),
            "cancel-01",
            if active { text_color() } else { muted_color() },
        );
    }
    response
}

fn local_text(moment: chrono::DateTime<chrono::Utc>) -> String {
    local_naive(moment).format("%Y-%m-%d %H:%M").to_string()
}

fn parse_local(text: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    for format in [
        "%Y-%m-%d %H:%M",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%dT%H:%M:%S",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(text.trim(), format) {
            return local_to_utc(naive);
        }
    }
    parse_iso(text)
}

fn field(ui: &mut Ui, id: &str, label: &str, value: &mut String, hint: &str) {
    ui.label(
        RichText::new(label)
            .font(FontId::proportional(11.0))
            .color(text_color()),
    );
    ui.add_space(GAP_XS);
    let width = ui.available_width();
    text_field(ui, id, value, hint, width, CONTROL_H);
}

fn error_note(ui: &mut Ui, text: &str) {
    Frame::NONE
        .fill(with_alpha(bad(), 24))
        .stroke(Stroke::new(1.0_f32, with_alpha(bad(), 110)))
        .corner_radius(10.0)
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon_rect, _) =
                    ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                paint_icon(ui, icon_rect, "alert-circle", bad());
                ui.add(
                    egui::Label::new(
                        RichText::new(text)
                            .font(FontId::proportional(11.0))
                            .color(bad()),
                    )
                    .wrap(),
                );
            });
        });
}

fn section_divider(ui: &mut Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, line());
    ui.add_space(GAP_MD);
}

// ------------------------------------------------------------------- session
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SessionEditIssue {
    Game,
    Format,
    Order,
    Future,
}

impl SessionEditIssue {
    pub fn message(&self) -> &'static str {
        match self {
            SessionEditIssue::Game => "Enter a game name.",
            SessionEditIssue::Format => "Use YYYY-MM-DD HH:MM for both times.",
            SessionEditIssue::Order => "End must be after start.",
            SessionEditIssue::Future => "Start and end cannot be in the future.",
        }
    }
}

/// Check the edit dialog before saving. Times are local wall-clock text and
/// are compared with `now` in UTC, so a session in the future is rejected.
pub(crate) fn validate_session_edit(
    game: &str,
    start: &str,
    end: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<(chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>), SessionEditIssue> {
    if game.trim().is_empty() {
        return Err(SessionEditIssue::Game);
    }
    let start = parse_local(start).ok_or(SessionEditIssue::Format)?;
    let end = parse_local(end).ok_or(SessionEditIssue::Format)?;
    if end <= start {
        return Err(SessionEditIssue::Order);
    }
    if start > now || end > now {
        return Err(SessionEditIssue::Future);
    }
    Ok((start, end))
}

fn stream_client_combo(
    ui: &mut Ui,
    id: &str,
    value: &mut Option<crate::streaming::CloudClient>,
    auto_label: &str,
) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(value.map(|client| client.label()).unwrap_or(auto_label))
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, auto_label);
            for client in crate::streaming::CloudClient::ALL {
                ui.selectable_value(value, Some(client), client.label());
            }
        });
}

pub struct SessionEditor {
    pub id: String,
    pub game: String,
    pub start: String,
    pub end: String,
    pub streamed: bool,
    pub stream_client: Option<crate::streaming::CloudClient>,
    pub error: String,
    pub open: bool,
}

impl SessionEditor {
    pub fn new(session: &Session) -> Self {
        Self {
            id: session.id.clone(),
            game: session.game.clone(),
            start: parse_iso(&session.start)
                .map(local_text)
                .unwrap_or_default(),
            end: parse_iso(&session.end).map(local_text).unwrap_or_default(),
            streamed: session.is_streamed(),
            stream_client: session.stream_client(),
            error: String::new(),
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut save = false;
        let mut cancel = false;
        modal("Edit session", 500.0).show(ctx, |ui| {
            modal_header(
                ui,
                "edit-02",
                "Session",
                "Edit session",
                "Fix the game name or adjust when this session started and ended.",
                &mut keep,
            );
            field(ui, "edit-game", "Game", &mut self.game, "Game name");
            ui.add_space(GAP_MD);
            ui.horizontal(|ui| {
                switch(ui, "Streamed (cloud gaming)", &mut self.streamed);
            });
            if self.streamed {
                ui.add_space(GAP_SM);
                stream_client_combo(
                    ui,
                    "edit-stream-client",
                    &mut self.stream_client,
                    "No client named",
                );
            }
            ui.add_space(GAP_MD);
            field(
                ui,
                "edit-start",
                "Started (local)",
                &mut self.start,
                "YYYY-MM-DD HH:MM",
            );
            ui.add_space(GAP_MD);
            field(
                ui,
                "edit-end",
                "Ended (local)",
                &mut self.end,
                "YYYY-MM-DD HH:MM",
            );
            if !self.error.is_empty() {
                ui.add_space(GAP_MD);
                error_note(ui, &self.error);
            }
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_icon_button(ui, "checkmark-circle-02", "Save session").clicked() {
                    save = true;
                }
                if secondary_button(ui, "Cancel").clicked() {
                    cancel = true;
                }
            });
        });
        if cancel {
            keep = false;
        }
        if save {
            match validate_session_edit(&self.game, &self.start, &self.end, utcnow()) {
                Ok((start, end)) => {
                    let edited = shared.edit_session(
                        &self.id,
                        self.game.trim(),
                        &format_iso(start),
                        &format_iso(end),
                    );
                    let streamed_ok = shared.update_streamed(
                        &self.id,
                        self.streamed,
                        if self.streamed {
                            self.stream_client
                        } else {
                            None
                        },
                    );
                    if edited && streamed_ok {
                        keep = false;
                    } else {
                        self.error = "Could not save this session. Try again.".into();
                    }
                }
                Err(issue) => self.error = issue.message().into(),
            }
        }
        self.open = keep;
        keep
    }
}

// ------------------------------------------------------------------- remove
pub struct RemoveGames {
    pub confirm_key: Option<String>,
    pub notice: String,
    pub open: bool,
}

impl RemoveGames {
    pub fn new() -> Self {
        Self {
            confirm_key: None,
            notice: String::new(),
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut remove: Option<(String, String)> = None;
        let mut set_confirm: Option<String> = None;
        let mut cancel_confirm = false;
        modal("Remove a game", 560.0).show(ctx, |ui| {
            modal_header(
                ui,
                "trash",
                "Library",
                "Remove a game",
                "Removing stops tracking. Past sessions are kept. A false positive goes into ignored_paths and is never tracked again.",
                &mut keep,
            );
            if !self.notice.is_empty() {
                soft_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(&self.notice)
                            .font(FontId::proportional(11.0))
                            .color(accent()),
                    );
                });
                ui.add_space(GAP_MD);
            }
            ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                let games = shared.tracked_games();
                if games.is_empty() {
                    soft_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new("No games are being tracked right now. Anything detected while running will appear here.")
                                .font(FontId::proportional(11.5))
                                .color(muted_color()),
                        );
                    });
                }
                for (index, (key, name)) in games.iter().enumerate() {
                    if index > 0 {
                        ui.add_space(GAP_SM);
                    }
                    soft_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(name)
                                            .font(FontId::proportional(12.0))
                                            .color(text_color()),
                                    )
                                    .truncate(),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(truncate(key, 72))
                                            .font(mono(8.5))
                                            .color(muted_color()),
                                    )
                                    .truncate(),
                                );
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if self.confirm_key.as_deref() != Some(key.as_str())
                                    && secondary_button(ui, "Remove").clicked()
                                {
                                    set_confirm = Some(key.clone());
                                }
                            });
                        });
                        if self.confirm_key.as_deref() == Some(key.as_str()) {
                            ui.add_space(GAP_XS);
                            ui.label(
                                RichText::new(remove_confirm_prompt(name))
                                    .font(FontId::proportional(10.5))
                                    .color(bad()),
                            );
                            ui.add_space(GAP_XS);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = GAP_SM;
                                if danger_icon_button(ui, "trash", "Remove game").clicked() {
                                    remove = Some((key.clone(), name.clone()));
                                }
                                if secondary_button(ui, "Cancel").clicked() {
                                    cancel_confirm = true;
                                }
                            });
                        }
                    });
                }
            });
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_icon_button(ui, "checkmark-circle-02", "Close").clicked() {
                    keep = false;
                }
            });
        });
        if cancel_confirm {
            self.confirm_key = None;
        }
        if let Some(key) = set_confirm {
            self.confirm_key = Some(key);
            self.notice.clear();
        }
        if let Some((key, name)) = remove {
            shared.remove_tracking(&key);
            self.confirm_key = None;
            self.notice = format!("Removed {name}. Past sessions were kept.");
        }
        self.open = keep;
        keep
    }
}

// -------------------------------------------------------------------- track

pub struct TrackProcess {
    pub entries: Vec<crate::picker::PickerEntry>,
    pub search: String,
    /// The program path of the selected row.
    pub selected: Option<String>,
    pub display: String,
    pub folder_path: String,
    pub folder_note: String,
    pub folder_error: String,
    pub list_error: String,
    pub error: String,
    pub hidden: usize,
    pub loading: bool,
    loader: Option<Receiver<crate::picker::PickerList>>,
    pub poster: Option<PosterStage>,
    pub open: bool,
}

impl TrackProcess {
    /// Start the read on a worker thread. The list arrives on a later frame.
    pub fn new(folders: Vec<String>) -> Self {
        let (sender, receiver) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(crate::picker::load(&folders));
        });
        Self {
            entries: Vec::new(),
            search: String::new(),
            selected: None,
            display: String::new(),
            folder_path: String::new(),
            folder_note: String::new(),
            folder_error: String::new(),
            list_error: String::new(),
            error: String::new(),
            hidden: 0,
            loading: true,
            loader: Some(receiver),
            poster: None,
            open: true,
        }
    }

    /// True while a chosen poster is being downloaded and written.
    pub fn poster_saving(&self) -> bool {
        matches!(&self.poster, Some(stage) if stage.saving)
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(receiver) = self.loader.take() else {
            return;
        };
        match receiver.try_recv() {
            Ok(list) => {
                self.entries = list.entries;
                self.hidden = list.hidden;
                self.loading = false;
            }
            Err(TryRecvError::Empty) => {
                self.loader = Some(receiver);
                ctx.request_repaint_after(Duration::from_millis(120));
            }
            Err(TryRecvError::Disconnected) => {
                self.loading = false;
                self.list_error =
                    "The program list could not be loaded. Close this dialog and try again.".into();
            }
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        self.poll(ctx);
        if self.poster.is_some() {
            return self.show_poster(ctx, shared);
        }
        let mut keep = self.open;
        let mut add = false;
        let mut add_folder = false;
        let mut choose_folder = false;
        // Compact the layout on short windows so the whole dialog,
        // including its Cancel and Track buttons, stays on screen at 600 px.
        let compact = ctx.content_rect().height() < 700.0;
        let list_h = if compact {
            (ctx.content_rect().height() - 556.0).clamp(44.0, 180.0)
        } else {
            240.0
        };
        let gap_sm = if compact { GAP_XS } else { GAP_SM };
        let gap_md = if compact { GAP_XS } else { GAP_MD };
        let gap_lg = if compact { GAP_SM } else { GAP_LG };
        modal("Add a game", 600.0).show(ctx, |ui| {
            modal_header(
                ui,
                "add-01",
                "Library",
                "Add a game",
                "Pick the game's own .exe, not a launcher. If the scan missed it, add its folder below.",
                &mut keep,
            );
            section(ui, "Game folder");
            ui.add_space(gap_sm);
            ui.horizontal(|ui| {
                let browse_w = pill_button_width(ui, Some("folder-01"), "Browse…");
                let add_folder_w = pill_button_width(ui, Some("add-01"), "Add folder");
                let field_w = (ui.available_width()
                    - browse_w
                    - add_folder_w
                    - GAP_SM * 2.0)
                    .max(100.0);
                let folder_field = text_field(
                    ui,
                    "track-folder",
                    &mut self.folder_path,
                    "Paste a folder path, or browse",
                    field_w,
                    CONTROL_H,
                );
                if folder_field.changed() {
                    self.folder_error.clear();
                }
                if secondary_icon_button(ui, "folder-01", "Browse…").clicked() {
                    choose_folder = true;
                }
                if secondary_icon_button(ui, "add-01", "Add folder").clicked() {
                    add_folder = true;
                }
            });
            if !self.folder_error.is_empty() {
                ui.add_space(GAP_XS);
                error_note(ui, &self.folder_error);
            }
            if !self.folder_path.trim().is_empty() {
                ui.add_space(GAP_XS);
                ui.add(
                    egui::Label::new(
                        RichText::new(truncate(self.folder_path.trim(), 76))
                            .font(mono(8.5))
                            .color(muted_color()),
                    )
                    .truncate(),
                );
            }
            if !self.folder_note.is_empty() {
                ui.add_space(GAP_XS);
                ui.label(
                    RichText::new(&self.folder_note)
                        .font(FontId::proportional(11.0))
                        .color(muted_color()),
                );
            }
            ui.add_space(gap_lg);
            section_divider(ui);
            section(ui, "Or pick a program");
            ui.add_space(gap_sm);
            let width = ui.available_width();
            text_field(
                ui,
                "track-search",
                &mut self.search,
                "Filter installed and running programs…",
                width,
                CONTROL_H,
            );
            ui.add_space(gap_sm);
            if self.loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new("Reading installed programs once…")
                            .font(FontId::proportional(11.0))
                            .color(muted_color()),
                    );
                });
            } else {
                if !self.list_error.is_empty() {
                    error_note(ui, &self.list_error);
                    ui.add_space(gap_sm);
                } else if self.hidden > 0 {
                    ui.label(
                        RichText::new(hidden_apps_note(self.hidden))
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    );
                    ui.add_space(gap_sm);
                }
                ScrollArea::vertical().max_height(list_h).show(ui, |ui| {
                    let needle = self.search.trim().to_lowercase();
                    let config = shared.config();
                    let mut visible = 0usize;
                    if self.entries.is_empty() && self.list_error.is_empty() {
                        soft_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(
                                    "No installed or running game is visible. Add its folder above, use Library → Scan, or start the game and open this window again.",
                                )
                                .font(FontId::proportional(11.0))
                                .color(muted_color()),
                            );
                        });
                    }
                    for entry in &self.entries {
                        if config.is_app_ignored(&entry.name, &entry.path, "")
                            || config.is_app_removed(&entry.name, &entry.path, "")
                        {
                            continue;
                        }
                        if !needle.is_empty()
                            && !entry.name.to_lowercase().contains(&needle)
                            && !entry.path.to_lowercase().contains(&needle)
                        {
                            continue;
                        }
                        if visible > 0 {
                            ui.add_space(GAP_XS);
                        }
                        visible += 1;
                        let selected = self.selected.as_deref() == Some(entry.path.as_str());
                        let subtitle = match entry.store.as_deref() {
                            Some(store) if !store.is_empty() && store != "Other" => {
                                format!("{} — {}", entry.path, store)
                            }
                            _ => entry.path.clone(),
                        };
                        if choice_row(ui, selected, &entry.name, &subtitle, 42.0).changed() {
                            self.selected = Some(entry.path.clone());
                            if self.display.trim().is_empty() {
                                let name = entry.name.trim();
                                self.display = if name.to_lowercase().ends_with(".exe") {
                                    name[..name.len() - 4].to_string()
                                } else {
                                    name.to_string()
                                };
                            }
                        }
                    }
                    if visible == 0 && !self.entries.is_empty() {
                        soft_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new("No program matches this filter.")
                                    .font(FontId::proportional(11.0))
                                    .color(muted_color()),
                            );
                        });
                    }
                });
            }
            ui.add_space(gap_md);
            field(
                ui,
                "track-display",
                "Display name",
                &mut self.display,
                "e.g. Valorant",
            );
            if !self.error.is_empty() {
                ui.add_space(gap_md);
                error_note(ui, &self.error);
            }
            ui.add_space(gap_lg);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let clicked = ui
                    .add_enabled_ui(!self.loading, |ui| {
                        primary_icon_button(ui, "checkmark-circle-02", "Track this process")
                    })
                    .inner
                    .clicked();
                if clicked {
                    add = true;
                }
                if secondary_button(ui, "Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if choose_folder {
            // rfd shows the native folder dialog. It runs on the thread that owns
            // the window, so it is called here, after
            // the window is painted, and not on a worker thread. The call blocks
            // the paint loop while the dialog is open; that is the normal way to
            // show a modal dialog in eframe. Cancel returns None, so the typed
            // path, the note and the error stay as they were.
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Choose the game folder")
                .pick_folder()
            {
                self.folder_path = path.to_string_lossy().to_string();
                self.folder_note.clear();
                self.folder_error.clear();
                self.error.clear();
                ctx.request_repaint();
            }
        }
        if add_folder {
            match shared.add_game_folder(&self.folder_path) {
                Ok(added) => {
                    self.folder_path = added.path.clone();
                    self.folder_note = added.message();
                    self.folder_error.clear();
                    self.error.clear();
                }
                Err(err) => {
                    self.folder_note.clear();
                    self.folder_error = err;
                }
            }
        }
        if add {
            match self.selected.as_ref() {
                Some(path) if !self.display.trim().is_empty() => {
                    match shared.add_tracked_game(path, &self.display) {
                        Ok(()) => {
                            let mut stage = PosterStage::new(self.display.trim().to_string());
                            stage.start_search(shared);
                            self.poster = Some(stage);
                            keep = true;
                        }
                        Err(err) => self.error = err,
                    }
                }
                _ => self.error = "Pick a program and give it a display name.".into(),
            }
        }
        self.open = keep;
        keep
    }
}

// ---------------------------------------------------------------- poster picker

type PosterSearchRx = Receiver<Result<(String, Vec<crate::posters::PosterMatch>), String>>;

type PosterSaveRx = Receiver<Result<crate::posters::PosterChoice, String>>;

pub struct PosterStage {
    pub game: String,
    pub query: String,
    pub results: Vec<crate::posters::PosterMatch>,
    pub loading: bool,
    pub saving: bool,
    pub error: String,
    pub notice: String,
    search_rx: Option<PosterSearchRx>,
    save_rx: Option<PosterSaveRx>,
}

impl PosterStage {
    fn new(game: String) -> Self {
        Self {
            query: game.clone(),
            game,
            results: Vec::new(),
            loading: false,
            saving: false,
            error: String::new(),
            notice: String::new(),
            search_rx: None,
            save_rx: None,
        }
    }

    fn start_search(&mut self, shared: &Arc<Shared>) {
        let name = self.query.trim().to_string();
        if name.is_empty() {
            self.error = "Type the game name to search.".into();
            return;
        }
        if shared.config().local_only {
            self.error =
                "Poster search is off in local-only mode because it sends your key hash. Use a poster URL or a local file instead."
                    .into();
            return;
        }
        self.error.clear();
        self.notice.clear();
        self.loading = true;
        self.results.clear();
        let (tx, rx) = std::sync::mpsc::channel();
        let endpoint = crate::posters::search_endpoint();
        let key_hash = shared.upload.key_hash();
        let query = name.clone();
        std::thread::spawn(move || {
            let agent = crate::posters::agent();
            let result = crate::posters::search(&agent, &endpoint, &key_hash, &query);
            let _ = tx.send(result);
        });
        self.search_rx = Some(rx);
    }

    fn start_save(&mut self, shared: &Arc<Shared>, found: crate::posters::PosterMatch) {
        self.error.clear();
        self.notice.clear();
        self.saving = true;
        let (tx, rx) = std::sync::mpsc::channel();
        let root = shared.paths.root.clone();
        let game = self.game.clone();
        std::thread::spawn(move || {
            let agent = crate::posters::agent();
            let result = crate::posters::save_igdb_choice(&agent, &root, &game, &found);
            let _ = tx.send(result);
        });
        self.save_rx = Some(rx);
    }

    fn poll(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) {
        let mut search_done: Option<Result<(String, Vec<crate::posters::PosterMatch>), String>> =
            None;
        if let Some(rx) = self.search_rx.as_ref() {
            match rx.try_recv() {
                Ok(result) => search_done = Some(result),
                Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(120)),
                Err(TryRecvError::Disconnected) => {
                    search_done = Some(Err("Poster search stopped. Try again.".into()))
                }
            }
        }
        if let Some(result) = search_done {
            self.search_rx = None;
            self.loading = false;
            match result {
                Ok((query, results)) => {
                    self.query = query;
                    self.results = results;
                }
                Err(err) => self.error = err,
            }
        }
        let mut save_done: Option<Result<crate::posters::PosterChoice, String>> = None;
        if let Some(rx) = self.save_rx.as_ref() {
            match rx.try_recv() {
                Ok(result) => save_done = Some(result),
                Err(TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(120)),
                Err(TryRecvError::Disconnected) => {
                    save_done = Some(Err("The poster was not saved. Try again.".into()))
                }
            }
        }
        if let Some(result) = save_done {
            self.save_rx = None;
            self.saving = false;
            match result {
                Ok(choice) => match shared.set_poster_choice(&self.game, choice) {
                    Ok(()) => {
                        self.notice = "Poster saved for this game.".into();
                        self.results.clear();
                    }
                    Err(err) => self.error = err,
                },
                Err(err) => self.error = err,
            }
        }
    }
}

impl TrackProcess {
    fn show_poster(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let Some(stage) = self.poster.as_mut() else {
            return false;
        };
        stage.poll(ctx, shared);
        let mut keep = true;
        let mut search = false;
        let mut upload = false;
        let mut close = false;
        let mut choose: Option<usize> = None;
        modal("Choose a poster", 560.0).show(ctx, |ui| {
            modal_header(
                ui,
                "upload-01",
                "Poster",
                "Choose a poster",
                "The choice is saved with this game, so it is not searched or downloaded again. Without one, your game shows a named placeholder.",
                &mut keep,
            );
            ui.label(
                RichText::new(format!("Pick a poster for “{}”", stage.game))
                    .font(display_font(14.0))
                    .color(text_color()),
            );
            ui.add_space(GAP_MD);
            ui.horizontal(|ui| {
                let search_w = 94.0;
                let upload_w = 118.0;
                let field_w = (ui.available_width() - search_w - upload_w - GAP_SM * 2.0).max(110.0);
                text_field(
                    ui,
                    "poster-query",
                    &mut stage.query,
                    "Game name to search",
                    field_w,
                    CONTROL_H,
                );
                if stage.loading || stage.saving {
                    ui.add_enabled_ui(false, |ui| {
                        secondary_icon_button(ui, "search-01", "Search");
                    });
                } else if secondary_icon_button(ui, "search-01", "Search").clicked() {
                    search = true;
                }
                if stage.saving {
                    ui.add_enabled_ui(false, |ui| {
                        secondary_icon_button(ui, "upload-01", "Upload poster…");
                    });
                } else if secondary_icon_button(ui, "upload-01", "Upload poster…").clicked() {
                    upload = true;
                }
            });
            if !stage.error.is_empty() {
                ui.add_space(GAP_MD);
                error_note(ui, &stage.error);
            }
            if !stage.notice.is_empty() {
                ui.add_space(GAP_MD);
                soft_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(&stage.notice)
                            .font(FontId::proportional(11.0))
                            .color(accent()),
                    );
                });
            }
            ui.add_space(GAP_MD);
            section_divider(ui);
            if stage.loading || stage.saving {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(
                        RichText::new(if stage.loading {
                            "Searching for posters…"
                        } else {
                            "Saving the poster…"
                        })
                        .font(FontId::proportional(11.0))
                        .color(muted_color()),
                    );
                });
                ui.add_space(GAP_SM);
            }
            if stage.results.is_empty() && !stage.loading && stage.notice.is_empty() {
                ui.label(
                    RichText::new("No matches yet. Clean up the name and press Search, or upload your own poster (JPG or PNG).")
                        .font(FontId::proportional(11.0))
                        .color(muted_color()),
                );
                ui.add_space(GAP_SM);
            }
            ScrollArea::vertical().max_height(230.0).show(ui, |ui| {
                for (index, item) in stage.results.iter().enumerate() {
                    let year = item
                        .year
                        .map(|year| format!(" ({year})"))
                        .unwrap_or_default();
                    let title = format!("{}{}", item.name, year);
                    let subtitle = item.platforms.join(", ");
                    if index > 0 {
                        ui.add_space(GAP_XS);
                    }
                    let response = choice_row(ui, false, &title, &subtitle, 44.0);
                    if !stage.saving && (response.clicked() || response.changed()) {
                        choose = Some(index);
                    }
                }
            });
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let secondary_label = if stage.notice.is_empty() {
                    "Skip for now"
                } else {
                    "Close"
                };
                if stage.saving {
                    ui.add_enabled_ui(false, |ui| {
                        primary_icon_button(ui, "checkmark-circle-02", "Done");
                        secondary_button(ui, secondary_label);
                    });
                } else {
                    if primary_icon_button(ui, "checkmark-circle-02", "Done").clicked() {
                        close = true;
                    }
                    if secondary_button(ui, secondary_label).clicked() {
                        close = true;
                    }
                }
            });
        });
        if !keep && !stage.saving {
            close = true;
        }
        if search {
            stage.start_search(shared);
        }
        if let Some(index) = choose {
            if let Some(found) = stage.results.get(index).cloned() {
                stage.start_save(shared, found);
            }
        }
        if upload {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("Choose a poster image")
                .add_filter("Poster image", &["jpg", "jpeg", "png"])
                .pick_file()
            {
                match crate::posters::save_custom_poster(&shared.paths.root, &stage.game, &path) {
                    Ok(choice) => match shared.set_poster_choice(&stage.game, choice) {
                        Ok(()) => {
                            stage.error.clear();
                            stage.notice = "Your poster is saved for this game.".into();
                        }
                        Err(err) => stage.error = err,
                    },
                    Err(err) => stage.error = err,
                }
            }
        }
        if close {
            self.poster = None;
            self.open = false;
            return false;
        }
        true
    }
}

// -------------------------------------------------------------------- review

/// Copy for the delete-all confirmation. It always names the app and the
/// exact number of sessions, and says that Undo works for a short time.
pub(crate) fn delete_all_sessions_confirm(name: &str, count: usize) -> String {
    format!(
        "Delete all {count} {} for “{name}”? Other apps are not touched. You can undo this for a few seconds.",
        session_word(count)
    )
}

/// The second line on a Tracked apps row: session count and total play time.
pub(crate) fn tracked_app_subtitle(sessions: usize, total_seconds: i64) -> String {
    format!(
        "{} · {} total",
        session_count(sessions),
        crate::format::fmt_duration(total_seconds.max(0), false)
    )
}

pub struct ReviewDialog {
    pub id: String,
    pub game: String,
    pub exe_path: String,
    pub install_dir: String,
    pub exe_key: String,
    pub rating: Option<u8>,
    pub finished: bool,
    /// Optional per-session counters (deaths and bosses), saved in extras.
    pub deaths: i64,
    pub bosses: i64,
    /// Local wall-clock start and end text, editable on saved sessions.
    pub start: String,
    pub end: String,
    pub error: String,
    pub open: bool,
    /// Present when the app was unknown and closed. The same dialog carries
    /// the "Was this a game?" choice, so the user is asked once.
    pub pending: Option<UnknownAppQuestion>,
    /// Pending choice: Some(true) is a game, Some(false) is not a game.
    pub choice: Option<bool>,
    /// Inline confirmation for "Delete all sessions for this app".
    pub confirm_delete: bool,
    pub notice: String,
}

impl ReviewDialog {
    pub fn new(session: &Session) -> Self {
        Self {
            id: session.id.clone(),
            game: session.game.clone(),
            exe_path: crate::shared::session_exe_path(session),
            install_dir: crate::shared::session_install_dir(session),
            exe_key: crate::shared::session_exe_key(session),
            rating: session.rating(),
            finished: session.is_finished(),
            deaths: session.deaths(),
            bosses: session.bosses(),
            start: parse_iso(&session.start)
                .map(local_text)
                .unwrap_or_default(),
            end: parse_iso(&session.end).map(local_text).unwrap_or_default(),
            error: String::new(),
            open: true,
            pending: None,
            choice: None,
            confirm_delete: false,
            notice: String::new(),
        }
    }

    /// The same review dialog for any saved past session from the Sessions or
    /// game page.
    pub fn for_session(session: &Session) -> Self {
        Self::new(session)
    }

    pub fn for_unknown(question: UnknownAppQuestion) -> Self {
        let session = &question.session;
        Self {
            id: session.id.clone(),
            game: question.name.clone(),
            exe_path: question.exe_path.clone(),
            install_dir: question.install_dir.clone(),
            exe_key: crate::shared::session_exe_key(session),
            rating: session.rating(),
            finished: session.is_finished(),
            deaths: session.deaths(),
            bosses: session.bosses(),
            start: String::new(),
            end: String::new(),
            error: String::new(),
            open: true,
            pending: Some(question),
            choice: None,
            confirm_delete: false,
            notice: String::new(),
        }
    }

    /// Escape closes the dialog. An unanswered unknown app stays unconfirmed
    /// and is snoozed so it does not reopen at once.
    pub fn on_escape(&mut self, shared: &Arc<Shared>) {
        self.open = false;
        if let Some(question) = self.pending.take() {
            shared.snooze_unknown_app(question);
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut save = false;
        let mut skip = false;
        let mut not_a_game = false;
        let mut confirm_delete_now = false;
        let mut remind_later = false;
        let session_count = shared.count_app_sessions(&self.game, &self.exe_path, &self.exe_key);
        let has_pending = self.pending.is_some();
        modal("How did it feel?", 480.0).show(ctx, |ui| {
            modal_header(
                ui,
                if has_pending { "help-circle" } else { "smile" },
                "Session review",
                "How did it feel?",
                if has_pending {
                    "The app closed. Answer once: was this a game? The rating is optional."
                } else {
                    "Optional. Rate it or mark it finished. Only what you choose is used in your recap."
                },
                &mut keep,
            );
            ui.label(
                RichText::new(&self.game)
                    .font(display_font(16.0))
                    .color(text_color()),
            );
            if !has_pending {
                ui.add_space(GAP_SM);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP_SM;
                    let col_w = ((ui.available_width() - GAP_SM) / 2.0).max(100.0);
                    ui.vertical(|ui| {
                        ui.set_width(col_w);
                        ui.label(
                            RichText::new("Start")
                                .font(FontId::proportional(10.0))
                                .color(muted_color()),
                        );
                        text_field(
                            ui,
                            "review-start",
                            &mut self.start,
                            "YYYY-MM-DD HH:MM",
                            col_w,
                            CONTROL_H,
                        );
                    });
                    ui.vertical(|ui| {
                        ui.set_width(col_w);
                        ui.label(
                            RichText::new("End")
                                .font(FontId::proportional(10.0))
                                .color(muted_color()),
                        );
                        text_field(
                            ui,
                            "review-end",
                            &mut self.end,
                            "YYYY-MM-DD HH:MM",
                            col_w,
                            CONTROL_H,
                        );
                    });
                });
                ui.label(
                    RichText::new("Local time. Edit it here to fix the start or end.")
                        .font(FontId::proportional(10.0))
                        .color(muted_color()),
                );
            }
            if has_pending {
                ui.add_space(GAP_XS);
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "Tracked for {} while it ran.",
                            crate::format::fmt_duration(
                                self.pending
                                    .as_ref()
                                    .map(|question| question.session.duration)
                                    .unwrap_or(0),
                                false
                            )
                        ))
                        .font(FontId::proportional(11.0))
                        .color(muted_color()),
                    )
                    .wrap(),
                );
                ui.add_space(GAP_MD);
                section_icon(ui, "help-circle", "Was this a game?");
                ui.add_space(GAP_SM);
                ui.add(
                    egui::Label::new(
                        RichText::new(crate::confirm::unknown_app_text(&self.game))
                            .font(FontId::proportional(11.5))
                            .color(text_color()),
                    )
                    .wrap(),
                );
                ui.label(
                    RichText::new(
                        "This session is unconfirmed. It stays out of totals, charts and streaks until you choose.",
                    )
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
                );
                ui.add_space(GAP_SM);
                ui.horizontal_wrapped(|ui| {
                    let yes_selected = self.choice == Some(true);
                    let yes = if yes_selected {
                        primary_icon_button(ui, "checkmark-circle-02", "Yes, it's a game")
                    } else {
                        secondary_icon_button(ui, "checkmark-circle-02", "Yes, it's a game")
                    };
                    let yes = yes.clicked() || activated(ui, &yes);
                    if yes {
                        self.choice = Some(true);
                        self.error.clear();
                    }
                    let no_selected = self.choice == Some(false);
                    let no = if no_selected {
                        primary_icon_button(ui, "eye-off", "Not a game")
                    } else {
                        secondary_icon_button(ui, "eye-off", "Not a game")
                    };
                    let no = no.clicked() || activated(ui, &no);
                    if no {
                        self.choice = Some(false);
                        self.error.clear();
                    }
                    ui.label(
                        RichText::new(match self.choice {
                            Some(true) => "It will be saved as a game.",
                            Some(false) => "It will be marked not a game and this track is dropped.",
                            None => "Choose one.",
                        })
                        .font(FontId::proportional(10.0))
                        .color(muted_color()),
                    );
                });
                ui.add_space(GAP_MD);
            }
            section_icon(ui, "star", "Rating · 1 to 5");
            ui.add_space(GAP_SM);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP_SM;
                for value in 1..=5u8 {
                    let selected = self.rating == Some(value);
                    let picked = rating_button(ui, value, selected);
                    if picked.clicked() || picked.changed() {
                        self.rating = if selected { None } else { Some(value) };
                    }
                }
                ui.add_space(GAP_XS);
                ui.label(
                    RichText::new(if self.rating.is_some() {
                        "Click again to clear"
                    } else {
                        "Not rated"
                    })
                    .font(FontId::proportional(10.0))
                    .color(muted_color()),
                );
            });
            ui.add_space(GAP_MD);
            Frame::NONE
                .fill(panel_soft())
                .stroke(Stroke::new(1.0_f32, line()))
                .corner_radius(RADIUS)
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("I finished this game")
                                .font(FontId::proportional(12.0))
                                .color(text_color()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            switch(ui, "I finished this game", &mut self.finished);
                        });
                    });
                });
            ui.add_space(GAP_MD);
            section_icon(ui, "fire", "Counters · optional");
            ui.add_space(GAP_SM);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = GAP_SM;
                for (label, value) in [("Deaths", &mut self.deaths), ("Bosses", &mut self.bosses)] {
                    Frame::NONE
                        .fill(panel_soft())
                        .stroke(Stroke::new(1.0_f32, line()))
                        .corner_radius(RADIUS)
                        .inner_margin(Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(label)
                                        .font(FontId::proportional(11.0))
                                        .color(text_color()),
                                );
                                if secondary_button(ui, "−").clicked() {
                                    *value = (*value - 1).max(0);
                                }
                                ui.label(
                                    RichText::new(value.to_string())
                                        .font(mono(11.0))
                                        .color(text_color()),
                                );
                                if secondary_button(ui, "+").clicked() {
                                    *value += 1;
                                }
                            });
                        });
                }
            });
            ui.add_space(GAP_MD);
            if self.confirm_delete {
                Frame::NONE
                    .fill(with_alpha(bad(), 20))
                    .stroke(Stroke::new(1.0_f32, with_alpha(bad(), 110)))
                    .corner_radius(RADIUS)
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                RichText::new(delete_all_sessions_confirm(&self.game, session_count))
                                    .font(FontId::proportional(11.5))
                                    .color(text_color()),
                            )
                            .wrap(),
                        );
                        ui.add_space(GAP_SM);
                        ui.horizontal_wrapped(|ui| {
                            let label = format!("Delete all {session_count}");
                            let delete = danger_icon_button(ui, "trash", &label).clicked();
                            if delete {
                                confirm_delete_now = true;
                            }
                            if secondary_button(ui, "Cancel").clicked() {
                                self.confirm_delete = false;
                            }
                        });
                    });
            } else {
                section_icon(ui, "eye-off", "This app");
                ui.add_space(GAP_SM);
                ui.horizontal_wrapped(|ui| {
                    let mark = secondary_icon_button(ui, "eye-off", "Not a game");
                    if mark.clicked() || activated(ui, &mark) {
                        not_a_game = true;
                    }
                    if session_count > 0 {
                        let clear = secondary_icon_button(ui, "trash", "Delete all sessions for this app");
                        if clear.clicked() || activated(ui, &clear) {
                            self.confirm_delete = true;
                        }
                    } else {
                        ui.label(
                            RichText::new("No saved sessions for this app.")
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                        );
                    }
                });
            }
            if !self.notice.is_empty() {
                ui.add_space(GAP_SM);
                ui.add(
                    egui::Label::new(
                        RichText::new(&self.notice)
                            .font(FontId::proportional(11.0))
                            .color(muted_color()),
                    )
                    .wrap(),
                );
            }
            if !self.error.is_empty() {
                ui.add_space(GAP_MD);
                error_note(ui, &self.error);
            }
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let save_label = if has_pending { "Save answer" } else { "Save entry" };
                if primary_icon_button(ui, "checkmark-circle-02", save_label).clicked() {
                    save = true;
                }
                if secondary_button(ui, "Skip").clicked() {
                    skip = true;
                }
                if !has_pending && secondary_button(ui, "Remind me later").clicked() {
                    remind_later = true;
                }
            });
        });
        if not_a_game {
            shared.mark_not_a_game(&self.game, &self.exe_path, &self.install_dir);
            keep = false;
        }
        if confirm_delete_now {
            let removed = shared.delete_app_sessions(&self.game, &self.exe_path, &self.exe_key);
            self.confirm_delete = false;
            self.notice = format!(
                "Deleted {} {} for {}. Undo is in the toast.",
                removed.len(),
                session_word(removed.len()),
                self.game
            );
            // For a pending unknown app, keep the dialog open so the question
            // can still be answered. A saved session has nothing left to rate.
            if self.pending.is_none() {
                keep = false;
            }
        }
        if save {
            if let Some(question) = self.pending.clone() {
                match self.choice {
                    None => {
                        self.error = "Choose whether this was a game.".into();
                    }
                    Some(yes) => {
                        self.pending = None;
                        shared.answer_unknown_app(question.clone(), yes);
                        if yes {
                            shared.update_review(&question.session.id, self.rating, self.finished);
                            shared.update_session_counters(
                                &question.session.id,
                                self.deaths,
                                self.bosses,
                            );
                        }
                        keep = false;
                    }
                }
            } else {
                // Edit start and end together with the rating. A bad time or
                // a reversed order keeps the dialog open with a clear message.
                match validate_session_edit(&self.game, &self.start, &self.end, utcnow()) {
                    Ok((start, end)) => {
                        let times_ok = shared.edit_session(
                            &self.id,
                            self.game.trim(),
                            &format_iso(start),
                            &format_iso(end),
                        );
                        let review_ok = shared.update_review(&self.id, self.rating, self.finished);
                        let counters_ok =
                            shared.update_session_counters(&self.id, self.deaths, self.bosses);
                        if times_ok && review_ok && counters_ok {
                            keep = false;
                        } else {
                            self.error = "Could not save this entry. Try again.".into();
                        }
                    }
                    Err(issue) => self.error = issue.message().into(),
                }
            }
        }
        if remind_later {
            shared.snooze_review(&self.id, Shared::REVIEW_SNOOZE_MINUTES);
            keep = false;
        }
        if skip {
            keep = false;
        }
        if !keep {
            if let Some(question) = self.pending.take() {
                shared.snooze_unknown_app(question);
            }
        }
        self.open = keep;
        keep
    }
}

// ------------------------------------------------------------ sibling files

/// Offered right after an app is marked not a game. Accepting adds the
/// sibling helper files in the same folder to the ignore list.
pub struct SiblingDialog {
    pub suggestion: SiblingSuggestion,
    pub open: bool,
}

impl SiblingDialog {
    pub fn new(suggestion: SiblingSuggestion) -> Self {
        Self {
            suggestion,
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut accept = false;
        modal("Ignore sibling apps?", 500.0).show(ctx, |ui| {
            modal_header(
                ui,
                "eye-off",
                "Not a game",
                "Ignore sibling apps too?",
                &format!(
                    "These files are in the same folder as {}. They look like its updater, service or helper. Ignore them too?",
                    self.suggestion.app
                ),
                &mut keep,
            );
            Frame::NONE
                .fill(panel_soft())
                .stroke(Stroke::new(1.0_f32, line()))
                .corner_radius(RADIUS)
                .inner_margin(Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for sibling in &self.suggestion.siblings {
                        ui.label(
                            RichText::new(&sibling.name)
                                .font(FontId::proportional(12.0))
                                .color(text_color()),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(&sibling.exe)
                                    .font(mono(10.0))
                                    .color(muted_color()),
                            )
                            .truncate(),
                        );
                        ui.add_space(4.0);
                    }
                });
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_icon_button(ui, "eye-off", "Ignore these too").clicked() {
                    accept = true;
                }
                if secondary_button(ui, "No thanks").clicked() {
                    keep = false;
                }
            });
        });
        if accept {
            shared.ignore_sibling_apps(&self.suggestion.siblings);
            keep = false;
        }
        self.open = keep;
        keep
    }
}

// ------------------------------------------------------------ tracked apps

/// How rows inside each Tracked apps group are ordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TrackedSort {
    Time,
    Name,
    LastPlayed,
}

impl TrackedSort {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Time => "Time",
            Self::Name => "Name",
            Self::LastPlayed => "Last played",
        }
    }
}

/// The three Tracked apps groups. Games are tracked as games, Not a game are
/// ignored, Never answered have neither an allowed nor an ignored rule.
#[derive(Debug, Default)]
pub(crate) struct TrackedGroups {
    pub games: Vec<TrackedApp>,
    pub not_a_game: Vec<TrackedApp>,
    pub never_answered: Vec<TrackedApp>,
}

impl TrackedGroups {
    pub(crate) fn total(&self) -> usize {
        self.games.len() + self.not_a_game.len() + self.never_answered.len()
    }
}

/// Last played date as plain local text, or "Never".
pub(crate) fn format_last_played(value: Option<&str>) -> String {
    match value.and_then(parse_iso) {
        Some(moment) => moment
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d")
            .to_string(),
        None => "Never".into(),
    }
}

fn sort_tracked(list: &mut [TrackedApp], sort: TrackedSort) {
    match sort {
        TrackedSort::Time => list.sort_by(|a, b| {
            b.total_seconds
                .cmp(&a.total_seconds)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.exe_path.cmp(&b.exe_path))
        }),
        TrackedSort::Name => list.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| b.total_seconds.cmp(&a.total_seconds))
                .then_with(|| a.exe_path.cmp(&b.exe_path))
        }),
        TrackedSort::LastPlayed => list.sort_by(|a, b| {
            let left = a.last_played.as_deref().and_then(parse_iso);
            let right = b.last_played.as_deref().and_then(parse_iso);
            right
                .cmp(&left)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.exe_path.cmp(&b.exe_path))
        }),
    }
}

/// Filter by app name or exe path, split into the three groups, and order
/// each group by the chosen sort.
pub(crate) fn group_tracked_apps(
    apps: &[TrackedApp],
    query: &str,
    sort: TrackedSort,
) -> TrackedGroups {
    let needle = query.trim().to_lowercase();
    let mut groups = TrackedGroups::default();
    for app in apps {
        if !needle.is_empty()
            && !app.name.to_lowercase().contains(&needle)
            && !app.exe_path.to_lowercase().contains(&needle)
        {
            continue;
        }
        if app.ignored {
            groups.not_a_game.push(app.clone());
        } else if app.allowed {
            groups.games.push(app.clone());
        } else {
            groups.never_answered.push(app.clone());
        }
    }
    sort_tracked(&mut groups.games, sort);
    sort_tracked(&mut groups.not_a_game, sort);
    sort_tracked(&mut groups.never_answered, sort);
    groups
}

/// Every app Game Hours has a saved session for. Each row carries one on/off
/// switch and the three explicit actions: Not a game, Delete all sessions,
/// Remove from list.
pub struct TrackedAppsDialog {
    pub open: bool,
    pub search: String,
    pub sort: TrackedSort,
    pub confirm_delete: Option<String>,
    pub notice: Option<String>,
}

impl TrackedAppsDialog {
    pub fn new() -> Self {
        Self {
            open: true,
            search: String::new(),
            sort: TrackedSort::Time,
            confirm_delete: None,
            notice: None,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let apps = shared.tracked_apps();
        let mut toggle: Option<(TrackedApp, bool)> = None;
        let mut mark: Option<TrackedApp> = None;
        let mut delete: Option<TrackedApp> = None;
        let mut remove: Option<String> = None;
        modal("Tracked apps", 760.0).show(ctx, |ui| {
            modal_header(
                ui,
                "list-view",
                "Tracked apps",
                "Tracked apps",
                "Every app Game Hours has recorded. Switch one off to mark it not a game, delete all its sessions, or remove it from this list only.",
                &mut keep,
            );
            if let Some(note) = &self.notice {
                ui.add(
                    egui::Label::new(
                        RichText::new(note)
                            .font(FontId::proportional(11.0))
                            .color(muted_color()),
                    )
                    .wrap(),
                );
                ui.add_space(GAP_SM);
            }
            let width = ui.available_width();
            text_field(
                ui,
                "tracked-apps-search",
                &mut self.search,
                "Search by app name or exe path…",
                width,
                CONTROL_H,
            );
            ui.add_space(GAP_SM);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = GAP_XS;
                ui.label(
                    RichText::new("Sort")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
                for key in [TrackedSort::Time, TrackedSort::Name, TrackedSort::LastPlayed] {
                    let selected = self.sort == key;
                    let clicked = if selected {
                        primary_button(ui, key.label()).clicked()
                    } else {
                        secondary_button(ui, key.label()).clicked()
                    };
                    if clicked && !selected {
                        self.sort = key;
                    }
                }
            });
            ui.add_space(GAP_MD);
            let groups = group_tracked_apps(&apps, &self.search, self.sort);
            if apps.is_empty() {
                ui.label(mono_label("NO TRACKED APPS YET", 10.0));
            } else if groups.total() == 0 {
                ui.label(mono_label("NO APP MATCHES THIS SEARCH", 10.0));
            } else {
                let max_h = (ctx.content_rect().height() - 320.0).max(110.0);
                egui::ScrollArea::vertical()
                    .id_salt("tracked-apps-scroll")
                    .max_height(max_h)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (heading, group) in [
                            ("GAMES", &groups.games),
                            ("NOT A GAME", &groups.not_a_game),
                            ("NEVER ANSWERED", &groups.never_answered),
                        ] {
                            if group.is_empty() {
                                continue;
                            }
                            ui.label(mono_label(format!("{heading} · {}", group.len()), 9.5));
                            ui.add_space(GAP_XS);
                            for app in group.iter() {
                                Frame::NONE
                                    .fill(panel_soft())
                                    .stroke(Stroke::new(1.0_f32, line()))
                                    .corner_radius(RADIUS)
                                    .inner_margin(Margin::symmetric(12, 10))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&app.name)
                                                            .font(display_font(14.0))
                                                            .color(text_color()),
                                                    )
                                                    .truncate(),
                                                );
                                                if !app.exe_path.is_empty() {
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(truncate(
                                                                &app.exe_path,
                                                                72,
                                                            ))
                                                            .font(mono(10.0))
                                                            .color(faint_color()),
                                                        )
                                                        .truncate(),
                                                    );
                                                }
                                            });
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    let mut on = !app.ignored;
                                                    let switch_label = format!(
                                                        "Track {} as a game",
                                                        app.name
                                                    );
                                                    if switch(ui, &switch_label, &mut on)
                                                        .changed()
                                                    {
                                                        toggle = Some((app.clone(), on));
                                                    }
                                                    if app.ignored {
                                                        badge(ui, "Not a game");
                                                    } else if app.allowed {
                                                        badge(ui, "Yes, a game");
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(2.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing.x = GAP_SM;
                                            ui.label(
                                                RichText::new(tracked_app_subtitle(
                                                    app.sessions,
                                                    app.total_seconds,
                                                ))
                                                .font(mono(10.5))
                                                .color(muted_color()),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "Last played: {}",
                                                    format_last_played(
                                                        app.last_played.as_deref()
                                                    )
                                                ))
                                                .font(mono(10.0))
                                                .color(muted_color()),
                                            );
                                        });
                                        if let Some(rule) = &app.matched_rule {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(truncate(rule, 84))
                                                        .font(mono(10.0))
                                                        .color(faint_color()),
                                                )
                                                .truncate(),
                                            );
                                        }
                                        if self.confirm_delete.as_deref()
                                            == Some(app.key.as_str())
                                        {
                                            ui.add_space(GAP_SM);
                                            Frame::NONE
                                                .fill(with_alpha(bad(), 20))
                                                .stroke(Stroke::new(
                                                    1.0_f32,
                                                    with_alpha(bad(), 110),
                                                ))
                                                .corner_radius(RADIUS)
                                                .inner_margin(Margin::symmetric(10, 8))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(
                                                                delete_all_sessions_confirm(
                                                                    &app.name,
                                                                    app.sessions,
                                                                ),
                                                            )
                                                            .font(FontId::proportional(11.0))
                                                            .color(text_color()),
                                                        )
                                                        .wrap(),
                                                    );
                                                    ui.add_space(GAP_SM);
                                                    ui.horizontal_wrapped(|ui| {
                                                        let label =
                                                            format!("Delete all {}", app.sessions);
                                                        if danger_icon_button(ui, "trash", &label)
                                                            .clicked()
                                                        {
                                                            delete = Some(app.clone());
                                                        }
                                                        if secondary_button(ui, "Cancel")
                                                            .clicked()
                                                        {
                                                            self.confirm_delete = None;
                                                        }
                                                    });
                                                });
                                        } else {
                                            ui.add_space(GAP_SM);
                                            ui.horizontal_wrapped(|ui| {
                                                let not_game = secondary_icon_button(
                                                    ui,
                                                    "eye-off",
                                                    "Not a game",
                                                );
                                                if not_game.clicked()
                                                    || activated(ui, &not_game)
                                                {
                                                    mark = Some(app.clone());
                                                }
                                                let clear = secondary_icon_button(
                                                    ui,
                                                    "trash",
                                                    "Delete all sessions",
                                                );
                                                if clear.clicked()
                                                    || activated(ui, &clear)
                                                {
                                                    self.confirm_delete =
                                                        Some(app.key.clone());
                                                    self.notice = None;
                                                }
                                                if quiet_button(ui, "Remove from list").clicked()
                                                {
                                                    remove = Some(app.key.clone());
                                                }
                                            });
                                        }
                                    });
                                ui.add_space(GAP_SM);
                            }
                            ui.add_space(GAP_XS);
                        }
                    });
            }
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "Done").clicked() {
                    keep = false;
                }
            });
        });
        if let Some((app, on)) = toggle {
            shared.set_app_as_game(&app.name, &app.exe_path, &app.exe_key, &app.install_dir, on);
            self.confirm_delete = None;
            self.notice = Some(if on {
                format!("{} is tracked as a game again.", app.name)
            } else {
                format!(
                    "{} is not a game now. Its sessions stay out of totals, charts and streaks.",
                    app.name
                )
            });
        }
        if let Some(app) = mark {
            shared.mark_not_a_game(&app.name, &app.exe_path, &app.install_dir);
            keep = false;
        }
        if let Some(app) = delete {
            let removed = shared.delete_app_sessions(&app.name, &app.exe_path, &app.exe_key);
            self.confirm_delete = None;
            self.notice = Some(format!(
                "Deleted {} {} for {}. Undo is in the toast.",
                removed.len(),
                session_word(removed.len()),
                app.name
            ));
        }
        if let Some(key) = remove {
            shared.hide_tracked_app_from_list(&key);
            self.notice = Some("Removed from this list only. The app is still tracked.".into());
            self.confirm_delete = None;
        }
        self.open = keep;
        keep
    }
}

// ------------------------------------------------------- add a game yourself

/// Filter the short recent-app list by name or exe path and sort by name.
pub(crate) fn filter_recent_apps(
    apps: &[crate::shared::RecentApp],
    query: &str,
) -> Vec<crate::shared::RecentApp> {
    let needle = query.trim().to_lowercase();
    let mut list: Vec<crate::shared::RecentApp> = apps
        .iter()
        .filter(|app| {
            needle.is_empty()
                || app.name.to_lowercase().contains(&needle)
                || app.exe_path.to_lowercase().contains(&needle)
        })
        .cloned()
        .collect();
    list.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.exe_path.cmp(&b.exe_path))
    });
    list
}

/// Display name for a pasted exe path: the file stem without `.exe`.
pub(crate) fn display_name_from_path(path: &str) -> String {
    let trimmed = path.trim().trim_matches('"').trim();
    let file = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed).trim();
    let stem = match file.rsplit_once('.') {
        Some((stem, ext)) if ext.eq_ignore_ascii_case("exe") => stem,
        _ => file,
    }
    .trim();
    if stem.is_empty() {
        return String::new();
    }
    let has_upper = stem.chars().any(|ch| ch.is_uppercase());
    if has_upper {
        stem.to_string()
    } else {
        let mut chars = stem.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            None => String::new(),
        }
    }
}

/// Add a game Game Hours missed and never asked about: pick its exe from a
/// short list, or paste the path, and say "This is a game".
pub struct AddGameDialog {
    pub search: String,
    pub exe_path: String,
    pub error: String,
    pub open: bool,
}

impl AddGameDialog {
    pub fn new() -> Self {
        Self {
            search: String::new(),
            exe_path: String::new(),
            error: String::new(),
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut pick: Option<crate::shared::RecentApp> = None;
        let mut submit_path = false;
        let candidates = filter_recent_apps(&shared.recent_apps(), &self.search);
        modal("Add a game yourself", 560.0).show(ctx, |ui| {
            modal_header(
                ui,
                "add-01",
                "Library",
                "Add a game yourself",
                "For a game Game Hours missed and never asked about. Pick its .exe and say this is a game. It will be tracked and never asked about again.",
                &mut keep,
            );
            section(ui, "Seen recently");
            ui.add_space(GAP_SM);
            let width = ui.available_width();
            text_field(
                ui,
                "add-game-search",
                &mut self.search,
                "Filter by app name or exe path…",
                width,
                CONTROL_H,
            );
            ui.add_space(GAP_SM);
            let list_h = (ctx.content_rect().height() - 420.0).clamp(70.0, 170.0);
            ScrollArea::vertical()
                .id_salt("add-game-list")
                .max_height(list_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if candidates.is_empty() {
                        ui.label(
                            RichText::new("No app matches. Paste the .exe path below.")
                                .font(FontId::proportional(11.0))
                                .color(muted_color()),
                        );
                    }
                    for app in &candidates {
                        Frame::NONE
                            .fill(panel_soft())
                            .stroke(Stroke::new(1.0_f32, line()))
                            .corner_radius(RADIUS)
                            .inner_margin(Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&app.name)
                                                    .font(FontId::proportional(12.0))
                                                    .color(text_color()),
                                            )
                                            .truncate(),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(truncate(&app.exe_path, 64))
                                                    .font(mono(9.5))
                                                    .color(muted_color()),
                                            )
                                            .truncate(),
                                        );
                                    });
                                    ui.with_layout(
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            if secondary_icon_button(
                                                ui,
                                                "checkmark-circle-02",
                                                "This is a game",
                                            )
                                            .clicked()
                                            {
                                                pick = Some(app.clone());
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(GAP_XS);
                    }
                });
            ui.add_space(GAP_MD);
            section_divider(ui);
            section(ui, "Or paste the .exe path");
            ui.add_space(GAP_SM);
            text_field(
                ui,
                "add-game-path",
                &mut self.exe_path,
                r"e.g. C:\Games\My Game\MyGame.exe",
                width,
                CONTROL_H,
            );
            let name = display_name_from_path(&self.exe_path);
            ui.label(
                RichText::new(if name.is_empty() {
                    "The game name comes from the file name.".into()
                } else {
                    format!("Game name: {name}")
                })
                .font(FontId::proportional(10.5))
                .color(muted_color()),
            );
            if !self.error.is_empty() {
                ui.add_space(GAP_MD);
                error_note(ui, &self.error);
            }
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_icon_button(ui, "checkmark-circle-02", "This is a game").clicked() {
                    submit_path = true;
                }
                if secondary_button(ui, "Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if let Some(app) = pick {
            shared.allow_exe_as_game(&app.name, &app.exe_path, &app.install_dir);
            keep = false;
        }
        if submit_path {
            let path = self.exe_path.trim().trim_matches('"').trim().to_string();
            let name = display_name_from_path(&path);
            if path.is_empty() || name.is_empty() {
                self.error = "Paste the .exe path or pick one from the list.".into();
            } else {
                let dir = crate::confirm::install_dir(&path);
                shared.allow_exe_as_game(&name, &path, &dir);
                keep = false;
            }
        }
        self.open = keep;
        keep
    }
}

/// Manual "Start playing now" from the tray for a game whose window is not
/// detected.
pub struct StartPlayingDialog {
    pub search: String,
    pub name: String,
    pub streamed: bool,
    pub stream_client: Option<crate::streaming::CloudClient>,
    pub error: String,
    pub open: bool,
}

impl StartPlayingDialog {
    pub fn new() -> Self {
        Self {
            search: String::new(),
            name: String::new(),
            streamed: false,
            stream_client: None,
            error: String::new(),
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut pick: Option<crate::shared::RecentApp> = None;
        let mut start_typed = false;
        let candidates = filter_recent_apps(&shared.recent_apps(), &self.search);
        modal("Start playing", 540.0).show(ctx, |ui| {
            modal_header(
                ui,
                "play-circle",
                "Tracking",
                "Start playing now",
                "Use this for a game whose window is not detected. Pick a game or type its name. Stop it from the tray or the Track page.",
                &mut keep,
            );
            section(ui, "Pick a game");
            ui.add_space(GAP_SM);
            let width = ui.available_width();
            text_field(
                ui,
                "start-playing-search",
                &mut self.search,
                "Filter by app name or exe path…",
                width,
                CONTROL_H,
            );
            ui.add_space(GAP_SM);
            let list_h = (ctx.content_rect().height() - 420.0).clamp(70.0, 160.0);
            ScrollArea::vertical()
                .id_salt("start-playing-list")
                .max_height(list_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if candidates.is_empty() {
                        ui.label(
                            RichText::new("No app matches. Type the game name below.")
                                .font(FontId::proportional(11.0))
                                .color(muted_color()),
                        );
                    }
                    for app in &candidates {
                        Frame::NONE
                            .fill(panel_soft())
                            .stroke(Stroke::new(1.0_f32, line()))
                            .corner_radius(RADIUS)
                            .inner_margin(Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&app.name)
                                                    .font(FontId::proportional(12.0))
                                                    .color(text_color()),
                                            )
                                            .truncate(),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(truncate(&app.exe_path, 64))
                                                    .font(mono(9.5))
                                                    .color(muted_color()),
                                            )
                                            .truncate(),
                                        );
                                    });
                                    ui.with_layout(
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            if secondary_icon_button(ui, "play", "Start now")
                                                .clicked()
                                            {
                                                pick = Some(app.clone());
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(GAP_XS);
                    }
                });
            ui.add_space(GAP_MD);
            section_divider(ui);
            section(ui, "Or type a game name");
            ui.add_space(GAP_SM);
            text_field(
                ui,
                "start-playing-name",
                &mut self.name,
                "e.g. Elden Ring",
                width,
                CONTROL_H,
            );
            ui.add_space(GAP_MD);
            ui.horizontal(|ui| {
                switch(ui, "Streamed (cloud gaming)", &mut self.streamed);
            });
            if self.streamed {
                ui.add_space(GAP_SM);
                stream_client_combo(
                    ui,
                    "start-playing-stream-client",
                    &mut self.stream_client,
                    "Detect running client",
                );
            }
            if !self.error.is_empty() {
                ui.add_space(GAP_MD);
                error_note(ui, &self.error);
            }
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_icon_button(ui, "play", "Start playing").clicked() {
                    start_typed = true;
                }
                if secondary_button(ui, "Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if let Some(app) = pick {
            match shared.start_game_now_exe_streamed(
                &app.name,
                &app.exe_path,
                &app.install_dir,
                self.streamed,
                self.stream_client,
            ) {
                Ok(()) => keep = false,
                Err(err) => self.error = err,
            }
        }
        if start_typed {
            let name = self.name.trim();
            if name.is_empty() {
                self.error = "Pick a game or type a name.".into();
            } else {
                match shared.start_game_now_streamed(name, self.streamed, self.stream_client) {
                    Ok(()) => keep = false,
                    Err(err) => self.error = err,
                }
            }
        }
        self.open = keep;
        keep
    }
}

fn rating_button(ui: &mut Ui, value: u8, selected: bool) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(44.0, 38.0), egui::Sense::click());
    let keyboard = activated(ui, &response);
    let label = format!("Rate {value} of 5");
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, label.clone())
    });
    if response.clicked() || keyboard {
        response.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let active = response.hovered() || response.has_focus();
        painter.rect(
            rect,
            RADIUS,
            if selected {
                accent_fill()
            } else if active {
                hover_bg()
            } else {
                panel_soft()
            },
            Stroke::new(1.0_f32, if selected { accent_fill() } else { line() }),
            egui::StrokeKind::Inside,
        );
        if response.has_focus() {
            painter.rect_stroke(
                rect.expand(1.5),
                RADIUS + 1.5,
                Stroke::new(1.4_f32, accent()),
                egui::StrokeKind::Outside,
            );
        }
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            value.to_string(),
            display_font(14.0),
            if selected { on_accent() } else { text_color() },
        );
    }
    response
}

// -------------------------------------------------------------------- key qr
pub struct KeyQrDialog {
    qr: Result<crate::qr::QrMatrix, String>,
    pub open: bool,
}

impl KeyQrDialog {
    pub fn new(key: &str) -> Self {
        Self {
            qr: crate::qr::login_qr(key),
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let mut keep = self.open;
        modal("Sign in on your phone", 380.0).show(ctx, |ui| {
            modal_header(
                ui,
                "qr-code-01",
                "Web sign-in",
                "Sign in on your phone",
                "",
                &mut keep,
            );
            match &self.qr {
                Ok(matrix) => {
                    draw_qr(ui, matrix);
                }
                Err(err) => error_note(ui, err),
            }
            ui.add_space(GAP_MD);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "Scan with your phone camera to open Game Hours and sign in to this account.",
                    )
                    .font(FontId::proportional(11.5))
                    .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_icon_button(ui, "checkmark-circle-02", "Close").clicked() {
                    keep = false;
                }
            });
        });
        self.open = keep;
        keep
    }
}

/// Draw the QR code inside a white card, centred in the dialog, and return
/// the card's outer width.
fn draw_qr(ui: &mut Ui, matrix: &crate::qr::QrMatrix) -> f32 {
    const QUIET: usize = 4;
    const SIZE: f32 = 252.0;
    let total = (matrix.size + QUIET * 2) as f32;
    let cell = (SIZE / total).max(1.0).floor();
    let side = cell * total;
    let frame_pad = 12.0;
    let card_w = side + frame_pad * 2.0;
    let outer = ui.available_width();
    let left_pad = ((outer - card_w) / 2.0).max(0.0);
    ui.horizontal(|ui| {
        ui.add_space(left_pad);
        Frame::NONE
            .fill(Color32::WHITE)
            .stroke(Stroke::new(1.0_f32, line()))
            .corner_radius(16.0)
            .inner_margin(Margin::same(frame_pad as i8))
            .show(ui, |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
                let painter = ui.painter();
                let dark = Color32::from_rgb(16, 18, 14);
                for row in 0..matrix.size {
                    for col in 0..matrix.size {
                        if matrix.is_dark(row, col) {
                            let x = rect.left() + (col + QUIET) as f32 * cell;
                            let y = rect.top() + (row + QUIET) as f32 * cell;
                            painter.rect_filled(
                                egui::Rect::from_min_size(
                                    egui::pos2(x, y),
                                    egui::vec2(cell + 0.5, cell + 0.5),
                                ),
                                0.0,
                                dark,
                            );
                        }
                    }
                }
            });
    });
    card_w
}

// ------------------------------------------------------------------ restore
pub struct RestoreBackupDialog {
    entries: Vec<BackupEntry>,
    selected: Option<usize>,
    confirming: bool,
    error: String,
    result: Option<String>,
    pub open: bool,
}

impl RestoreBackupDialog {
    pub fn new(entries: Vec<BackupEntry>) -> Self {
        let selected = entries.iter().position(|entry| entry.sessions.is_some());
        Self {
            entries,
            selected,
            confirming: false,
            error: String::new(),
            result: None,
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut select: Option<usize> = None;
        let mut start_confirm = false;
        let mut confirm_restore = false;
        let mut cancel_confirm = false;
        modal("Restore a backup", 540.0).show(ctx, |ui| {
            modal_header(
                ui,
                "database",
                "Data & maintenance",
                "Restore a backup",
                "Restore replaces all local sessions with a daily backup from the backups folder. A safety copy of the current data is saved first.",
                &mut keep,
            );
            if let Some(done) = &self.result {
                soft_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(done)
                            .font(FontId::proportional(11.5))
                            .color(text_color()),
                    );
                });
                ui.add_space(GAP_LG);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_icon_button(ui, "checkmark-circle-02", "Done").clicked() {
                        keep = false;
                    }
                });
                self.open = keep;
                return;
            }
            if self.entries.is_empty() {
                soft_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("No daily backups found yet. Game Hours saves one copy a day in backups/ when it starts.")
                            .font(FontId::proportional(11.5))
                            .color(muted_color()),
                    );
                });
                ui.add_space(GAP_LG);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_icon_button(ui, "checkmark-circle-02", "Close").clicked() {
                        keep = false;
                    }
                });
                self.open = keep;
                return;
            }
            ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                for (index, entry) in self.entries.iter().enumerate() {
                    if index > 0 {
                        ui.add_space(GAP_XS);
                    }
                    let count = match entry.sessions {
                        Some(count) => session_count(count),
                        None => "unreadable".to_string(),
                    };
                    let title = format!("{} · {}", entry.date, count);
                    let size = if entry.bytes >= 1024 {
                        format!("{:.1} KB", entry.bytes as f64 / 1024.0)
                    } else {
                        format!("{} bytes", entry.bytes)
                    };
                    let subtitle = format!("{} · {}", entry.file_name, size);
                    if choice_row(
                        ui,
                        self.selected == Some(index),
                        &title,
                        &subtitle,
                        46.0,
                    )
                    .changed()
                    {
                        select = Some(index);
                    }
                }
            });
            ui.add_space(GAP_MD);
            if !self.error.is_empty() {
                error_note(ui, &self.error);
                ui.add_space(GAP_MD);
            }
            if self.confirming {
                let name = self
                    .selected
                    .and_then(|index| self.entries.get(index))
                    .map(|entry| entry.file_name.clone())
                    .unwrap_or_default();
                soft_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(format!(
                            "Restore {name}? This replaces all {} local {}. Your current data is saved in backups/ first.",
                            shared.sessions.records().len(),
                            session_word(shared.sessions.records().len())
                        ))
                        .font(FontId::proportional(11.5))
                        .color(text_color()),
                    );
                });
                ui.add_space(GAP_MD);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if danger_icon_button(ui, "alert-circle", "Restore backup").clicked() {
                        confirm_restore = true;
                    }
                    if secondary_button(ui, "Cancel").clicked() {
                        cancel_confirm = true;
                    }
                });
            } else {
                let readable = self
                    .selected
                    .and_then(|index| self.entries.get(index))
                    .map(|entry| entry.sessions.is_some())
                    .unwrap_or(false);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let clicked = ui
                        .add_enabled_ui(readable, |ui| {
                            primary_icon_button(ui, "database", "Restore selected backup")
                        })
                        .inner
                        .clicked();
                    if clicked {
                        start_confirm = true;
                    }
                    if secondary_button(ui, "Close").clicked() {
                        keep = false;
                    }
                });
            }
        });
        if let Some(index) = select {
            self.selected = Some(index);
            self.confirming = false;
            self.error.clear();
        }
        if start_confirm {
            let readable = self
                .selected
                .and_then(|index| self.entries.get(index))
                .map(|entry| entry.sessions.is_some())
                .unwrap_or(false);
            if readable {
                self.confirming = true;
                self.error.clear();
            }
        }
        if cancel_confirm {
            self.confirming = false;
        }
        if confirm_restore {
            if let Some(entry) = self.selected.and_then(|index| self.entries.get(index)) {
                match shared.restore_backup(&entry.file_name) {
                    Ok(outcome) => {
                        self.result = Some(format!(
                            "Restored {} from {}. Safety copy saved as {}.",
                            session_count(outcome.restored),
                            outcome.backup,
                            outcome.safety_copy
                        ));
                        self.confirming = false;
                        self.error.clear();
                    }
                    Err(err) => {
                        self.confirming = false;
                        self.error = err;
                    }
                }
            }
        }
        self.open = keep;
        keep
    }
}

// ----------------------------------------------------------------- key reset
pub struct KeyResetDialog {
    pub open: bool,
}

impl KeyResetDialog {
    pub fn new() -> Self {
        Self { open: true }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut reset = false;
        modal("Reset web key", 480.0).show(ctx, |ui| {
            modal_header(
                ui,
                "alert-circle",
                "Web sign-in",
                "Reset your web key?",
                "This makes a new key and stops the old key at once. Your sessions, devices, username, leaderboard and daily goal stay on the same account. You must sign in again with the new key on every phone or browser that used the old one.",
                &mut keep,
            );
            soft_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Only use this if the old key was shared or leaked. The desktop app sends your history again under the new key.")
                        .font(FontId::proportional(11.5))
                        .color(muted_color()),
                );
            });
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if danger_icon_button(ui, "alert-circle", "Reset key").clicked() {
                    reset = true;
                }
                if secondary_button(ui, "Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if reset {
            shared.request_key_reset();
            keep = false;
        }
        self.open = keep;
        keep
    }
}

// -------------------------------------------------------------------- rename
pub struct RenameGameDialog {
    games: Vec<(String, usize)>,
    selected: Option<String>,
    new_name: String,
    case_insensitive: bool,
    error: String,
    result: Option<String>,
    picker_open: bool,
    pub open: bool,
}

impl RenameGameDialog {
    pub fn new(games: Vec<(String, usize)>, initial: Option<String>) -> Self {
        let selected = initial.and_then(|name| {
            games
                .iter()
                .find(|(game, _)| game == &name)
                .or_else(|| {
                    games
                        .iter()
                        .find(|(game, _)| game.eq_ignore_ascii_case(&name))
                })
                .map(|(game, _)| game.clone())
        });
        Self {
            games,
            selected,
            new_name: String::new(),
            case_insensitive: false,
            error: String::new(),
            result: None,
            picker_open: false,
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut rename = false;
        modal("Rename game everywhere", 500.0).show(ctx, |ui| {
            modal_header(
                ui,
                "edit-02",
                "Session ledger",
                "Rename game everywhere",
                "Change the game name on every matching session. Totals stay together under the new name.",
                &mut keep,
            );
            if let Some(done) = &self.result {
                soft_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(done)
                            .font(FontId::proportional(11.5))
                            .color(text_color()),
                    );
                });
                ui.add_space(GAP_LG);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_icon_button(ui, "checkmark-circle-02", "Done").clicked() {
                        keep = false;
                    }
                });
                self.open = keep;
                return;
            }
            if self.games.is_empty() {
                soft_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("No sessions to rename yet.")
                            .font(FontId::proportional(11.5))
                            .color(muted_color()),
                    );
                });
                ui.add_space(GAP_LG);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_icon_button(ui, "checkmark-circle-02", "Close").clicked() {
                        keep = false;
                    }
                });
                self.open = keep;
                return;
            }
            ui.label(
                RichText::new("Game to rename")
                    .font(FontId::proportional(11.0))
                    .color(text_color()),
            );
            ui.add_space(GAP_XS);
            let width = ui.available_width();
            let selected_label = self
                .selected
                .clone()
                .unwrap_or_else(|| "Choose a game".into());
            // The list opens inside the dialog body, directly under its button,
            // so it is always above the modal layer and every row can be clicked.
            let toggle = ui.add_sized(
                [width, CONTROL_H],
                egui::Button::new(
                    RichText::new(truncate(&selected_label, 40))
                        .font(FontId::proportional(11.5))
                        .color(text_color()),
                )
                .fill(field_bg())
                .stroke(Stroke::new(1.0_f32, line()))
                .corner_radius(12.0),
            );
            toggle.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::Role::Button,
                    true,
                    format!("Game to rename: {selected_label}"),
                )
            });
            if toggle.clicked() {
                self.picker_open = !self.picker_open;
            }
            if self.picker_open {
                ui.add_space(GAP_XS);
                Frame::NONE
                    .fill(panel_soft())
                    .stroke(Stroke::new(1.0_f32, line()))
                    .corner_radius(12.0)
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_width((width - 12.0).max(60.0));
                        egui::ScrollArea::vertical()
                            .id_salt("rename-game-list")
                            .max_height(200.0)
                            .show(ui, |ui| {
                                for (game, count) in &self.games {
                                    let selected = self.selected.as_deref() == Some(game.as_str());
                                    let label = format!("{game} ({count})");
                                    let row = ui.add_sized(
                                        [ui.available_width(), 28.0],
                                        egui::Button::selectable(
                                            selected,
                                            RichText::new(label)
                                                .font(FontId::proportional(11.5)),
                                        ),
                                    );
                                    if row.clicked() {
                                        self.selected = Some(game.clone());
                                        self.error.clear();
                                        self.picker_open = false;
                                    }
                                }
                            });
                    });
            }
            ui.add_space(GAP_MD);
            field(
                ui,
                "rename-game-name",
                "New game name",
                &mut self.new_name,
                "e.g. Hades II",
            );
            ui.add_space(GAP_MD);
            soft_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new("Match names ignoring upper/lower case")
                                .font(FontId::proportional(12.0))
                                .color(text_color()),
                        )
                        .wrap(),
                    );
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            switch(
                                ui,
                                "Match names ignoring upper/lower case",
                                &mut self.case_insensitive,
                            );
                        });
                });
            });
            if !self.error.is_empty() {
                ui.add_space(GAP_MD);
                error_note(ui, &self.error);
            }
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_icon_button(ui, "checkmark-circle-02", "Rename sessions").clicked() {
                    rename = true;
                }
                if secondary_button(ui, "Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if rename {
            let Some(from) = self.selected.clone() else {
                self.error = "Choose a game to rename.".into();
                self.open = keep;
                return keep;
            };
            match shared.rename_game_everywhere(&from, &self.new_name, self.case_insensitive) {
                Ok(count) if count > 0 => {
                    self.error.clear();
                    self.result = Some(format!(
                        "Renamed {} to {}.",
                        session_count(count),
                        self.new_name.trim()
                    ));
                }
                Ok(_) => {
                    self.error = "No sessions matched that name.".into();
                }
                Err(err) => self.error = err,
            }
        }
        self.open = keep;
        keep
    }
}

// ------------------------------------------------------------ library rename
pub struct LibraryRenameDialog {
    game: crate::scan::ScannedGame,
    new_name: String,
    error: String,
    pub open: bool,
}

impl LibraryRenameDialog {
    pub fn new(game: crate::scan::ScannedGame) -> Self {
        Self {
            new_name: game.name.clone(),
            game,
            error: String::new(),
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut save = false;
        modal("Edit game name", 460.0).show(ctx, |ui| {
            modal_header(
                ui,
                "edit-02",
                "Library",
                "Edit game name",
                "Use the game's real name. Saved sessions are renamed too, and the cover is looked up again under the new name.",
                &mut keep,
            );
            field(
                ui,
                "library-game-name",
                "Game name",
                &mut self.new_name,
                "e.g. Euro Truck Simulator 2",
            );
            if !self.error.is_empty() {
                ui.add_space(GAP_MD);
                error_note(ui, &self.error);
            }
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_icon_button(ui, "checkmark-circle-02", "Save name").clicked() {
                    save = true;
                }
                if secondary_button(ui, "Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if save {
            match shared.rename_library_game(&self.game, &self.new_name) {
                Ok(_) => keep = false,
                Err(err) => self.error = err,
            }
        }
        self.open = keep;
        keep
    }
}

// ------------------------------------------------------------------- update
pub struct UpdateConfirmDialog {
    version: String,
    error: String,
    pub open: bool,
}

pub(crate) fn update_confirm_message(version: &str) -> String {
    format!(
        "Game Hours {version} is ready to install. The app will close and restart to finish the update. Save any work before you continue."
    )
}

impl UpdateConfirmDialog {
    pub fn new(version: impl Into<String>) -> Self {
        Self {
            version: version.into(),
            error: String::new(),
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut install = false;
        let mut notes = false;
        modal("Update Game Hours", 460.0).show(ctx, |ui| {
            modal_header(
                ui,
                "system-update-01",
                "Update",
                "Install this update?",
                "",
                &mut keep,
            );
            ui.add(
                egui::Label::new(
                    RichText::new(update_confirm_message(&self.version))
                        .font(FontId::proportional(12.5))
                        .color(text_color()),
                )
                .wrap(),
            );
            if !self.error.is_empty() {
                ui.add_space(GAP_MD);
                error_note(ui, &self.error);
            }
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_icon_button(ui, "download-04", "Update and restart").clicked() {
                    install = true;
                }
                if secondary_button(ui, "Release notes").clicked() {
                    notes = true;
                }
                if secondary_button(ui, "Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if notes {
            if let Err(err) = shared.open_release_notes() {
                self.error = err;
            }
        }
        if install {
            match shared.install_update() {
                Ok(()) => keep = false,
                Err(err) => self.error = err,
            }
        }
        self.open = keep;
        keep
    }
}

// ---------------------------------------------------------------- what's new
/// Notes for the running build, from the real `CHANGELOG.md`. The list
/// scrolls inside the dialog so it stays inside a 640x600 window.
pub struct ReconcileDialog {
    gaps: Vec<crate::reconcile::MissedGap>,
    editing: Option<String>,
    game_input: String,
    hours_input: String,
    message: String,
    error: String,
    pub open: bool,
}

impl ReconcileDialog {
    pub fn new(gaps: Vec<crate::reconcile::MissedGap>) -> Self {
        Self {
            gaps,
            editing: None,
            game_input: String::new(),
            hours_input: String::new(),
            message: String::new(),
            error: String::new(),
            open: true,
        }
    }

    fn time_label(iso: &str) -> String {
        parse_iso(iso)
            .map(|moment| local_naive(moment).format("%b %d, %H:%M").to_string())
            .unwrap_or_else(|| iso.to_string())
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let gaps = self.gaps.clone();
        let mut start_edit: Option<(String, String, String)> = None;
        let mut cancel_edit = false;
        let mut submit_add: Option<(String, String, String)> = None;
        let mut ignore: Option<String> = None;
        let mut dismiss: Option<String> = None;
        modal("Missed hours", 580.0).show(ctx, |ui| {
            modal_header(
                ui,
                "clock-01",
                "Missed hours",
                "Reconcile session gaps",
                "These are real gaps of 6 hours to 7 days between saved sessions, when the app was closed or the PC was off. Add the hours you played, ignore a gap for good, or dismiss it.",
                &mut keep,
            );
            if !self.message.is_empty() {
                soft_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(&self.message)
                            .font(FontId::proportional(11.0))
                            .color(text_color()),
                    );
                });
                ui.add_space(GAP_SM);
            }
            if !self.error.is_empty() {
                ui.label(
                    RichText::new(&self.error)
                        .font(FontId::proportional(11.0))
                        .color(bad()),
                );
                ui.add_space(GAP_SM);
            }
            if gaps.is_empty() {
                soft_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("No missed-hour gaps are waiting. Every gap has been resolved or there is no gap of 6 hours or more between saved sessions.")
                            .font(FontId::proportional(11.0))
                            .color(muted_color()),
                    );
                });
            } else {
                ScrollArea::vertical().max_height(330.0).show(ui, |ui| {
                    for gap in &gaps {
                        soft_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{} — {}",
                                        Self::time_label(&gap.start),
                                        Self::time_label(&gap.end)
                                    ))
                                    .font(mono(9.0))
                                    .color(text_color()),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} gap",
                                        fmt_duration(gap.seconds, false)
                                    ))
                                    .font(mono(9.0))
                                    .color(accent()),
                                );
                            });
                            ui.label(
                                RichText::new(format!(
                                    "After {} · before {}",
                                    gap.before_game, gap.after_game
                                ))
                                .font(FontId::proportional(10.5))
                                .color(muted_color()),
                            );
                            let editing = self.editing.as_deref() == Some(gap.id.as_str());
                            if editing {
                                ui.add_space(GAP_XS);
                                ui.horizontal_wrapped(|ui| {
                                    text_field(
                                        ui,
                                        &format!("reconcile-game-{}", gap.id),
                                        &mut self.game_input,
                                        "Game name",
                                        190.0,
                                        32.0,
                                    );
                                    text_field(
                                        ui,
                                        &format!("reconcile-hours-{}", gap.id),
                                        &mut self.hours_input,
                                        "Hours",
                                        80.0,
                                        32.0,
                                    );
                                    if primary_button(ui, "Add hours").clicked() {
                                        submit_add = Some((
                                            gap.id.clone(),
                                            self.game_input.trim().to_string(),
                                            self.hours_input.trim().to_string(),
                                        ));
                                    }
                                    if secondary_button(ui, "Cancel").clicked() {
                                        cancel_edit = true;
                                    }
                                });
                                let max_hours = gap.seconds as f64 / 3600.0;
                                ui.label(
                                    RichText::new(format!(
                                        "Whole gap is {:.1} hours.",
                                        max_hours
                                    ))
                                    .font(FontId::proportional(9.5))
                                    .color(faint_color()),
                                );
                            } else {
                                ui.add_space(GAP_XS);
                                ui.horizontal_wrapped(|ui| {
                                    if secondary_button(ui, "Add hours").clicked() {
                                        let default_hours = if gap.seconds % 3600 == 0 {
                                            format!("{}", gap.seconds / 3600)
                                        } else {
                                            format!("{:.1}", gap.seconds as f64 / 3600.0)
                                        };
                                        start_edit = Some((
                                            gap.id.clone(),
                                            gap.after_game.clone(),
                                            default_hours,
                                        ));
                                    }
                                    if quiet_button(ui, "Ignore").clicked() {
                                        ignore = Some(gap.id.clone());
                                    }
                                    if quiet_button(ui, "Dismiss").clicked() {
                                        dismiss = Some(gap.id.clone());
                                    }
                                });
                            }
                        });
                        ui.add_space(GAP_SM);
                    }
                });
            }
            ui.add_space(GAP_MD);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "Done").clicked() {
                    keep = false;
                }
            });
        });
        if let Some((id, game, hours)) = start_edit {
            self.editing = Some(id);
            self.game_input = game;
            self.hours_input = hours;
            self.error.clear();
            self.message.clear();
        }
        if cancel_edit {
            self.editing = None;
            self.error.clear();
        }
        if let Some((id, game, hours)) = submit_add {
            let seconds = hours
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite() && *value > 0.0)
                .map(|value| (value * 3600.0).round() as i64);
            match seconds {
                Some(seconds) => match shared.resolve_missed_gap(
                    &id,
                    crate::reconcile::ReconcileAction::Add { game, seconds },
                ) {
                    Ok(message) => {
                        self.message = message;
                        self.error.clear();
                        self.editing = None;
                        self.gaps = shared.pending_missed_gaps();
                    }
                    Err(err) => self.error = err,
                },
                None => self.error = "Enter the hours as a number, for example 1.5.".into(),
            }
        }
        if let Some(id) = ignore {
            match shared.resolve_missed_gap(&id, crate::reconcile::ReconcileAction::Ignore) {
                Ok(message) => {
                    self.message = message;
                    self.error.clear();
                    self.editing = None;
                    self.gaps = shared.pending_missed_gaps();
                }
                Err(err) => self.error = err,
            }
        }
        if let Some(id) = dismiss {
            match shared.resolve_missed_gap(&id, crate::reconcile::ReconcileAction::Dismiss) {
                Ok(message) => {
                    self.message = message;
                    self.error.clear();
                    self.editing = None;
                    self.gaps = shared.pending_missed_gaps();
                }
                Err(err) => self.error = err,
            }
        }
        self.open = keep;
        keep
    }
}

pub struct SoftwareDialog {
    entries: Vec<crate::software::SoftwareEntry>,
    pub open: bool,
}

impl SoftwareDialog {
    pub fn new(entries: Vec<crate::software::SoftwareEntry>) -> Self {
        Self {
            entries,
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let mut keep = self.open;
        let entries = &self.entries;
        modal("Software tracking", 580.0).show(ctx, |ui| {
            modal_header(
                ui,
                "list-view",
                "Detection",
                "Software tracking",
                "Running apps and saved rules, with the real reason each one is tracked or ignored. Built-in rules come from the non-game list; your answers come from Settings and Library.",
                &mut keep,
            );
            if entries.is_empty() {
                soft_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("No tracked or ignored software is listed yet. Apps appear here as they run or as rules are saved.")
                            .font(FontId::proportional(11.0))
                            .color(muted_color()),
                    );
                });
            } else {
                ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for entry in entries {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(&entry.name)
                                    .font(FontId::proportional(11.5))
                                    .color(text_color()),
                            );
                            ui.label(
                                RichText::new(entry.status.label())
                                    .font(mono_medium(8.0))
                                    .color(if entry.status.is_tracked() {
                                        accent()
                                    } else {
                                        faint_color()
                                    }),
                            );
                        });
                        ui.label(
                            RichText::new(&entry.reason)
                                .font(FontId::proportional(10.0))
                                .color(muted_color()),
                        );
                        if !entry.exe.is_empty() {
                            ui.label(
                                RichText::new(truncate(&entry.exe, 90))
                                    .font(mono(8.0))
                                    .color(faint_color()),
                            );
                        }
                        ui.add_space(GAP_SM);
                    }
                });
            }
            ui.add_space(GAP_MD);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "Done").clicked() {
                    keep = false;
                }
            });
        });
        self.open = keep;
        keep
    }
}

pub struct GameDetailsDialog {
    pub game: crate::scan::ScannedGame,
    pub details: Option<crate::details::GameDetails>,
    pub favourite: bool,
    pub note: String,
    pub open: bool,
}

impl GameDetailsDialog {
    pub fn new(shared: &Arc<Shared>, game: crate::scan::ScannedGame) -> Self {
        let details = shared.game_details(&game.name);
        let favourite = shared.extras_snapshot().is_favourite(&game.name);
        Self {
            game,
            details,
            favourite,
            note: String::new(),
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let mut keep = self.open;
        let mut launch = false;
        let mut refresh = false;
        let mut toggle_favourite = false;
        modal("Game details", 580.0).show(ctx, |ui| {
            modal_header(
                ui,
                "library",
                "Library",
                &self.game.name,
                "Installed game details, launch and favourite. Metadata comes from the existing IGDB/Steam lookup used for posters.",
                &mut keep,
            );
            soft_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(format!("{} — {}", self.game.store, self.game.source))
                        .font(FontId::proportional(11.0))
                        .color(text_color()),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(&self.game.install_dir)
                            .font(mono(8.5))
                            .color(faint_color()),
                    )
                    .truncate(),
                );
                if !self.game.exe_path.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&self.game.exe_path)
                                .font(mono(8.5))
                                .color(faint_color()),
                        )
                        .truncate(),
                    );
                }
            });
            ui.add_space(GAP_MD);
            if let Some(details) = &self.details {
                ui.horizontal_wrapped(|ui| {
                    ui.label(mono_label(format!("SOURCE: {}", details.source_label().to_uppercase()), 8.0));
                    if let Some(rating) = details.rating {
                        ui.label(mono_label(format!("RATING {rating:.1}/100"), 8.0));
                    }
                    let release = details.release_label();
                    if !release.is_empty() {
                        ui.label(mono_label(format!("RELEASED {release}"), 8.0));
                    }
                });
                if !details.genres.is_empty() {
                    ui.label(
                        RichText::new(details.genres.join(" · "))
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    );
                }
                if !details.platforms.is_empty() {
                    ui.label(
                        RichText::new(format!("Platforms: {}", details.platforms.join(", ")))
                            .font(FontId::proportional(10.5))
                            .color(muted_color()),
                    );
                }
                ui.add_space(GAP_XS);
                if details.summary.is_empty() {
                    ui.label(
                        RichText::new(format!(
                            "{} returned no description for this game.",
                            details.source_label()
                        ))
                        .font(FontId::proportional(11.0))
                        .color(muted_color()),
                    );
                } else {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&details.summary)
                                .font(FontId::proportional(11.0))
                                .color(text_color()),
                        )
                        .wrap(),
                    );
                }
                ui.label(
                    RichText::new(format!("Looked up {}", details.fetched_at))
                        .font(mono(8.0))
                        .color(faint_color()),
                );
            } else {
                ui.label(
                    RichText::new("No metadata cached yet. Look up details to fetch real IGDB or Steam store data. Without server keys the lookup returns Steam store art only; no description is invented.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                );
            }
            if !self.note.is_empty() {
                ui.add_space(GAP_SM);
                ui.label(RichText::new(&self.note).font(FontId::proportional(10.5)).color(accent()));
            }
            ui.add_space(GAP_MD);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = GAP_SM;
                if primary_button(ui, "Launch game").clicked() {
                    launch = true;
                }
                if secondary_button(
                    ui,
                    if self.favourite { "Remove favourite" } else { "Add favourite" },
                )
                .clicked()
                {
                    toggle_favourite = true;
                }
                if secondary_button(ui, "Look up details").clicked() {
                    refresh = true;
                }
            });
            ui.add_space(GAP_MD);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if secondary_button(ui, "Close").clicked() {
                    keep = false;
                }
            });
        });
        if toggle_favourite {
            self.favourite = !self.favourite;
            let name = self.game.name.clone();
            let on = self.favourite;
            shared.update_extras(|extras| {
                extras.set_favourite(&name, on);
            });
            self.note = if on {
                "Added to favourites.".into()
            } else {
                "Removed from favourites.".into()
            };
        }
        if refresh {
            match shared.refresh_game_details(&self.game.name) {
                Ok(details) => {
                    self.note = format!("Saved real metadata from {}.", details.source_label());
                    self.details = Some(details);
                }
                Err(err) => self.note = err,
            }
        }
        if launch {
            self.note = match crate::launcher::launch(&self.game) {
                Ok(message) => message,
                Err(err) => err,
            };
        }
        self.open = keep;
        keep
    }
}

pub struct WhatsNewDialog {
    build: String,
    notes: Vec<crate::whats_new::Note>,
    pub open: bool,
}

impl WhatsNewDialog {
    pub fn new(build: impl Into<String>, notes: Vec<crate::whats_new::Note>) -> Self {
        Self {
            build: build.into(),
            notes,
            open: true,
        }
    }

    pub fn build(&self) -> &str {
        &self.build
    }

    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let mut keep = self.open;
        modal("What's new", 560.0).show(ctx, |ui| {
            modal_header(
                ui,
                "sparkles",
                "Update",
                "What's new in Game Hours",
                &format!("Version {}", self.build),
                &mut keep,
            );
            // Keep the header in view at 640x600 and let the notes scroll.
            let max_list_h = (ctx.content_rect().height() - 24.0 - 44.0 - 160.0).max(120.0);
            ScrollArea::vertical()
                .id_salt("gh-whats-new-list")
                .max_height(max_list_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (index, note) in self.notes.iter().enumerate() {
                        if index > 0 {
                            ui.add_space(GAP_SM);
                        }
                        soft_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if !note.title.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&note.title)
                                            .font(display_font(12.5))
                                            .color(text_color()),
                                    )
                                    .wrap(),
                                );
                                if !note.body.is_empty() {
                                    ui.add_space(GAP_XS);
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&note.body)
                                                .font(FontId::proportional(11.5))
                                                .color(muted_color()),
                                        )
                                        .wrap(),
                                    );
                                }
                            } else {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&note.body)
                                            .font(FontId::proportional(11.5))
                                            .color(text_color()),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                    }
                });
        });
        self.open = keep;
        keep
    }
}

/// The on-open popup that tells the user their Wrapped is ready and offers to
/// open it. Only built when real wrapped data exists; the hours, sessions,
/// games, top game and player type shown are the real story values.
pub struct WrappedReadyDialog {
    year: i32,
    rows: Vec<(&'static str, String)>,
    pub open: bool,
    open_wrapped: bool,
}

impl WrappedReadyDialog {
    pub fn from_story(story: &crate::wrapped_story::WrappedStory) -> Self {
        let mut rows: Vec<(&'static str, String)> = Vec::new();
        rows.push((
            "Hours played",
            crate::wrapped_story::hours_label(story.total_seconds),
        ));
        rows.push(("Sessions", story.sessions.to_string()));
        if story.games_played > 0 {
            rows.push(("Games", story.games_played.to_string()));
        }
        if let Some((game, seconds)) = story.top_game() {
            rows.push((
                "Top game",
                format!("{game} · {}", crate::wrapped_story::hours_label(*seconds)),
            ));
        }
        if let Some(player) = &story.player_type {
            rows.push(("Player type", player.tag.name().to_string()));
        }
        Self {
            year: story.year,
            rows,
            open: true,
            open_wrapped: false,
        }
    }

    #[cfg(test)]
    pub fn year(&self) -> i32 {
        self.year
    }

    #[cfg(test)]
    pub fn rows(&self) -> &[(&'static str, String)] {
        &self.rows
    }

    /// True after the user chose "Open Wrapped".
    pub fn open_wrapped(&self) -> bool {
        self.open_wrapped
    }

    /// "Later", the close button and Escape: close without opening Wrapped.
    pub fn choose_later(&mut self) {
        self.open = false;
    }

    /// The primary action: close and ask the app to open the Wrapped screen.
    pub fn choose_open_wrapped(&mut self) {
        self.open = false;
        self.open_wrapped = true;
    }

    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let mut keep = self.open;
        let mut open_now = false;
        let mut later_now = false;
        modal("Wrapped ready", 440.0).show(ctx, |ui| {
            modal_header(
                ui,
                "calendar-03",
                "Wrapped",
                &format!("Your {} Wrapped is ready", self.year),
                "A story of your year in games, built only from your real sessions on this PC.",
                &mut keep,
            );
            soft_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (index, (label, value)) in self.rows.iter().enumerate() {
                    if index > 0 {
                        ui.add_space(GAP_XS);
                    }
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(label.to_uppercase())
                                    .font(mono_medium(8.0))
                                    .color(muted_color()),
                            )
                            .truncate(),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(value.as_str())
                                        .font(FontId::proportional(11.5))
                                        .color(text_color()),
                                )
                                .truncate(),
                            );
                        });
                    });
                }
            });
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_button(ui, "Open Wrapped").clicked() {
                    open_now = true;
                    keep = false;
                }
                if secondary_button(ui, "Later").clicked() {
                    later_now = true;
                    keep = false;
                }
            });
        });
        if open_now {
            self.choose_open_wrapped();
        } else if later_now {
            self.choose_later();
        } else {
            self.open = keep;
        }
        keep
    }
}

// ------------------------------------------------------------------- profiles
/// Quick switcher and setup for shared PC profiles. It shows the real
/// profiles.json list, lets the current profile be renamed, adds an empty
/// profile, and restarts the app into the selected profile.
pub struct ProfilesDialog {
    rename_name: String,
    new_name: String,
    error: String,
    notice: String,
    pub open: bool,
}

impl ProfilesDialog {
    pub fn new(current_name: impl Into<String>) -> Self {
        Self {
            rename_name: current_name.into(),
            new_name: String::new(),
            error: String::new(),
            notice: String::new(),
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        let base = crate::profiles::base_dir(&shared.paths.root);
        let store = crate::profiles::load_store(&base);
        let mut keep = self.open;
        let mut switch_to: Option<String> = None;
        let mut rename_now = false;
        let mut create_now = false;
        modal("Switch profile", 520.0).show(ctx, |ui| {
            modal_header(
                ui,
                "user-circle",
                "Profiles",
                "Shared PC profiles",
                "Each profile keeps its own playtime, sessions, goals, settings and sign-in on this PC.",
                &mut keep,
            );
            ScrollArea::vertical()
                .id_salt("gh-profiles-list")
                .max_height((ctx.content_rect().height() - 260.0).max(140.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for profile in &store.profiles {
                        let current = profile.id == store.active;
                        soft_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&profile.name)
                                                .font(display_font(12.5))
                                                .color(text_color()),
                                        )
                                        .truncate(),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(if current {
                                                "Current profile".to_string()
                                            } else if profile.id == crate::profiles::DEFAULT_ID {
                                                "Keeps the original data folder".to_string()
                                            } else {
                                                format!("Folder: profiles/{}", profile.id)
                                            })
                                            .font(mono(8.5))
                                            .color(faint_color()),
                                        )
                                        .truncate(),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if current {
                                        ui.label(
                                            RichText::new("CURRENT")
                                                .font(mono(8.5))
                                                .color(accent()),
                                        );
                                    } else if secondary_button(ui, "Switch").clicked() {
                                        switch_to = Some(profile.id.clone());
                                    }
                                });
                            });
                        });
                        ui.add_space(GAP_XS);
                    }
                });
            ui.add_space(GAP_MD);
            field(
                ui,
                "profile-rename",
                "Current profile name",
                &mut self.rename_name,
                "Profile name",
            );
            ui.add_space(GAP_XS);
            if secondary_button(ui, "Rename profile").clicked() {
                rename_now = true;
            }
            ui.add_space(GAP_MD);
            section_divider(ui);
            field(
                ui,
                "profile-new",
                "Add a profile",
                &mut self.new_name,
                "Profile name",
            );
            ui.add_space(GAP_XS);
            ui.add(
                egui::Label::new(
                    RichText::new("The new profile starts empty and opens after Game Hours restarts. Existing data is not copied between profiles.")
                        .font(FontId::proportional(10.5))
                        .color(muted_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_SM);
            if primary_icon_button(ui, "add-01", "Add profile and switch").clicked() {
                create_now = true;
            }
            if !self.error.is_empty() {
                ui.add_space(GAP_MD);
                error_note(ui, &self.error);
            }
            if !self.notice.is_empty() {
                ui.add_space(GAP_MD);
                ui.add(
                    egui::Label::new(
                        RichText::new(&self.notice)
                            .font(FontId::proportional(11.0))
                            .color(muted_color()),
                    )
                    .wrap(),
                );
            }
        });

        if rename_now {
            match crate::profiles::rename_active(&base, &self.rename_name) {
                Ok(profile) => {
                    self.rename_name = profile.name;
                    self.error.clear();
                    self.notice = "Profile renamed.".into();
                }
                Err(err) => {
                    self.error = err;
                    self.notice.clear();
                }
            }
        }
        if create_now {
            match crate::profiles::create_profile(&base, &self.new_name) {
                Ok(profile) => {
                    self.new_name.clear();
                    self.error.clear();
                    self.notice.clear();
                    switch_to = Some(profile.id);
                }
                Err(err) => {
                    self.error = err;
                    self.notice.clear();
                }
            }
        }
        if let Some(id) = switch_to {
            if id == store.active {
                keep = false;
            } else if !shared.tracking_idle_for_close() {
                self.error = "A game is being tracked. Stop it before switching profiles.".into();
                self.notice.clear();
            } else {
                match crate::profiles::switch_and_restart(&base, &id) {
                    Ok(()) => {
                        shared
                            .update_quit
                            .store(true, std::sync::atomic::Ordering::SeqCst);
                        self.error.clear();
                        self.notice.clear();
                        keep = false;
                    }
                    Err(err) => {
                        self.error = err;
                        self.notice.clear();
                    }
                }
            }
        }
        self.open = keep;
        keep
    }
}

// -------------------------------------------------------------------- suggest
/// The Suggest box keeps about five lines of height and scrolls inside once
/// the note is longer, so typing never stretches the dialog.
const SUGGEST_TEXT_ROWS: usize = 5;

pub struct SuggestDialog {
    text: String,
    sending: bool,
    form_closed: bool,
    error: String,
    pending: Option<Receiver<crate::suggest::SuggestOutcome>>,
    focus_text: bool,
    sent: bool,
    pub open: bool,
    #[cfg(test)]
    field_rect: Option<Rect>,
}

impl SuggestDialog {
    pub fn new(form_closed: bool) -> Self {
        Self {
            text: String::new(),
            sending: false,
            form_closed,
            error: String::new(),
            pending: None,
            focus_text: true,
            sent: false,
            open: true,
            #[cfg(test)]
            field_rect: None,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        use crate::suggest;

        let mut keep = self.open;
        if self.sending {
            if let Some(pending) = &self.pending {
                match pending.try_recv() {
                    Ok(suggest::SuggestOutcome::Sent) => {
                        self.sending = false;
                        self.pending = None;
                        self.text.clear();
                        self.sent = true;
                        keep = false;
                    }
                    Ok(suggest::SuggestOutcome::FormClosed) => {
                        self.sending = false;
                        self.pending = None;
                        self.form_closed = true;
                        self.error = suggest::CLOSED_NOTE.into();
                    }
                    Ok(suggest::SuggestOutcome::Failed) | Err(TryRecvError::Disconnected) => {
                        self.sending = false;
                        self.pending = None;
                        self.error = suggest::FAILED_NOTE.into();
                    }
                    Err(TryRecvError::Empty) => {
                        ctx.request_repaint_after(Duration::from_millis(50));
                    }
                }
            } else {
                self.sending = false;
                self.error = suggest::FAILED_NOTE.into();
            }
        }

        let help = if self.form_closed {
            suggest::HELP_FALLBACK
        } else {
            suggest::HELP_FORM
        };
        let mut send = false;
        let mut cancel = false;
        modal("Send a suggestion", 460.0).show(ctx, |ui| {
            modal_header(ui, "edit-02", "Suggest", "Send a suggestion", "", &mut keep);
            let mut text_focused = false;
            let field = Frame::NONE
                .fill(field_bg())
                .stroke(Stroke::new(1.0_f32, line()))
                .corner_radius(10.0)
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let text_height = ui.fonts_mut(|fonts| {
                        let row = fonts.row_height(&FontId::proportional(13.0));
                        (row + ui.spacing().extra_text_line_spacing) * SUGGEST_TEXT_ROWS as f32
                    });
                    let response = ScrollArea::vertical()
                        .id_salt("gh-suggest-text-scroll")
                        .max_height(text_height)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            let width = ui.available_width();
                            ui.add(
                                egui::TextEdit::multiline(&mut self.text)
                                    .id(egui::Id::unique("gh-suggest-text"))
                                    .desired_rows(SUGGEST_TEXT_ROWS)
                                    .desired_width(width)
                                    .char_limit(suggest::MAX_CHARS)
                                    .hint_text(
                                        RichText::new(
                                            "What should be better? Plain words are fine.",
                                        )
                                        .color(faint_color()),
                                    )
                                    .font(FontId::proportional(13.0))
                                    .text_color(text_color())
                                    .frame(Frame::NONE)
                                    .margin(Margin::ZERO),
                            )
                        })
                        .inner;
                    if self.focus_text {
                        response.request_focus();
                        self.focus_text = false;
                    }
                    text_focused = response.has_focus();
                });
            #[cfg(test)]
            {
                self.field_rect = Some(field.response.rect);
            }
            if text_focused {
                ui.painter().rect_stroke(
                    field.response.rect,
                    10.0,
                    Stroke::new(1.4_f32, accent()),
                    StrokeKind::Inside,
                );
            }
            let count = self.text.chars().count();
            if count > 0 {
                ui.add_space(GAP_XS);
                // Align::TOP keeps this middle row from taking the modal's
                // spare height; Align::Center stretched the dialog every frame.
                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                    ui.label(
                        RichText::new(format!("{count} of {}", suggest::MAX_CHARS))
                            .font(mono(10.0))
                            .color(muted_color()),
                    );
                });
            }
            ui.add_space(GAP_SM);
            ui.add(
                egui::Label::new(
                    RichText::new(help)
                        .font(FontId::proportional(11.5))
                        .color(muted_color()),
                )
                .wrap(),
            );
            if !self.error.is_empty() {
                ui.add_space(GAP_SM);
                error_note(ui, &self.error);
            }
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let label = if self.sending {
                    "Sending…"
                } else if self.form_closed {
                    "Open GitHub"
                } else {
                    "Send"
                };
                ui.add_enabled_ui(!self.sending, |ui| {
                    if primary_button(ui, label).clicked() {
                        send = true;
                    }
                });
                if secondary_button(ui, "Cancel").clicked() {
                    cancel = true;
                }
            });
        });

        if cancel {
            keep = false;
        }
        if send {
            if self.text.trim().chars().count() < 3 {
                self.error = suggest::SHORT_NOTE.into();
                self.focus_text = true;
            } else if self.form_closed {
                let diagnostics = suggest::diagnostics(&crate::updater::app_version());
                match suggest::open_issue(
                    &suggest::issue_title(&self.text),
                    &self.text,
                    &diagnostics,
                ) {
                    Ok(()) => keep = false,
                    Err(err) => self.error = err,
                }
            } else if !self.sending {
                self.error.clear();
                let text = self.text.clone();
                let diagnostics = suggest::diagnostics(&crate::updater::app_version());
                let (tx, rx) = mpsc::channel();
                match thread::Builder::new()
                    .name("suggest".into())
                    .spawn(move || {
                        let _ = tx.send(suggest::send_note(&text, &diagnostics));
                    }) {
                    Ok(_) => {
                        self.pending = Some(rx);
                        self.sending = true;
                    }
                    Err(_) => self.error = suggest::FAILED_NOTE.into(),
                }
            }
        }
        self.open = keep;
        keep
    }
}

// ------------------------------------------------------------- import result
pub struct ImportResultDialog {
    result: ImportResult,
    source: String,
    pub open: bool,
}

impl ImportResultDialog {
    pub fn new(result: ImportResult, source: impl Into<String>) -> Self {
        Self {
            result,
            source: source.into(),
            open: true,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let mut keep = self.open;
        modal("Import result", 460.0).show(ctx, |ui| {
            modal_header(
                ui,
                "upload-01",
                "Data & maintenance",
                "Import complete",
                "",
                &mut keep,
            );
            soft_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::Label::new(
                        RichText::new(self.result.summary(&self.source))
                            .font(FontId::proportional(12.5))
                            .color(text_color()),
                    )
                    .wrap(),
                );
                if self.result.invalid > 0 {
                    ui.add_space(GAP_XS);
                    ui.label(
                        RichText::new("Invalid records have a bad date or missing fields.")
                            .font(FontId::proportional(11.0))
                            .color(muted_color()),
                    );
                }
                if self.result.duplicates > 0 {
                    ui.add_space(GAP_XS);
                    ui.label(
                        RichText::new("Duplicate ids already exist in the session ledger or repeat in the file.")
                            .font(FontId::proportional(11.0))
                            .color(muted_color()),
                    );
                }
            });
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_icon_button(ui, "checkmark-circle-02", "Done").clicked() {
                    keep = false;
                }
            });
        });
        self.open = keep;
        keep
    }
}

// --------------------------------------------------------------- full import
pub struct FullImportDialog {
    preview: FullImportPreview,
    pub open: bool,
    done: Option<String>,
    error: Option<String>,
}

impl FullImportDialog {
    pub fn new(preview: FullImportPreview) -> Self {
        Self {
            preview,
            open: true,
            done: None,
            error: None,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        if let Some(done) = &self.done {
            let mut keep = self.open;
            modal("Import complete", 460.0).show(ctx, |ui| {
                modal_header(
                    ui,
                    "checkmark-circle-02",
                    "Data & maintenance",
                    "Import complete",
                    "",
                    &mut keep,
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(done)
                            .font(FontId::proportional(12.5))
                            .color(text_color()),
                    )
                    .wrap(),
                );
                ui.add_space(GAP_LG);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_icon_button(ui, "checkmark-circle-02", "Done").clicked() {
                        keep = false;
                    }
                });
            });
            self.open = keep;
            return keep;
        }
        let mut keep = self.open;
        let mut confirm = false;
        modal("Import everything", 500.0).show(ctx, |ui| {
            modal_header(ui, "upload-01", "Data & maintenance", "Replace local data?", "", &mut keep);
            soft_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("File: {} (exported {})", self.preview.file_name, self.preview.exported_at))
                            .font(FontId::proportional(11.5))
                            .color(muted_color()),
                    )
                    .wrap(),
                );
                ui.add_space(GAP_XS);
                ui.add(
                    egui::Label::new(
                        RichText::new(self.preview.summary())
                            .font(FontId::proportional(12.5))
                            .color(text_color()),
                    )
                    .wrap(),
                );
                ui.add_space(GAP_XS);
                ui.add(
                    egui::Label::new(
                        RichText::new("Importing replaces all local sessions, games, extras and settings. Sign-in tokens and API keys already on this PC stay. A full safety copy is written to backups/ first.")
                            .font(FontId::proportional(11.0))
                            .color(muted_color()),
                    )
                    .wrap(),
                );
                if let Some(err) = &self.error {
                    ui.add_space(GAP_XS);
                    ui.label(RichText::new(err).font(FontId::proportional(11.5)).color(accent()));
                }
            });
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_icon_button(ui, "upload-01", "Replace local data").clicked() {
                    confirm = true;
                }
                if secondary_button(ui, "Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if confirm {
            match shared.apply_full_import(&self.preview) {
                Ok(message) => self.done = Some(message),
                Err(err) => self.error = Some(format!("Import failed: {err}")),
            }
            self.open = true;
            return true;
        }
        self.open = keep;
        keep
    }
}

// ----------------------------------------------------------- playnite import
pub struct PlayniteImportDialog {
    preview: PlaynitePreview,
    pub open: bool,
    done: Option<String>,
    error: Option<String>,
}

impl PlayniteImportDialog {
    pub fn new(preview: PlaynitePreview) -> Self {
        Self {
            preview,
            open: true,
            done: None,
            error: None,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        if let Some(done) = &self.done {
            let mut keep = self.open;
            modal("Playnite import complete", 480.0).show(ctx, |ui| {
                modal_header(
                    ui,
                    "checkmark-circle-02",
                    "Data & maintenance",
                    "Playnite import complete",
                    "",
                    &mut keep,
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(done)
                            .font(FontId::proportional(12.5))
                            .color(text_color()),
                    )
                    .wrap(),
                );
                ui.add_space(GAP_LG);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_icon_button(ui, "checkmark-circle-02", "Done").clicked() {
                        keep = false;
                    }
                });
            });
            self.open = keep;
            return keep;
        }
        let mut keep = self.open;
        let mut confirm = false;
        modal("Import from Playnite", 520.0).show(ctx, |ui| {
            modal_header(ui, "upload-01", "Data & maintenance", "Import from Playnite?", "", &mut keep);
            soft_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("File: {}", self.preview.file_name))
                            .font(FontId::proportional(11.5))
                            .color(muted_color()),
                    )
                    .wrap(),
                );
                ui.add_space(GAP_XS);
                ui.add(
                    egui::Label::new(
                        RichText::new(self.preview.summary())
                            .font(FontId::proportional(12.5))
                            .color(text_color()),
                    )
                    .wrap(),
                );
                ui.add_space(GAP_XS);
                ui.add(
                    egui::Label::new(
                        RichText::new("Playnite stores a lifetime Playtime total per game, not separate session timestamps, so each total becomes a before-Game-Hours row with the real LastActivity date when present. Names, platforms, stores and completion statuses are added as metadata. Existing Game Hours sessions stay untouched.")
                            .font(FontId::proportional(11.0))
                            .color(muted_color()),
                    )
                    .wrap(),
                );
                if let Some(err) = &self.error {
                    ui.add_space(GAP_XS);
                    ui.label(RichText::new(err).font(FontId::proportional(11.5)).color(accent()));
                }
            });
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_icon_button(ui, "upload-01", "Import Playnite library").clicked() {
                    confirm = true;
                }
                if secondary_button(ui, "Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if confirm {
            match shared.apply_playnite_import(&self.preview.games, &self.preview.file_name) {
                Ok(message) => self.done = Some(message),
                Err(err) => self.error = Some(format!("Import failed: {err}")),
            }
            self.open = true;
            return true;
        }
        self.open = keep;
        keep
    }
}

// ------------------------------------------------------------------- confirm
pub enum PendingDelete {
    Session(String),
    App {
        name: String,
        exe_path: String,
        install_dir: String,
    },
    Everything,
}

pub struct ConfirmDialog {
    pub message: String,
    pub pending: PendingDelete,
    pub open: bool,
    done: Option<String>,
}

impl ConfirmDialog {
    pub fn new(message: impl Into<String>, pending: PendingDelete) -> Self {
        Self {
            message: message.into(),
            pending,
            open: true,
            done: None,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shared: &Arc<Shared>) -> bool {
        if let Some(done) = &self.done {
            let mut keep = self.open;
            modal("Done", 440.0).show(ctx, |ui| {
                modal_header(
                    ui,
                    "checkmark-circle-02",
                    "Done",
                    "Everything deleted",
                    "",
                    &mut keep,
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(done)
                            .font(FontId::proportional(12.5))
                            .color(text_color()),
                    )
                    .wrap(),
                );
                ui.add_space(GAP_LG);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_button(ui, "Done").clicked() {
                        keep = false;
                    }
                });
            });
            self.open = keep;
            return keep;
        }
        let mut keep = self.open;
        let mut confirm = false;
        let everything = matches!(self.pending, PendingDelete::Everything);
        modal("Confirm", 440.0).show(ctx, |ui| {
            modal_header(
                ui,
                "alert-circle",
                "Please confirm",
                if everything {
                    "Delete everything?"
                } else {
                    "Delete this item?"
                },
                "",
                &mut keep,
            );
            ui.add(
                egui::Label::new(
                    RichText::new(&self.message)
                        .font(FontId::proportional(12.5))
                        .color(text_color()),
                )
                .wrap(),
            );
            ui.add_space(GAP_LG);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if danger_icon_button(
                    ui,
                    "trash",
                    if everything {
                        "Delete everything"
                    } else {
                        "Delete"
                    },
                )
                .clicked()
                {
                    confirm = true;
                }
                if secondary_button(ui, "Cancel").clicked() {
                    keep = false;
                }
            });
        });
        if confirm {
            match &self.pending {
                PendingDelete::Session(id) => {
                    shared.delete_session(id);
                }
                PendingDelete::App {
                    name,
                    exe_path,
                    install_dir,
                } => {
                    shared.delete_app(name, exe_path, install_dir);
                }
                PendingDelete::Everything => {
                    match shared.delete_all_data() {
                        Ok(message) => self.done = Some(message),
                        Err(err) => self.done = Some(format!("Could not delete everything: {err}")),
                    }
                    self.open = true;
                    return true;
                }
            }
            keep = false;
        }
        self.open = keep;
        keep
    }
}

#[cfg(test)]
mod tests {
    use super::{
        delete_all_sessions_confirm, display_name_from_path, filter_recent_apps,
        format_last_played, group_tracked_apps, hidden_apps_note, modal_body_width, parse_local,
        remove_confirm_prompt, session_count, tracked_app_subtitle, update_confirm_message,
        validate_session_edit, SessionEditIssue, TrackedSort,
    };

    #[test]
    fn session_counts_and_remove_prompt_use_clear_plural_copy() {
        assert_eq!(session_count(0), "0 sessions");
        assert_eq!(session_count(1), "1 session");
        assert_eq!(session_count(3), "3 sessions");
        let prompt = remove_confirm_prompt("Hades II");
        assert!(prompt.contains("“Hades II”"), "{prompt}");
        assert!(prompt.contains("not be tracked again"), "{prompt}");
        assert_eq!(
            hidden_apps_note(1),
            "1 installed or running app is left out — it is not a game."
        );
        assert!(hidden_apps_note(2).contains("2 installed or running apps"));
    }

    #[test]
    fn update_confirm_names_the_version_and_warns_about_restart() {
        let text = update_confirm_message("2.7.0-build.125");
        assert!(text.contains("2.7.0-build.125"), "{text}");
        assert!(text.contains("restart"), "{text}");
    }

    #[test]
    fn session_edit_rejects_future_start_and_end_times() {
        let now = parse_local("2026-12-19 12:00").expect("now");
        assert!(
            validate_session_edit("Hades II", "2026-12-19 09:00", "2026-12-19 10:00", now).is_ok()
        );
        assert_eq!(
            validate_session_edit("Hades II", "2026-12-19 11:00", "2026-12-19 13:00", now),
            Err(SessionEditIssue::Future)
        );
        assert_eq!(
            validate_session_edit("Hades II", "2026-12-19 13:00", "2026-12-19 14:00", now),
            Err(SessionEditIssue::Future)
        );
        assert_eq!(
            SessionEditIssue::Future.message(),
            "Start and end cannot be in the future."
        );
    }

    #[test]
    fn session_edit_checks_game_order_and_format_with_clear_messages() {
        let now = parse_local("2026-12-19 12:00").expect("now");
        assert_eq!(
            validate_session_edit("   ", "2026-12-19 09:00", "2026-12-19 10:00", now),
            Err(SessionEditIssue::Game)
        );
        assert_eq!(
            validate_session_edit("Hades II", "2026-12-19 10:00", "2026-12-19 10:00", now),
            Err(SessionEditIssue::Order)
        );
        assert_eq!(
            validate_session_edit("Hades II", "not a time", "2026-12-19 10:00", now),
            Err(SessionEditIssue::Format)
        );
        assert_eq!(SessionEditIssue::Game.message(), "Enter a game name.");
        assert_eq!(
            SessionEditIssue::Order.message(),
            "End must be after start."
        );
        assert_eq!(
            SessionEditIssue::Format.message(),
            "Use YYYY-MM-DD HH:MM for both times."
        );
    }

    #[test]
    fn dialogs_fit_the_window_at_640() {
        for requested in [560.0, 460.0, 440.0, 340.0] {
            let body = modal_body_width(640.0, requested);
            assert!(body >= 340.0, "body {body} too narrow");
            assert!(body + 44.0 <= 640.0 - 24.0 + 0.01);
        }
        let narrow = modal_body_width(500.0, 560.0);
        assert!(narrow + 44.0 <= 500.0 - 24.0 + 0.01);
        assert!(modal_body_width(640.0, 560.0) == 560.0);
    }

    #[test]
    fn a_plain_game_in_a_program_folder_is_offered() {
        let exe = r"C:\Program Files\SomeStudio\SomeGame\SomeGame.exe";
        // The picker and the library scan use the same rule.
        assert_eq!(
            crate::nongames::reason_for_install("SomeGame", "Some Studio", exe),
            None
        );
    }

    #[test]
    fn the_picker_still_refuses_known_non_games() {
        for (name, exe) in [
            ("vlc.exe", r"C:\Program Files\VideoLAN\VLC\vlc.exe"),
            (
                "AvastUI.exe",
                r"C:\Program Files\Avast Software\Avast\AvastUI.exe",
            ),
            (
                "DriverBooster.exe",
                r"C:\Program Files\IObit\Driver Booster\DriverBooster.exe",
            ),
        ] {
            assert!(
                crate::nongames::reason_for_install(name, "", exe).is_some(),
                "{name} must stay out of the picker"
            );
        }
    }

    fn dialog_test_shared() -> std::sync::Arc<crate::shared::Shared> {
        let root = std::env::temp_dir().join(format!("gh-dialog-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        crate::shared::Shared::new(
            crate::config::AppPaths { root: root.clone() },
            crate::config::Config::default(),
            crate::config::GameList::load(root.join("games.json")),
            crate::store::SessionStore::load(root.join("sessions.json")),
        )
    }

    #[test]
    fn whats_new_dialog_fits_the_window_at_640x600_in_dark_and_light() {
        use super::WhatsNewDialog;
        use eframe::egui::{self, pos2, vec2, Rect};

        let notes = crate::whats_new::current_notes(&crate::updater::app_version())
            .expect("real notes from CHANGELOG.md");
        for theme in ["dark", "light"] {
            let ctx = egui::Context::default();
            crate::ui_theme::apply_theme(&ctx, theme, false);
            let mut dialog = WhatsNewDialog::new("2.12.0-build.201", notes.clone());
            let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, 600.0));
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                let out = ctx.run_ui(input, |ui| {
                    dialog.show(ui.ctx());
                });
                out.drop_without_applying_deltas();
            }
            let area = ctx
                .memory(|memory| memory.area_rect(egui::Id::unique(("gh-modal", "What's new"))))
                .expect("what's new dialog area");
            assert!(
                area.left() >= screen.left() - 0.5 && area.right() <= screen.right() + 0.5,
                "{theme}: dialog must stay inside the 640 px width: {area:?}"
            );
            assert!(
                area.top() >= screen.top() - 0.5 && area.bottom() <= screen.bottom() + 0.5,
                "{theme}: dialog must stay inside the 600 px height: {area:?}"
            );
            assert!(
                dialog.open,
                "{theme}: the dialog waits for the user to close it"
            );
        }
    }

    #[test]
    fn escape_and_the_close_button_close_whats_new() {
        use super::{Dialog, WhatsNewDialog};
        use eframe::egui::{self, pos2, vec2, Event, Key, Modifiers, Rect};

        let shared = dialog_test_shared();
        let notes = crate::whats_new::current_notes(&crate::updater::app_version())
            .expect("real notes from CHANGELOG.md");
        let build = "2.12.0-build.201";
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, 600.0));

        // Escape closes the dialog and marks the build as seen.
        let ctx = egui::Context::default();
        crate::ui_theme::apply_theme(&ctx, "dark", false);
        let mut dialog = Dialog::WhatsNew(WhatsNewDialog::new(build, notes.clone()));
        let mut keep = true;
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events: vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| {
            keep = dialog.show(ui.ctx(), &shared);
        });
        out.drop_without_applying_deltas();
        assert!(!keep, "Escape must close the what's-new dialog");
        assert_eq!(dialog.whats_new_closed(), Some(build));

        // The X button in the header takes focus first; Enter activates it and
        // runs the same close action as a click.
        let ctx = egui::Context::default();
        crate::ui_theme::apply_theme(&ctx, "dark", false);
        let mut dialog = Dialog::WhatsNew(WhatsNewDialog::new(build, notes));
        let mut keep = true;
        for events in [
            vec![],
            vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        ] {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| {
                keep = dialog.show(ui.ctx(), &shared);
            });
            out.drop_without_applying_deltas();
        }
        assert!(!keep, "the X button must close the what's-new dialog");
        assert_eq!(dialog.whats_new_closed(), Some(build));
    }

    fn wrapped_story_fixture() -> crate::wrapped_story::WrappedStory {
        use crate::store::Session;
        use crate::timeutil::{format_iso, local_midnight};
        use chrono::NaiveDate;

        let date = NaiveDate::from_ymd_opt(2026, 3, 14).expect("date");
        let start = local_midnight(date).expect("midnight") + chrono::Duration::hours(20);
        let end = start + chrono::Duration::minutes(150);
        let session = Session {
            id: "wrapped-ready-fixture".into(),
            game: "Hades II".into(),
            start: format_iso(start),
            end: format_iso(end),
            duration: 9000,
            deleted: false,
            extra: serde_json::Map::new(),
        };
        crate::wrapped_story::build_story_2026(&[session]).expect("story from one real session")
    }

    #[test]
    fn wrapped_ready_dialog_shows_real_story_values_and_actions() {
        use super::WrappedReadyDialog;

        assert!(
            crate::wrapped_story::build_story_2026(&[]).is_none(),
            "no sessions means no story and no popup"
        );
        let story = wrapped_story_fixture();
        let mut dialog = WrappedReadyDialog::from_story(&story);
        assert_eq!(dialog.year(), 2026);
        let rows = dialog.rows();
        assert!(rows.contains(&(
            "Hours played",
            crate::wrapped_story::hours_label(story.total_seconds)
        )));
        assert!(rows.contains(&("Sessions", "1".to_string())));
        assert!(rows.contains(&("Games", "1".to_string())));
        assert!(rows
            .iter()
            .any(|(label, value)| *label == "Top game" && value.starts_with("Hades II · ")));
        assert!(rows
            .iter()
            .any(|(label, value)| *label == "Player type" && value == "WEEKEND WARRIOR"));

        // Later closes without opening Wrapped.
        dialog.choose_later();
        assert!(!dialog.open);
        assert!(!dialog.open_wrapped(), "Later must not open Wrapped");

        // Open Wrapped closes and asks the app to open the Wrapped screen.
        let mut dialog = WrappedReadyDialog::from_story(&story);
        dialog.choose_open_wrapped();
        assert!(!dialog.open);
        assert!(dialog.open_wrapped(), "Open Wrapped must be reported");
    }

    #[test]
    fn wrapped_ready_dialog_fits_at_640x600_in_dark_and_light() {
        use super::WrappedReadyDialog;
        use eframe::egui::{self, pos2, vec2, Rect};

        let story = wrapped_story_fixture();
        for theme in ["dark", "light"] {
            let ctx = egui::Context::default();
            crate::ui_theme::apply_theme(&ctx, theme, false);
            let mut dialog = WrappedReadyDialog::from_story(&story);
            let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, 600.0));
            for _ in 0..3 {
                let input = egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                };
                let out = ctx.run_ui(input, |ui| {
                    dialog.show(ui.ctx());
                });
                out.drop_without_applying_deltas();
            }
            let area = ctx
                .memory(|memory| memory.area_rect(egui::Id::unique(("gh-modal", "Wrapped ready"))))
                .expect("wrapped ready dialog area");
            assert!(
                area.left() >= screen.left() - 0.5 && area.right() <= screen.right() + 0.5,
                "{theme}: dialog must stay inside the 640 px width: {area:?}"
            );
            assert!(
                area.top() >= screen.top() - 0.5 && area.bottom() <= screen.bottom() + 0.5,
                "{theme}: dialog must stay inside the 600 px height: {area:?}"
            );
            assert!(dialog.open, "{theme}: the dialog waits for the user");
        }
    }

    #[test]
    fn wrapped_ready_escape_and_close_mark_it_dismissed() {
        use super::{Dialog, WrappedReadyDialog};
        use eframe::egui::{self, pos2, vec2, Event, Key, Modifiers, Rect};

        let shared = dialog_test_shared();
        let story = wrapped_story_fixture();
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, 600.0));

        let ctx = egui::Context::default();
        crate::ui_theme::apply_theme(&ctx, "dark", false);
        let mut dialog = Dialog::WrappedReady(WrappedReadyDialog::from_story(&story));
        let mut keep = true;
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events: vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| {
            keep = dialog.show(ui.ctx(), &shared);
        });
        out.drop_without_applying_deltas();
        assert!(!keep, "Escape must close the wrapped-ready popup");
        assert_eq!(
            dialog.wrapped_ready_closed(),
            Some(false),
            "Escape counts as Later, not Open Wrapped"
        );
    }

    #[test]
    fn suggest_dialog_stays_compact_while_typing() {
        use super::{SuggestDialog, SUGGEST_TEXT_ROWS};
        use eframe::egui::{self, pos2, vec2, Rect};

        for screen in [vec2(900.0, 700.0), vec2(640.0, 600.0)] {
            let ctx = egui::Context::default();
            crate::ui_theme::apply_theme(&ctx, "dark", false);
            let mut dialog = SuggestDialog::new(false);
            let texts = [
                String::new(),
                "hello world".to_string(),
                "word ".repeat(100),
                "line\n".repeat(30),
            ];
            let mut sizes = Vec::new();
            for text in texts {
                dialog.text = text;
                for _ in 0..3 {
                    let input = egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), screen)),
                        ..Default::default()
                    };
                    let out = ctx.run_ui(input, |ui| {
                        dialog.show(ui.ctx());
                    });
                    out.drop_without_applying_deltas();
                }
                let area = ctx
                    .memory(|memory| {
                        memory.area_rect(egui::Id::unique(("gh-modal", "Send a suggestion")))
                    })
                    .expect("suggest dialog area");
                let field = dialog.field_rect.expect("text field rect");
                assert!(
                    area.top() <= field.top() && area.bottom() >= field.bottom(),
                    "text field must stay inside the dialog: area {area:?}, field {field:?}"
                );
                assert!(
                    area.height() <= 400.0,
                    "dialog grew to {:.1} px at {screen:?}",
                    area.height()
                );
                sizes.push(field.height());
            }
            let first = sizes[0];
            for height in &sizes {
                assert!(
                    (height - first).abs() <= 1.0,
                    "text box height changed with text: {sizes:?}"
                );
            }
            let mut row = 0.0;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), screen)),
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| {
                let font = eframe::egui::FontId::proportional(13.0);
                row = ui.fonts_mut(|fonts| fonts.row_height(&font))
                    + ui.spacing().extra_text_line_spacing;
            });
            out.drop_without_applying_deltas();
            let expected = row * SUGGEST_TEXT_ROWS as f32 + 20.0;
            assert!(
                (first - expected).abs() <= 4.0,
                "text box is {first:.1} px, expected about {expected:.1} px for five rows"
            );
        }
    }

    #[test]
    fn delete_all_confirm_names_the_app_and_the_real_count() {
        let one = delete_all_sessions_confirm("BatteryHub", 1);
        assert!(one.contains("Delete all 1 session"), "{one}");
        assert!(one.contains("“BatteryHub”"), "{one}");
        assert!(one.contains("undo"), "{one}");
        let many = delete_all_sessions_confirm("BatteryHub", 4);
        assert!(many.contains("Delete all 4 sessions"), "{many}");
        assert!(many.contains("“BatteryHub”"), "{many}");
        assert!(many.contains("Other apps are not touched"), "{many}");
    }

    #[test]
    fn tracked_app_row_shows_session_count_and_total_time() {
        assert_eq!(tracked_app_subtitle(1, 90), "1 session · 1m total");
        assert_eq!(tracked_app_subtitle(3, 4800), "3 sessions · 1h 20m total");
        assert_eq!(tracked_app_subtitle(2, 0), "2 sessions · 0s total");
    }

    fn tracked(
        key: &str,
        name: &str,
        path: &str,
        seconds: i64,
        ignored: bool,
        allowed: bool,
        last: Option<&str>,
    ) -> crate::shared::TrackedApp {
        crate::shared::TrackedApp {
            key: key.into(),
            name: name.into(),
            exe_path: path.into(),
            install_dir: String::new(),
            exe_key: String::new(),
            sessions: 1,
            total_seconds: seconds,
            ignored,
            allowed,
            last_played: last.map(str::to_string),
            matched_rule: None,
        }
    }

    #[test]
    fn tracked_apps_split_into_three_groups_and_filter_by_name_or_path() {
        let apps = vec![
            tracked(
                "g1",
                "Elden Ring",
                r"D:\Games\Elden Ring\eldenring.exe",
                9000,
                false,
                true,
                Some("2026-12-21T20:00:00Z"),
            ),
            tracked(
                "g2",
                "Hades II",
                r"D:\Games\Hades II\hades2.exe",
                7200,
                false,
                true,
                Some("2026-12-22T10:00:00Z"),
            ),
            tracked(
                "n1",
                "BatteryHub",
                r"C:\Apps\BatteryHub\BatteryHub.exe",
                3600,
                true,
                false,
                Some("2026-12-20T10:00:00Z"),
            ),
            tracked(
                "u1",
                "OpenCode",
                r"C:\Apps\OpenCode\opencode.exe",
                5000,
                false,
                false,
                None,
            ),
            tracked(
                "u2",
                "SomeTool",
                r"C:\Apps\SomeTool\tool.exe",
                100,
                false,
                false,
                Some("2026-12-19T10:00:00Z"),
            ),
        ];
        let groups = group_tracked_apps(&apps, "", TrackedSort::Time);
        assert_eq!(groups.total(), 5);
        assert_eq!(
            groups
                .games
                .iter()
                .map(|a| a.key.as_str())
                .collect::<Vec<_>>(),
            vec!["g1", "g2"]
        );
        assert_eq!(
            groups
                .not_a_game
                .iter()
                .map(|a| a.key.as_str())
                .collect::<Vec<_>>(),
            vec!["n1"]
        );
        assert_eq!(
            groups
                .never_answered
                .iter()
                .map(|a| a.key.as_str())
                .collect::<Vec<_>>(),
            vec!["u1", "u2"]
        );

        // Search reaches both the app name and the exe path, case-insensitively.
        let by_name = group_tracked_apps(&apps, "battery", TrackedSort::Time);
        assert_eq!(by_name.total(), 1);
        assert_eq!(by_name.not_a_game[0].key, "n1");
        let by_path = group_tracked_apps(&apps, r"D:\GAMES\hades", TrackedSort::Time);
        assert_eq!(by_path.total(), 1);
        assert_eq!(by_path.games[0].key, "g2");
        assert_eq!(
            group_tracked_apps(&apps, "nothing-here", TrackedSort::Time).total(),
            0
        );

        // Name sort is A to Z inside each group.
        let by_name_sort = group_tracked_apps(&apps, "", TrackedSort::Name);
        assert_eq!(
            by_name_sort
                .games
                .iter()
                .map(|a| a.key.as_str())
                .collect::<Vec<_>>(),
            vec!["g1", "g2"]
        );
        assert_eq!(
            by_name_sort
                .never_answered
                .iter()
                .map(|a| a.key.as_str())
                .collect::<Vec<_>>(),
            vec!["u1", "u2"]
        );

        // Last played sort is newest first, and Never comes last.
        let by_last = group_tracked_apps(&apps, "", TrackedSort::LastPlayed);
        assert_eq!(by_last.games[0].key, "g2");
        assert_eq!(by_last.games[1].key, "g1");
        assert_eq!(by_last.never_answered[0].key, "u2");
        assert_eq!(by_last.never_answered[1].key, "u1");
    }

    #[test]
    fn last_played_date_is_plain_or_never() {
        assert_eq!(format_last_played(None), "Never");
        let shown = format_last_played(Some("2026-12-20T10:00:00Z"));
        assert!(shown.starts_with("2026-12-2"), "{shown}");
        assert_eq!(shown.len(), 10, "{shown}");
        assert_eq!(format_last_played(Some("not a date")), "Never");
    }

    #[test]
    fn recent_apps_filter_by_name_and_path_and_sort_by_name() {
        let apps = vec![
            crate::shared::RecentApp {
                name: "Zed".into(),
                exe_path: r"C:\Apps\Zed\zed.exe".into(),
                install_dir: r"C:\Apps\Zed".into(),
            },
            crate::shared::RecentApp {
                name: "BatteryHub".into(),
                exe_path: r"C:\Apps\BatteryHub\BatteryHub.exe".into(),
                install_dir: r"C:\Apps\BatteryHub".into(),
            },
            crate::shared::RecentApp {
                name: "Alpha".into(),
                exe_path: r"D:\Games\Alpha\alpha.exe".into(),
                install_dir: r"D:\Games\Alpha".into(),
            },
        ];
        let all = filter_recent_apps(&apps, "");
        assert_eq!(
            all.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            vec!["Alpha", "BatteryHub", "Zed"]
        );
        let found = filter_recent_apps(&apps, "zed.exe");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Zed");
        assert!(filter_recent_apps(&apps, "missing").is_empty());
    }

    #[test]
    fn pasted_exe_path_gives_a_clear_game_name() {
        assert_eq!(
            display_name_from_path(r"C:\Games\Elden Ring\eldenring.exe"),
            "Eldenring"
        );
        assert_eq!(
            display_name_from_path(r"C:\Apps\BatteryHub\BatteryHub.exe"),
            "BatteryHub"
        );
        assert_eq!(
            display_name_from_path(r"D:\Games\MyGame\MyGame.EXE"),
            "MyGame"
        );
        assert_eq!(display_name_from_path(r"C:\Games\Plain Name"), "Plain Name");
        assert_eq!(display_name_from_path("   "), "");
    }

    #[test]
    fn review_dialog_starts_with_the_saved_local_times_but_pending_has_none() {
        let mut session = crate::store::Session {
            id: "s1".into(),
            game: "Elden Ring".into(),
            start: "2026-12-20T10:00:00Z".into(),
            end: "2026-12-20T11:30:00Z".into(),
            duration: 5400,
            deleted: false,
            extra: serde_json::Map::new(),
        };
        session.extra.insert(
            "exePath".into(),
            serde_json::json!(r"D:\Games\Elden Ring\eldenring.exe"),
        );
        let dialog = super::ReviewDialog::for_session(&session);
        assert!(dialog.pending.is_none());
        assert_eq!(
            super::parse_local(&dialog.start),
            crate::timeutil::parse_iso(&session.start)
        );
        assert_eq!(
            super::parse_local(&dialog.end),
            crate::timeutil::parse_iso(&session.end)
        );
        assert!(
            dialog.start.len() == 16,
            "YYYY-MM-DD HH:MM, got {:?}",
            dialog.start
        );

        let question = crate::shared::UnknownAppQuestion {
            key: "auto:q".into(),
            name: "BatteryHub".into(),
            exe_path: r"C:\Apps\BatteryHub\BatteryHub.exe".into(),
            install_dir: r"C:\Apps\BatteryHub".into(),
            session,
        };
        let pending = super::ReviewDialog::for_unknown(question);
        assert!(pending.start.is_empty());
        assert!(pending.end.is_empty());
    }
}
