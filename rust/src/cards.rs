use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;

use ab_glyph::{FontArc, PxScale};
use chrono::{Datelike, Timelike};
use image::{Rgba, RgbaImage};
use imageproc::drawing::{
    draw_filled_circle_mut, draw_filled_rect_mut, draw_text_mut, text_size,
};
use imageproc::rect::Rect as ImageRect;

use crate::aggregate::{period_bounds, records_in_period, PeriodKind};
use crate::format::{fmt_duration, fmt_hours_short};
use crate::library::{
    all_badges, badge_labels, shelf_stats, Game, ShelfStats,
};
use crate::store::Session;
use crate::timeutil::{
    format_iso, local_date, local_midnight, local_naive, month_bounds, next_local_midnight,
    utcnow, year_bounds,
};

const WIDTH: u32 = 1080;
const HEIGHT: u32 = 1350;
const PROFILE_SIZE: u32 = 1080;
const BG_TOP: [u8; 3] = [18, 12, 40];
const BG_BOTTOM: [u8; 3] = [5, 3, 15];
const PANEL: [u8; 3] = [24, 18, 48];
const PANEL_SOFT: [u8; 3] = [32, 25, 60];
const TEXT: [u8; 3] = [255, 255, 255];
const MUTED: [u8; 3] = [156, 163, 175];
const ACCENT: [u8; 3] = [167, 139, 250];
const ACCENT_STRONG: [u8; 3] = [109, 74, 255];
const OK: [u8; 3] = [74, 222, 128];
const WARN: [u8; 3] = [251, 191, 36];
const PINK: [u8; 3] = [244, 114, 182];

fn color(rgb: [u8; 3]) -> Rgba<u8> {
    Rgba([rgb[0], rgb[1], rgb[2], 255])
}

struct Fonts {
    bold: Option<FontArc>,
    regular: Option<FontArc>,
}

impl Fonts {
    fn load() -> Self {
        Self {
            bold: load_font(true),
            regular: load_font(false),
        }
    }
}

fn load_font(bold: bool) -> Option<FontArc> {
    let candidates = if bold {
        [
            r"C:\Windows\Fonts\seguisb.ttf",
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\arialbd.ttf",
        ]
    } else {
        [
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
            r"C:\Windows\Fonts\segoeui.ttf",
        ]
    };
    for path in candidates {
        if let Ok(data) = fs::read(path) {
            if let Ok(font) = FontArc::try_from_vec(data) {
                return Some(font);
            }
        }
    }
    None
}

fn draw_text(
    image: &mut RgbaImage,
    font: Option<&FontArc>,
    size: f32,
    x: i32,
    y: i32,
    rgb: [u8; 3],
    text: &str,
) {
    if let Some(font) = font {
        draw_text_mut(
            image,
            color(rgb),
            x,
            y,
            PxScale::from(size),
            font,
            text,
        );
    }
}

fn text_width(font: &FontArc, size: f32, text: &str) -> u32 {
    text_size(PxScale::from(size), font, text).0
}

