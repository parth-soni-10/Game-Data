use super::*;

/// One left bar, one content width, one column rhythm.
pub(super) const SIDEBAR_W: f32 = 224.0;

pub(super) const PAGE_PAD: f32 = GAP_XL;

pub(super) const TILE_NAME_H: f32 = 20.0;

// ------------------------------------------------------------------- drawing

/// The reference dashboard sits on a calm, neutral background. Keep the hook
/// so every screen has one shell, but leave the background clean (no grid).
pub(super) fn paint_grid(_ui: &Ui) {}

/// The page width inside the sidebar. The scroll clip is wider than this, so
/// every screen uses the window width, not `available_width`.
pub(super) fn page_content_width(screen_width: f32) -> f32 {
    (screen_width - SIDEBAR_W - PAGE_PAD * 2.0).max(320.0)
}

/// "1 SESSION", "2 SESSIONS": a count and its noun, singular at one.
pub(super) fn count_label(count: usize, singular: &str, plural: &str) -> String {
    if count == 1 {
        format!("1 {singular}")
    } else {
        format!("{count} {plural}")
    }
}

/// Shrink a poster title until it fits. It never cuts the title.
pub(super) fn poster_title_font(ui: &Ui, text: &str, width: f32) -> FontId {
    let mut size = 12.5_f32;
    while size > 9.5 {
        let font = display_font(size);
        let text_w = ui
            .painter()
            .layout_no_wrap(text.to_string(), font.clone(), text_color())
            .size()
            .x;
        if text_w <= width {
            return font;
        }
        size -= 0.5;
    }
    display_font(9.5)
}

/// Screen title on the left. One width, so a long subtitle cannot push the
/// controls off the row.
pub(super) fn title_block(ui: &mut Ui, eyebrow: &str, title: &str, subtitle: &str) {
    ui.vertical(|ui| {
        ui.set_max_width(560.0_f32.min(ui.available_width()));
        ui.label(
            RichText::new(eyebrow)
                .font(mono_medium(8.0))
                .color(accent()),
        );
        ui.add_space(GAP_XS);
        ui.label(
            RichText::new(title)
                .font(display_font(26.0))
                .color(text_color()),
        );
        ui.add_space(GAP_XS);
        ui.add(
            egui::Label::new(
                RichText::new(subtitle)
                    .font(FontId::proportional(11.0))
                    .color(muted_color()),
            )
            .wrap(),
        );
    });
}

/// The shown period with previous and next chevrons, all in one bordered
/// control. Returns `(previous clicked, next clicked)`.
pub(super) fn period_navigator(ui: &mut Ui, label: &str) -> (bool, bool) {
    let width = 208.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, CONTROL_H), Sense::hover());
    let button = CONTROL_H - 6.0;
    let prev_rect = Rect::from_min_size(rect.left_top() + Vec2::splat(3.0), Vec2::splat(button));
    let next_rect = Rect::from_min_size(
        egui::pos2(rect.right() - 3.0 - button, rect.top() + 3.0),
        Vec2::splat(button),
    );
    let prev = ui.interact(prev_rect, ui.scope_id().with("period-prev"), Sense::click());
    let next = ui.interact(next_rect, ui.scope_id().with("period-next"), Sense::click());
    prev.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Previous period")
    });
    next.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Next period")
    });
    let prev_key = crate::ui_theme::activated(ui, &prev);
    let next_key = crate::ui_theme::activated(ui, &next);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        painter.rect(
            rect,
            crate::ui_theme::PILL,
            panel(),
            Stroke::new(1.0_f32, line()),
            StrokeKind::Inside,
        );
        for (response, hit_rect, icon_name) in [
            (&prev, prev_rect, "chevron-left"),
            (&next, next_rect, "chevron-right"),
        ] {
            let active = response.hovered() || response.has_focus();
            if active {
                painter.rect_filled(
                    hit_rect,
                    hit_rect.width() * 0.5,
                    crate::ui_theme::hover_bg(),
                );
            }
            let icon_rect = Rect::from_center_size(hit_rect.center(), Vec2::splat(15.0));
            paint_icon(
                ui,
                icon_rect,
                icon_name,
                if active { text_color() } else { muted_color() },
            );
            if response.has_focus() {
                painter.rect_stroke(
                    hit_rect,
                    hit_rect.width() * 0.5,
                    Stroke::new(1.3_f32, accent()),
                    StrokeKind::Inside,
                );
            }
        }
        let font = display_font(11.5);
        let text = fit_text(ui, label, &font, width - button * 2.0 - 16.0);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            font,
            text_color(),
        );
    }
    (prev.clicked() || prev_key, next.clicked() || next_key)
}

