use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{self, Color32, Frame, Margin, RichText, Stroke, Ui};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub panel_soft: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub line: Color32,
    pub accent: Color32,
    pub accent_strong: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub bad: Color32,
    pub pink: Color32,
}

const DARK: Palette = Palette {
    bg: Color32::from_rgb(5, 3, 15),
    panel: Color32::from_rgb(13, 10, 28),
    panel_soft: Color32::from_rgb(21, 17, 41),
    text: Color32::from_rgb(255, 255, 255),
    muted: Color32::from_rgb(156, 163, 175),
    line: Color32::from_rgba_premultiplied(255, 255, 255, 20),
    accent: Color32::from_rgb(167, 139, 250),
    accent_strong: Color32::from_rgb(109, 74, 255),
    ok: Color32::from_rgb(74, 222, 128),
    warn: Color32::from_rgb(251, 191, 36),
    bad: Color32::from_rgb(248, 113, 113),
    pink: Color32::from_rgb(244, 114, 182),
};

const LIGHT: Palette = Palette {
    bg: Color32::from_rgb(245, 243, 251),
    panel: Color32::from_rgb(255, 255, 255),
    panel_soft: Color32::from_rgb(236, 232, 247),
    text: Color32::from_rgb(27, 21, 51),
    muted: Color32::from_rgb(107, 100, 127),
    line: Color32::from_rgba_premultiplied(27, 21, 51, 28),
    accent: Color32::from_rgb(109, 74, 255),
    accent_strong: Color32::from_rgb(91, 58, 230),
    ok: Color32::from_rgb(15, 159, 110),
    warn: Color32::from_rgb(180, 83, 9),
    bad: Color32::from_rgb(220, 38, 38),
    pink: Color32::from_rgb(219, 39, 119),
};

static LIGHT_MODE: AtomicBool = AtomicBool::new(false);

pub fn colors() -> Palette {
    if LIGHT_MODE.load(Ordering::Relaxed) {
        LIGHT
    } else {
        DARK
    }
}

pub fn is_light() -> bool {
    LIGHT_MODE.load(Ordering::Relaxed)
}

pub fn bg() -> Color32 {
    colors().bg
}

pub fn panel() -> Color32 {
    colors().panel
}

pub fn panel_soft() -> Color32 {
    colors().panel_soft
}

pub fn text_color() -> Color32 {
    colors().text
}

pub fn muted_color() -> Color32 {
    colors().muted
}

pub fn line() -> Color32 {
    colors().line
}

pub fn accent() -> Color32 {
    colors().accent
}

pub fn accent_strong() -> Color32 {
    colors().accent_strong
}

pub fn ok() -> Color32 {
    colors().ok
}

pub fn warn() -> Color32 {
    colors().warn
}

pub fn bad() -> Color32 {
    colors().bad
}

pub fn pink() -> Color32 {
    colors().pink
}

#[cfg(windows)]
pub fn system_is_light() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|value| value != 0)
        .unwrap_or(false)
}

#[cfg(not(windows))]
pub fn system_is_light() -> bool {
    false
}

pub fn resolve_light(mode: &str) -> bool {
    match mode.trim().to_lowercase().as_str() {
        "light" => true,
        "dark" => false,
        _ => system_is_light(),
    }
}

pub fn apply_theme(ctx: &egui::Context, mode: &str) {
    let light = resolve_light(mode);
    LIGHT_MODE.store(light, Ordering::Relaxed);
    let palette = colors();
    log::info!("theme applied: {}", if light { "light" } else { "dark" });

    let mut visuals = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.panel_fill = palette.bg;
    visuals.window_fill = palette.panel;
    visuals.faint_bg_color = palette.panel_soft;
    visuals.extreme_bg_color = if light {
        Color32::from_rgb(250, 248, 255)
    } else {
        Color32::from_rgb(8, 6, 20)
    };
    visuals.override_text_color = Some(palette.text);
    visuals.hyperlink_color = palette.accent;
    visuals.warn_fg_color = palette.warn;
    visuals.error_fg_color = palette.bad;
    visuals.window_stroke = Stroke::new(1.0_f32, palette.line);
    visuals.window_corner_radius = 16.0.into();
    visuals.widgets.inactive.bg_fill = if light {
        Color32::from_rgb(248, 246, 255)
    } else {
        Color32::from_rgba_premultiplied(255, 255, 255, 12)
    };
    visuals.widgets.inactive.weak_bg_fill = visuals.widgets.inactive.bg_fill;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, palette.text);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, palette.line);
    visuals.widgets.hovered.bg_fill = if light {
        Color32::from_rgb(232, 226, 248)
    } else {
        Color32::from_rgba_premultiplied(255, 255, 255, 26)
    };
    visuals.widgets.hovered.weak_bg_fill = visuals.widgets.hovered.bg_fill;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, palette.text);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, palette.accent);
    visuals.widgets.active.bg_fill = palette.accent_strong;
    visuals.widgets.active.weak_bg_fill = palette.accent_strong;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, palette.accent);
    visuals.selection.bg_fill = Color32::from_rgba_premultiplied(
        palette.accent_strong.r(),
        palette.accent_strong.g(),
        palette.accent_strong.b(),
        if light { 80 } else { 110 },
    );
    visuals.selection.stroke = Stroke::new(1.0_f32, palette.accent);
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
        .fill(colors().panel)
        .stroke(Stroke::new(1.0_f32, colors().line))
        .corner_radius(16.0_f32)
        .inner_margin(Margin::same(14))
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_frame().show(ui, add).inner
}

pub fn accent_button(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    egui::Button::new(text)
        .fill(colors().accent_strong)
        .stroke(Stroke::new(1.0_f32, colors().accent))
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(colors().muted).size(11.0)
}

pub fn section(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .color(colors().muted)
            .size(10.0)
            .strong(),
    );
}

pub fn stat_card(ui: &mut Ui, label: &str, value: &str, note: &str, compact: bool, accent: Color32) {
    card_frame().show(ui, |ui| {
        ui.set_min_height(84.0);
        ui.vertical(|ui| {
            ui.label(
                RichText::new(label.to_uppercase())
                    .color(colors().muted)
                    .size(10.0)
                    .strong(),
            );
            ui.label(
                RichText::new(value)
                    .color(accent)
                    .size(if compact { 18.0 } else { 24.0 })
                    .strong(),
            );
            ui.label(RichText::new(note).color(colors().muted).size(11.0));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_mode_resolution() {
        assert!(resolve_light("light"));
        assert!(resolve_light(" LIGHT "));
        assert!(!resolve_light("dark"));
        assert_eq!(resolve_light("system"), system_is_light());
    }

    #[test]
    fn palette_text_is_distinct_from_backgrounds() {
        for palette in [DARK, LIGHT] {
            assert_ne!(palette.bg, palette.text);
            assert_ne!(palette.panel, palette.text);
            assert_ne!(palette.panel_soft, palette.text);
        }
    }
}
