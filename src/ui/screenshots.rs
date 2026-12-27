use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::posters::crop_uv;
use super::sessions::text_action;
use super::*;
use crate::screenshots::{delete_screenshot, load_screenshots, Screenshot};
use crate::store::Session;

/// Decode at most this many new thumbnails in one frame so opening a gallery
/// with many shots keeps the page responsive.
const MAX_THUMB_LOADS_PER_FRAME: usize = 2;
const TILE_MIN_W: f32 = 168.0;
const TILE_MAX_COLS: usize = 4;
const TILE_GAP: f32 = GAP_MD;
const TILE_ACTION_H: f32 = 26.0;
const TILE_TEXT_H: f32 = 14.0;

#[derive(Clone, Default)]
struct GalleryCache {
    game: String,
    textures: HashMap<String, Option<egui::TextureHandle>>,
    attempted: HashSet<String>,
    notice: Option<(String, bool)>,
}

/// Screenshot gallery for the one game shown in the Sessions game summary.
/// Files stay on this PC; the delete action removes just one local file.
pub(super) fn gallery_card(
    ui: &mut Ui,
    game: &str,
    root: &Path,
    sessions: &[Session],
    live_ids: &HashSet<String>,
) {
    let cache_id = ui.make_persistent_id("gh-screenshot-gallery-cache");
    let mut cache = ui
        .data(|data| data.get_temp::<GalleryCache>(cache_id))
        .unwrap_or_default();
    if cache.game != game {
        cache = GalleryCache {
            game: game.to_string(),
            ..GalleryCache::default()
        };
    }
    let shots = load_screenshots(root, game);
    let current_paths: HashSet<String> = shots
        .iter()
        .map(|shot| shot.path(root).to_string_lossy().to_string())
        .collect();
    cache.textures.retain(|key, _| current_paths.contains(key));
    cache.attempted.retain(|key| current_paths.contains(key));

    let mut delete_target: Option<Screenshot> = None;
    let mut loads_this_frame = 0_usize;
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            section_icon(ui, "gamepad-01", "Screenshots");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                badge(ui, &count_label(shots.len(), "shot", "shots"));
            });
        });
        ui.add_space(GAP_XS);
        ui.label(
            RichText::new("Saved on this PC only. Never uploaded.")
                .font(FontId::proportional(10.5))
                .color(muted_color()),
        );
        if let Some((notice, ok)) = &cache.notice {
            ui.add_space(GAP_SM);
            ui.label(
                RichText::new(notice)
                    .font(FontId::proportional(10.5))
                    .color(if *ok {
                        crate::ui_theme::colors().good
                    } else {
                        crate::ui_theme::colors().bad
                    }),
            );
        }
        ui.add_space(GAP_MD);
        if shots.is_empty() {
            ui.label(
                RichText::new(
                    "No screenshots yet. Turn on Settings → Screenshot capture, then press Ctrl+Alt+S while this game window has focus.",
                )
                .font(FontId::proportional(11.0))
                .color(muted_color()),
            );
            return;
        }
        let gap = TILE_GAP;
        let available = ui.available_width().max(140.0);
        let cols = (((available + gap) / (TILE_MIN_W + gap)).floor() as usize)
            .clamp(1, TILE_MAX_COLS);
        let tile_w = ((available - gap * (cols as f32 - 1.0)) / cols as f32).max(120.0);
        let thumb_h = (tile_w * 9.0 / 16.0).round();
        for chunk in shots.chunks(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for shot in chunk {
                    screenshot_tile(
                        ui,
                        game,
                        root,
                        shot,
                        sessions,
                        live_ids,
                        tile_w,
                        thumb_h,
                        &mut cache,
                        &mut loads_this_frame,
                        &mut delete_target,
                    );
                }
            });
            ui.add_space(gap);
        }
    });
    if let Some(shot) = delete_target {
        cache.notice = Some(match delete_screenshot(root, &shot) {
            Ok(()) => ("Screenshot deleted from this PC.".to_string(), true),
            Err(err) => (format!("Could not delete that screenshot: {err}"), false),
        });
    }
    ui.data_mut(|data| data.insert_temp(cache_id, cache));
}

#[allow(clippy::too_many_arguments)]
fn screenshot_tile(
    ui: &mut Ui,
    game: &str,
    root: &Path,
    shot: &Screenshot,
    sessions: &[Session],
    live_ids: &HashSet<String>,
    tile_w: f32,
    thumb_h: f32,
    cache: &mut GalleryCache,
    loads_this_frame: &mut usize,
    delete_target: &mut Option<Screenshot>,
) {
    let path = shot.path(root);
    let key = path.to_string_lossy().to_string();
    let tile_h = thumb_h + GAP_XS + TILE_TEXT_H + GAP_XS + TILE_TEXT_H + GAP_XS + TILE_ACTION_H;
    ui.allocate_ui_with_layout(
        Vec2::new(tile_w, tile_h),
        Layout::top_down(Align::Min),
        |ui| {
            ui.set_width(tile_w);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(tile_w, thumb_h), Sense::hover());
            let visible = ui.is_rect_visible(rect);
            if visible
                && !cache.attempted.contains(&key)
                && *loads_this_frame < MAX_THUMB_LOADS_PER_FRAME
            {
                *loads_this_frame += 1;
                cache.attempted.insert(key.clone());
                let texture = thumbnail_texture(ui.ctx(), &path, &key);
                cache.textures.insert(key.clone(), texture);
            }
            let loading = !cache.attempted.contains(&key);
            let texture = cache.textures.get(&key).and_then(|entry| entry.as_ref());
            match texture {
                Some(texture) if visible => {
                    let uv = crop_uv(texture, rect.width() / rect.height());
                    ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
                }
                _ => paint_thumbnail_placeholder(ui, rect, loading),
            }
            ui.add_space(GAP_XS);
            let when = captured_label(shot);
            ui.add(
                egui::Label::new(
                    RichText::new(&when)
                        .font(mono_medium(10.0))
                        .color(text_color()),
                )
                .truncate(),
            );
            ui.add_space(GAP_XS);
            ui.add(
                egui::Label::new(
                    RichText::new(session_label(shot, sessions, live_ids))
                        .font(FontId::proportional(10.0))
                        .color(faint_color()),
                )
                .truncate(),
            );
            ui.add_space(GAP_XS);
            if text_action(
                ui,
                "trash",
                "DELETE",
                &format!("Delete screenshot of {game} from {when}"),
                muted_color(),
            ) {
                *delete_target = Some(shot.clone());
            }
        },
    );
}

