use super::*;

/// One left bar, one content width, one column rhythm.
pub(super) const SIDEBAR_W: f32 = 240.0;

pub(super) const PAGE_PAD: f32 = GAP_XL;

pub(super) const TILE_NAME_H: f32 = 20.0;

// ------------------------------------------------------------------- drawing

/// The reference dashboard sits on a quiet background with a soft dot grid
/// and two gentle corner glows. Painted once per frame behind the page content
/// in the current theme's palette.
pub(super) fn paint_grid(ui: &Ui) {
    let rect = ui.max_rect();
    if rect.width() < 80.0 || rect.height() < 80.0 {
        return;
    }
    let painter = ui.painter();
    let light = crate::ui_theme::is_light();
    let (glow_a, glow_b, dot) = if light {
        (
            Color32::from_rgba_unmultiplied(139, 148, 244, 16),
            Color32::from_rgba_unmultiplied(244, 178, 138, 18),
            Color32::from_rgba_unmultiplied(34, 38, 64, 18),
        )
    } else {
        (
            Color32::from_rgba_unmultiplied(233, 178, 93, 9),
            Color32::from_rgba_unmultiplied(233, 178, 93, 8),
            Color32::from_rgba_unmultiplied(255, 255, 255, 12),
        )
    };
    painter.circle_filled(
        egui::pos2(rect.left() + rect.width() * 0.05, rect.bottom() - 40.0),
        rect.width().max(320.0) * 0.34,
        glow_a,
    );
    painter.circle_filled(
        egui::pos2(rect.right() - 24.0, rect.top() + 24.0),
        rect.width().max(320.0) * 0.3,
        glow_b,
    );
    let step = 24.0;
    let radius = if light { 0.9 } else { 0.8 };
    let mut y = rect.top() + 12.0;
    while y < rect.bottom() {
        let mut x = rect.left() + 12.0;
        while x < rect.right() {
            painter.circle_filled(egui::pos2(x, y), radius, dot);
            x += step;
        }
        y += step;
    }
}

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
    display_font(10.0)
}

/// Screen title on the left. One width, so a long subtitle cannot push the
/// controls off the row.
pub(super) fn title_block(ui: &mut Ui, eyebrow: &str, title: &str, subtitle: &str) {
    ui.vertical(|ui| {
        ui.set_max_width(620.0_f32.min(ui.available_width()));
        ui.label(
            RichText::new(eyebrow)
                .font(mono_medium(10.0))
                .color(accent()),
        );
        ui.add_space(GAP_XS + 1.0);
        ui.label(
            RichText::new(title)
                .font(display_font(27.0))
                .color(text_color()),
        );
        ui.add_space(GAP_XS);
        ui.add(
            egui::Label::new(
                RichText::new(subtitle)
                    .font(FontId::proportional(11.5))
                    .color(muted_color()),
            )
            .wrap(),
        );
    });
}

/// The shown period with previous and next chevrons, all in one bordered
/// control. Returns `(previous clicked, next clicked)`.
pub(super) fn period_navigator(ui: &mut Ui, label: &str) -> (bool, bool) {
    let width = 180.0;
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

/// One sidebar row: icon, label and an optional right-aligned count. The
/// active row sits on a raised rounded card with a hairline border.
pub(super) fn nav_item_count(
    ui: &mut Ui,
    label: &str,
    icon_name: &str,
    active: bool,
    count: Option<String>,
) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::click());
    let pressed = response.clicked() || crate::ui_theme::activated(ui, &response);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, label)
    });
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if active {
            painter.rect(
                rect,
                crate::ui_theme::RADIUS,
                panel(),
                Stroke::new(1.0_f32, line()),
                StrokeKind::Inside,
            );
        } else if response.hovered() {
            painter.rect_filled(rect, crate::ui_theme::RADIUS, with_alpha(panel_soft(), 200));
        }
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                crate::ui_theme::RADIUS,
                Stroke::new(1.4_f32, accent()),
                StrokeKind::Inside,
            );
        }
        let icon_rect = Rect::from_center_size(
            egui::pos2(rect.left() + 20.0, rect.center().y),
            Vec2::splat(16.0),
        );
        paint_icon(
            ui,
            icon_rect,
            icon_name,
            if active { accent() } else { muted_color() },
        );
        painter.text(
            egui::pos2(rect.left() + 37.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::new(12.0, egui::FontFamily::Proportional),
            if active { text_color() } else { muted_color() },
        );
        if let Some(count) = count {
            painter.text(
                egui::pos2(rect.right() - 10.0, rect.center().y),
                Align2::RIGHT_CENTER,
                count,
                mono_medium(10.0),
                faint_color(),
            );
        }
    }
    pressed
}

