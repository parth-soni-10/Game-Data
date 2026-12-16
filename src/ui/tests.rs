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
fn count_labels_use_the_singular_at_one() {
    assert_eq!(count_label(1, "SESSION", "SESSIONS"), "1 SESSION");
    assert_eq!(count_label(1, "title", "titles"), "1 title");
    assert_eq!(count_label(0, "SESSION", "SESSIONS"), "0 SESSIONS");
    assert_eq!(count_label(2, "title", "titles"), "2 titles");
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
fn recap_stat_cards_fit_inside_the_home_page() {
    for width in [
        640.0 - SIDEBAR_W - PAGE_PAD * 2.0,
        1280.0 - SIDEBAR_W - PAGE_PAD * 2.0,
        1320.0 - SIDEBAR_W - PAGE_PAD * 2.0,
        1920.0 - SIDEBAR_W - PAGE_PAD * 2.0,
    ] {
        let card_w = recap_stat_card_width(width);
        let inner_w = recap_stat_inner_width(card_w);
        let outer_w = inner_w + STAT_CARD_CHROME;
        assert!(
            outer_w <= card_w + 0.5,
            "stat card overflow: outer {outer_w} > slot {card_w} at width {width}"
        );
        let used = outer_w * 4.0 + GAP_SM * 3.0;
        assert!(used <= width + 0.5, "stat row overflow: {used} > {width}");
    }
}

#[test]
fn posters_keep_three_by_four() {
    for width in [132.0, 160.0, 220.0] {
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
