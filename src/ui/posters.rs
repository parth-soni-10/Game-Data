use super::*;

#[derive(Default)]
pub(super) struct CoverCache {
    pub(super) textures: HashMap<String, Option<egui::TextureHandle>>,
    pub(super) by_name: HashMap<String, String>,
}

// ------------------------------------------------------------------- posters

pub(super) fn cover_texture(
    ctx: &egui::Context,
    covers: &mut CoverCache,
    root: &std::path::Path,
    appid: &str,
) -> Option<egui::TextureHandle> {
    let path = crate::covers::cache_path(root, appid);
    file_texture(ctx, covers, appid, &path)
}

pub(super) fn title_texture(
    ctx: &egui::Context,
    covers: &mut CoverCache,
    root: &std::path::Path,
    title: &str,
) -> Option<egui::TextureHandle> {
    let path = crate::covers::existing_cover_path(root, title)?;
    let key = format!("title-{}", crate::covers::title_key(title));
    file_texture(ctx, covers, &key, &path)
}

pub(super) fn file_texture(
    ctx: &egui::Context,
    covers: &mut CoverCache,
    key: &str,
    path: &std::path::Path,
) -> Option<egui::TextureHandle> {
    if let Some(texture) = covers.textures.get(key) {
        return texture.clone();
    }
    if !path.exists() {
        return None;
    }
    let loaded = (|| -> Option<egui::TextureHandle> {
        let bytes = std::fs::read(path).ok()?;
        let image = image::load_from_memory(&bytes).ok()?;
        let rgba = image.to_rgba8();
        let (width, height) = rgba.dimensions();
        let color = egui::ColorImage::from_rgba_unmultiplied(
            [width as usize, height as usize],
            rgba.as_raw(),
        );
        Some(ctx.load_texture(format!("cover-{key}"), color, egui::TextureOptions::LINEAR))
    })();
    covers.textures.insert(key.to_string(), loaded.clone());
    loaded
}

/// The app icon (dark rounded square with a lime clock) for the sidebar brand
/// mark. Decoded once from the same PNG that ships in assets/icon-256.png.
pub(super) fn app_icon_texture(
    ctx: &egui::Context,
    slot: &mut Option<egui::TextureHandle>,
) -> Option<egui::TextureHandle> {
    if let Some(texture) = slot {
        return Some(texture.clone());
    }
    let bytes = include_bytes!("../../assets/icon-256.png");
    let rgba = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = rgba.dimensions();
    let color =
        egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], rgba.as_raw());
    let texture = ctx.load_texture("app-icon", color, egui::TextureOptions::LINEAR);
    *slot = Some(texture.clone());
    Some(texture)
}

/// Fill a fixed slot without stretching the art: take the middle crop.
pub(super) fn crop_uv(texture: &egui::TextureHandle, slot_aspect: f32) -> Rect {
    crop_uv_focus(texture, slot_aspect, 0.5)
}

/// Cover crop with a vertical focus point: 0.0 keeps the top of the art,
/// 0.5 the middle and 1.0 the bottom, like CSS `object-position`.
pub(super) fn crop_uv_focus(texture: &egui::TextureHandle, slot_aspect: f32, focus_y: f32) -> Rect {
    let size = texture.resolution_vec2();
    let full = Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0));
    if size.x <= 0.0 || size.y <= 0.0 || slot_aspect <= 0.0 {
        return full;
    }
    let art_aspect = size.x / size.y;
    if art_aspect > slot_aspect {
        let width = (slot_aspect / art_aspect).clamp(0.0, 1.0);
        let left = (1.0 - width) / 2.0;
        Rect::from_min_max(egui::pos2(left, 0.0), egui::pos2(left + width, 1.0))
    } else {
        let height = (art_aspect / slot_aspect).clamp(0.0, 1.0);
        let top = (1.0 - height) * focus_y.clamp(0.0, 1.0);
        Rect::from_min_max(egui::pos2(0.0, top), egui::pos2(1.0, top + height))
    }
}

pub(super) fn initials(name: &str) -> String {
    let text: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect();
    if text.is_empty() {
        "?".into()
    } else {
        text.to_uppercase()
    }
}