pub(super) fn poster_height(width: f32) -> f32 {
    (width * 4.0 / 3.0).round()
}

pub(super) fn nav_item(ui: &mut Ui, label: &str, icon_name: &str, active: bool) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 38.0), Sense::click());
    let pressed = response.clicked() || crate::ui_theme::activated(ui, &response);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, label)
    });
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if active {
            painter.rect(
                rect,
                10.0,
                panel(),
                Stroke::new(1.0_f32, line()),
                StrokeKind::Inside,
            );
        } else if response.hovered() {
            painter.rect_filled(rect, 10.0, with_alpha(panel_soft(), 190));
        }
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                10.0,
                Stroke::new(1.4_f32, accent()),
                StrokeKind::Inside,
            );
        }
        let icon_rect = Rect::from_center_size(
            egui::pos2(rect.left() + 22.0, rect.center().y),
            Vec2::splat(17.0),
        );
        paint_icon(
            ui,
            icon_rect,
            icon_name,
            if active { text_color() } else { muted_color() },
        );
        painter.text(
            egui::pos2(rect.left() + 40.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            display_font(12.5),
            if active { text_color() } else { muted_color() },
        );
    }
    pressed
}

/// Seven-day mini chart for the sidebar card. Every day has a slot and a
/// weekday letter, so the week reads as a chart even when only one day has
/// play time. The busiest day gets a value label.
pub(super) fn mini_bars(ui: &mut Ui, buckets: &[Bucket]) {
    const LABEL_H: f32 = 14.0;
    const TOP_H: f32 = 12.0;
    let height = 62.0;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let count = buckets.len().max(1);
    let max = buckets
        .iter()
        .map(|bucket| bucket.seconds)
        .max()
        .unwrap_or(0);
    let scale_max = nice_axis_max(max).max(1) as f32;
    let chart_top = rect.top() + TOP_H;
    let chart_bottom = rect.bottom() - LABEL_H;
    let chart_h = (chart_bottom - chart_top).max(6.0);
    let slot = rect.width() / count as f32;
    let today = local_date(utcnow());
    let painter = ui.painter();
    painter.line_segment(
        [
            egui::pos2(rect.left(), chart_bottom),
            egui::pos2(rect.right(), chart_bottom),
        ],
        Stroke::new(1.0_f32, with_alpha(line(), 190)),
    );
    let peak_index = buckets
        .iter()
        .enumerate()
        .filter(|(_, bucket)| bucket.seconds > 0)
        .max_by_key(|(_, bucket)| bucket.seconds)
        .map(|(index, _)| index);
    let mut hover_text = String::new();
    if let Some(pointer) = response.hover_pos() {
        if rect.contains(pointer) {
            let index = (((pointer.x - rect.left()) / slot).floor() as usize).min(count - 1);
            if let Some(bucket) = buckets.get(index) {
                hover_text = format!(
                    "{} · {}",
                    bucket.label,
                    crate::format::fmt_duration(bucket.seconds, false)
                );
            }
        }
    }
    for (index, bucket) in buckets.iter().enumerate() {
        let center_x = rect.left() + slot * (index as f32 + 0.5);
        let bar_w = (slot * 0.46).clamp(4.0, 10.0);
        if bucket.seconds > 0 {
            let ratio = (bucket.seconds as f32 / scale_max).clamp(0.0, 1.0);
            let bar_h = (ratio * (chart_h - 2.0)).max(3.0);
            let bar = Rect::from_min_max(
                egui::pos2(center_x - bar_w / 2.0, chart_bottom - bar_h),
                egui::pos2(center_x + bar_w / 2.0, chart_bottom),
            );
            let color = if Some(index) == peak_index || bucket.day == today {
                accent()
            } else {
                with_alpha(accent(), if crate::ui_theme::is_light() { 115 } else { 95 })
            };
            painter.rect_filled(bar, 2.5, color);
            if Some(index) == peak_index {
                let label = crate::format::fmt_duration(bucket.seconds, false);
                let font = mono_semibold(7.5);
                let text_w = ui
                    .painter()
                    .layout_no_wrap(label.clone(), font.clone(), accent())
                    .size()
                    .x;
                let x = center_x.clamp(rect.left() + text_w / 2.0, rect.right() - text_w / 2.0);
                painter.text(
                    egui::pos2(x, rect.top() + 5.0),
                    Align2::CENTER_CENTER,
                    label,
                    font,
                    accent(),
                );
            }
        } else {
            painter.rect_filled(
                Rect::from_min_max(
                    egui::pos2(center_x - bar_w / 2.0, chart_bottom - 2.0),
                    egui::pos2(center_x + bar_w / 2.0, chart_bottom),
                ),
                1.0,
                with_alpha(line(), 170),
            );
        }
        let letter = bucket.label.chars().next().unwrap_or('·').to_string();
        let is_today = bucket.day == today;
        painter.text(
            egui::pos2(center_x, chart_bottom + LABEL_H / 2.0 + 1.0),
            Align2::CENTER_CENTER,
            letter,
            if is_today {
                mono_semibold(8.0)
            } else {
                mono_medium(8.0)
            },
            if is_today {
                text_color()
            } else if bucket.seconds > 0 {
                muted_color()
            } else {
                faint_color()
            },
        );
    }
    if !hover_text.is_empty() {
        let _ = response.on_hover_text(hover_text);
    }
}

