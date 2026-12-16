use self::home::*;
use self::posters::*;
use self::sessions::*;
use self::settings::*;
use self::widgets::*;
use super::copy_key_with;
use super::*;

#[test]
fn copy_key_reports_failure_and_asks_to_try_again() {
    let failed = copy_key_with("key-123", |_| Err("clipboard busy".into()));
    assert_eq!(failed, "Copy failed — try again");
    let mut copied = String::new();
    let ok = copy_key_with("key-123", |text| {
        copied = text.to_string();
        Ok(())
    });
    assert_eq!(ok, "Key copied");
    assert_eq!(copied, "key-123");
}

#[test]
fn cover_texture_loads_cached_jpeg() {
    let dir = std::env::temp_dir().join(format!("gh-covers-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(dir.join("covers")).expect("temp dir");
    let img = image::RgbaImage::from_pixel(4, 2, image::Rgba([200, 30, 30, 255]));
    let mut bytes = Vec::new();
    {
        let mut encoder = image::codecs::jpeg::JpegEncoder::new(&mut bytes);
        encoder.encode_image(&img).expect("encode jpeg");
    }
    std::fs::write(dir.join("covers/730.jpg"), &bytes).expect("write cover");
    let ctx = egui::Context::default();
    let mut covers = CoverCache::default();
    let texture = cover_texture(&ctx, &mut covers, &dir, "730");
    assert!(texture.is_some());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn home_at_640_has_no_cut_poster_title_or_sideways_scroll() {
    let page = page_content_width(640.0);
    assert!((page + SIDEBAR_W + PAGE_PAD * 2.0 - 640.0).abs() < 0.5);
    assert!(home_header_stacked(page));
    assert!(home_controls_split(page));
    assert!(!home_side_by_side(page));
    assert_eq!(home_more_columns(page), 1);
    assert_eq!(totals_columns(page), 2);
    let (cols, tile) = grid_layout(page, 12);
    assert_eq!(cols, 2);
    let used = cols as f32 * tile + GAP_LG * (cols as f32 - 1.0);
    assert!(used <= page + 1.0, "grid overflows: {used} > {page}");
    let titles = [
        "Counter-Strike 2",
        "Euro Truck Simulator 2",
        "Elden Ring",
        "Hades II",
        "Cyberpunk 2077",
        "Red Dead Redemption 2",
        "Terraria",
        "Hollow Knight",
        "Baldur's Gate 3",
        "Stardew Valley",
        "Factorio",
        "DOOM Eternal",
    ];
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            Vec2::new(640.0, 900.0),
        )),
        ..Default::default()
    };
    let mut cut = Vec::new();
    let ctx = egui::Context::default();
    crate::ui_theme::install_fonts(&ctx);
    let mut output = ctx.run_ui(input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            for title in titles {
                let font = poster_title_font(ui, title, tile);
                let width = ui
                    .painter()
                    .layout_no_wrap(title.to_string(), font, Color32::WHITE)
                    .size()
                    .x;
                if width > tile + 0.5 {
                    cut.push(title);
                }
            }
        });
    });
    // epaint 0.38 panics when a TexturesDelta is dropped unapplied. This test
    // has no renderer, so clear the delta instead of uploading it.
    output.textures_delta.clear();
    assert!(cut.is_empty(), "poster titles cut at 640: {cut:?}");
}

#[test]
fn the_grid_fits_every_window() {
    for (width, count) in [
        (420.0_f32, 6usize),
        (532.0, 6),
        (704.0, 6),
        (712.0, 6),
        (1352.0, 6),
        (1992.0, 6),
        (712.0, 2),
    ] {
        let (cols, tile) = grid_layout(width, count);
        assert!((2..=TILE_MAX_COLS).contains(&cols), "columns: {cols}");
        assert!(
            (TILE_MIN_W..=TILE_MAX_W).contains(&tile),
            "tile size: {tile}"
        );
        let used = cols as f32 * tile + GAP_LG * (cols as f32 - 1.0);
        assert!(used <= width + 1.0, "tiles overflow: {used} > {width}");
    }
}

