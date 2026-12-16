use super::*;

/// One left bar, one content width, one column rhythm.
pub(super) const SIDEBAR_W: f32 = 224.0;

pub(super) const PAGE_PAD: f32 = GAP_XL;

/// Poster tiles keep a 3:4 shape at every window size and fill the width.
pub(super) const TILE_MIN_W: f32 = 132.0;

pub(super) const TILE_MAX_W: f32 = 260.0;

pub(super) const TILE_MAX_COLS: usize = 10;

pub(super) const TILE_NAME_H: f32 = 20.0;

// ------------------------------------------------------------------- drawing

pub(super) fn paint_grid(ui: &Ui) {
    let rect = ui.max_rect();
    let color = crate::ui_theme::grid_line();
    let step = 64.0;
    let painter = ui.painter();
    // Snap lines to physical pixels so they don't shimmer between repaints.
    let ppp = ui.ctx().pixels_per_point().max(1.0);
    let snap = |value: f32| (value * ppp).round() / ppp;
    let mut x = snap(rect.left());
    while x <= rect.right() {
        painter.line_segment(
            [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
            Stroke::new(1.0_f32, color),
        );
        x += step;
    }
    let mut y = snap(rect.top());
    while y <= rect.bottom() {
        painter.line_segment(
            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
            Stroke::new(1.0_f32, color),
        );
        y += step;
    }
}

/// Poster columns and the width each tile gets. The tiles fill the grid, so
/// the right edge matches the side column at every window width. A short last
/// row is avoided when two even rows fit at a readable poster size.
pub(super) fn grid_layout(width: f32, count: usize) -> (usize, f32) {
    let fit = (((width + GAP_LG) / (TILE_MIN_W + GAP_LG)).floor() as usize).clamp(2, TILE_MAX_COLS);
    let mut cols = fit.min(count.max(2));
    if count > cols && count <= cols * 2 {
        let two_rows = count.div_ceil(2);
        if two_rows < cols {
            let tile = (width - GAP_LG * (two_rows as f32 - 1.0)) / two_rows as f32;
            if tile <= TILE_MAX_W {
                cols = two_rows;
            }
        }
    }
    let tile = ((width - GAP_LG * (cols as f32 - 1.0)) / cols as f32).clamp(TILE_MIN_W, TILE_MAX_W);
    (cols, tile)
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

/// The shown period, in a fixed slot, so Previous and Next always sit in the
/// same place.
pub(super) fn period_label(ui: &mut Ui, label: &str) {
    ui.allocate_ui_with_layout(
        Vec2::new(148.0, CONTROL_H),
        Layout::centered_and_justified(egui::Direction::LeftToRight),
        |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(truncate(label, 20))
                        .font(mono_medium(9.0))
                        .color(text_color()),
                )
                .truncate(),
            );
        },
    );
}

pub(super) fn poster_height(width: f32) -> f32 {
    (width * 4.0 / 3.0).round()
}

pub(super) fn nav_item(ui: &mut Ui, label: &str, active: bool) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::click());
    let pressed = response.clicked() || crate::ui_theme::activated(ui, &response);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if active || response.hovered() {
            painter.rect_filled(
                rect,
                RADIUS,
                if active {
                    panel_soft()
                } else {
                    with_alpha(panel_soft(), 170)
                },
            );
        }
        if active {
            painter.rect_filled(
                Rect::from_min_size(
                    rect.left_top() + Vec2::new(0.0, GAP_MD),
                    Vec2::new(3.0, 16.0),
                ),
                1.0,
                accent(),
            );
        }
        painter.text(
            rect.left_center() + Vec2::new(GAP_MD, 0.0),
            Align2::LEFT_CENTER,
            label,
            display_font(13.0),
            if active { text_color() } else { muted_color() },
        );
    }
    pressed
}