/// Minimum round ceiling for a time axis: 5 seconds, 1 minute or 1 hour.
pub(super) fn nice_axis_max(max_seconds: i64) -> i64 {
    if max_seconds <= 0 {
        60
    } else if max_seconds <= 60 {
        ((max_seconds + 4) / 5) * 5
    } else if max_seconds <= 3600 {
        ((max_seconds + 59) / 60) * 60
    } else {
        ((max_seconds + 3599) / 3600) * 3600
    }
}

/// One of five equal stat cards: fixed height, label at the top, value in the
/// middle and its note on the same baseline in every card.
#[allow(clippy::too_many_arguments)]
pub(super) fn stat_card(
    ui: &mut Ui,
    width: f32,
    height: f32,
    icon_name: &str,
    label: &str,
    value: &str,
    note: &str,
) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let spoken = if note.is_empty() {
        format!("{label}: {value}")
    } else {
        format!("{label}: {value}. {note}")
    };
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), spoken.clone())
    });
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    painter.rect(
        rect,
        crate::ui_theme::CARD_RADIUS,
        panel(),
        Stroke::new(1.0_f32, line()),
        StrokeKind::Inside,
    );
    let pad = 14.0;
    let tile = Rect::from_min_size(rect.left_top() + Vec2::splat(pad), Vec2::splat(28.0));
    painter.rect(
        tile,
        9.0,
        panel_soft(),
        Stroke::new(1.0_f32, with_alpha(line(), 190)),
        StrokeKind::Inside,
    );
    paint_icon(
        ui,
        Rect::from_center_size(tile.center(), Vec2::splat(16.0)),
        icon_name,
        muted_color(),
    );
    let label_left = tile.right() + 9.0;
    let label_w = (rect.right() - pad - label_left).max(20.0);
    let label_font = mono_medium(8.0);
    let label_text = fit_text(ui, &label.to_uppercase(), &label_font, label_w);
    painter.text(
        egui::pos2(label_left, tile.center().y),
        Align2::LEFT_CENTER,
        label_text,
        label_font,
        muted_color(),
    );
    let value_font = display_font(24.0);
    painter.text(
        egui::pos2(rect.left() + pad, rect.top() + height * 0.64),
        Align2::LEFT_CENTER,
        value,
        value_font,
        text_color(),
    );
    let note_font = FontId::proportional(9.5);
    let note_text = if note.is_empty() {
        " ".to_string()
    } else {
        fit_text(ui, note, &note_font, (width - pad * 2.0).max(30.0))
    };
    painter.text(
        egui::pos2(rect.left() + pad, rect.bottom() - 13.0),
        Align2::LEFT_CENTER,
        note_text,
        note_font,
        faint_color(),
    );
}