/// Draw a small icon inside a box without stretching it.
pub(super) fn draw_icon_fit(ui: &Ui, rect: Rect, texture: &egui::TextureHandle) {
    let size = texture.resolution_vec2();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    let scale = (rect.width() / size.x).min(rect.height() / size.y);
    let target = Rect::from_center_size(rect.center(), size * scale);
    ui.painter().image(
        texture.id(),
        target,
        Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

pub(super) fn icon_key(game: &str) -> String {
    format!("icon-{}", crate::covers::title_key(game))
}

/// Load a cached game icon PNG from the app data folder, if it exists.
pub(super) fn cached_icon_texture(
    ctx: &egui::Context,
    covers: &mut CoverCache,
    root: &std::path::Path,
    game: &str,
) -> Option<egui::TextureHandle> {
    let path = crate::icons::cache_path(root, game);
    if !path.exists() {
        return None;
    }
    file_texture(ctx, covers, &icon_key(game), &path)
}

/// A poster with no art: a plain card with the real tiny game icon when one
/// is cached, else the game's initials, so a missing poster still looks
/// deliberate.
pub(super) fn placeholder_with_icon(
    ui: &Ui,
    rect: Rect,
    game: &str,
    height: f32,
    icon: Option<&egui::TextureHandle>,
) {
    let painter = ui.painter();
    painter.rect_filled(rect, 10.0, panel_soft());
    painter.rect_stroke(rect, 10.0, Stroke::new(1.0_f32, line()), StrokeKind::Inside);
    if let Some(texture) = icon {
        let side = (rect.width().min(rect.height()) * 0.62).clamp(18.0, 64.0);
        let box_rect = Rect::from_center_size(rect.center(), Vec2::splat(side));
        draw_icon_fit(ui, box_rect, texture);
        return;
    }
    let font_size = (height * 0.17).clamp(8.0, 22.0);
    painter.text(
        rect.center() - Vec2::new(0.0, GAP_SM),
        Align2::CENTER_CENTER,
        initials(game),
        mono_semibold(font_size),
        faint_color(),
    );
    if height > 60.0 {
        let bar = Rect::from_min_size(
            egui::pos2(rect.left() + GAP_MD, rect.bottom() - GAP_MD - 2.0),
            Vec2::new((rect.width() - GAP_XL).max(8.0), 2.0),
        );
        painter.rect_filled(bar, 1.0, with_alpha(accent(), 120));
    }
}

impl GameHoursApp {
    pub(super) fn exe_for_game(&self, game: &str) -> String {
        self.cache
            .all
            .iter()
            .filter(|session| !session.deleted && session.game.eq_ignore_ascii_case(game))
            .map(crate::shared::session_exe_path)
            .find(|path| !path.is_empty())
            .unwrap_or_default()
    }

    /// Tiny real icon for a game: cached exe icon or Steam capsule, else
    /// initials when the texture is still missing.
    pub(super) fn icon_texture_for(
        &mut self,
        ctx: &egui::Context,
        game: &str,
        exe: Option<&str>,
        appid: Option<&str>,
    ) -> Option<egui::TextureHandle> {
        let root = self.shared.paths.root.clone();
        if let Some(texture) = cached_icon_texture(ctx, &mut self.covers, &root, game) {
            return Some(texture);
        }
        let appid = appid
            .map(str::to_string)
            .filter(|value| !value.is_empty())
            .or_else(|| self.covers.by_name.get(&game.to_lowercase()).cloned());
        let exe = exe
            .map(str::to_string)
            .filter(|value| !value.trim().is_empty())
            .or_else(|| {
                let path = self.exe_for_game(game);
                (!path.is_empty()).then_some(path)
            });
        self.shared
            .ensure_icon(game, exe.as_deref(), appid.as_deref());
        ctx.request_repaint_after(Duration::from_millis(600));
        None
    }

    pub(super) fn icon_for_game(
        &mut self,
        ctx: &egui::Context,
        game: &str,
        exe: Option<&str>,
        appid: Option<&str>,
    ) -> Option<egui::TextureHandle> {
        self.icon_texture_for(ctx, game, exe, appid)
    }

    pub(super) fn library_icon(
        &mut self,
        ctx: &egui::Context,
        game: &crate::scan::ScannedGame,
    ) -> Option<egui::TextureHandle> {
        self.icon_texture_for(ctx, &game.name, Some(&game.exe_path), game.appid.as_deref())
    }

    pub(super) fn poster(
        &mut self,
        ctx: &egui::Context,
        game: &str,
    ) -> Option<egui::TextureHandle> {
        self.poster_with_appid(ctx, game, None)
    }

    /// Poster for a game name, with an optional store app id known from the
    /// library scan. The chosen poster wins, then the app id cover, then the
    /// title cache.
    pub(super) fn poster_with_appid(
        &mut self,
        ctx: &egui::Context,
        game: &str,
        appid: Option<&str>,
    ) -> Option<egui::TextureHandle> {
        let root = self.shared.paths.root.clone();
        // A chosen IGDB or uploaded poster wins over automatic store art.
        if let Some(choice) = self.shared.poster_choice(game) {
            if let Some(path) = choice.poster_path(&root) {
                let key = format!(
                    "choice-{}-{}",
                    crate::posters::key(game),
                    choice.local_poster
                );
                if let Some(texture) = file_texture(ctx, &mut self.covers, &key, &path) {
                    return Some(texture);
                }
            }
        }
        let appid = appid
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or_else(|| self.covers.by_name.get(&game.to_lowercase()).cloned());
        if let Some(appid) = appid {
            return cover_texture(ctx, &mut self.covers, &root, &appid);
        }
        title_texture(ctx, &mut self.covers, &root, game)
    }

    /// Poster for one Library row. A scanned game carries its store app id, so
    /// its cover is requested and drawn the same way as on Home and Sessions.
    pub(super) fn library_poster(
        &mut self,
        ctx: &egui::Context,
        game: &crate::scan::ScannedGame,
    ) -> Option<egui::TextureHandle> {
        if let Some(appid) = game.appid.as_deref().filter(|value| !value.is_empty()) {
            self.shared.ensure_cover(appid);
        }
        let texture = self.poster_with_appid(ctx, &game.name, game.appid.as_deref());
        if texture.is_none() {
            self.shared.ensure_cover_for_title(&game.name);
        }
        texture
    }

    /// Hero art: the chosen wide artwork when there is one, else the poster.
    pub(super) fn artwork(
        &mut self,
        ctx: &egui::Context,
        game: &str,
    ) -> Option<egui::TextureHandle> {
        let root = self.shared.paths.root.clone();
        if let Some(choice) = self.shared.poster_choice(game) {
            if let Some(path) = choice.artwork_path(&root) {
                let key = format!("art-{}-{}", crate::posters::key(game), choice.local_artwork);
                if let Some(texture) = file_texture(ctx, &mut self.covers, &key, &path) {
                    return Some(texture);
                }
            }
        }
        self.poster(ctx, game)
    }
}
