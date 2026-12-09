use eframe::egui::{self, Color32, Frame, Margin, RichText, Stroke, Ui};

pub const BG: Color32 = Color32::from_rgb(5, 3, 15);
pub const PANEL: Color32 = Color32::from_rgb(13, 10, 28);
pub const PANEL_SOFT: Color32 = Color32::from_rgb(21, 17, 41);
pub const TEXT: Color32 = Color32::from_rgb(255, 255, 255);
pub const MUTED: Color32 = Color32::from_rgb(156, 163, 175);
pub const LINE: Color32 = Color32::from_rgba_premultiplied(255, 255, 255, 20);
pub const ACCENT: Color32 = Color32::from_rgb(167, 139, 250);
pub const ACCENT_STRONG: Color32 = Color32::from_rgb(109, 74, 255);
pub const OK: Color32 = Color32::from_rgb(74, 222, 128);
pub const WARN: Color32 = Color32::from_rgb(251, 191, 36);
pub const BAD: Color32 = Color32::from_rgb(248, 113, 113);
pub const PINK: Color32 = Color32::from_rgb(244, 114, 182);

pub fn install_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = PANEL;
    visuals.faint_bg_color = PANEL_SOFT;
    visuals.extreme_bg_color = Color32::from_rgb(8, 6, 20);
    visuals.widgets.inactive.bg_fill = Color32::from_rgba_premultiplied(255, 255, 255, 12);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(229, 231, 235));
    visuals.widgets.hovered.bg_fill = Color32::from_rgba_premultiplied(255, 255, 255, 26);
    visuals.widgets.active.bg_fill = ACCENT_STRONG;
    visuals.selection.bg_fill = Color32::from_rgba_premultiplied(109, 74, 255, 100);
    visuals.window_corner_radius = 16.0.into();
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 7.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.spacing.window_margin = Margin::same(14);
    style.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(22.0));
    style.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(13.0));
    style.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(13.0));
    style.text_styles.insert(egui::TextStyle::Small, egui::FontId::proportional(10.0));
    ctx.set_style(style);
}

pub fn card_frame() -> Frame {
    Frame::NONE
        .fill(PANEL)
        .stroke(Stroke::new(1.0_f32, LINE))
        .corner_radius(16.0_f32)
        .inner_margin(Margin::same(14))
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_frame().show(ui, add).inner
}

pub fn accent_button(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    egui::Button::new(text).fill(ACCENT_STRONG).stroke(Stroke::new(1.0_f32, ACCENT))
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(MUTED).size(11.0)
}

pub fn section(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).color(MUTED).size(10.0).strong());
}

pub fn stat_card(ui: &mut Ui, label: &str, value: &str, note: &str, compact: bool, accent: Color32) {
    card_frame().show(ui, |ui| {
        ui.set_min_height(84.0);
        ui.vertical(|ui| {
            ui.label(RichText::new(label.to_uppercase()).color(MUTED).size(10.0).strong());
            ui.label(
                RichText::new(value)
                    .color(accent)
                    .size(if compact { 18.0 } else { 24.0 })
                    .strong(),
            );
            ui.label(RichText::new(note).color(MUTED).size(11.0));
        });
    });
}

pub fn truncate(text: &str, max: usize) -> String {
    let mut chars = text.chars();
    let shortened = chars.by_ref().take(max).collect::<String>();
    if chars.next().is_some() {
        format!("{shortened}…")
    } else {
        shortened
    }
}

pub fn initials(name: &str) -> String {
    let words = name.split_whitespace().collect::<Vec<_>>();
    if words.is_empty() {
        return "?".into();
    }
    if words.len() == 1 {
        return words[0].chars().take(2).collect::<String>().to_uppercase();
    }
    format!(
        "{}{}",
        words[0].chars().next().unwrap_or('?'),
        words[1].chars().next().unwrap_or('?')
    )
    .to_uppercase()
}

pub fn placeholder_color(name: &str) -> Color32 {
    const PALETTE: [Color32; 10] = [
        Color32::from_rgb(109, 74, 255),
        Color32::from_rgb(15, 118, 110),
        Color32::from_rgb(180, 83, 9),
        Color32::from_rgb(157, 23, 77),
        Color32::from_rgb(29, 78, 216),
        Color32::from_rgb(124, 58, 237),
        Color32::from_rgb(4, 120, 87),
        Color32::from_rgb(185, 28, 28),
        Color32::from_rgb(3, 105, 161),
        Color32::from_rgb(161, 98, 7),
    ];
    let total = name.bytes().map(|byte| byte as usize).sum::<usize>();
    PALETTE[total % PALETTE.len()]
}