/// Play-time rhythm chart: labelled axes, full bucket names, value labels and
/// a hover readout. Works for a 7-day week, a 31-day month or 12 months.
pub(super) fn rhythm_chart(ui: &mut Ui, buckets: &[Bucket], busiest: Option<(usize, i64)>) {
    let height = 212.0;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let count = buckets.len().max(1);
    let raw_max = buckets
        .iter()
        .map(|bucket| bucket.seconds)
        .max()
        .unwrap_or(0);
    let axis_max = nice_axis_max(raw_max).max(1);
    let plot = Rect::from_min_max(
        egui::pos2(rect.left() + 54.0, rect.top() + 24.0),
        egui::pos2(rect.right() - 8.0, rect.bottom() - 28.0),
    );
    let plot_w = plot.width().max(40.0);
    let plot_h = plot.height().max(30.0);
    let slot = plot_w / count as f32;
    let busiest_index = busiest.map(|(index, _)| index);
    let today = local_date(utcnow());
    let pointer = response.hover_pos().filter(|pos| rect.contains(*pos));
    let hovered = pointer.map(|pos| {
        (((pos.x - plot.left()) / slot).floor() as isize).clamp(0, count as isize - 1) as usize
    });
    let painter = ui.painter();

    for (tick, fraction) in [(0.0_f32, 0.0_f32), (0.5, 0.5), (1.0, 1.0)] {
        let y = plot.bottom() - fraction * plot_h;
        let stroke = if tick == 0.0 {
            Stroke::new(1.0_f32, with_alpha(line(), 230))
        } else {
            Stroke::new(1.0_f32, with_alpha(line(), 145))
        };
        painter.line_segment(
            [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
            stroke,
        );
        let tick_value = (axis_max as f32 * tick).round() as i64;
        painter.text(
            egui::pos2(plot.left() - 10.0, y),
            Align2::RIGHT_CENTER,
            crate::format::fmt_duration(tick_value, false),
            mono_medium(8.5),
            muted_color(),
        );
    }

    let show_every_label = count <= 12;
    let label_step = if count <= 12 { 1 } else { 5 };
    for (index, bucket) in buckets.iter().enumerate() {
        let center_x = plot.left() + slot * (index as f32 + 0.5);
        let bar_w = (slot * 0.56).clamp(3.0, 28.0);
        let is_busiest = busiest_index == Some(index);
        let is_hovered = hovered == Some(index);
        let is_today = bucket.day == today;
        if is_hovered {
            let band = Rect::from_min_max(
                egui::pos2(plot.left() + slot * index as f32, plot.top() - 4.0),
                egui::pos2(plot.left() + slot * (index as f32 + 1.0), plot.bottom()),
            );
            painter.rect_filled(band, 4.0, with_alpha(line(), 55));
        }
        if bucket.seconds > 0 {
            let ratio = (bucket.seconds as f32 / axis_max as f32).clamp(0.0, 1.0);
            let bar_h = (ratio * plot_h).max(3.0);
            let bar = Rect::from_min_max(
                egui::pos2(center_x - bar_w / 2.0, plot.bottom() - bar_h),
                egui::pos2(center_x + bar_w / 2.0, plot.bottom()),
            );
            let color = if is_busiest || is_hovered {
                accent()
            } else {
                with_alpha(
                    accent(),
                    if crate::ui_theme::is_light() {
                        125
                    } else {
                        105
                    },
                )
            };
            painter.rect_filled(bar, 3.0, color);
            if show_every_label || is_busiest || is_hovered {
                let label = crate::format::fmt_duration(bucket.seconds, false);
                let font = mono_semibold(8.5);
                let text_w = ui
                    .painter()
                    .layout_no_wrap(label.clone(), font.clone(), accent())
                    .size()
                    .x;
                let x = center_x.clamp(plot.left() + text_w / 2.0, plot.right() - text_w / 2.0);
                painter.text(
                    egui::pos2(x, (plot.bottom() - bar_h - 9.0).max(rect.top() + 8.0)),
                    Align2::CENTER_CENTER,
                    label,
                    font,
                    if is_busiest || is_hovered {
                        accent()
                    } else {
                        muted_color()
                    },
                );
            }
        } else {
            painter.rect_filled(
                Rect::from_min_max(
                    egui::pos2(center_x - bar_w / 2.0, plot.bottom() - 2.0),
                    egui::pos2(center_x + bar_w / 2.0, plot.bottom()),
                ),
                1.0,
                with_alpha(line(), 190),
            );
        }

        let show_label = show_every_label
            || index == 0
            || index + 1 == count
            || index % label_step == 0
            || is_busiest
            || is_hovered
            || is_today;
        if show_label {
            let label = if count <= 12 {
                bucket.label.clone()
            } else {
                truncate(&bucket.label, 3)
            };
            let font = if is_busiest || is_today {
                mono_semibold(9.0)
            } else {
                mono_medium(9.0)
            };
            let color = if is_busiest || is_hovered {
                accent()
            } else if is_today {
                text_color()
            } else {
                muted_color()
            };
            painter.text(
                egui::pos2(center_x, plot.bottom() + 15.0),
                Align2::CENTER_CENTER,
                label,
                font,
                color,
            );
            if is_today {
                painter.circle_filled(egui::pos2(center_x, plot.bottom() + 26.0), 2.0, accent());
            }
        }
    }

    if let Some(index) = hovered {
        if let Some(bucket) = buckets.get(index) {
            let _ = response.on_hover_text(format!(
                "{} · {}",
                bucket.label,
                crate::format::fmt_duration(bucket.seconds, true)
            ));
        }
    }
}

/// One line with a label at the left edge and a value whose right edge is the
/// same right edge as every card above and below it.
#[allow(clippy::too_many_arguments)]
pub(super) fn kv_row(
    ui: &mut Ui,
    height: f32,
    left: &str,
    left_font: FontId,
    left_color: Color32,
    right: &str,
    right_font: FontId,
    right_color: Color32,
) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let right_w = ui
        .painter()
        .layout_no_wrap(right.to_string(), right_font.clone(), right_color)
        .size()
        .x;
    let left_text = fit_text(ui, left, &left_font, (width - right_w - GAP_MD).max(24.0));
    ui.painter().text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        left_text,
        left_font,
        left_color,
    );
    ui.painter().text(
        rect.right_center(),
        Align2::RIGHT_CENTER,
        right,
        right_font,
        right_color,
    );
}

/// Shortens text with an ellipsis until it fits in `max_width`.
pub(super) fn fit_text(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> String {
    let painter = ui.painter();
    if painter
        .layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x
        <= max_width
    {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut next = out.clone();
        next.push(ch);
        let width = painter
            .layout_no_wrap(format!("{next}…"), font.clone(), Color32::WHITE)
            .size()
            .x;
        if width > max_width {
            break;
        }
        out = next;
    }
    format!("{}…", out.trim_end())
}

pub(super) fn empty_state(ui: &mut Ui, icon_name: &str, heading: &str, note: &str) {
    soft_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical_centered(|ui| {
            ui.add_space(GAP_LG);
            let (tile, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
            ui.painter().rect(
                tile,
                12.0,
                panel(),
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
            ui.label(
                RichText::new(heading)
                    .font(display_font(15.0))
                    .color(text_color()),
            );
            ui.add_space(GAP_XS);
            ui.label(
                RichText::new(note)
                    .font(FontId::proportional(10.5))
                    .color(muted_color()),
            );
            ui.add_space(GAP_LG);
        });
    });
}
