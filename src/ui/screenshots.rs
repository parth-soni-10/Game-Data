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
    markup_shot: Option<Screenshot>,
    markup_items: Vec<crate::screenshots::Markup>,
    markup_mode: u8,
    markup_text: String,
    markup_texture: Option<egui::TextureHandle>,
    markup_drag: Option<(egui::Pos2, egui::Pos2)>,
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
    let mut markup_target: Option<Screenshot> = None;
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
            RichText::new("Saved on this PC only. Never uploaded. HDR displays are captured with tone mapping when Windows Graphics Capture is available and fall back to the window surface.")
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
        if cache.markup_shot.is_some() {
            ui.add_space(GAP_MD);
            markup_editor(ui, root, &mut cache);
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
                        &mut markup_target,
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
    if let Some(shot) = markup_target {
        cache.markup_shot = Some(shot);
        cache.markup_items.clear();
        cache.markup_mode = 0;
        cache.markup_text.clear();
        cache.markup_texture = None;
        cache.markup_drag = None;
        cache.notice = None;
    }
    ui.data_mut(|data| data.insert_temp(cache_id, cache));
}

/// Inline markup editor: drag boxes and arrows, click to place short text,
/// then save a marked copy. The original screenshot file is not changed.
fn markup_editor(ui: &mut Ui, root: &Path, cache: &mut GalleryCache) {
    use crate::screenshots::{save_marked_copy, Markup, MARKUP_WHITE, MARKUP_YELLOW};
    let Some(shot) = cache.markup_shot.clone() else {
        return;
    };
    let path = shot.path(root);
    if cache.markup_texture.is_none() {
        let bytes = std::fs::read(&path).ok();
        if let Some(bytes) = bytes {
            if let Ok(image) = image::load_from_memory(&bytes) {
                let rgba = image.to_rgba8();
                let (w, h) = rgba.dimensions();
                let color = egui::ColorImage::from_rgba_unmultiplied(
                    [w as usize, h as usize],
                    rgba.as_raw(),
                );
                cache.markup_texture = Some(ui.ctx().load_texture(
                    format!("markup-{}", shot.file_name),
                    color,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
    }
    let mut close = false;
    let mut save = false;
    soft_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new(format!("Markup for {} - {}", shot.game, captured_label(&shot)))
                .font(FontId::proportional(11.0))
                .color(text_color()),
        );
        ui.add_space(GAP_XS);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = GAP_SM;
            for (mode, label) in [(0_u8, "Box"), (1, "Arrow"), (2, "Text")] {
                if ui.selectable_label(cache.markup_mode == mode, label).clicked() {
                    cache.markup_mode = mode;
                }
            }
            if cache.markup_mode == 2 {
                text_field(
                    ui,
                    "markup-text",
                    &mut cache.markup_text,
                    "Label text",
                    140.0,
                    28.0,
                );
            }
            if quiet_button(ui, "Undo").clicked() {
                cache.markup_items.pop();
            }
            if quiet_button(ui, "Clear").clicked() {
                cache.markup_items.clear();
            }
            if primary_button(ui, "Save copy").clicked() {
                save = true;
            }
            if secondary_button(ui, "Cancel").clicked() {
                close = true;
            }
        });
        ui.add_space(GAP_XS);
        if let Some(texture) = cache.markup_texture.clone() {
            let size = texture.resolution_vec2();
            let aspect = if size.x > 0.0 && size.y > 0.0 {
                size.x / size.y
            } else {
                16.0 / 9.0
            };
            let available_w = ui.available_width().max(160.0);
            let max_h = (ui.ctx().content_rect().height() * 0.56).max(160.0);
            let w = available_w.min(max_h * aspect);
            let h = (w / aspect).max(90.0);
            let (rect, response) = ui.allocate_exact_size(
                Vec2::new(w, h),
                Sense::click_and_drag(),
            );
            let painter = ui.painter_at(rect);
            painter.image(
                texture.id(),
                rect,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            painter.rect_stroke(rect, 4.0, Stroke::new(1.0_f32, line()), StrokeKind::Inside);
            let to_screen = |nx: f32, ny: f32| {
                egui::pos2(rect.left() + nx.clamp(0.0, 1.0) * rect.width(), rect.top() + ny.clamp(0.0, 1.0) * rect.height())
            };
            let draw_item = |painter: &egui::Painter, item: &Markup| match item {
                Markup::Box { x, y, w, h, color } => {
                    let a = to_screen(*x, *y);
                    let b = to_screen(*x + *w, *y + *h);
                    let min = egui::pos2(a.x.min(b.x), a.y.min(b.y));
                    let max = egui::pos2(a.x.max(b.x), a.y.max(b.y));
                    painter.rect_stroke(
                        Rect::from_min_max(min, max),
                        0.0,
                        Stroke::new(3.0_f32, Color32::from_rgb(color[0], color[1], color[2])),
                        StrokeKind::Inside,
                    );
                }
                Markup::Arrow { x1, y1, x2, y2, color } => {
                    let a = to_screen(*x1, *y1);
                    let b = to_screen(*x2, *y2);
                    let col = Color32::from_rgb(color[0], color[1], color[2]);
                    painter.line_segment([a, b], Stroke::new(3.0_f32, col));
                    let angle = (b.y - a.y).atan2(b.x - a.x);
                    let head = 14.0_f32;
                    for delta in [2.55_f32, -2.55_f32] {
                        let hx = b.x + (angle + delta).cos() * head;
                        let hy = b.y + (angle + delta).sin() * head;
                        painter.line_segment([b, egui::pos2(hx, hy)], Stroke::new(3.0_f32, col));
                    }
                }
                Markup::Text { x, y, text, color } => {
                    let pos = to_screen(*x, *y);
                    let col = Color32::from_rgb(color[0], color[1], color[2]);
                    let font = FontId::proportional((h * 0.055).clamp(12.0, 28.0));
                    painter.text(
                        pos + Vec2::new(1.0, 1.0),
                        Align2::LEFT_TOP,
                        text,
                        font.clone(),
                        Color32::BLACK,
                    );
                    painter.text(pos, Align2::LEFT_TOP, text, font, col);
                }
            };
            for item in &cache.markup_items {
                draw_item(&painter, item);
            }
            if response.drag_started() {
                if let Some(pos) = response.interact_pointer_pos() {
                    cache.markup_drag = Some((pos, pos));
                }
            }
            if response.dragged() {
                if let (Some(pos), Some((start, _))) =
                    (response.interact_pointer_pos(), cache.markup_drag)
                {
                    cache.markup_drag = Some((start, pos));
                }
            }
            if let Some((start, end)) = cache.markup_drag {
                if cache.markup_mode != 2 {
                    let preview = if cache.markup_mode == 0 {
                        Markup::Box {
                            x: (start.x - rect.left()) / rect.width(),
                            y: (start.y - rect.top()) / rect.height(),
                            w: (end.x - start.x) / rect.width(),
                            h: (end.y - start.y) / rect.height(),
                            color: MARKUP_YELLOW,
                        }
                    } else {
                        Markup::Arrow {
                            x1: (start.x - rect.left()) / rect.width(),
                            y1: (start.y - rect.top()) / rect.height(),
                            x2: (end.x - rect.left()) / rect.width(),
                            y2: (end.y - rect.top()) / rect.height(),
                            color: MARKUP_YELLOW,
                        }
                    };
                    draw_item(&painter, &preview);
                }
            }
            if response.clicked() {
                if let Some(pos) = response.interact_pointer_pos() {
                    let nx = (pos.x - rect.left()) / rect.width();
                    let ny = (pos.y - rect.top()) / rect.height();
                    if cache.markup_mode == 2 {
                        let label = cache.markup_text.trim().to_string();
                        if !label.is_empty() {
                            cache.markup_items.push(Markup::Text {
                                x: nx.clamp(0.0, 1.0),
                                y: ny.clamp(0.0, 1.0),
                                text: label,
                                color: MARKUP_WHITE,
                            });
                        }
                    } else {
                        // A simple click adds a small default box or arrow.
                        let size = 0.12_f32;
                        if cache.markup_mode == 0 {
                            cache.markup_items.push(Markup::Box {
                                x: (nx - size / 2.0).clamp(0.0, 1.0),
                                y: (ny - size / 2.0).clamp(0.0, 1.0),
                                w: size,
                                h: size,
                                color: MARKUP_YELLOW,
                            });
                        } else {
                            cache.markup_items.push(Markup::Arrow {
                                x1: (nx - size).clamp(0.0, 1.0),
                                y1: ny.clamp(0.0, 1.0),
                                x2: nx.clamp(0.0, 1.0),
                                y2: ny.clamp(0.0, 1.0),
                                color: MARKUP_YELLOW,
                            });
                        }
                    }
                }
            }
            if response.drag_stopped() {
                if let Some((start, end)) = cache.markup_drag.take() {
                    let dx = (end.x - start.x).abs();
                    let dy = (end.y - start.y).abs();
                    if dx > 6.0 || dy > 6.0 {
                        let x1 = ((start.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                        let y1 = ((start.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
                        let x2 = ((end.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                        let y2 = ((end.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
                        if cache.markup_mode == 0 {
                            cache.markup_items.push(Markup::Box {
                                x: x1.min(x2),
                                y: y1.min(y2),
                                w: (x2 - x1).abs(),
                                h: (y2 - y1).abs(),
                                color: MARKUP_YELLOW,
                            });
                        } else if cache.markup_mode == 1 {
                            cache.markup_items.push(Markup::Arrow {
                                x1,
                                y1,
                                x2,
                                y2,
                                color: MARKUP_YELLOW,
                            });
                        }
                    }
                }
            }
            ui.add_space(GAP_XS);
            ui.label(
                RichText::new("Drag for a box or arrow, or pick Text and click. Arrow keys and boxes use the same normalized coordinates that are burned into the saved copy.")
                    .font(FontId::proportional(9.5))
                    .color(faint_color()),
            );
        } else {
            ui.label(
                RichText::new("This screenshot could not be decoded for markup.")
                    .font(FontId::proportional(10.5))
                    .color(crate::ui_theme::colors().bad),
            );
        }
    });
    if save {
        cache.notice = Some(match save_marked_copy(root, &shot, &cache.markup_items) {
            Ok(saved) => {
                cache.markup_shot = None;
                cache.markup_items.clear();
                cache.markup_texture = None;
                (format!("Saved marked copy as {}.", saved.file_name), true)
            }
            Err(err) => (err, false),
        });
    }
    if close {
        cache.markup_shot = None;
        cache.markup_items.clear();
        cache.markup_texture = None;
        cache.markup_drag = None;
    }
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
    markup_target: &mut Option<Screenshot>,
) {
    let path = shot.path(root);
    let key = path.to_string_lossy().to_string();
    let tile_h = thumb_h
        + GAP_XS
        + TILE_TEXT_H
        + GAP_XS
        + TILE_TEXT_H
        + GAP_XS
        + TILE_ACTION_H
        + GAP_XS
        + TILE_ACTION_H;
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
                "edit-02",
                "MARKUP",
                &format!("Mark up screenshot of {game} from {when}"),
                muted_color(),
            ) {
                *markup_target = Some(shot.clone());
            }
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