/// Progress toward the daily goal: fill fraction (0..1), short note and
/// whether today's goal is met. A goal of zero means the feature is off.
pub(super) fn daily_goal_status(seconds: i64, goal_minutes: u64) -> (f32, String, bool) {
    let goal_seconds = goal_minutes.min(1440) as i64 * 60;
    if goal_seconds <= 0 {
        return (0.0, String::new(), false);
    }
    let played = seconds.max(0);
    if played >= goal_seconds {
        return (1.0, "Goal met".into(), true);
    }
    let pct = (played as f32 / goal_seconds as f32).clamp(0.0, 1.0);
    let left_minutes = (goal_seconds - played + 59) / 60;
    (
        pct,
        format!("{} left", fmt_duration(left_minutes * 60, false)),
        false,
    )
}

/// Thin horizontal progress bar used by the daily goal on Home and Settings.
pub(super) fn goal_progress_bar(ui: &mut Ui, pct: f32, met: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(rect, 3.0, with_alpha(line(), 150));
    if pct > 0.0 {
        let width = (rect.width() * pct.clamp(0.0, 1.0))
            .max(4.0)
            .min(rect.width());
        let fill = Rect::from_min_size(rect.min, Vec2::new(width, rect.height()));
        ui.painter()
            .rect_filled(fill, 3.0, if met { accent() } else { accent_fill() });
    }
}

/// Seven-day mini chart for the sidebar card. Every day has a slot and a
/// weekday letter, so the week reads as a chart even when only one day has
/// play time. The busiest day gets a value label.
pub(super) fn mini_bars_summary(buckets: &[Bucket]) -> String {
    let total = buckets
        .iter()
        .map(|bucket| bucket.seconds.max(0))
        .sum::<i64>();
    let peak = buckets
        .iter()
        .filter(|bucket| bucket.seconds > 0)
        .max_by_key(|bucket| bucket.seconds);
    match peak {
        Some(bucket) => format!(
            "This week's play time. Busiest {} with {}. Total {}.",
            bucket.label,
            crate::format::fmt_duration(bucket.seconds, true),
            crate::format::fmt_duration(total, true)
        ),
        None => "This week's play time. No sessions yet.".into(),
    }
}

pub(super) fn mini_bars(ui: &mut Ui, buckets: &[Bucket]) {
    const LABEL_H: f32 = 14.0;
    const TOP_H: f32 = 12.0;
    let height = 62.0;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let summary = mini_bars_summary(buckets);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, ui.is_enabled(), &summary));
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
                let font = mono_semibold(10.0);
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
                mono_semibold(10.0)
            } else {
                mono_medium(10.0)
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
/// Ranked horizontal bars (label left, value right, thin track below), for
/// top games and ranked shares. Fractions are 0..1 of the widest row.
#[allow(clippy::too_many_arguments)]
pub(super) fn ranked_row(
    ui: &mut Ui,
    label: &str,
    value: &str,
    fraction: f32,
    strong: bool,
    meta: &str,
) {
    let width = ui.available_width();
    let row_h = if meta.is_empty() { 40.0 } else { 46.0 };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, row_h), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    let label_font = FontId::new(11.5, egui::FontFamily::Proportional);
    let value_font = mono_medium(10.0);
    let value_w = painter
        .layout_no_wrap(value.to_string(), value_font.clone(), text_color())
        .size()
        .x;
    let label_text = fit_text(ui, label, &label_font, (width - value_w - GAP_MD).max(30.0));
    painter.text(
        egui::pos2(rect.left(), rect.top() + 11.0),
        Align2::LEFT_CENTER,
        label_text,
        label_font,
        text_color(),
    );
    painter.text(
        egui::pos2(rect.right(), rect.top() + 11.0),
        Align2::RIGHT_CENTER,
        value,
        value_font,
        muted_color(),
    );
    let track = Rect::from_min_max(
        egui::pos2(rect.left(), rect.top() + 26.0),
        egui::pos2(rect.right(), rect.top() + 31.0),
    );
    painter.rect_filled(track, 2.5, panel_soft());
    let fill_w = (track.width() * fraction.clamp(0.0, 1.0)).max(3.0);
    let fill = Rect::from_min_max(track.min, egui::pos2(track.left() + fill_w, track.bottom()));
    let color = if strong {
        accent()
    } else {
        with_alpha(
            accent(),
            if crate::ui_theme::is_light() {
                125
            } else {
                150
            },
        )
    };
    painter.rect_filled(fill, 2.5, color);
    if !meta.is_empty() {
        painter.text(
            egui::pos2(rect.left(), rect.top() + 40.0),
            Align2::LEFT_CENTER,
            meta,
            FontId::new(10.0, egui::FontFamily::Proportional),
            faint_color(),
        );
    }
}