fn paint_thumbnail_placeholder(ui: &Ui, rect: Rect, loading: bool) {
    let painter = ui.painter();
    painter.rect_filled(rect, 10.0, panel_soft());
    painter.rect_stroke(rect, 10.0, Stroke::new(1.0_f32, line()), StrokeKind::Inside);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        if loading { "Loading…" } else { "No preview" },
        mono(10.0),
        faint_color(),
    );
}

fn thumbnail_texture(ctx: &egui::Context, path: &Path, key: &str) -> Option<egui::TextureHandle> {
    let bytes = std::fs::read(path).ok()?;
    let image = image::load_from_memory(&bytes).ok()?;
    let thumb = image.thumbnail(420, 260);
    let rgba = thumb.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width == 0 || height == 0 {
        return None;
    }
    let color =
        egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], rgba.as_raw());
    Some(ctx.load_texture(
        format!("gallery-{key}"),
        color,
        egui::TextureOptions::LINEAR,
    ))
}

fn captured_label(shot: &Screenshot) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(shot.captured_at_ms)
        .map(|moment| local_naive(moment).format("%b %d, %Y · %H:%M").to_string())
        .unwrap_or_else(|| "Saved screenshot".into())
}

fn session_label(shot: &Screenshot, sessions: &[Session], live_ids: &HashSet<String>) -> String {
    if let Some(session) = sessions
        .iter()
        .find(|session| session.id == shot.session_id)
    {
        return match parse_iso(&session.start) {
            Some(start) => format!("Session · {}", local_naive(start).format("%b %d, %H:%M")),
            None => "Session".into(),
        };
    }
    if live_ids.contains(&shot.session_id) {
        "Live session".into()
    } else {
        "Session".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot(session_id: &str) -> Screenshot {
        Screenshot {
            game: "Hades II".into(),
            session_id: session_id.into(),
            captured_at_ms: 1_766_664_000_000,
            file_name: format!("{session_id}__1766664000000.png"),
        }
    }

    #[test]
    fn session_labels_use_the_real_session_or_live_state() {
        let session = Session {
            id: "s-real".into(),
            game: "Hades II".into(),
            start: "2026-12-25T12:00:00Z".into(),
            ..Session::default()
        };
        let sessions = vec![session];
        let live: HashSet<String> = ["s-live".to_string()].into_iter().collect();
        assert!(session_label(&shot("s-real"), &sessions, &live).starts_with("Session · "));
        assert_eq!(
            session_label(&shot("s-live"), &sessions, &live),
            "Live session"
        );
        assert_eq!(session_label(&shot("s-gone"), &sessions, &live), "Session");
    }

    #[test]
    fn capture_time_is_formatted_without_a_fallback_for_real_ms() {
        assert!(!captured_label(&shot("s-real")).contains("Saved screenshot"));
    }

    #[test]
    fn gallery_draws_empty_seeded_and_corrupt_lists_without_panicking() {
        let root = std::env::temp_dir().join(format!("gh-gallery-ui-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp root");
        let empty = HashSet::new();
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                Vec2::new(900.0, 700.0),
            )),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let out = ctx.run_ui(input.clone(), |ui| {
            ui.set_width(800.0);
            gallery_card(ui, "Hades II", &root, &[], &empty);
        });
        out.drop_without_applying_deltas();

        let dir = crate::screenshots::screenshot_dir(&root, "Hades II");
        std::fs::create_dir_all(&dir).expect("game dir");
        let valid = image::RgbaImage::from_pixel(32, 18, image::Rgba([90, 160, 240, 255]));
        valid
            .save_with_format(
                dir.join(crate::screenshots::make_file_name(
                    "s-real",
                    1_766_664_000_000,
                )),
                image::ImageFormat::Png,
            )
            .expect("valid png");
        std::fs::write(dir.join("broken__1766664001000.png"), b"not a png").expect("broken png");
        for _ in 0..3 {
            input.time = Some(1.0);
            let out = ctx.run_ui(input.clone(), |ui| {
                ui.set_width(800.0);
                gallery_card(ui, "Hades II", &root, &[], &empty);
            });
            out.drop_without_applying_deltas();
        }
        let _ = std::fs::remove_dir_all(root);
    }
}