fn wrap_text(font: &FontArc, size: f32, max_width: u32, text: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let candidate = if current.is_empty() {
            word.to_string()
        } else {
            format!("{current} {word}")
        };
        if text_width(font, size, &candidate) <= max_width || current.is_empty() {
            current = candidate;
        } else {
            lines.push(current);
            current = word.to_string();
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

fn gradient(width: u32, height: u32) -> RgbaImage {
    let mut image = RgbaImage::new(width, height);
    for y in 0..height {
        let ratio = y as f32 / (height.max(2) - 1) as f32;
        let r = (BG_TOP[0] as f32 + (BG_BOTTOM[0] as f32 - BG_TOP[0] as f32) * ratio) as u8;
        let g = (BG_TOP[1] as f32 + (BG_BOTTOM[1] as f32 - BG_TOP[1] as f32) * ratio) as u8;
        let b = (BG_TOP[2] as f32 + (BG_BOTTOM[2] as f32 - BG_TOP[2] as f32) * ratio) as u8;
        for x in 0..width {
            image.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }
    image
}

fn rounded_rect(
    image: &mut RgbaImage,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    radius: i32,
    rgb: [u8; 3],
) {
    let fill = color(rgb);
    draw_filled_rect_mut(
        image,
        ImageRect::at(x + radius, y).of_size((width - radius * 2).max(1) as u32, height.max(1) as u32),
        fill,
    );
    draw_filled_rect_mut(
        image,
        ImageRect::at(x, y + radius).of_size(width.max(1) as u32, (height - radius * 2).max(1) as u32),
        fill,
    );
    for (cx, cy) in [
        (x + radius, y + radius),
        (x + width - radius, y + radius),
        (x + radius, y + height - radius),
        (x + width - radius, y + height - radius),
    ] {
        draw_filled_circle_mut(image, (cx, cy), radius, fill);
    }
}

fn tile(image: &mut RgbaImage, fonts: &Fonts, x: i32, y: i32, w: i32, h: i32, label: &str, value: &str, accent: [u8; 3]) {
    rounded_rect(image, x, y, w, h, 24, PANEL);
    rounded_rect(image, x, y, 8, h, 4, accent);
    draw_text(image, fonts.bold.as_ref(), 19.0, x + 30, y + 24, MUTED, &label.to_uppercase());
    draw_text(image, fonts.bold.as_ref(), 42.0, x + 30, y + 52, TEXT, value);
}

fn session_seconds_in_range(record: &Session, start: chrono::DateTime<chrono::Utc>, end: chrono::DateTime<chrono::Utc>) -> Option<(chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>, i64)> {
    let rec_start = record.start_dt()?;
    let rec_end = record.end_dt()?;
    if rec_end <= start || rec_start >= end {
        return None;
    }
    let clipped_start = rec_start.max(start);
    let clipped_end = rec_end.min(end);
    let seconds = (clipped_end - clipped_start).num_seconds();
    if seconds <= 0 {
        return None;
    }
    Some((clipped_start, clipped_end, seconds))
}

fn add_local_days(
    per_day: &mut HashMap<chrono::NaiveDate, i64>,
    mut cursor: chrono::DateTime<chrono::Utc>,
    end: chrono::DateTime<chrono::Utc>,
) {
    let mut guard = 0;
    while cursor < end && guard < 800 {
        guard += 1;
        let date = local_date(cursor);
        let next = next_local_midnight(date).unwrap_or(end);
        let segment_end = end.min(next);
        *per_day.entry(date).or_insert(0) += (segment_end - cursor).num_seconds().max(0);
        cursor = segment_end;
    }
}

#[derive(Clone, Debug, Default)]
pub struct WrappedStats {
    pub year: i32,
    pub month: u32,
    pub label: String,
    pub total_seconds: i64,
    pub sessions: i64,
    pub unique_games: usize,
    pub top: Vec<(String, i64)>,
    pub top_game: String,
    pub top_seconds: i64,
    pub longest_game: String,
    pub longest_seconds: i64,
    pub active_days: usize,
    pub days_in_month: i64,
    pub best_day: String,
    pub best_day_seconds: i64,
    pub avg_per_active_day: i64,
    pub avg_per_day: i64,
    pub shelf: ShelfStats,
}

pub fn build_wrapped(records: &[Session], games: &[Game], year: i32, month: u32) -> WrappedStats {
    let (start_date, end_date) = month_bounds(year, month);
    let start = local_midnight(start_date).unwrap_or_else(utcnow);
    let end = local_midnight(end_date).unwrap_or_else(utcnow);
    let mut per_game: HashMap<String, i64> = HashMap::new();
    let mut per_day: HashMap<chrono::NaiveDate, i64> = HashMap::new();
    let mut sessions = 0;
    let mut total = 0;
    let mut longest = (String::new(), 0);
    for record in records {
        if record.deleted {
            continue;
        }
        let Some((clipped_start, clipped_end, seconds)) = session_seconds_in_range(record, start, end) else {
            continue;
        };
        sessions += 1;
        total += seconds;
        *per_game.entry(record.game.clone()).or_insert(0) += seconds;
        add_local_days(&mut per_day, clipped_start, clipped_end);
        if record.duration >= longest.1 {
            longest = (record.game.clone(), record.duration);
        }
    }
    let mut top = per_game.into_iter().collect::<Vec<_>>();
    top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let top_game = top.first().map(|item| item.0.clone()).unwrap_or_default();
    let top_seconds = top.first().map(|item| item.1).unwrap_or(0);
    let active_days = per_day.len();
    let best = per_day.iter().max_by_key(|(_, seconds)| **seconds);
    let best_day = best
        .map(|(date, _)| date.format("%Y-%m-%d").to_string())
        .unwrap_or_default();
    let best_day_seconds = best.map(|(_, seconds)| *seconds).unwrap_or(0);
    let days_in_month = (end_date - start_date).num_days();
    WrappedStats {
        year,
        month,
        label: start_date.format("%B %Y").to_string(),
        total_seconds: total,
        sessions,
        unique_games: top.len(),
        top,
        top_game,
        top_seconds,
        longest_game: longest.0,
        longest_seconds: longest.1,
        active_days,
        days_in_month,
        best_day,
        best_day_seconds,
        avg_per_active_day: total / active_days.max(1) as i64,
        avg_per_day: total / days_in_month.max(1),
        shelf: shelf_stats(games, records, &[]),
    }
}

#[derive(Clone, Debug, Default)]
pub struct YearStats {
    pub year: i32,
    pub label: String,
    pub total_seconds: i64,
    pub sessions: i64,
    pub unique_games: usize,
    pub top: Vec<(String, i64)>,
    pub top_game: String,
    pub top_seconds: i64,
    pub longest_game: String,
    pub longest_seconds: i64,
    pub active_days: usize,
    pub elapsed_days: i64,
    pub longest_streak: usize,
    pub avg_per_active_day: i64,
    pub avg_per_day: i64,
    pub per_month: [i64; 12],
    pub best_month: u32,
    pub best_month_seconds: i64,
    pub per_genre: Vec<(String, i64)>,
    pub per_platform: Vec<(String, i64)>,
    pub part_of_day: HashMap<String, f64>,
    pub personality: (String, String),
    pub shelf: ShelfStats,
    pub completion_rate: f64,
    pub level: i32,
    pub badges: Vec<String>,
    pub top_rated: Vec<Game>,
}

pub fn build_year_wrapped(records: &[Session], games: &[Game], year: i32) -> YearStats {
    let (start_date, end_date) = year_bounds(year);
    let start = local_midnight(start_date).unwrap_or_else(utcnow);
    let end = local_midnight(end_date).unwrap_or_else(utcnow);
    let mut per_game: HashMap<String, i64> = HashMap::new();
    let mut per_day: HashMap<chrono::NaiveDate, i64> = HashMap::new();
    let mut per_month = [0i64; 12];
    let mut part_of_day: HashMap<String, f64> = HashMap::new();
    let mut sessions = 0;
    let mut total = 0;
    let mut longest = (String::new(), 0);
    for record in records {
        if record.deleted {
            continue;
        }
        let Some((clipped_start, clipped_end, seconds)) = session_seconds_in_range(record, start, end) else {
            continue;
        };
        sessions += 1;
        total += seconds;
        *per_game.entry(record.game.clone()).or_insert(0) += seconds;
        add_local_days(&mut per_day, clipped_start, clipped_end);
        let month_index = local_date(clipped_start).month0() as usize;
        per_month[month_index] += seconds;
        let mut cursor = clipped_start;
        while cursor < clipped_end {
            let next_hour = cursor + chrono::Duration::hours(1);
            let segment_end = clipped_end.min(next_hour);
            let hour = local_naive(cursor).hour();
            let bucket = if (5..12).contains(&hour) {
                "morning"
            } else if (12..18).contains(&hour) {
                "afternoon"
            } else if (18..22).contains(&hour) {
                "evening"
            } else {
                "night"
            };
            *part_of_day.entry(bucket.into()).or_insert(0.0) +=
                (segment_end - cursor).num_seconds() as f64;
            cursor = segment_end;
        }
        if record.duration >= longest.1 {
            longest = (record.game.clone(), record.duration);
        }
    }
    let mut top = per_game
        .iter()
        .map(|(name, seconds)| (name.clone(), *seconds))
        .collect::<Vec<_>>();
    top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let top_game = top.first().map(|item| item.0.clone()).unwrap_or_default();
    let top_seconds = top.first().map(|item| item.1).unwrap_or(0);
    let active_days = per_day.len();
    let mut days = per_day.keys().copied().collect::<Vec<_>>();
    days.sort();
    let mut longest_streak = 0;
    let mut current = 0;
    let mut previous = None;
    for day in days {
        if previous.map(|prev| day == prev + chrono::Duration::days(1)).unwrap_or(false) {
            current += 1;
        } else {
            current = 1;
        }
        longest_streak = longest_streak.max(current);
        previous = Some(day);
    }
    let weekend: i64 = per_day
        .iter()
        .filter(|(day, _)| day.weekday().num_days_from_monday() >= 5)
        .map(|(_, seconds)| *seconds)
        .sum();
    let today = local_date(utcnow());
    let mut elapsed_days = if chrono::NaiveDate::from_ymd_opt(year, 2, 29).is_some() {
        366
    } else {
        365
    };
    if year == today.year() {
        elapsed_days = (today - start_date).num_days() + 1;
    }
    let elapsed_days = elapsed_days.max(1);
    let game_genres = games
        .iter()
        .map(|game| (game.name.clone(), game.genres.clone()))
        .collect::<HashMap<_, _>>();
    let game_platforms = games
        .iter()
        .map(|game| (game.name.clone(), game.platform.clone()))
        .collect::<HashMap<_, _>>();
    let mut per_genre: HashMap<String, i64> = HashMap::new();
    let mut per_platform: HashMap<String, i64> = HashMap::new();
    for (name, seconds) in &per_game {
        for genre in game_genres.get(name).cloned().unwrap_or_else(|| vec!["Unsorted".into()]) {
            *per_genre.entry(genre).or_insert(0) += *seconds;
        }
        *per_platform
            .entry(game_platforms.get(name).cloned().unwrap_or_else(|| "PC".into()))
            .or_insert(0) += *seconds;
    }
    let mut per_genre = per_genre.into_iter().collect::<Vec<_>>();
    per_genre.sort_by(|a, b| b.1.cmp(&a.1));
    let mut per_platform = per_platform.into_iter().collect::<Vec<_>>();
    per_platform.sort_by(|a, b| b.1.cmp(&a.1));
    let shelf = shelf_stats(games, records, &[]);
    let top_share = if total > 0 { top_seconds as f64 / total as f64 } else { 0.0 };
    let night_share = if total > 0 {
        part_of_day.get("night").copied().unwrap_or(0.0) / total as f64
    } else {
        0.0
    };
    let weekend_share = if total > 0 { weekend as f64 / total as f64 } else { 0.0 };
    let personality = personality(
        top_share,
        night_share,
        weekend_share,
        longest.1,
        per_genre.len(),
        per_game.len(),
        active_days,
        &shelf,
    );
    let best_month_index = (0..12)
        .max_by_key(|index| per_month[*index])
        .unwrap_or(0);
    let best_month_seconds = per_month[best_month_index];
    let best_month = if best_month_seconds > 0 {
        (best_month_index + 1) as u32
    } else {
        0
    };
    YearStats {
        year,
        label: year.to_string(),
        total_seconds: total,
        sessions,
        unique_games: per_game.len(),
        top,
        top_game,
        top_seconds,
        longest_game: longest.0,
        longest_seconds: longest.1,
        active_days,
        elapsed_days,
        longest_streak,
        avg_per_active_day: total / active_days.max(1) as i64,
        avg_per_day: total / elapsed_days,
        per_month,
        best_month,
        best_month_seconds,
        per_genre,
        per_platform,
        part_of_day,
        personality,
        completion_rate: shelf.completion_rate,
        level: shelf.level,
        badges: shelf.badges.clone(),
        top_rated: shelf.top_rated.clone(),
        shelf,
    }
}

pub fn personality(
    top_share: f64,
    night_share: f64,
    weekend_share: f64,
    longest_seconds: i64,
    genres: usize,
    games: usize,
    active_days: usize,
    shelf: &ShelfStats,
) -> (String, String) {
    if top_share >= 0.55 && games > 0 {
        return (
            "The One-Game Devotee".into(),
            "You found your game and gave it your year. Loyalty looks good on you.".into(),
        );
    }
    if night_share >= 0.35 {
        return (
            "The Night Owl".into(),
            "The rest of the world sleeps; you queue for one more run.".into(),
        );
    }
    if shelf.completion_rate >= 55.0 && shelf.completed >= 3 {
        return (
            "The Completionist".into(),
            "Credits are not the end for you — they are the whole point.".into(),
        );
    }
    if weekend_share >= 0.45 {
        return (
            "The Weekend Warrior".into(),
            "Monday to Friday is recovery. Saturday is where the story happens.".into(),
        );
    }
    if genres >= 5 {
        return (
            "The Genre Nomad".into(),
            "No comfort zone, just a passport. One day roguelikes, the next RPGs.".into(),
        );
    }
    if longest_seconds >= 4 * 3600 {
        return (
            "The Marathoner".into(),
            "Four-hour sessions are a warm-up. You do not check the clock, you check the map.".into(),
        );
    }
    if active_days >= 120 {
        return (
            "The Daily Regular".into(),
            "You showed up more days than not. Consistency is a superpower.".into(),
        );
    }
    if games >= 12 {
        return (
            "The Backlog Explorer".into(),
            "So many worlds, so little loading-screen time. You kept sampling the buffet.".into(),
        );
    }
    (
        "The Free Player".into(),
        "No pattern, no pressure. You played what felt right, and that is the whole point.".into(),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareRange {
    AllTime,
    Week,
    Month,
    Year,
    CustomMonth,
}

#[derive(Clone, Debug, Default)]
pub struct ShareStats {
    pub range_label: String,
    pub game_label: String,
    pub store_label: String,
    pub total_seconds: i64,
    pub sessions: i64,
    pub unique_games: usize,
    pub top: Vec<(String, i64)>,
    pub stores: Vec<(String, i64)>,
    pub active_days: usize,
    pub longest_game: String,
    pub longest_seconds: i64,
    pub avg_per_active_day: i64,
}

pub fn build_share(
    records: &[Session],
    games: &[Game],
    range: ShareRange,
    custom_year: i32,
    custom_month: u32,
    game_filter: Option<&str>,
    store_filter: Option<&str>,
) -> ShareStats {
    let today = local_date(utcnow());
    let (selected, label) = match range {
        ShareRange::AllTime => (
            records
                .iter()
                .filter(|record| !record.deleted)
                .cloned()
                .collect::<Vec<_>>(),
            "All time".to_string(),
        ),
        ShareRange::Week => {
            let (start, end) = period_bounds(PeriodKind::Weekly, today);
            (
                records_in_period(records, start, end),
                "This week".to_string(),
            )
        }
        ShareRange::Month => {
            let (start, end) = period_bounds(PeriodKind::Monthly, today);
            (
                records_in_period(records, start, end),
                today.format("%B %Y").to_string(),
            )
        }
        ShareRange::Year => {
            let (start, end) = period_bounds(PeriodKind::Yearly, today);
            (
                records_in_period(records, start, end),
                today.year().to_string(),
            )
        }
        ShareRange::CustomMonth => {
            let first = chrono::NaiveDate::from_ymd_opt(custom_year, custom_month.clamp(1, 12), 1)
                .unwrap_or(today);
            let (start, end) = period_bounds(PeriodKind::Monthly, first);
            (
                records_in_period(records, start, end),
                first.format("%B %Y").to_string(),
            )
        }
    };
    let game_label = game_filter.unwrap_or("All games").to_string();
    let store_label = store_filter.unwrap_or("All operators").to_string();
    let mut total = 0;
    let mut sessions = 0;
    let mut per_game: HashMap<String, i64> = HashMap::new();
    let mut per_store: HashMap<String, i64> = HashMap::new();
    let mut days = HashSet::new();
    let mut longest = (String::new(), 0);
    for record in selected {
        if let Some(game) = game_filter {
            if !record.game.eq_ignore_ascii_case(game) {
                continue;
            }
        }
        let store = crate::shared::session_store(&record, games);
        if let Some(filter) = store_filter {
            if !store.eq_ignore_ascii_case(filter) {
                continue;
            }
        }
        sessions += 1;
        total += record.duration.max(0);
        *per_game.entry(record.game.clone()).or_insert(0) += record.duration.max(0);
        *per_store.entry(store).or_insert(0) += record.duration.max(0);
        if let Some(start) = record.start_dt() {
            days.insert(local_date(start));
        }
        if record.duration >= longest.1 {
            longest = (record.game.clone(), record.duration);
        }
    }
    let mut top = per_game.into_iter().collect::<Vec<_>>();
    top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut stores = per_store.into_iter().collect::<Vec<_>>();
    stores.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let active_days = days.len();
    ShareStats {
        range_label: label,
        game_label,
        store_label,
        total_seconds: total,
        sessions,
        unique_games: top.len(),
        top,
        stores,
        active_days,
        longest_game: longest.0,
        longest_seconds: longest.1,
        avg_per_active_day: total / active_days.max(1) as i64,
    }
}

pub fn share_summary(stats: &ShareStats) -> String {
    let hours = stats.total_seconds as f64 / 3600.0;
    let mut lines = vec![
        "Game Hours · share summary".to_string(),
        format!(
            "{} · {} · {}",
            stats.range_label, stats.game_label, stats.store_label
        ),
        format!(
            "{hours:.1} hours across {} sessions and {} games",
            stats.sessions, stats.unique_games
        ),
    ];
    if let Some((game, seconds)) = stats.top.first() {
        lines.push(format!("Top game: {game} ({})", fmt_duration(*seconds, false)));
    }
    if stats.longest_seconds > 0 {
        lines.push(format!(
            "Longest session: {} ({})",
            stats.longest_game,
            fmt_duration(stats.longest_seconds, false)
        ));
    }
    lines.push(format!("Active days: {}", stats.active_days));
    lines.join("\n")
}

pub fn render_share(stats: &ShareStats) -> RgbaImage {
    let fonts = Fonts::load();
    let mut image = gradient(WIDTH, HEIGHT);
    let width = WIDTH as i32;
    draw_text(&mut image, fonts.bold.as_ref(), 22.0, 64, 64, ACCENT, "GAME HOURS  ·  SHAREABLE SUMMARY");
    let title = format!("{}  ·  {}", stats.range_label, stats.game_label);
    let title_lines = fonts
        .bold
        .as_ref()
        .map(|font| wrap_text(font, 58.0, (width - 128) as u32, &title))
        .unwrap_or_default();
    let mut y = 112;
    for line in title_lines.iter().take(2) {
        draw_text(&mut image, fonts.bold.as_ref(), 58.0, 64, y, TEXT, line);
        y += 66;
    }
    draw_text(
        &mut image,
        fonts.regular.as_ref(),
        24.0,
        64,
        y + 4,
        MUTED,
        &format!("Operators: {}", stats.store_label),
    );
    let hours = stats.total_seconds as f64 / 3600.0;
    draw_text(&mut image, fonts.bold.as_ref(), 120.0, 64, y + 66, TEXT, &format!("{hours:.1}"));
    draw_text(&mut image, fonts.bold.as_ref(), 24.0, 72, y + 200, MUTED, "HOURS PLAYED");

    rounded_rect(&mut image, 64, y + 238, width - 128, 210, 30, PANEL);
    draw_text(&mut image, fonts.bold.as_ref(), 20.0, 96, y + 264, ACCENT, "TOP GAME");
    let top_name = stats.top.first().map(|(name, _)| name.as_str()).unwrap_or("Nothing tracked");
    let top_lines = fonts
        .bold
        .as_ref()
        .map(|font| wrap_text(font, 46.0, (width - 220) as u32, top_name))
        .unwrap_or_default();
    for (index, line) in top_lines.iter().take(2).enumerate() {
        draw_text(&mut image, fonts.bold.as_ref(), 46.0, 96, y + 296 + index as i32 * 54, TEXT, line);
    }
    draw_text(
        &mut image,
        fonts.regular.as_ref(),
        26.0,
        96,
        y + 402,
        OK,
        &stats
            .top
            .first()
            .map(|(_, seconds)| fmt_duration(*seconds, false))
            .unwrap_or_else(|| "No time yet".into()),
    );
    draw_filled_circle_mut(&mut image, (width - 150, y + 330), 52, Rgba([109, 74, 255, 190]));

    let gap = 18;
    let tile_w = (width - 128 - gap) / 2;
    let tile_y = y + 474;
    tile(&mut image, &fonts, 64, tile_y, tile_w, 124, "Sessions", &stats.sessions.to_string(), ACCENT);
    tile(&mut image, &fonts, 64 + tile_w + gap, tile_y, tile_w, 124, "Active days", &stats.active_days.to_string(), OK);
    tile(&mut image, &fonts, 64, tile_y + 140, tile_w, 124, "Longest session", &fmt_duration(stats.longest_seconds, false), WARN);
    tile(&mut image, &fonts, 64 + tile_w + gap, tile_y + 140, tile_w, 124, "Games", &stats.unique_games.to_string(), PINK);

    let mut list_y = tile_y + 300;
    draw_text(&mut image, fonts.bold.as_ref(), 20.0, 64, list_y, MUTED, "WHERE THE TIME WENT");
    list_y += 38;
    let rows = stats.top.iter().take(5).collect::<Vec<_>>();
    if rows.is_empty() {
        draw_text(&mut image, fonts.regular.as_ref(), 24.0, 64, list_y, MUTED, "No sessions match these filters.");
    } else {
        let max = rows.iter().map(|row| row.1).max().unwrap_or(1).max(1);
        let bar_left = 360;
        let bar_right = width - 180;
        for (name, seconds) in rows {
            draw_text(&mut image, fonts.bold.as_ref(), 23.0, 64, list_y + 2, TEXT, &name.chars().take(30).collect::<String>());
            rounded_rect(&mut image, bar_left, list_y + 6, bar_right - bar_left, 22, 11, PANEL_SOFT);
            let fill = ((bar_right - bar_left) as f32 * *seconds as f32 / max as f32).max(12.0) as i32;
            rounded_rect(&mut image, bar_left, list_y + 6, fill, 22, 11, ACCENT);
            draw_text(&mut image, fonts.bold.as_ref(), 20.0, bar_right + 16, list_y, MUTED, &fmt_duration(*seconds, false));
            list_y += 42;
        }
    }
    let store_text = stats
        .stores
        .iter()
        .take(5)
        .map(|(name, seconds)| format!("{name} {}", fmt_duration(*seconds, false)))
        .collect::<Vec<_>>()
        .join("  ·  ");
    draw_text(
        &mut image,
        fonts.regular.as_ref(),
        20.0,
        64,
        HEIGHT as i32 - 86,
        MUTED,
        &store_text,
    );
    draw_text(&mut image, fonts.regular.as_ref(), 20.0, 64, HEIGHT as i32 - 52, MUTED, "Tracked locally by Game Hours");
    draw_text(&mut image, fonts.bold.as_ref(), 18.0, width - 220, HEIGHT as i32 - 52, ACCENT, "NO BUTTONS. JUST HOURS.");
    image
}

#[derive(Clone, Debug, Default)]
pub struct ProfileStats {
    pub total: usize,
    pub reviewed: usize,
    pub completed: usize,
    pub favorites: usize,
    pub total_tracked_seconds: i64,
    pub level: i32,
    pub xp: i32,
    pub xp_to_next: i32,
    pub earned_badges: Vec<(String, String, String)>,
    pub locked_badges: Vec<(String, String, String)>,
    pub top_rated: Vec<Game>,
    pub most_played: Vec<(String, crate::library::TrackedStat)>,
}

pub fn build_profile(records: &[Session], games: &[Game]) -> ProfileStats {
    let stats = shelf_stats(games, records, &[]);
    let earned = badge_labels(&stats.badges);
    let locked = all_badges()
        .into_iter()
        .filter(|(key, _, _)| !stats.badges.iter().any(|value| value == key))
        .map(|(key, label, rule)| (key.to_string(), label.to_string(), rule.to_string()))
        .collect();
    ProfileStats {
        total: stats.total,
        reviewed: stats.reviewed,
        completed: stats.completed,
        favorites: stats.favorites,
        total_tracked_seconds: stats.total_tracked_seconds,
        level: stats.level,
        xp: stats.xp,
        xp_to_next: stats.xp_to_next,
        earned_badges: earned,
        locked_badges: locked,
        top_rated: stats.top_rated,
        most_played: stats.most_played,
    }
}

fn draw_wrapped_header(image: &mut RgbaImage, fonts: &Fonts, label: &str, hours: f64, sessions: i64, unique: usize) {
    draw_text(image, fonts.bold.as_ref(), 22.0, 72, 70, ACCENT, "GAME HOURS  ·  MONTHLY WRAPPED");
    draw_text(image, fonts.bold.as_ref(), 78.0, 72, 112, TEXT, label);
    let headline = if hours >= 0.1 {
        format!("{hours:.1} hours")
    } else {
        "No tracked time".into()
    };
    draw_text(image, fonts.bold.as_ref(), 54.0, 72, 214, TEXT, &headline);
    let subtitle = if sessions > 0 {
        format!("across {sessions} sessions and {unique} games")
    } else {
        "Add a session and the month starts writing itself".into()
    };
    draw_text(image, fonts.regular.as_ref(), 27.0, 72, 282, MUTED, &subtitle);
}

pub fn render_wrapped(stats: &WrappedStats) -> RgbaImage {
    let fonts = Fonts::load();
    let mut image = gradient(WIDTH, HEIGHT);
    let hours = stats.total_seconds as f64 / 3600.0;
    draw_wrapped_header(&mut image, &fonts, &stats.label, hours, stats.sessions, stats.unique_games);

    rounded_rect(&mut image, 72, 352, WIDTH as i32 - 144, 258, 34, PANEL);
    draw_text(&mut image, fonts.bold.as_ref(), 20.0, 108, 384, ACCENT, "MOST PLAYED");
    let top_lines = fonts
        .bold
        .as_ref()
        .map(|font| wrap_text(font, 48.0, WIDTH - 260, &stats.top_game))
        .unwrap_or_default();
    let mut y = 424;
    for line in top_lines.iter().take(2) {
        draw_text(&mut image, fonts.bold.as_ref(), 48.0, 108, y, TEXT, line);
        y += 58;
    }
    draw_text(
        &mut image,
        fonts.regular.as_ref(),
        28.0,
        108,
        552,
        OK,
        &if stats.top_seconds > 0 {
            fmt_duration(stats.top_seconds, false)
        } else {
            "Nothing tracked yet".into()
        },
    );
    draw_filled_circle_mut(&mut image, (WIDTH as i32 - 172, 468), 64, Rgba([109, 74, 255, 200]));

    let gap = 20;
    let left = 72;
    let width = (WIDTH as i32 - 144 - gap) / 2;
    tile(&mut image, &fonts, left, 646, width, 154, "Active days", &format!("{}/{}", stats.active_days, stats.days_in_month), OK);
    tile(&mut image, &fonts, left + width + gap, 646, width, 154, "Longest session", &fmt_duration(stats.longest_seconds, false), WARN);
    tile(&mut image, &fonts, left, 820, width, 154, "Avg / active day", &fmt_duration(stats.avg_per_active_day, false), ACCENT);
    tile(&mut image, &fonts, left + width + gap, 820, width, 154, "Games played", &stats.unique_games.to_string(), PINK);

    draw_text(&mut image, fonts.bold.as_ref(), 20.0, 72, 1012, MUTED, "WHERE THE TIME WENT");
    let rows = stats.top.iter().take(5).collect::<Vec<_>>();
    if rows.is_empty() {
        draw_text(
            &mut image,
            fonts.regular.as_ref(),
            28.0,
            72,
            1052,
            MUTED,
            "No sessions yet — launch anything and it is tracked automatically.",
        );
    } else {
        let max = rows.iter().map(|row| row.1).max().unwrap_or(1);
        let bar_left = 390;
        let bar_right = WIDTH as i32 - 190;
        let mut y = 1052;
        for (name, seconds) in rows {
            draw_text(&mut image, fonts.bold.as_ref(), 24.0, 72, y + 2, TEXT, &name.chars().take(32).collect::<String>());
            let fraction = *seconds as f32 / max.max(1) as f32;
            rounded_rect(&mut image, bar_left, y + 6, bar_right - bar_left, 24, 12, PANEL_SOFT);
            let fill_width = ((bar_right - bar_left) as f32 * fraction).max(14.0) as i32;
            rounded_rect(&mut image, bar_left, y + 6, fill_width, 24, 12, ACCENT);
            draw_text(&mut image, fonts.bold.as_ref(), 21.0, bar_right + 18, y, MUTED, &fmt_duration(*seconds, false));
            y += 46;
        }
    }
    draw_text(&mut image, fonts.regular.as_ref(), 20.0, 72, HEIGHT as i32 - 54, MUTED, "Tracked automatically by Game Hours");
    draw_text(&mut image, fonts.bold.as_ref(), 18.0, WIDTH as i32 - 220, HEIGHT as i32 - 54, ACCENT, "NO BUTTONS. JUST HOURS.");
    image
}

pub fn render_year(stats: &YearStats) -> RgbaImage {
    let fonts = Fonts::load();
    let width = WIDTH as i32;
    let height = 1920i32;
    let mut image = gradient(WIDTH, 1920);
    draw_text(&mut image, fonts.bold.as_ref(), 22.0, 64, 60, ACCENT, &format!("GAME HOURS  ·  {} IN REVIEW", stats.label));
    let hours = stats.total_seconds as f64 / 3600.0;
    draw_text(&mut image, fonts.bold.as_ref(), 150.0, 64, 112, TEXT, &format!("{hours:.1}"));
    draw_text(&mut image, fonts.bold.as_ref(), 26.0, 76, 286, MUTED, "HOURS PLAYED");
    draw_text(
        &mut image,
        fonts.regular.as_ref(),
        28.0,
        64,
        330,
        MUTED,
        &format!("{} sessions · {} games · {} days", stats.sessions, stats.unique_games, stats.active_days),
    );
    rounded_rect(&mut image, 64, 400, width - 128, 240, 34, PANEL);
    draw_text(&mut image, fonts.bold.as_ref(), 20.0, 100, 430, ACCENT, "YOUR #1 GAME");
    let name = if stats.top_game.is_empty() { "Nothing tracked" } else { stats.top_game.as_str() };
    let lines = fonts
        .bold
        .as_ref()
        .map(|font| wrap_text(font, 54.0, (WIDTH as i32 - 250) as u32, name))
        .unwrap_or_default();
    for (index, line) in lines.iter().take(2).enumerate() {
        draw_text(&mut image, fonts.bold.as_ref(), 54.0, 100, 470 + index as i32 * 62, TEXT, line);
    }
    let top_duration = if stats.top_seconds > 0 {
        fmt_duration(stats.top_seconds, false)
    } else {
        "Launch a game and the year starts.".to_string()
    };
    draw_text(&mut image, fonts.regular.as_ref(), 28.0, 100, 584, OK, &top_duration);
    draw_filled_circle_mut(&mut image, (width - 160, 516), 64, Rgba([109, 74, 255, 200]));

    let gap = 18;
    let tile_w = (width - 128 - gap) / 2;
    let best_month_label = if stats.best_month > 0 {
        month_name(stats.best_month)
    } else {
        "—".to_string()
    };
    tile(&mut image, &fonts, 64, 674, tile_w, 128, "Sessions", &stats.sessions.to_string(), ACCENT);
    tile(&mut image, &fonts, 64 + tile_w + gap, 674, tile_w, 128, "Longest session", &fmt_duration(stats.longest_seconds, false), WARN);
    tile(&mut image, &fonts, 64, 820, tile_w, 128, "Best streak", &format!("{} days", stats.longest_streak), OK);
    tile(&mut image, &fonts, 64 + tile_w + gap, 820, tile_w, 128, "Best month", &best_month_label, PINK);

    draw_text(&mut image, fonts.bold.as_ref(), 20.0, 64, 996, MUTED, "YOUR YEAR, MONTH BY MONTH");
    let months = ["J", "F", "M", "A", "M", "J", "J", "A", "S", "O", "N", "D"];
    let peak = stats.per_month.iter().copied().max().unwrap_or(0).max(1);
    let chart_left = 86;
    let chart_right = width - 70;
    let chart_top = 1040;
    let chart_bottom = 1236;
    let bar_width = (chart_right - chart_left) / 12;
    for (index, seconds) in stats.per_month.iter().enumerate() {
        let x0 = chart_left + index as i32 * bar_width + 6;
        let x1 = chart_left + (index as i32 + 1) * bar_width - 6;
        let bar_height = ((chart_bottom - chart_top) as f32 * (*seconds as f32 / peak as f32)) as i32;
        let accent = if index as u32 + 1 == stats.best_month { ACCENT } else { ACCENT_STRONG };
        rounded_rect(&mut image, x0, chart_bottom - bar_height, x1 - x0, bar_height.max(1), 8, accent);
        draw_text(&mut image, fonts.regular.as_ref(), 17.0, x0 + (x1 - x0) / 2 - 7, chart_bottom + 12, MUTED, months[index]);
    }
    if stats.best_month > 0 {
        draw_text(
            &mut image,
            fonts.bold.as_ref(),
            24.0,
            64,
            1286,
            TEXT,
            &format!("Best month: {} ({})", month_name(stats.best_month), fmt_duration(stats.best_month_seconds, false)),
        );
    }
    rounded_rect(&mut image, 64, 1346, width - 128, 180, 30, PANEL);
    draw_text(&mut image, fonts.bold.as_ref(), 20.0, 100, 1376, ACCENT, "YOUR GAMING PERSONALITY");
    draw_text(&mut image, fonts.bold.as_ref(), 44.0, 100, 1412, TEXT, &stats.personality.0);
    if let Some(font) = fonts.regular.as_ref() {
        for (index, line) in wrap_text(font, 24.0, (width - 240) as u32, &stats.personality.1).iter().take(2).enumerate() {
            draw_text(&mut image, fonts.regular.as_ref(), 24.0, 100, 1470 + index as i32 * 30, MUTED, line);
        }
    }
    draw_text(&mut image, fonts.bold.as_ref(), 20.0, 64, 1566, MUTED, "TOP GAMES");
    let mut y = 1606;
    for (rank, (name, seconds)) in stats.top.iter().take(4).enumerate() {
        draw_text(&mut image, fonts.bold.as_ref(), 26.0, 72, y, ACCENT, &format!("{:02}", rank + 1));
        draw_text(&mut image, fonts.bold.as_ref(), 27.0, 148, y, TEXT, &name.chars().take(36).collect::<String>());
        draw_text(&mut image, fonts.bold.as_ref(), 24.0, width - 260, y, MUTED, &fmt_duration(*seconds, false));
        y += 52;
    }
    if stats.top.is_empty() {
        draw_text(&mut image, fonts.regular.as_ref(), 26.0, 64, 1606, MUTED, "No sessions yet — next year has a clean page.");
    }
    let platform = stats.per_platform.iter().take(4).map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ");
    let platform = if platform.is_empty() { "PC".to_string() } else { platform };
    let genres = stats.per_genre.iter().take(4).map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ");
    let genres = if genres.is_empty() { "Every genre".to_string() } else { genres };
    draw_text(&mut image, fonts.bold.as_ref(), 22.0, 64, height - 120, PINK, &platform);
    draw_text(&mut image, fonts.bold.as_ref(), 22.0, 64, height - 86, ACCENT, &genres);
    draw_text(
        &mut image,
        fonts.regular.as_ref(),
        20.0,
        64,
        height - 52,
        MUTED,
        &format!("Level {} · {:.0}% completion · Game Hours", stats.level, stats.completion_rate),
    );
    image
}

fn month_name(month: u32) -> String {
    chrono::NaiveDate::from_ymd_opt(2000, month.clamp(1, 12), 1)
        .map(|date| date.format("%B").to_string())
        .unwrap_or_default()
}

pub fn render_profile(stats: &ProfileStats) -> RgbaImage {
    let fonts = Fonts::load();
    let mut image = gradient(PROFILE_SIZE, PROFILE_SIZE);
    let width = PROFILE_SIZE as i32;
    draw_text(&mut image, fonts.bold.as_ref(), 20.0, 64, 58, ACCENT, "GAME HOURS  ·  PLAYER CARD");
    draw_text(&mut image, fonts.bold.as_ref(), 64.0, 64, 96, TEXT, "PLAYER ONE");
    draw_text(&mut image, fonts.regular.as_ref(), 24.0, 64, 172, MUTED, "Every hour measured automatically");
    rounded_rect(&mut image, width - 300, 66, 236, 186, 30, PANEL);
    draw_text(&mut image, fonts.bold.as_ref(), 19.0, width - 258, 84, MUTED, "LEVEL");
    draw_text(&mut image, fonts.bold.as_ref(), 82.0, width - 258, 110, TEXT, &stats.level.to_string());
    let progress = (1.0 - stats.xp_to_next as f32 / 250.0).clamp(0.0, 1.0);
    rounded_rect(&mut image, width - 258, 212, 158, 14, 7, PANEL_SOFT);
    rounded_rect(&mut image, width - 258, 212, ((158.0 * progress) as i32).max(10), 14, 7, ACCENT);
    let gap = 18;
    let card_w = (width - 128 - gap) / 2;
    let tiles = [
        ("Hours tracked", fmt_duration(stats.total_tracked_seconds, false), ACCENT),
        ("Games on shelf", stats.total.to_string(), OK),
        ("Completed", stats.completed.to_string(), WARN),
        ("Reviews written", stats.reviewed.to_string(), PINK),
    ];
    for (index, (label, value, accent)) in tiles.iter().enumerate() {
        let column = index % 2;
        let row = index / 2;
        let x0 = 64 + column as i32 * (card_w + gap);
        let y0 = 270 + row as i32 * 146;
        tile(&mut image, &fonts, x0, y0, card_w, 128, label, value, *accent);
    }
    draw_text(&mut image, fonts.bold.as_ref(), 20.0, 64, 590, MUTED, "BADGES");
    let mut x = 64;
    let mut y = 626;
    for (_key, label, _rule) in &stats.earned_badges {
        let font = fonts.bold.as_ref();
        let pill_w = font.map(|font| text_width(font, 21.0, label) as i32 + 46).unwrap_or(140);
        if x + pill_w > width - 64 {
            x = 64;
            y += 52;
        }
        rounded_rect(&mut image, x, y, pill_w, 38, 19, ACCENT_STRONG);
        draw_text(&mut image, fonts.bold.as_ref(), 21.0, x + 23, y + 8, TEXT, label);
        x += pill_w + 10;
    }
    if stats.earned_badges.is_empty() {
        draw_text(&mut image, fonts.regular.as_ref(), 24.0, 64, 626, MUTED, "Your first badge is one review away.");
        y += 52;
    }
    x = 64;
    y += 52;
    for (_key, label, _rule) in stats.locked_badges.iter().take(5) {
        let font = fonts.regular.as_ref();
        let pill_w = font.map(|font| text_width(font, 19.0, label) as i32 + 38).unwrap_or(120);
        if x + pill_w > width - 64 {
            x = 64;
            y += 44;
        }
        draw_text(&mut image, fonts.regular.as_ref(), 19.0, x, y + 6, MUTED, label);
        x += pill_w + 10;
    }
    draw_text(&mut image, fonts.bold.as_ref(), 20.0, 64, y + 64, MUTED, "TOP OF THE SHELF");
    y += 102;
    if stats.top_rated.is_empty() {
        draw_text(&mut image, fonts.regular.as_ref(), 26.0, 64, y, MUTED, "Rate a game and it shows up here.");
    }
    for game in stats.top_rated.iter().take(4) {
        draw_text(&mut image, fonts.bold.as_ref(), 27.0, 64, y, TEXT, &game.name.chars().take(38).collect::<String>());
        draw_text(&mut image, fonts.bold.as_ref(), 26.0, width - 290, y, WARN, &crate::library::rating_stars(game.rating));
        y += 46;
    }
    draw_text(&mut image, fonts.regular.as_ref(), 20.0, 64, PROFILE_SIZE as i32 - 54, MUTED, "Every verdict, every hour, kept in order.");
    draw_text(&mut image, fonts.bold.as_ref(), 20.0, width - 210, PROFILE_SIZE as i32 - 54, ACCENT, "GAME HOURS");
    image
}

pub fn wrapped_summary(stats: &WrappedStats) -> String {
    let hours = stats.total_seconds as f64 / 3600.0;
    let mut lines = vec![
        format!("Game Hours · {} wrapped", stats.label),
        format!("{hours:.1} hours across {} sessions and {} games.", stats.sessions, stats.unique_games),
    ];
    if !stats.top_game.is_empty() {
        lines.push(format!("Most played: {} ({}).", stats.top_game, fmt_duration(stats.top_seconds, false)));
    }
    if stats.longest_seconds > 0 {
        lines.push(format!("Longest session: {} ({}).", stats.longest_game, fmt_duration(stats.longest_seconds, false)));
    }
    lines.push(format!("Active days: {}/{}.", stats.active_days, stats.days_in_month));
    if !stats.best_day.is_empty() {
        lines.push(format!("Biggest day: {} ({}).", stats.best_day, fmt_duration(stats.best_day_seconds, false)));
    }
    lines.join("\n")
}

pub fn year_summary(stats: &YearStats) -> String {
    let hours = stats.total_seconds as f64 / 3600.0;
    let mut lines = vec![
        format!("Game Hours · {} in review", stats.label),
        format!("{hours:.1} hours · {} sessions · {} games", stats.sessions, stats.unique_games),
    ];
    if !stats.top_game.is_empty() {
        lines.push(format!("Top game: {} ({}).", stats.top_game, fmt_duration(stats.top_seconds, false)));
    }
    if stats.longest_seconds > 0 {
        lines.push(format!("Longest session: {} ({}).", stats.longest_game, fmt_duration(stats.longest_seconds, false)));
    }
    lines.push(format!(
        "Active {} days · best streak {} days · {}",
        stats.active_days, stats.longest_streak, stats.personality.0
    ));
    lines.join("\n")
}

pub fn profile_summary(stats: &ProfileStats) -> String {
    let badges = stats
        .earned_badges
        .iter()
        .map(|(_, label, _)| label.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let mut lines = vec![
        format!("Game Hours · Level {} player card", stats.level),
        format!("{} games on the shelf · {} reviews · {} completed", stats.total, stats.reviewed, stats.completed),
        format!("{} tracked · {} favourites", fmt_duration(stats.total_tracked_seconds, false), stats.favorites),
    ];
    if !badges.is_empty() {
        lines.push(format!("Badges: {badges}"));
    }
    lines.join("\n")
}

pub fn save_card(image: &RgbaImage, path: &Path) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    image.save(path)?;
    Ok(())
}

pub fn _unused(_: BTreeMap<String, i64>, _: HashSet<String>, _: &str) {
    let _ = fmt_hours_short(0);
    let _ = local_naive(utcnow());
    let _ = format_iso(utcnow());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Game;
    use crate::store::Session;
    use chrono::Datelike;
    use serde_json::Map;

    fn sample() -> (Vec<Session>, Vec<Game>) {
        let now = utcnow();
        let start = now - chrono::Duration::hours(3);
        let session = Session {
            id: "card-test".into(),
            game: "Test Game".into(),
            start: format_iso(start),
            end: format_iso(now),
            duration: 3 * 3600,
            deleted: false,
            extra: Map::new(),
        };
        let mut game = Game::default();
        game.name = "Test Game".into();
        game.status = "completed".into();
        game.rating = 4.5;
        game.genres = vec!["RPG".into()];
        game.platform = "PC".into();
        (vec![session], vec![game])
    }

    #[test]
    fn share_filters_by_game_and_store() {
        let now = utcnow();
        let mut steam_extra = Map::new();
        steam_extra.insert("store".into(), serde_json::Value::String("Steam".into()));
        let mut epic_extra = Map::new();
        epic_extra.insert("store".into(), serde_json::Value::String("Epic".into()));
        let records = vec![
            Session {
                id: "share-steam".into(),
                game: "Test Game".into(),
                start: format_iso(now - chrono::Duration::hours(2)),
                end: format_iso(now),
                duration: 7200,
                deleted: false,
                extra: steam_extra,
            },
            Session {
                id: "share-epic".into(),
                game: "Test Game".into(),
                start: format_iso(now - chrono::Duration::hours(1)),
                end: format_iso(now),
                duration: 3600,
                deleted: false,
                extra: epic_extra,
            },
        ];
        let mut game = Game::default();
        game.name = "Test Game".into();
        game.store = "Steam".into();
        let stats = build_share(
            &records,
            &[game],
            ShareRange::AllTime,
            2026,
            12,
            Some("Test Game"),
            Some("Steam"),
        );
        assert_eq!(stats.total_seconds, 7200);
        assert_eq!(stats.sessions, 1);
        assert_eq!(stats.stores, vec![("Steam".into(), 7200)]);
        let image = render_share(&stats);
        assert_eq!(image.dimensions(), (WIDTH, HEIGHT));
        assert!(!share_summary(&stats).is_empty());
    }

    #[test]
    fn empty_year_has_no_best_month() {
        let year = build_year_wrapped(&[], &[], 2026);
        assert_eq!(year.best_month, 0);
        assert_eq!(year.best_month_seconds, 0);
        let image = render_year(&year);
        assert_eq!(image.dimensions(), (WIDTH, 1920));
    }

    #[test]
    fn renders_all_cards_without_panicking() {
        let (records, games) = sample();
        let date = local_date(utcnow());
        let wrapped = build_wrapped(&records, &games, date.year(), date.month());
        let image = render_wrapped(&wrapped);
        assert_eq!(image.dimensions(), (WIDTH, HEIGHT));
        let year = build_year_wrapped(&records, &games, date.year());
        let image = render_year(&year);
        assert_eq!(image.dimensions(), (WIDTH, 1920));
        let profile = build_profile(&records, &games);
        let image = render_profile(&profile);
        assert_eq!(image.dimensions(), (PROFILE_SIZE, PROFILE_SIZE));
        assert!(!wrapped_summary(&wrapped).is_empty());
        assert!(!year_summary(&year).is_empty());
        assert!(!profile_summary(&profile).is_empty());
    }
}