/// Play-time rhythm chart: a smooth area/line chart over the period buckets,
/// with a gradient fill, a dashed marker on the peak, a dot on today and a
/// hover tooltip card that follows the pointer.
pub(super) fn rhythm_summary(buckets: &[Bucket], busiest: Option<(usize, i64)>) -> String {
    let total = buckets
        .iter()
        .map(|bucket| bucket.seconds.max(0))
        .sum::<i64>();
    match busiest.and_then(|(index, seconds)| buckets.get(index).map(|bucket| (bucket, seconds))) {
        Some((bucket, seconds)) => format!(
            "Play time rhythm. Peak {} with {}. Total {}.",
            bucket.label,
            crate::format::fmt_duration(seconds, true),
            crate::format::fmt_duration(total, true)
        ),
        None => "Play time rhythm. No play time in this period.".into(),
    }
}

pub(super) fn rhythm_chart(ui: &mut Ui, buckets: &[Bucket], busiest: Option<(usize, i64)>) {
    let height = 232.0;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let summary = rhythm_summary(buckets, busiest);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, ui.is_enabled(), &summary));
    let count = buckets.len().max(1);
    let raw_max = buckets
        .iter()
        .map(|bucket| bucket.seconds)
        .max()
        .unwrap_or(0);
    let axis_max = nice_axis_max(raw_max).max(1);
    let plot = Rect::from_min_max(
        egui::pos2(rect.left() + 48.0, rect.top() + 34.0),
        egui::pos2(rect.right() - 10.0, rect.bottom() - 30.0),
    );
    let plot_w = plot.width().max(40.0);
    let plot_h = plot.height().max(30.0);
    let slot = plot_w / count as f32;
    let busiest_index = busiest.map(|(index, _)| index);
    let today = local_date(utcnow());
    let painter = ui.painter_at(rect);
    let point_x = |index: usize| plot.left() + slot * (index as f32 + 0.5);
    let point_y = |seconds: i64| {
        let ratio = (seconds as f32 / axis_max as f32).clamp(0.0, 1.0);
        plot.bottom() - ratio * plot_h
    };
    let pointer = response.hover_pos().filter(|pos| rect.contains(*pos));
    let hovered = pointer.map(|pos| {
        (((pos.x - plot.left()) / slot).floor() as isize).clamp(0, count as isize - 1) as usize
    });

    // Horizontal grid lines and y-axis ticks.
    for (tick, fraction) in [(0.0_f32, 0.0_f32), (0.5, 0.5), (1.0, 1.0)] {
        let y = plot.bottom() - fraction * plot_h;
        painter.line_segment(
            [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
            Stroke::new(
                1.0_f32,
                with_alpha(line(), if tick == 0.0 { 200 } else { 70 }),
            ),
        );
        let tick_value = (axis_max as f32 * tick).round() as i64;
        painter.text(
            egui::pos2(plot.left() - 10.0, y),
            Align2::RIGHT_CENTER,
            crate::format::fmt_duration(tick_value, false),
            mono_medium(10.0),
            muted_color(),
        );
    }

    let points: Vec<egui::Pos2> = buckets
        .iter()
        .enumerate()
        .map(|(index, bucket)| egui::pos2(point_x(index), point_y(bucket.seconds)))
        .collect();

    // Gradient area fill under the line, built from real bucket values only.
    if points.len() >= 2 {
        let mut mesh = egui::epaint::Mesh::default();
        let top_color = with_alpha(accent(), if crate::ui_theme::is_light() { 66 } else { 78 });
        let bottom_color = with_alpha(accent(), 0);
        for index in 0..points.len() - 1 {
            let (a, b) = (points[index], points[index + 1]);
            let a_bottom = egui::pos2(a.x, plot.bottom());
            let b_bottom = egui::pos2(b.x, plot.bottom());
            let base = mesh.vertices.len() as u32;
            for (pos, color) in [
                (a, top_color),
                (b, top_color),
                (b_bottom, bottom_color),
                (a_bottom, bottom_color),
            ] {
                mesh.vertices.push(egui::epaint::Vertex {
                    pos,
                    uv: egui::epaint::WHITE_UV,
                    color,
                });
            }
            mesh.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        painter.add(egui::Shape::mesh(mesh));
    }

    // Dashed vertical marker on the busiest bucket.
    if let Some((index, seconds)) = busiest {
        if let Some(bucket) = buckets.get(index) {
            let x = point_x(index);
            let mut y = plot.bottom();
            while y > plot.top() {
                let next = (y - 5.0).max(plot.top());
                painter.line_segment(
                    [egui::pos2(x, y), egui::pos2(x, next)],
                    Stroke::new(1.0_f32, with_alpha(accent(), 150)),
                );
                y = next - 4.0;
            }
            let label = bucket.label.clone();
            let font = mono_medium(10.0);
            let text_w = painter
                .layout_no_wrap(label.clone(), font.clone(), accent())
                .size()
                .x;
            let pill_w = text_w + 14.0;
            let px = x.clamp(plot.left() + pill_w / 2.0, plot.right() - pill_w / 2.0);
            let pill =
                Rect::from_center_size(egui::pos2(px, rect.top() + 10.0), Vec2::new(pill_w, 18.0));
            painter.rect_filled(
                pill,
                9.0,
                with_alpha(accent(), if crate::ui_theme::is_light() { 36 } else { 44 }),
            );
            painter.text(pill.center(), Align2::CENTER_CENTER, label, font, accent());
            let _ = seconds;
        }
    }

    // Hover crosshair.
    if let Some(index) = hovered {
        if index < points.len() {
            let x = points[index].x;
            painter.line_segment(
                [
                    egui::pos2(x, plot.top() - 4.0),
                    egui::pos2(x, plot.bottom()),
                ],
                Stroke::new(1.0_f32, with_alpha(accent(), 130)),
            );
        }
    }

    // Glow under the line, the line itself, then the point markers.
    if points.len() >= 2 {
        painter.add(egui::Shape::line(
            points.clone(),
            Stroke::new(
                6.0_f32,
                with_alpha(accent(), if crate::ui_theme::is_light() { 26 } else { 40 }),
            ),
        ));
        painter.add(egui::Shape::line(
            points.clone(),
            Stroke::new(2.0_f32, accent()),
        ));
    }
    let show_dots = count <= 12;
    for (index, bucket) in buckets.iter().enumerate() {
        let is_busiest = busiest_index == Some(index);
        let is_hovered = hovered == Some(index);
        let is_today = bucket.day == today;
        if let Some(point) = points.get(index) {
            if show_dots || is_busiest || is_hovered || is_today {
                let radius = if is_busiest || is_hovered { 4.0 } else { 2.6 };
                painter.circle_filled(*point, radius + 1.5, panel());
                painter.circle_filled(*point, radius, accent());
            }
        }
        let show_every_label = count <= 12;
        let label_step = if count <= 12 { 1 } else { 5 };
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
            let color = if is_busiest || is_hovered {
                accent()
            } else if is_today {
                text_color()
            } else {
                muted_color()
            };
            let font = if is_busiest || is_today || is_hovered {
                mono_medium(10.0)
            } else {
                mono(10.0)
            };
            let x = point_x(index).clamp(plot.left() + 10.0, plot.right() - 10.0);
            painter.text(
                egui::pos2(x, plot.bottom() + 15.0),
                Align2::CENTER_CENTER,
                label,
                font,
                color,
            );
            if is_today {
                painter.circle_filled(
                    egui::pos2(point_x(index), plot.bottom() + 26.0),
                    2.0,
                    accent(),
                );
            }
        }
    }

    // Hover tooltip card.
    if let Some(index) = hovered {
        if let Some(bucket) = buckets.get(index) {
            let card_w = 136.0;
            let card_h = 54.0;
            let anchor_x = points.get(index).map(|p| p.x).unwrap_or(rect.left());
            let anchor_y = points.get(index).map(|p| p.y).unwrap_or(plot.top());
            let left = (anchor_x + 12.0).clamp(rect.left() + 4.0, rect.right() - card_w - 4.0);
            let mut top = anchor_y - card_h - 12.0;
            if top < rect.top() + 4.0 {
                top = anchor_y + 14.0;
            }
            let card = Rect::from_min_size(egui::pos2(left, top), Vec2::new(card_w, card_h));
            painter.rect(
                card,
                12.0,
                panel(),
                Stroke::new(1.0_f32, line()),
                StrokeKind::Inside,
            );
            let label_font = FontId::new(10.0, egui::FontFamily::Proportional);
            let label = fit_text(ui, &bucket.label, &label_font, card_w - 20.0);
            painter.text(
                egui::pos2(card.left() + 10.0, card.top() + 13.0),
                Align2::LEFT_CENTER,
                label,
                label_font,
                muted_color(),
            );
            painter.text(
                egui::pos2(card.left() + 10.0, card.top() + 35.0),
                Align2::LEFT_CENTER,
                crate::format::fmt_duration(bucket.seconds, true),
                display_font(13.0),
                text_color(),
            );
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