#[test]
fn a_short_last_row_is_balanced_when_it_fits() {
    // Six games at 1280 would leave a row of two; three and three is even.
    assert_eq!(grid_layout(712.0, 6).0, 3);
    // Six games at 1920 fit in one row of six.
    assert_eq!(grid_layout(1352.0, 6).0, 6);
}

#[test]
fn count_labels_use_the_singular_at_one() {
    assert_eq!(count_label(1, "SESSION", "SESSIONS"), "1 SESSION");
    assert_eq!(count_label(1, "title", "titles"), "1 title");
    assert_eq!(count_label(0, "SESSION", "SESSIONS"), "0 SESSIONS");
    assert_eq!(count_label(2, "title", "titles"), "2 titles");
}

#[test]
fn home_compact_fits_every_card_at_1280x800() {
    let content = page_content_width(1280.0);
    let (cols, tile) = grid_layout(content - SIDE_COL - GAP_LG, 4);
    let used = cols as f32 * tile + GAP_LG * (cols as f32 - 1.0);
    let games = games_section_height(cols, tile, 4);
    let more_col = ((used - GAP_LG) / 2.0).max(240.0);
    let weekly = week_card_height() + GAP_LG + heatmap_card_height(more_col, 3);
    let available = 446.0;
    assert!(home_compact(content, available, games, weekly));
    let compact_weekly = week_card_height() + GAP_LG + heatmap_card_height(SIDE_COL, 3);
    assert!(compact_weekly <= available);
    assert!(games + GAP_SM + 122.0 <= available);
    // A larger window keeps the usual layout.
    let content = page_content_width(1440.0);
    let (cols, tile) = grid_layout(content - SIDE_COL - GAP_LG, 4);
    let used = cols as f32 * tile + GAP_LG * (cols as f32 - 1.0);
    let games = games_section_height(cols, tile, 4);
    let more_col = ((used - GAP_LG) / 2.0).max(240.0);
    let weekly = week_card_height() + GAP_LG + heatmap_card_height(more_col, 3);
    assert!(!home_compact(content, 565.0, games, weekly));
    // The 640 layout stacks and is unchanged.
    assert!(!home_compact(
        page_content_width(640.0),
        385.0,
        500.0,
        500.0
    ));
}

#[test]
fn settings_compact_fits_the_core_cards_at_1280x800() {
    let page = page_content_width(1280.0);
    assert!(settings_compact(page, 800.0));
    // Phone and larger windows keep their usual layout.
    assert!(!settings_compact(page_content_width(640.0), 600.0));
    assert!(!settings_compact(page_content_width(1440.0), 900.0));
    assert!(!settings_compact(page, 900.0));
    // Two compact columns and their gap fit inside the page.
    let column = settings_column_width(page);
    assert!(column * 2.0 + GAP_LG <= page + 0.5);
}

#[test]
fn table_columns_fit_the_content_width() {
    for width in [
        1280.0_f32 - SIDEBAR_W - PAGE_PAD * 2.0 - 32.0,
        1920.0 - SIDEBAR_W - PAGE_PAD * 2.0 - 32.0,
    ] {
        let [game, store, started, hours, actions] = table_columns(width);
        let used = game + store + started + hours + actions + GAP_SM * 4.0;
        assert!(used <= width + 1.0, "columns overflow: {used} > {width}");
    }
}

#[test]
fn posters_keep_three_by_four() {
    for width in [TILE_MIN_W, 160.0, 220.0] {
        let ratio = width / poster_height(width);
        assert!((ratio - 0.75).abs() < 0.02, "ratio {ratio}");
    }
}

#[test]
fn placeholder_initials_are_one_or_two_letters() {
    assert_eq!(initials("Elden Ring"), "ER");
    assert_eq!(initials("Cyberpunk 2077"), "C2");
    assert_eq!(initials(""), "?");
}