pub(super) fn mini_bars(ui: &mut Ui, buckets: &[Bucket]) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::hover());
    let max = buckets
        .iter()
        .map(|bucket| bucket.seconds)
        .max()
        .unwrap_or(0)
        .max(1);
    let slot = rect.width() / buckets.len().max(1) as f32;
    let today = local_date(utcnow());
    let painter = ui.painter();
    for (index, bucket) in buckets.iter().enumerate() {
        if bucket.seconds <= 0 {
            continue;
        }
        let height = (bucket.seconds as f32 / max as f32 * (rect.height() - 2.0)).max(2.0);
        let width = (slot * 0.55).clamp(2.0, 12.0);
        let x = rect.left() + index as f32 * slot + (slot - width) / 2.0;
        let bar = Rect::from_min_max(
            egui::pos2(x, rect.bottom() - height),
            egui::pos2(x + width, rect.bottom()),
        );
        let color = if bucket.day == today {
            if crate::ui_theme::is_light() {
                accent()
            } else {
                highlight()
            }
        } else {
            with_alpha(accent(), if crate::ui_theme::is_light() { 110 } else { 80 })
        };
        painter.rect_filled(bar, 2.0, color);
    }
}

/// Day letters under the week bars, on the same rhythm as the bars.
pub(super) fn bucket_labels(ui: &mut Ui, buckets: &[Bucket]) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 14.0), Sense::hover());
    let slot = rect.width() / buckets.len().max(1) as f32;
    for (index, bucket) in buckets.iter().enumerate() {
        ui.painter().text(
            egui::pos2(
                rect.left() + index as f32 * slot + slot / 2.0,
                rect.center().y,
            ),
            Align2::CENTER_CENTER,
            truncate(&bucket.label, 2).to_uppercase(),
            mono(7.0),
            faint_color(),
        );
    }
}

/// Section label at the left, small count or unit at the right, on one fixed
/// height so two columns always start their content on the same line.
pub(super) fn section_meta(ui: &mut Ui, left: &str, right: &str) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 14.0), Sense::hover());
    ui.painter().text(
        rect.left_center(),
        Align2::LEFT_CENTER,
        left.to_uppercase(),
        mono_medium(8.5),
        muted_color(),
    );
    if !right.is_empty() {
        ui.painter().text(
            rect.right_center(),
            Align2::RIGHT_CENTER,
            right.to_uppercase(),
            mono_medium(8.5),
            faint_color(),
        );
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

pub(super) fn draw_heatmap(ui: &mut Ui, days: &[(NaiveDate, i64)]) {
    let cols = 12usize;
    let rows = 7usize;
    let gap = GAP_XS;
    let width = ui.available_width();
    let cell = ((width - gap * (cols as f32 - 1.0)) / cols as f32).clamp(4.0, 26.0);
    let height = rows as f32 * cell + gap * (rows as f32 - 1.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if days.is_empty() {
        return;
    }
    let max = days
        .iter()
        .map(|(_, seconds)| *seconds)
        .max()
        .unwrap_or(1)
        .max(1);
    let start = egui::pos2(rect.left(), rect.top());
    let today = local_date(utcnow());
    for (index, (day, seconds)) in days.iter().enumerate() {
        let column = index / rows;
        let row = index % rows;
        let min = egui::pos2(
            start.x + column as f32 * (cell + gap),
            start.y + row as f32 * (cell + gap),
        );
        let cell_rect = Rect::from_min_size(min, Vec2::splat(cell));
        let color = if *seconds <= 0 {
            panel_soft()
        } else {
            let intensity = (*seconds as f32 / max as f32).clamp(0.0, 1.0);
            with_alpha(accent(), (50.0 + intensity * 200.0) as u8)
        };
        ui.painter().rect_filled(cell_rect, 2.0, color);
        if *day == today {
            ui.painter().rect_stroke(
                cell_rect,
                2.0,
                Stroke::new(1.0_f32, accent()),
                StrokeKind::Inside,
            );
        }
    }
}

pub(super) fn empty_state(ui: &mut Ui, heading: &str, note: &str) {
    soft_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.vertical_centered(|ui| {
            ui.add_space(GAP_LG);
            ui.label(
                RichText::new(heading)
                    .font(display_font(15.0))
                    .color(text_color()),
            );
            ui.label(
                RichText::new(note)
                    .font(FontId::proportional(10.0))
                    .color(muted_color()),
            );
            ui.add_space(GAP_LG);
        });
    });
}
