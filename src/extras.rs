//! Local progress extras kept apart from tracked sessions:
//! imported or manual past hours (baselines), per-game platform tags, backlog
//! planning, a yearly finish goal, counters and milestones.
//!
//! Everything here comes from real local data. Nothing invents hours.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::store::Session;

pub const PLATFORMS: [&str; 6] = ["Steam", "Epic", "GOG", "Console", "Emulator", "Other"];
pub const BACKLOG_STATUSES: [&str; 6] = [
    "backlog",
    "playing",
    "on_hold",
    "finished",
    "completed",
    "dropped",
];

/// True for a status that counts as finished/beaten.
pub fn is_finished_status(status: &str) -> bool {
    matches!(status, "finished" | "completed" | "beaten")
}

fn game_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Clean a price entered for a game. Only finite positive prices count,
/// rounded to cents and capped at 100,000; anything else means no price.
pub fn parse_price_value(price: f64) -> Option<f64> {
    if !price.is_finite() || price <= 0.0 {
        return None;
    }
    let rounded = (price.min(100_000.0) * 100.0).round() / 100.0;
    (rounded > 0.0).then_some(rounded)
}

fn clean_platform(value: &str) -> String {
    let trimmed = value.trim();
    PLATFORMS
        .iter()
        .find(|item| item.eq_ignore_ascii_case(trimmed))
        .map(|item| (*item).to_string())
        .unwrap_or_else(|| "Other".to_string())
}

/// One manual game entry for retro, demo, Japanese or itch releases.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ManualGame {
    pub name: String,
    pub platform: String,
    pub cover: String,
    pub added_on: String,
}

/// One saved Library filter view.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct LibraryView {
    pub name: String,
    pub store: String,
    pub genre: String,
    pub year: String,
    pub length: String,
    pub status: String,
}

/// Split a pasted list of game names on lines, commas or semicolons.
/// Blank names are dropped and duplicates (ignoring case) are kept once.
pub fn batch_game_names(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for raw in input.split(['\n', '\r', ',', ';']) {
        let name: String = raw.trim().chars().take(120).collect();
        let key = name.to_lowercase();
        if key.is_empty() || !seen.insert(key) {
            continue;
        }
        out.push(name);
        if out.len() >= 200 {
            break;
        }
    }
    out
}

/// One imported or manual past-hours row. It is never a session and never
/// enters the tracked session ledger or the web upload.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Baseline {
    pub id: String,
    pub game: String,
    pub platform: String,
    pub seconds: i64,
    /// "manual", "steam", "gog" or "epic".
    pub source: String,
    pub added: String,
    /// Date the old hours are from (YYYY-MM-DD), chosen by the user. Kept
    /// apart from tracked sessions and never rewritten by sync or re-import.
    #[serde(default)]
    pub played_on: String,
}

impl Default for Baseline {
    fn default() -> Self {
        Self {
            id: uuid::Uuid::new_v4().simple().to_string(),
            game: String::new(),
            platform: "Other".into(),
            seconds: 0,
            source: "manual".into(),
            added: String::new(),
            played_on: String::new(),
        }
    }
}

/// True when `text` is a real calendar date in YYYY-MM-DD form.
pub fn valid_before_date(text: &str) -> bool {
    chrono::NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").is_ok()
}

fn clean_before_date(text: &str) -> String {
    let trimmed = text.trim();
    if valid_before_date(trimmed) {
        trimmed.to_string()
    } else {
        String::new()
    }
}

impl Baseline {
    pub fn hours(&self) -> f64 {
        self.seconds.max(0) as f64 / 3600.0
    }

    pub fn source_label(&self) -> &str {
        match self.source.as_str() {
            "manual" => "Added by hand",
            "steam" => "Steam local files",
            "gog" => "GOG files",
            "epic" => "Epic files",
            "playnite" => "Playnite library",
            _ => "Imported",
        }
    }

    /// Plain honest label: these are hours from before Game Hours, with the
    /// date if one was recorded. Never mixed into tracked totals.
    pub fn before_game_date(&self) -> &str {
        if self.played_on.trim().is_empty() {
            "date not set"
        } else {
            self.played_on.trim()
        }
    }

    pub fn before_game_label(&self) -> String {
        format!(
            "{} before Game Hours ({})",
            crate::format::fmt_duration(self.seconds.max(0), false),
            self.before_game_date()
        )
    }
}

/// Backlog plan for one game.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Backlog {
    /// backlog, playing, finished or dropped.
    pub status: String,
    /// User's expected length in hours. 0 means not set.
    pub expected_hours: f64,
    /// Local date the game was marked finished, if it was.
    pub finished_on: Option<String>,
    /// Local date the game was started (playing, on hold or finished), if known.
    #[serde(default)]
    pub started_on: Option<String>,
    /// Local date the game entered the backlog or plan, when known.
    pub added_on: Option<String>,
    /// Optional local finish-by date chosen by the user (YYYY-MM-DD).
    #[serde(default)]
    pub target_date: Option<String>,
    /// Optional planned hours per week; 0 means not set. Target date and
    /// weekly hours are mutually exclusive: setting one clears the other.
    #[serde(default)]
    pub hours_per_week: f64,
}

impl Default for Backlog {
    fn default() -> Self {
        Self {
            status: "backlog".into(),
            expected_hours: 0.0,
            finished_on: None,
            started_on: None,
            added_on: None,
            target_date: None,
            hours_per_week: 0.0,
        }
    }
}

/// Per-game half-star rating, one-line verdict and notes.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct GameReview {
    /// Half-star score: 1 = half a star, 10 = five stars. 0 = unrated.
    pub half_stars: u8,
    pub verdict: String,
    pub notes: String,
}

impl GameReview {
    pub fn stars(&self) -> f32 {
        self.half_stars.min(10) as f32 / 2.0
    }

    pub fn stars_label(&self) -> String {
        if self.half_stars == 0 {
            "Unrated".into()
        } else {
            format!("{:.1} / 5 stars", self.stars())
        }
    }
}

/// A named custom shelf of games, in the user's chosen order.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Shelf {
    pub id: String,
    pub name: String,
    pub games: Vec<String>,
}

/// One tier row in the tier list.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct TierRow {
    pub id: String,
    pub label: String,
    pub games: Vec<String>,
}

/// A tier list of games with unranked games kept apart.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct TierList {
    pub rows: Vec<TierRow>,
    pub unranked: Vec<String>,
}

impl Default for TierList {
    fn default() -> Self {
        Self {
            rows: ["S", "A", "B", "C", "D"]
                .into_iter()
                .map(|label| TierRow {
                    id: label.to_lowercase(),
                    label: label.into(),
                    games: Vec::new(),
                })
                .collect(),
            unranked: Vec::new(),
        }
    }
}

impl TierList {
    #[allow(dead_code)]
    pub fn label_for(&self, game: &str) -> Option<&str> {
        let key = game_key(game);
        self.rows
            .iter()
            .find(|row| row.games.iter().any(|item| game_key(item) == key))
            .map(|row| row.label.as_str())
    }

    fn remove_game(&mut self, key: &str) {
        for row in &mut self.rows {
            row.games.retain(|item| game_key(item) != key);
        }
        self.unranked.retain(|item| game_key(item) != key);
    }

    /// Place one game in a tier row (or unranked when `row_id` is empty).
    pub fn assign(&mut self, game: &str, row_id: &str) -> bool {
        let name = game.trim();
        let key = game_key(name);
        if key.is_empty() {
            return false;
        }
        if !row_id.trim().is_empty() && !self.rows.iter().any(|row| row.id == row_id) {
            return false;
        }
        self.remove_game(&key);
        if row_id.trim().is_empty() {
            self.unranked.push(name.to_string());
            return true;
        }
        if let Some(row) = self.rows.iter_mut().find(|row| row.id == row_id) {
            row.games.push(name.to_string());
        }
        true
    }

    pub fn unassign(&mut self, game: &str) -> bool {
        let key = game_key(game);
        let before =
            self.rows.iter().map(|row| row.games.len()).sum::<usize>() + self.unranked.len();
        self.remove_game(&key);
        let after =
            self.rows.iter().map(|row| row.games.len()).sum::<usize>() + self.unranked.len();
        before != after
    }

    pub fn reorder_row_games(&mut self, row_id: Option<&str>, from: usize, to: usize) -> bool {
        let list = match row_id {
            Some(id) => match self.rows.iter_mut().find(|row| row.id == id) {
                Some(row) => &mut row.games,
                None => return false,
            },
            None => &mut self.unranked,
        };
        move_in_list(list, from, to)
    }

    pub fn reorder_rows(&mut self, from: usize, to: usize) -> bool {
        if from >= self.rows.len() || to >= self.rows.len() || from == to {
            return false;
        }
        let item = self.rows.remove(from);
        self.rows.insert(to, item);
        true
    }
}

fn move_in_list(list: &mut Vec<String>, from: usize, to: usize) -> bool {
    if from >= list.len() || to >= list.len() || from == to {
        return false;
    }
    let item = list.remove(from);
    list.insert(to, item);
    true
}

fn clean_games(list: &[String], seen: &mut std::collections::HashSet<String>) -> Vec<String> {
    let mut out = Vec::new();
    for raw in list {
        let name = raw.trim();
        let key = game_key(name);
        if key.is_empty() || !seen.insert(key) {
            continue;
        }
        out.push(name.to_string());
    }
    out
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Extras {
    pub baselines: Vec<Baseline>,
    /// Lowercase game key -> platform tags.
    pub tags: BTreeMap<String, Vec<String>>,
    /// Lowercase game key -> backlog plan.
    pub backlog: BTreeMap<String, Backlog>,
    /// How many games the user wants to finish this year. 0 means no goal.
    pub yearly_goal: u32,
    /// Custom named shelves of games.
    pub shelves: Vec<Shelf>,
    /// Tier ranking of games.
    pub tiers: TierList,
    /// Favourite games, kept in the user's chosen order.
    pub favourites: Vec<String>,
    /// Lowercase game key -> half-star score, verdict and notes.
    pub game_reviews: BTreeMap<String, GameReview>,
    /// Prices the user entered for never-launched games, in the local currency.
    /// Kept in extras.json only; never uploaded.
    #[serde(default)]
    pub game_prices: BTreeMap<String, f64>,
    /// Lowercase game key -> HowLongToBeat length style key ("main",
    /// "main_plus" or "completionist"). The measurement stays in lengths.json.
    #[serde(default)]
    pub length_styles: BTreeMap<String, String>,
    /// Saved Library filter views.
    pub library_views: Vec<LibraryView>,
    /// Manual game entries for retro, demo, Japanese, itch and disc releases.
    pub manual_games: Vec<ManualGame>,
    /// Unreleased games watched for a real Steam release date.
    pub watchlist: Vec<crate::watchlist::WatchEntry>,
}

impl Extras {
    pub fn load(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else {
            return Self::default();
        };
        match serde_json::from_str::<Extras>(&text) {
            Ok(mut extras) => {
                extras.normalize();
                extras
            }
            Err(err) => {
                log::warn!("ignoring unreadable extras file {}: {err}", path.display());
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::config::write_json(path, self)
    }

    fn normalize(&mut self) {
        for baseline in &mut self.baselines {
            baseline.game = baseline.game.trim().to_string();
            baseline.platform = clean_platform(&baseline.platform);
            baseline.seconds = baseline.seconds.max(0);
            baseline.played_on = clean_before_date(&baseline.played_on);
            if baseline.id.trim().is_empty() {
                baseline.id = uuid::Uuid::new_v4().simple().to_string();
            }
        }
        self.baselines.retain(|row| !row.game.is_empty());
        self.baselines.sort_by(|a, b| {
            game_key(&a.game)
                .cmp(&game_key(&b.game))
                .then(a.id.cmp(&b.id))
        });
        self.backlog.retain(|key, _| !key.trim().is_empty());
        for (key, plan) in &mut self.backlog {
            if plan.status == "beaten" {
                plan.status = "finished".into();
            }
            if !BACKLOG_STATUSES.contains(&plan.status.as_str()) {
                plan.status = "backlog".into();
            }
            if plan.expected_hours < 0.0 || !plan.expected_hours.is_finite() {
                plan.expected_hours = 0.0;
            }
            plan.target_date = plan
                .target_date
                .as_deref()
                .map(clean_before_date)
                .filter(|date| !date.is_empty());
            plan.hours_per_week = if plan.hours_per_week.is_finite() && plan.hours_per_week > 0.0 {
                (plan.hours_per_week.min(168.0) * 100.0).round() / 100.0
            } else {
                0.0
            };
            if plan.target_date.is_some() {
                plan.hours_per_week = 0.0;
            }
            let _ = key;
        }
        for game in &mut self.manual_games {
            game.name = game.name.trim().chars().take(120).collect();
            game.platform = clean_platform(&game.platform);
            game.cover = game.cover.trim().chars().take(500).collect();
            game.added_on = clean_before_date(&game.added_on);
        }
        self.manual_games
            .retain(|game| !game.name.trim().is_empty() && !game.name.trim().starts_with("--"));
        self.watchlist.retain(|entry| {
            !entry.appid.trim().is_empty()
                && !entry.name.trim().is_empty()
                && !entry.release_date.trim().is_empty()
        });
        for view in &mut self.library_views {
            view.name = view.name.trim().chars().take(60).collect();
            view.store = view.store.trim().chars().take(60).collect();
            view.genre = view.genre.trim().chars().take(60).collect();
            view.year = view.year.trim().chars().take(20).collect();
            view.length = view.length.trim().chars().take(20).collect();
            view.status = view.status.trim().chars().take(20).collect();
        }
        self.library_views.retain(|view| !view.name.is_empty());
        for review in self.game_reviews.values_mut() {
            review.half_stars = review.half_stars.min(10);
            review.verdict = review.verdict.trim().chars().take(120).collect();
            review.notes = review.notes.trim().chars().take(2000).collect();
        }
        self.game_reviews.retain(|key, review| {
            !key.trim().is_empty()
                && !(review.half_stars == 0 && review.verdict.is_empty() && review.notes.is_empty())
        });
        let cleaned_prices: BTreeMap<String, f64> = self
            .game_prices
            .iter()
            .filter_map(|(game, price)| {
                let key = game_key(game);
                let price = parse_price_value(*price)?;
                (!key.is_empty()).then_some((key, price))
            })
            .collect();
        self.game_prices = cleaned_prices;
        let cleaned_styles: BTreeMap<String, String> = self
            .length_styles
            .iter()
            .filter_map(|(game, style)| {
                let key = game_key(game);
                let style = crate::lengths::LengthStyle::from_key(style)?;
                (!key.is_empty()).then(|| (key, style.key().to_string()))
            })
            .collect();
        self.length_styles = cleaned_styles;
        for tags in self.tags.values_mut() {
            tags.retain(|tag| !tag.trim().is_empty());
            tags.sort();
            tags.dedup();
        }
        self.tags.retain(|_, tags| !tags.is_empty());
        let mut seen_shelves = std::collections::HashSet::new();
        for shelf in &mut self.shelves {
            shelf.name = shelf.name.trim().chars().take(60).collect();
            if shelf.id.trim().is_empty() || !seen_shelves.insert(shelf.id.clone()) {
                shelf.id = uuid::Uuid::new_v4().simple().to_string();
                seen_shelves.insert(shelf.id.clone());
            }
        }
        self.shelves.retain(|shelf| !shelf.name.is_empty());
        // A game lives on one shelf at most, in the order the user picked.
        let mut shelf_seen = std::collections::HashSet::new();
        for shelf in &mut self.shelves {
            shelf.games = clean_games(&shelf.games, &mut shelf_seen);
        }
        if self.tiers.rows.is_empty() {
            self.tiers = TierList::default();
        }
        let mut tier_seen = std::collections::HashSet::new();
        for row in &mut self.tiers.rows {
            row.label = row.label.trim().chars().take(24).collect();
            if row.id.trim().is_empty() {
                row.id = uuid::Uuid::new_v4().simple().to_string();
            }
            if row.label.is_empty() {
                row.label = "Tier".into();
            }
            row.games = clean_games(&row.games, &mut tier_seen);
        }
        self.tiers.unranked = clean_games(&self.tiers.unranked, &mut tier_seen);
        let mut favourite_seen = std::collections::HashSet::new();
        self.favourites = clean_games(&self.favourites, &mut favourite_seen);
    }

    /// Add or replace one baseline row. A row from the same game, platform and
    /// source replaces the old one, so a repeated import never doubles hours.
    pub fn upsert_baseline(&mut self, mut entry: Baseline, now: &str) -> String {
        entry.game = entry.game.trim().to_string();
        entry.platform = clean_platform(&entry.platform);
        entry.seconds = entry.seconds.max(0);
        entry.source = match entry.source.trim() {
            "steam" => "steam",
            "gog" => "gog",
            "epic" => "epic",
            "playnite" => "playnite",
            _ => "manual",
        }
        .into();
        if entry.added.trim().is_empty() {
            entry.added = now.to_string();
        }
        if entry.id.trim().is_empty() {
            entry.id = uuid::Uuid::new_v4().simple().to_string();
        }
        entry.played_on = clean_before_date(&entry.played_on);
        if let Some(index) = self.baselines.iter().position(|row| row.id == entry.id) {
            let id = self.baselines[index].id.clone();
            entry.id = id.clone();
            if entry.added.trim().is_empty() {
                entry.added = self.baselines[index].added.clone();
            }
            if entry.played_on.is_empty() {
                entry.played_on = self.baselines[index].played_on.clone();
            }
            self.baselines[index] = entry;
            return id;
        }
        let key = game_key(&entry.game);
        if let Some(existing) = self.baselines.iter_mut().find(|row| {
            game_key(&row.game) == key
                && row.platform == entry.platform
                && row.source == entry.source
        }) {
            let id = existing.id.clone();
            existing.game = entry.game;
            existing.seconds = entry.seconds;
            if !entry.played_on.is_empty() {
                existing.played_on = entry.played_on;
            }
            if entry.added.trim().is_empty() {
                existing.added = now.to_string();
            }
            return id;
        }
        let id = entry.id.clone();
        self.baselines.push(entry);
        self.normalize();
        id
    }

    pub fn remove_baseline(&mut self, id: &str) -> bool {
        let before = self.baselines.len();
        self.baselines.retain(|row| row.id != id);
        self.baselines.len() != before
    }

    #[allow(dead_code)]
    pub fn baseline_seconds(&self, game: &str) -> i64 {
        let key = game_key(game);
        self.baselines
            .iter()
            .filter(|row| game_key(&row.game) == key)
            .map(|row| row.seconds.max(0))
            .sum()
    }

    pub fn baseline_total(&self) -> i64 {
        self.baselines.iter().map(|row| row.seconds.max(0)).sum()
    }

    /// "12h before Game Hours (2014-03-02)" for one game, kept apart from
    /// tracked time. None when the game has no dated old-hours rows.
    pub fn before_game_label(&self, game: &str) -> Option<String> {
        let key = game_key(game);
        let rows = self
            .baselines
            .iter()
            .filter(|row| game_key(&row.game) == key)
            .collect::<Vec<_>>();
        if rows.is_empty() {
            return None;
        }
        let seconds = rows.iter().map(|row| row.seconds.max(0)).sum::<i64>();
        let mut dates = rows
            .iter()
            .map(|row| row.played_on.trim())
            .filter(|date| valid_before_date(date))
            .map(str::to_string)
            .collect::<Vec<_>>();
        dates.sort();
        dates.dedup();
        let date_text = if dates.is_empty() {
            "date not set".to_string()
        } else {
            dates.join(", ")
        };
        Some(format!(
            "{} before Game Hours ({date_text})",
            crate::format::fmt_duration(seconds, false)
        ))
    }

    pub fn set_tag(&mut self, game: &str, tag: &str) -> bool {
        let key = game_key(game);
        let tag = clean_platform(tag);
        if key.is_empty() {
            return false;
        }
        let tags = self.tags.entry(key).or_default();
        if tags.iter().any(|item| item == &tag) {
            return false;
        }
        tags.push(tag);
        tags.sort();
        true
    }

    pub fn remove_tag(&mut self, game: &str, tag: &str) -> bool {
        let key = game_key(game);
        let Some(tags) = self.tags.get_mut(&key) else {
            return false;
        };
        let before = tags.len();
        tags.retain(|item| !item.eq_ignore_ascii_case(tag.trim()));
        let changed = tags.len() != before;
        if tags.is_empty() {
            self.tags.remove(&key);
        }
        changed
    }

    /// Tags set by hand plus platforms with baseline rows for the game.
    pub fn platforms_for(&self, game: &str) -> Vec<String> {
        let key = game_key(game);
        let mut set = BTreeSet::new();
        if let Some(tags) = self.tags.get(&key) {
            set.extend(tags.iter().cloned());
        }
        for row in &self.baselines {
            if game_key(&row.game) == key {
                set.insert(clean_platform(&row.platform));
            }
        }
        set.into_iter().collect()
    }

    /// Save or replace one named Library filter view.
    pub fn save_library_view(&mut self, view: LibraryView) -> bool {
        let name: String = view.name.trim().chars().take(60).collect();
        if name.is_empty() {
            return false;
        }
        let mut view = view;
        view.name = name;
        if let Some(slot) = self
            .library_views
            .iter_mut()
            .find(|item| item.name.eq_ignore_ascii_case(&view.name))
        {
            *slot = view;
            return true;
        }
        self.library_views.push(view);
        self.library_views
            .sort_by_key(|view| view.name.to_lowercase());
        true
    }

    pub fn remove_library_view(&mut self, name: &str) -> bool {
        let before = self.library_views.len();
        self.library_views
            .retain(|view| !view.name.eq_ignore_ascii_case(name.trim()));
        self.library_views.len() != before
    }

    /// True when the game is already in the backlog plan.
    pub fn has_backlog(&self, game: &str) -> bool {
        self.backlog.contains_key(&game_key(game))
    }

    /// Add every pasted name to the backlog once. Duplicate or blank names are
    /// skipped and returned as already-present names.
    pub fn add_batch_backlog(&mut self, input: &str, today: NaiveDate) -> (usize, Vec<String>) {
        let mut added = 0usize;
        let mut already = Vec::new();
        for name in batch_game_names(input) {
            if self.has_backlog(&name) {
                already.push(name);
                continue;
            }
            if self.add_backlog(&name, 0.0, today) {
                added += 1;
            }
        }
        (added, already)
    }

    /// Add or replace one manual game entry with its platform and cover path.
    pub fn add_manual_game(
        &mut self,
        name: &str,
        platform: &str,
        cover: &str,
        today: NaiveDate,
    ) -> Result<(), String> {
        let name: String = name.trim().chars().take(120).collect();
        if name.is_empty() {
            return Err("Enter a game name for the manual entry.".into());
        }
        let platform = clean_platform(platform);
        let cover: String = cover.trim().chars().take(500).collect();
        let added_on = today.format("%Y-%m-%d").to_string();
        if let Some(slot) = self
            .manual_games
            .iter_mut()
            .find(|item| item.name.eq_ignore_ascii_case(&name))
        {
            slot.platform = platform;
            slot.cover = cover;
            return Ok(());
        }
        self.manual_games.push(ManualGame {
            name,
            platform,
            cover,
            added_on,
        });
        self.manual_games
            .sort_by_key(|game| game.name.to_lowercase());
        Ok(())
    }

    pub fn remove_manual_game(&mut self, name: &str) -> bool {
        let before = self.manual_games.len();
        self.manual_games
            .retain(|game| !game.name.eq_ignore_ascii_case(name.trim()));
        self.manual_games.len() != before
    }

    pub fn add_watch_entry(&mut self, entry: crate::watchlist::WatchEntry) -> bool {
        if entry.appid.trim().is_empty()
            || entry.name.trim().is_empty()
            || entry.release_date.trim().is_empty()
        {
            return false;
        }
        if let Some(slot) = self
            .watchlist
            .iter_mut()
            .find(|item| item.appid == entry.appid)
        {
            *slot = entry;
            return true;
        }
        self.watchlist.push(entry);
        self.watchlist.sort_by(|a, b| {
            a.release_date
                .cmp(&b.release_date)
                .then_with(|| a.name.cmp(&b.name))
        });
        true
    }

    pub fn remove_watch_entry(&mut self, appid: &str) -> bool {
        let before = self.watchlist.len();
        self.watchlist.retain(|entry| entry.appid != appid.trim());
        self.watchlist.len() != before
    }

    /// Honest per-game source lines: Game Hours tracked time plus every
    /// imported or manual baseline with its source, platform and date.
    pub fn source_rows(&self, game: &str, tracked_seconds: i64) -> Vec<String> {
        let key = game_key(game);
        let mut rows = vec![format!(
            "Game Hours tracked: {}",
            crate::format::fmt_duration(tracked_seconds.max(0), false)
        )];
        for row in self
            .baselines
            .iter()
            .filter(|row| game_key(&row.game) == key)
        {
            rows.push(format!(
                "{}: {} ({}, {})",
                row.source_label(),
                crate::format::fmt_duration(row.seconds.max(0), false),
                row.platform,
                row.before_game_date()
            ));
        }
        rows
    }

    pub fn game_review(&self, game: &str) -> Option<&GameReview> {
        self.game_reviews.get(&game_key(game))
    }

    pub fn set_game_review(
        &mut self,
        game: &str,
        half_stars: u8,
        verdict: &str,
        notes: &str,
    ) -> bool {
        let key = game_key(game);
        if key.is_empty() {
            return false;
        }
        let review = GameReview {
            half_stars: half_stars.min(10),
            verdict: verdict.trim().chars().take(120).collect(),
            notes: notes.trim().chars().take(2000).collect(),
        };
        if review.half_stars == 0 && review.verdict.is_empty() && review.notes.is_empty() {
            return self.game_reviews.remove(&key).is_some();
        }
        self.game_reviews.insert(key, review);
        true
    }

    pub fn remove_game_review(&mut self, game: &str) -> bool {
        self.game_reviews.remove(&game_key(game)).is_some()
    }

    /// Clean a price entered for a game: finite positive dollars/euros rounded
    /// to cents, capped at 100,000. Zero or invalid means no price.
    #[allow(dead_code)]
    pub fn game_price(&self, game: &str) -> Option<f64> {
        self.game_prices
            .get(&game_key(game))
            .copied()
            .and_then(parse_price_value)
    }

    /// Save or clear the price paid for a game. Returns true when the stored
    /// value changed.
    pub fn set_game_price(&mut self, game: &str, price: Option<f64>) -> bool {
        let key = game_key(game);
        if key.is_empty() {
            return false;
        }
        let next = price.and_then(parse_price_value);
        let old = self.game_prices.get(&key).copied();
        if old == next {
            return false;
        }
        match next {
            Some(value) => {
                self.game_prices.insert(key, value);
            }
            None => {
                self.game_prices.remove(&key);
            }
        }
        true
    }

    /// Stored length style for a game, or `None` when the user has not chosen
    /// one yet. Plan and Tonight default to the main story without saving it.
    pub fn stored_length_style(&self, game: &str) -> Option<crate::lengths::LengthStyle> {
        self.length_styles
            .get(&game_key(game))
            .and_then(|style| crate::lengths::LengthStyle::from_key(style))
    }

    /// Effective length style for a game (main story by default).
    pub fn length_style(&self, game: &str) -> crate::lengths::LengthStyle {
        self.stored_length_style(game)
            .unwrap_or(crate::lengths::LengthStyle::Main)
    }

    /// Save the chosen HowLongToBeat length style for one game.
    pub fn set_length_style(&mut self, game: &str, style: &str) -> bool {
        let key = game_key(game);
        let Some(style) = crate::lengths::LengthStyle::from_key(style) else {
            return false;
        };
        if key.is_empty() {
            return false;
        }
        self.length_styles.insert(key, style.key().to_string());
        true
    }

    #[allow(dead_code)]
    pub fn remove_length_style(&mut self, game: &str) -> bool {
        self.length_styles.remove(&game_key(game)).is_some()
    }

    pub fn set_backlog_status(&mut self, game: &str, status: &str, today: NaiveDate) -> bool {
        let key = game_key(game);
        if key.is_empty() || !BACKLOG_STATUSES.contains(&status) {
            return false;
        }
        let entry = self.backlog.entry(key).or_default();
        if entry.added_on.is_none() {
            entry.added_on = Some(today.format("%Y-%m-%d").to_string());
        }
        entry.status = status.to_string();
        let date = today.format("%Y-%m-%d").to_string();
        if matches!(status, "playing" | "on_hold" | "finished" | "completed")
            && entry.started_on.is_none()
        {
            entry.started_on = Some(date.clone());
        }
        entry.finished_on = if is_finished_status(status) {
            Some(date)
        } else {
            None
        };
        true
    }

    /// Add a game to the backlog with an optional expected length and today's
    /// added date. Existing row values are kept when the game is already there.
    pub fn add_backlog(&mut self, game: &str, expected_hours: f64, today: NaiveDate) -> bool {
        let key = game_key(game);
        if key.is_empty() {
            return false;
        }
        let entry = self.backlog.entry(key).or_default();
        if entry.added_on.is_none() {
            entry.added_on = Some(today.format("%Y-%m-%d").to_string());
        }
        if entry.status.trim().is_empty() {
            entry.status = "backlog".into();
        }
        if expected_hours.is_finite() && expected_hours > 0.0 {
            entry.expected_hours = expected_hours.min(10_000.0);
        }
        true
    }

    pub fn set_backlog_hours(&mut self, game: &str, hours: f64) {
        let key = game_key(game);
        if key.is_empty() {
            return;
        }
        let entry = self.backlog.entry(key).or_default();
        entry.expected_hours = if hours.is_finite() {
            hours.max(0.0)
        } else {
            0.0
        };
    }

    pub fn remove_backlog(&mut self, game: &str) -> bool {
        self.backlog.remove(&game_key(game)).is_some()
    }

    /// Set a fixed finish-by date for a queued game. A non-empty value must be
    /// a real YYYY-MM-DD calendar date and clears hours per week; an empty
    /// value clears the target date. Returns true when the row changed.
    pub fn set_backlog_target_date(&mut self, game: &str, date: &str) -> bool {
        let key = game_key(game);
        if key.is_empty() {
            return false;
        }
        let trimmed = date.trim();
        if trimmed.is_empty() {
            let Some(entry) = self.backlog.get_mut(&key) else {
                return false;
            };
            if entry.target_date.is_none() {
                return false;
            }
            entry.target_date = None;
            return true;
        }
        let Ok(parsed) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") else {
            return false;
        };
        let entry = self.backlog.entry(key).or_default();
        if entry.status.trim().is_empty() {
            entry.status = "backlog".into();
        }
        entry.target_date = Some(parsed.format("%Y-%m-%d").to_string());
        entry.hours_per_week = 0.0;
        true
    }

    /// Set planned hours per week for a queued game. A positive value clears
    /// any fixed target date; 0 clears the weekly plan. Returns true when the
    /// row changed.
    pub fn set_backlog_hours_per_week(&mut self, game: &str, hours: f64) -> bool {
        let key = game_key(game);
        if key.is_empty() {
            return false;
        }
        if !hours.is_finite() || hours <= 0.0 {
            let Some(entry) = self.backlog.get_mut(&key) else {
                return false;
            };
            if entry.hours_per_week == 0.0 {
                return false;
            }
            entry.hours_per_week = 0.0;
            return true;
        }
        let rounded = (hours.min(168.0) * 100.0).round() / 100.0;
        let entry = self.backlog.entry(key).or_default();
        if entry.status.trim().is_empty() {
            entry.status = "backlog".into();
        }
        entry.target_date = None;
        entry.hours_per_week = rounded;
        true
    }

    /// Clear both finish-by settings for a queued game.
    pub fn clear_backlog_finish_plan(&mut self, game: &str) -> bool {
        let Some(entry) = self.backlog.get_mut(&game_key(game)) else {
            return false;
        };
        if entry.target_date.is_none() && entry.hours_per_week == 0.0 {
            return false;
        }
        entry.target_date = None;
        entry.hours_per_week = 0.0;
        true
    }

    /// Create a named shelf. Returns its stable id; rejects blank or duplicate names.
    pub fn create_shelf(&mut self, name: &str) -> Option<String> {
        let name: String = name.trim().chars().take(60).collect();
        if name.is_empty()
            || self
                .shelves
                .iter()
                .any(|shelf| shelf.name.eq_ignore_ascii_case(&name))
        {
            return None;
        }
        let id = uuid::Uuid::new_v4().simple().to_string();
        self.shelves.push(Shelf {
            id: id.clone(),
            name,
            games: Vec::new(),
        });
        Some(id)
    }

    pub fn is_favourite(&self, game: &str) -> bool {
        let key = game_key(game);
        !key.is_empty() && self.favourites.iter().any(|item| game_key(item) == key)
    }

    /// Add or remove a favourite. Returns the new favourite state.
    pub fn set_favourite(&mut self, game: &str, favourite: bool) -> bool {
        let name = game.trim();
        let key = game_key(name);
        if key.is_empty() {
            return false;
        }
        let exists = self.is_favourite(name);
        if favourite && !exists {
            self.favourites.push(name.to_string());
        } else if !favourite && exists {
            self.favourites.retain(|item| game_key(item) != key);
        }
        favourite
    }

    #[allow(dead_code)]
    pub fn rename_shelf(&mut self, id: &str, name: &str) -> bool {
        let name: String = name.trim().chars().take(60).collect();
        if name.is_empty() {
            return false;
        }
        if self
            .shelves
            .iter()
            .any(|shelf| shelf.id != id && shelf.name.eq_ignore_ascii_case(&name))
        {
            return false;
        }
        let Some(shelf) = self.shelves.iter_mut().find(|shelf| shelf.id == id) else {
            return false;
        };
        shelf.name = name;
        true
    }

    pub fn delete_shelf(&mut self, id: &str) -> bool {
        let before = self.shelves.len();
        self.shelves.retain(|shelf| shelf.id != id);
        self.shelves.len() != before
    }

    /// Add a game to a shelf; a game appears on one shelf at most.
    pub fn add_to_shelf(&mut self, shelf_id: &str, game: &str) -> Result<(), &'static str> {
        let name = game.trim();
        let key = game_key(name);
        if key.is_empty() {
            return Err("Enter a game name.");
        }
        if !self.shelves.iter().any(|shelf| shelf.id == shelf_id) {
            return Err("Shelf not found.");
        }
        if self
            .shelves
            .iter()
            .any(|shelf| shelf.games.iter().any(|item| game_key(item) == key))
        {
            return Err("That game is already on a shelf.");
        }
        if let Some(shelf) = self.shelves.iter_mut().find(|shelf| shelf.id == shelf_id) {
            shelf.games.push(name.to_string());
        }
        Ok(())
    }

    pub fn remove_from_shelf(&mut self, shelf_id: &str, game: &str) -> bool {
        let key = game_key(game);
        let Some(shelf) = self.shelves.iter_mut().find(|shelf| shelf.id == shelf_id) else {
            return false;
        };
        let before = shelf.games.len();
        shelf.games.retain(|item| game_key(item) != key);
        shelf.games.len() != before
    }

    pub fn reorder_shelf(&mut self, shelf_id: &str, from: usize, to: usize) -> bool {
        let Some(shelf) = self.shelves.iter_mut().find(|shelf| shelf.id == shelf_id) else {
            return false;
        };
        move_in_list(&mut shelf.games, from, to)
    }

    #[allow(dead_code)]
    pub fn shelf_of(&self, game: &str) -> Option<&str> {
        let key = game_key(game);
        self.shelves
            .iter()
            .find(|shelf| shelf.games.iter().any(|item| game_key(item) == key))
            .map(|shelf| shelf.name.as_str())
    }
}

/// One game's tracked and imported totals, kept apart.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameSummary {
    pub game: String,
    pub tracked_seconds: i64,
    pub imported_seconds: i64,
    pub total_seconds: i64,
    pub platforms: Vec<String>,
    pub deaths: i64,
    pub bosses: i64,
}

fn display_game(games: &BTreeMap<String, String>, key: &str) -> String {
    games.get(key).cloned().unwrap_or_else(|| key.to_string())
}

/// Per-game totals for every game with tracked sessions or imported hours.
pub fn game_summaries(sessions: &[Session], extras: &Extras) -> Vec<GameSummary> {
    let mut map: BTreeMap<String, GameSummary> = BTreeMap::new();
    for session in sessions {
        if session.deleted {
            continue;
        }
        let key = game_key(&session.game);
        if key.is_empty() {
            continue;
        }
        let entry = map.entry(key).or_insert_with(|| GameSummary {
            game: session.game.trim().to_string(),
            ..GameSummary::default()
        });
        entry.tracked_seconds += session.duration.max(0);
        entry.deaths += session.deaths();
        entry.bosses += session.bosses();
    }
    for baseline in &extras.baselines {
        let key = game_key(&baseline.game);
        if key.is_empty() {
            continue;
        }
        let entry = map.entry(key).or_insert_with(|| GameSummary {
            game: baseline.game.trim().to_string(),
            ..GameSummary::default()
        });
        entry.imported_seconds += baseline.seconds.max(0);
    }
    for (key, entry) in &mut map {
        entry.total_seconds = entry.tracked_seconds + entry.imported_seconds;
        entry.platforms = extras.platforms_for(key);
    }
    let _ = display_game;
    map.into_values().collect()
}

/// Real local-day play dates from sessions.
fn played_days<'a>(sessions: impl IntoIterator<Item = &'a Session>) -> BTreeSet<NaiveDate> {
    let mut days = BTreeSet::new();
    for session in sessions {
        if session.deleted {
            continue;
        }
        if let Some(start) = session.start_dt() {
            let local = crate::timeutil::local_naive(start);
            days.insert(local.date());
        }
    }
    days
}

/// A milestone earned from real sessions. No stored fake trophies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Milestone {
    pub id: String,
    pub title: String,
    pub detail: String,
    pub earned_on: String,
}

fn session_date(session: &Session) -> Option<NaiveDate> {
    let start = session.start_dt()?;
    Some(crate::timeutil::local_naive(start).date())
}

/// Milestones from real sessions only: first session, 1h, 10h and 100h per
/// game, a 7-day play streak, finished games and a recap for a finished year.
pub fn milestones(sessions: &[Session], today: NaiveDate) -> Vec<Milestone> {
    let mut active: Vec<&Session> = sessions
        .iter()
        .filter(|session| !session.deleted && session.duration > 0)
        .collect();
    active.sort_by(|a, b| a.start.cmp(&b.start));

    let mut out = Vec::new();
    if let Some(first) = active.first() {
        if let Some(date) = session_date(first) {
            out.push(Milestone {
                id: "first-session".into(),
                title: "First session".into(),
                detail: format!(
                    "{} · {}",
                    first.game.trim(),
                    crate::format::fmt_duration(first.duration, false)
                ),
                earned_on: date.format("%Y-%m-%d").to_string(),
            });
        }
    }

    // Per-game hour thresholds, using the day each threshold was first reached.
    let mut totals: BTreeMap<String, i64> = BTreeMap::new();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut thresholds = BTreeMap::new();
    for session in &active {
        let key = game_key(&session.game);
        if key.is_empty() {
            continue;
        }
        names
            .entry(key.clone())
            .or_insert_with(|| session.game.trim().to_string());
        let before = totals.get(&key).copied().unwrap_or(0);
        let after = before + session.duration.max(0);
        let Some(date) = session_date(session) else {
            totals.insert(key, after);
            continue;
        };
        for (hours, label) in [(1i64, "1 hour"), (10, "10 hours"), (100, "100 hours")] {
            let target = hours * 3600;
            if before < target && after >= target {
                thresholds
                    .entry((key.clone(), hours))
                    .or_insert((date, label));
            }
        }
        totals.insert(key, after);
    }
    for ((key, hours), (date, _label)) in thresholds {
        let game = names.get(&key).cloned().unwrap_or_else(|| key.clone());
        let title = if hours == 1 {
            format!("First hour · {game}")
        } else {
            format!("{hours} hours · {game}")
        };
        out.push(Milestone {
            id: format!("hours-{hours}-{key}"),
            title,
            detail: format!("Tracked play time reached {hours}h."),
            earned_on: date.format("%Y-%m-%d").to_string(),
        });
    }

    // A 7-day play streak, earned on the day the 7th day in a row was reached.
    let days = played_days(active.iter().copied());
    let mut run = 0u32;
    let mut previous: Option<NaiveDate> = None;
    for day in &days {
        run = if previous
            .map(|old| *day == old + Duration::days(1))
            .unwrap_or(false)
        {
            run + 1
        } else {
            1
        };
        if run == 7 {
            out.push(Milestone {
                id: format!("streak-{}", day.format("%Y-%m-%d")),
                title: "7-day streak".into(),
                detail: "Played a game 7 days in a row.".into(),
                earned_on: day.format("%Y-%m-%d").to_string(),
            });
            break;
        }
        previous = Some(*day);
    }

    // Finished games, using the first real finished session for each title.
    let mut finished: BTreeSet<String> = BTreeSet::new();
    for session in &active {
        if !session.is_finished() {
            continue;
        }
        let key = game_key(&session.game);
        if key.is_empty() || !finished.insert(key.clone()) {
            continue;
        }
        if let Some(date) = session_date(session) {
            out.push(Milestone {
                id: format!("finished-{key}"),
                title: format!("Finished {}", session.game.trim()),
                detail: "Marked finished in a session review.".into(),
                earned_on: date.format("%Y-%m-%d").to_string(),
            });
        }
    }

    // A year recap exists only after that year has ended and it has real play.
    let mut years: BTreeSet<i32> = BTreeSet::new();
    for session in &active {
        if let Some(date) = session_date(session) {
            years.insert(date.year());
        }
    }
    for year in years {
        if year < today.year() {
            out.push(Milestone {
                id: format!("year-{year}"),
                title: format!("{year} recap"),
                detail: format!("A full year of play time in {year}."),
                earned_on: format!("{}-01-01", year + 1),
            });
        }
    }

    out.sort_by(|a, b| b.earned_on.cmp(&a.earned_on).then(a.id.cmp(&b.id)));
    out
}

/// Average tracked seconds per day across the last `window_days` days.
/// Zero means there is not enough real data to estimate a finish date.
pub fn recent_pace_seconds_per_day(
    sessions: &[Session],
    today: NaiveDate,
    window_days: u32,
) -> f64 {
    let days = window_days.max(1) as i64;
    let start = today - Duration::days(days - 1);
    let end = today + Duration::days(1);
    let mut total = 0i64;
    for session in sessions {
        if session.deleted || session.duration <= 0 {
            continue;
        }
        if let Some(date) = session_date(session) {
            if date >= start && date < end {
                total += session.duration;
            }
        }
    }
    total as f64 / days as f64
}

/// Remaining time for a backlog game after real tracked hours.
pub fn remaining_seconds(tracked_seconds: i64, expected_hours: f64) -> f64 {
    if !expected_hours.is_finite() || expected_hours <= 0.0 {
        return 0.0;
    }
    (expected_hours * 3600.0 - tracked_seconds.max(0) as f64).max(0.0)
}

/// Estimated finish date from the user's own recent pace. None when the
/// expected length is not set, the game is already done, or the recent pace
/// is zero (not enough data).
pub fn estimate_finish(
    tracked_seconds: i64,
    expected_hours: f64,
    sessions: &[Session],
    today: NaiveDate,
) -> Option<NaiveDate> {
    let remaining = remaining_seconds(tracked_seconds, expected_hours);
    if remaining <= 0.0 {
        return None;
    }
    let pace = recent_pace_seconds_per_day(sessions, today, 28);
    if pace <= 0.0 {
        return None;
    }
    let days = (remaining / pace).ceil() as i64;
    Some(today + Duration::days(days.max(1)))
}

/// One queued game's finish-by plan from the existing Plan queue.
#[derive(Clone, Debug, PartialEq)]
pub struct FinishByPlan {
    pub game: String,
    pub status: String,
    pub tracked_seconds: i64,
    pub expected_hours: f64,
    pub remaining_hours: f64,
    pub target_date: Option<NaiveDate>,
    pub hours_per_week: f64,
    /// Fixed target date, or the projected date from hours per week. Moves
    /// earlier as real tracked play reduces the remaining hours.
    pub finish_on: Option<NaiveDate>,
    /// Hours per week needed to reach a fixed target date from today.
    pub required_hours_per_week: Option<f64>,
    /// True when a fixed target date is today or already past and work remains.
    pub past_target: bool,
}

/// Build finish-by plans for queued games (backlog, playing, on hold). Dates
/// move as real tracked sessions are added; finished and dropped rows are not
/// queued and are skipped.
pub fn finish_by_plan(
    extras: &Extras,
    sessions: &[Session],
    today: NaiveDate,
) -> Vec<FinishByPlan> {
    let mut tracked_by_game: BTreeMap<String, i64> = BTreeMap::new();
    for session in sessions {
        if session.deleted || session.duration <= 0 {
            continue;
        }
        let key = game_key(&session.game);
        if !key.is_empty() {
            *tracked_by_game.entry(key).or_default() += session.duration.max(0);
        }
    }
    let mut plans = Vec::new();
    for (key, entry) in &extras.backlog {
        if !matches!(entry.status.as_str(), "backlog" | "playing" | "on_hold") {
            continue;
        }
        let tracked_seconds = tracked_by_game.get(key).copied().unwrap_or(0);
        let expected_hours = if entry.expected_hours.is_finite() && entry.expected_hours > 0.0 {
            entry.expected_hours
        } else {
            0.0
        };
        let tracked_hours = tracked_seconds as f64 / 3600.0;
        let remaining_hours = (expected_hours - tracked_hours).max(0.0);
        let target_date = entry
            .target_date
            .as_deref()
            .and_then(|text| NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").ok());
        let hours_per_week = if entry.hours_per_week.is_finite() && entry.hours_per_week > 0.0 {
            entry.hours_per_week
        } else {
            0.0
        };
        let projected = if hours_per_week > 0.0 && expected_hours > 0.0 {
            if remaining_hours <= 0.0 {
                Some(today)
            } else {
                let days = (remaining_hours / hours_per_week * 7.0).ceil() as i64;
                Some(today + Duration::days(days.max(1)))
            }
        } else {
            None
        };
        let finish_on = target_date.or(projected);
        let (required_hours_per_week, past_target) = if let Some(date) = target_date {
            if remaining_hours <= 0.0 || expected_hours <= 0.0 {
                (None, false)
            } else {
                let days = (date - today).num_days();
                if days > 0 {
                    let weeks = days as f64 / 7.0;
                    (Some(remaining_hours / weeks), false)
                } else {
                    (None, true)
                }
            }
        } else {
            (None, false)
        };
        plans.push(FinishByPlan {
            game: key.clone(),
            status: entry.status.clone(),
            tracked_seconds,
            expected_hours,
            remaining_hours,
            target_date,
            hours_per_week,
            finish_on,
            required_hours_per_week,
            past_target,
        });
    }
    plans.sort_by(|a, b| {
        match (a.finish_on, b.finish_on) {
            (Some(left), Some(right)) => left.cmp(&right),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        }
        .then_with(|| a.game.cmp(&b.game))
    });
    plans
}

/// Monday-first weeks for one calendar month; dates outside the month are
/// `None`. Used by the Plan finish-by calendar view.
pub fn month_grid(year: i32, month: u32) -> Vec<[Option<NaiveDate>; 7]> {
    let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return Vec::new();
    };
    let next_month = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    };
    let Some(next_first) = next_month else {
        return Vec::new();
    };
    let days_in_month = (next_first - first).num_days().max(0) as usize;
    let offset = first.weekday().num_days_from_monday() as usize;
    let total_cells = (offset + days_in_month).div_ceil(7) * 7;
    let mut weeks = Vec::new();
    for row in 0..(total_cells / 7) {
        let mut week = [None; 7];
        for (column, slot) in week.iter_mut().enumerate() {
            let day_index = (row * 7 + column) as i64 - offset as i64;
            if (0..days_in_month as i64).contains(&day_index) {
                *slot = first.checked_add_days(chrono::Days::new(day_index as u64));
            }
        }
        weeks.push(week);
    }
    weeks
}

/// One backlog suggestion for a fixed amount of time tonight.
#[derive(Clone, Debug, PartialEq)]
pub struct TonightPick {
    pub game: String,
    pub status: String,
    pub length_hours: f64,
    pub remaining_hours: f64,
    pub length_source: String,
    /// True when the remaining length is known and fits the time available.
    pub fits: bool,
    pub known: bool,
}

/// Pick backlog games that fit the time available. Known lengths come from
/// the Plan expected hours or the real cached HowLongToBeat entry; unknown
/// lengths are listed honestly and never given a made-up length.
pub fn what_to_play_tonight(
    extras: &Extras,
    sessions: &[Session],
    lengths: &BTreeMap<String, crate::lengths::GameLength>,
    available_minutes: u32,
    include_playing: bool,
) -> Vec<TonightPick> {
    let available_hours = available_minutes.max(1) as f64 / 60.0;
    let open_ended = available_minutes >= 180;
    let mut picks = Vec::new();
    for (key, entry) in &extras.backlog {
        if entry.status != "backlog" && !(include_playing && entry.status == "playing") {
            continue;
        }
        let tracked: f64 = sessions
            .iter()
            .filter(|session| {
                !session.deleted && session.duration > 0 && game_key(&session.game) == *key
            })
            .map(|session| session.duration as f64)
            .sum::<f64>()
            / 3600.0;
        let (length_hours, length_source) = if entry.expected_hours > 0.0 {
            (entry.expected_hours, "Plan expected hours".to_string())
        } else if let Some(length) = crate::lengths::lookup_length(lengths, key) {
            let style = extras.length_style(key);
            match style.seconds(length) {
                Some(seconds) => (
                    seconds as f64 / 3600.0,
                    format!("HowLongToBeat {}", style.label()),
                ),
                None => (0.0, format!("HowLongToBeat has no {} time", style.label())),
            }
        } else {
            (0.0, "Length not checked".to_string())
        };
        let known = length_hours > 0.0;
        let remaining = if known {
            (length_hours - tracked).max(0.0)
        } else {
            0.0
        };
        let fits = if known {
            open_ended || remaining <= available_hours
        } else {
            false
        };
        if known && !fits {
            continue;
        }
        picks.push(TonightPick {
            game: key.clone(),
            status: entry.status.clone(),
            length_hours,
            remaining_hours: remaining,
            length_source,
            fits,
            known,
        });
    }
    picks.sort_by(|a, b| {
        b.fits
            .cmp(&a.fits)
            .then_with(|| {
                b.remaining_hours
                    .partial_cmp(&a.remaining_hours)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.game.cmp(&b.game))
    });
    picks
}

/// One month of the real backlog burn-rate history.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BurnMonth {
    pub month: String,
    pub finished_hours: f64,
    pub added_hours: f64,
}

/// Backlog burn rate from dated backlog rows and real tracked time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BacklogBurnRate {
    pub months: Vec<BurnMonth>,
    pub finished_hours: f64,
    pub added_hours: f64,
    pub net_hours_per_month: f64,
    pub remaining_hours: f64,
    pub clear_on: Option<NaiveDate>,
    pub line: String,
    pub dated: bool,
}

fn parse_backlog_date(text: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").ok()
}

fn month_back(today: NaiveDate, back: u32) -> (i32, u32) {
    let index = today.year() * 12 + today.month0() as i32 - back as i32;
    (index.div_euclid(12), (index.rem_euclid(12) + 1) as u32)
}

fn month_text(year: i32, month: u32) -> String {
    format!("{year:04}-{month:02}")
}

/// Hours beaten against hours added each month, with a plain answer to
/// whether the pile will ever clear. Only dated rows and expected lengths
/// are used; missing history is reported instead of invented.
pub fn backlog_burn_rate(
    extras: &Extras,
    sessions: &[Session],
    today: NaiveDate,
) -> BacklogBurnRate {
    const WINDOW_MONTHS: u32 = 6;
    let keys: Vec<String> = (0..WINDOW_MONTHS)
        .rev()
        .map(|back| {
            let (year, month) = month_back(today, back);
            month_text(year, month)
        })
        .collect();
    let mut rows: Vec<BurnMonth> = keys
        .iter()
        .map(|month| BurnMonth {
            month: month.clone(),
            ..BurnMonth::default()
        })
        .collect();
    let tracked_by_game = |key: &str| -> f64 {
        sessions
            .iter()
            .filter(|session| {
                !session.deleted && session.duration > 0 && game_key(&session.game) == key
            })
            .map(|session| session.duration as f64)
            .sum::<f64>()
            / 3600.0
    };
    let mut dated = false;
    let mut remaining_hours = 0.0;
    for (key, entry) in &extras.backlog {
        if (entry.status == "backlog" || entry.status == "playing") && entry.expected_hours > 0.0 {
            remaining_hours += entry.expected_hours;
        }
        if let Some(month) = entry
            .added_on
            .as_deref()
            .and_then(parse_backlog_date)
            .map(|date| month_text(date.year(), date.month()))
        {
            if let Some(row) = rows.iter_mut().find(|row| row.month == month) {
                dated = true;
                if entry.expected_hours > 0.0 {
                    row.added_hours += entry.expected_hours;
                }
            }
        }
        if let Some(month) = entry
            .finished_on
            .as_deref()
            .and_then(parse_backlog_date)
            .map(|date| month_text(date.year(), date.month()))
        {
            if let Some(row) = rows.iter_mut().find(|row| row.month == month) {
                dated = true;
                let hours = if entry.expected_hours > 0.0 {
                    entry.expected_hours
                } else {
                    tracked_by_game(key)
                };
                row.finished_hours += hours;
            }
        }
    }
    let finished_hours: f64 = rows.iter().map(|row| row.finished_hours).sum();
    let added_hours: f64 = rows.iter().map(|row| row.added_hours).sum();
    let finished_per_month = finished_hours / WINDOW_MONTHS as f64;
    let added_per_month = added_hours / WINDOW_MONTHS as f64;
    let net = finished_per_month - added_per_month;
    let clear_on = if remaining_hours <= 0.0 || net <= 0.0 || !dated {
        None
    } else {
        let days = (remaining_hours / net * 30.44).ceil() as i64;
        Some(today + Duration::days(days.max(1)))
    };
    let line = if remaining_hours <= 0.0 {
        "Will you ever finish this pile? It is already clear: no backlog hours with a known length remain.".to_string()
    } else if !dated {
        "Will you ever finish this pile? Not enough dated backlog history yet. Add expected hours and keep statuses dated, and the real rate appears here.".to_string()
    } else if let Some(date) = clear_on {
        format!(
            "Will you ever finish this pile? At about {:.1} h finished a month against {:.1} h added, the remaining {:.1} h clears around {}.",
            finished_per_month,
            added_per_month,
            remaining_hours,
            date.format("%d %b %Y")
        )
    } else if net <= 0.0 && added_hours > 0.0 {
        format!(
            "Will you ever finish this pile? Not at this pace: {:.1} h finished a month against {:.1} h added, so the pile is not shrinking.",
            finished_per_month, added_per_month
        )
    } else {
        format!(
            "Will you ever finish this pile? No dated finish yet; {:.1} h added a month and {:.1} h left with a known length.",
            added_per_month, remaining_hours
        )
    };
    BacklogBurnRate {
        months: rows,
        finished_hours,
        added_hours,
        net_hours_per_month: net,
        remaining_hours,
        clear_on,
        line,
        dated,
    }
}

/// Distinct games marked finished in backlog or in sessions during `year`.
pub fn finished_games_in_year(
    extras: &Extras,
    sessions: &[Session],
    year: i32,
) -> BTreeSet<String> {
    let mut finished = BTreeSet::new();
    for (key, plan) in &extras.backlog {
        if is_finished_status(&plan.status)
            && plan
                .finished_on
                .as_deref()
                .and_then(|text| text.get(0..4))
                .and_then(|y| y.parse::<i32>().ok())
                == Some(year)
        {
            finished.insert(key.clone());
        }
    }
    for session in sessions {
        if session.deleted || !session.is_finished() {
            continue;
        }
        let Some(date) = session_date(session) else {
            continue;
        };
        if date.year() == year {
            finished.insert(game_key(&session.game));
        }
    }
    finished.retain(|key| !key.is_empty());
    finished
}

// ------------------------------------------------------------------ imports

/// One row read from local store files. No account and no network needed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportedPlay {
    pub game: String,
    pub platform: String,
    pub seconds: i64,
    pub source: String,
}

/// Parse one Steam `appmanifest_*.acf` file. Steam stores total play time in
/// `Playtime` minutes. Missing or zero minutes are not imported.
pub fn parse_steam_acf(text: &str) -> Option<ImportedPlay> {
    let mut name = String::new();
    let mut playtime: Option<i64> = None;
    let mut appid = String::new();
    for line in text.lines() {
        let mut parts = line.split('"');
        let _before = parts.next();
        let (Some(key), Some(_gap), Some(value)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        match key.trim() {
            "name" => name = value.trim().to_string(),
            "appid" => appid = value.trim().to_string(),
            "Playtime" => playtime = value.trim().parse::<i64>().ok(),
            _ => {}
        }
    }
    let minutes = playtime?;
    if name.is_empty() || minutes <= 0 {
        return None;
    }
    let game = if name.trim().is_empty() {
        format!("Steam app {appid}")
    } else {
        name
    };
    Some(ImportedPlay {
        game,
        platform: "Steam".into(),
        seconds: minutes * 60,
        source: "steam".into(),
    })
}

/// Read Steam app manifests under one Steam folder. Covers the main library
/// and every extra library listed in `libraryfolders.vdf`.
pub fn steam_imports_from_root(root: &Path) -> Vec<ImportedPlay> {
    let mut steamapps = vec![root.join("steamapps")];
    for folder in crate::steam::library_folders(root) {
        steamapps.push(folder.join("steamapps"));
    }
    steamapps.sort();
    steamapps.dedup();
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for dir in steamapps {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path: PathBuf = entry.path();
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if !name.starts_with("appmanifest_") || !name.ends_with(".acf") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            if let Some(row) = parse_steam_acf(&text) {
                let key = (row.game.to_lowercase(), row.source.clone());
                if seen.insert(key) {
                    out.push(row);
                }
            }
        }
    }
    out
}

/// Scan the local Steam folder. Returns rows sorted by game name. An error
/// string means Steam was not found, not a failed import.
pub fn scan_steam_imports() -> Result<Vec<ImportedPlay>, String> {
    let root = crate::steam::steam_root()
        .ok_or_else(|| "Steam folder was not found on this PC.".to_string())?;
    let rows = steam_imports_from_root(&root);
    if rows.is_empty() {
        return Err("No Steam play time was found in the local Steam files.".into());
    }
    Ok(rows)
}

/// Merge imported rows into baselines. The same source and game replaces the
/// old row, so running the import twice never doubles past hours.
pub fn apply_import(extras: &mut Extras, plays: &[ImportedPlay], now: &str) -> usize {
    let mut changed = 0;
    for play in plays {
        if play.seconds <= 0 || play.game.trim().is_empty() {
            continue;
        }
        let before = extras.baselines.clone();
        extras.upsert_baseline(
            Baseline {
                id: String::new(),
                game: play.game.clone(),
                platform: play.platform.clone(),
                seconds: play.seconds,
                source: play.source.clone(),
                added: String::new(),
                played_on: String::new(),
            },
            now,
        );
        if extras.baselines != before {
            changed += 1;
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Session;
    use serde_json::json;

    fn session(game: &str, start: &str, duration: i64) -> Session {
        let start_dt = crate::timeutil::parse_iso(start).expect("start");
        let end = crate::timeutil::format_iso(start_dt + Duration::seconds(duration));
        Session {
            id: uuid::Uuid::new_v4().simple().to_string(),
            game: game.into(),
            start: start.into(),
            end,
            duration,
            deleted: false,
            extra: Default::default(),
        }
    }

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).expect("date")
    }

    #[test]
    fn baselines_stay_apart_and_repeat_import_does_not_double_count() {
        let mut extras = Extras::default();
        let plays = vec![ImportedPlay {
            game: "Portal 2".into(),
            platform: "Steam".into(),
            seconds: 7200,
            source: "steam".into(),
        }];
        assert_eq!(apply_import(&mut extras, &plays, "2026-12-25"), 1);
        assert_eq!(extras.baseline_total(), 7200);
        assert_eq!(apply_import(&mut extras, &plays, "2026-12-25"), 0);
        assert_eq!(extras.baseline_total(), 7200, "no double count");
        let sessions = vec![session("Portal 2", "2026-12-01T10:00:00Z", 3600)];
        let rows = game_summaries(&sessions, &extras);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].tracked_seconds, 3600);
        assert_eq!(rows[0].imported_seconds, 7200);
        assert_eq!(rows[0].total_seconds, 10800);
        assert_eq!(rows[0].platforms, vec!["Steam".to_string()]);
    }

    #[test]
    fn baseline_rows_can_be_edited_and_removed() {
        let mut extras = Extras::default();
        let id = extras.upsert_baseline(
            Baseline {
                id: String::new(),
                game: "Elden Ring".into(),
                platform: "console".into(),
                seconds: 3600,
                source: "manual".into(),
                added: String::new(),
                played_on: String::new(),
            },
            "2026-12-25",
        );
        assert_eq!(extras.baselines[0].platform, "Console");
        let same = extras.upsert_baseline(
            Baseline {
                id,
                game: "Elden Ring".into(),
                platform: "Console".into(),
                seconds: 7200,
                source: "manual".into(),
                added: String::new(),
                played_on: String::new(),
            },
            "2026-12-25",
        );
        assert_eq!(extras.baselines.len(), 1);
        assert_eq!(extras.baseline_seconds("elden ring"), 7200);
        assert!(extras.remove_baseline(&same));
        assert!(extras.baselines.is_empty());
    }

    #[test]
    fn platform_tags_merge_manual_tags_and_baseline_platforms() {
        let mut extras = Extras::default();
        assert!(extras.set_tag("Hades II", "console"));
        assert!(!extras.set_tag("Hades II", "Console"));
        let _ = extras.upsert_baseline(
            Baseline {
                id: String::new(),
                game: "Hades II".into(),
                platform: "Steam".into(),
                seconds: 60,
                source: "manual".into(),
                added: String::new(),
                played_on: String::new(),
            },
            "2026-12-25",
        );
        assert_eq!(
            extras.platforms_for("hades ii"),
            vec!["Console".to_string(), "Steam".to_string()]
        );
        assert!(extras.remove_tag("Hades II", "Console"));
        assert_eq!(extras.platforms_for("Hades II"), vec!["Steam".to_string()]);
    }

    #[test]
    fn steam_manifest_parser_reads_playtime_and_skips_empty() {
        let acf = r#"
"AppState"
{
    "appid" "620"
    "name" "Portal 2"
    "Playtime" "1234"
    "Playtime2wks" "15"
}
"#;
        let row = parse_steam_acf(acf).expect("steam row");
        assert_eq!(row.game, "Portal 2");
        assert_eq!(row.platform, "Steam");
        assert_eq!(row.seconds, 1234 * 60);
        let empty = r#""AppState" { "appid" "1" "name" "Fresh" "Playtime" "0" }"#;
        assert!(parse_steam_acf(empty).is_none());
    }

    #[test]
    fn milestones_use_real_dates_and_cumulative_hours() {
        let mut first = session("Hades II", "2026-12-01T10:00:00Z", 3600);
        first.extra.insert("finished".into(), json!(true));
        let sessions = vec![first, session("Hades II", "2026-12-02T10:00:00Z", 3600 * 9)];
        let earned = milestones(&sessions, date(2026, 12, 25));
        let ids: Vec<&str> = earned.iter().map(|m| m.id.as_str()).collect();
        assert!(ids.contains(&"first-session"));
        assert!(ids.contains(&"hours-1-hades ii"));
        assert!(ids.contains(&"hours-10-hades ii"));
        assert!(!ids.contains(&"hours-100-hades ii"));
        assert!(ids.contains(&"finished-hades ii"));
        let streak_days: Vec<Session> = (1..=7)
            .map(|day| session("Celeste", &format!("2026-12-0{day}T10:00:00Z"), 60))
            .collect();
        let streak = milestones(&streak_days, date(2026, 12, 25));
        let found = streak
            .iter()
            .find(|m| m.id == "streak-2026-12-07")
            .expect("streak");
        assert_eq!(found.earned_on, "2026-12-07");
    }

    #[test]
    fn milestones_report_no_fake_trophies_and_year_recaps_need_finished_years() {
        assert!(milestones(&[], date(2026, 12, 25)).is_empty());
        let sessions = vec![session("Celeste", "2026-12-01T10:00:00Z", 60)];
        let earned = milestones(&sessions, date(2026, 12, 25));
        assert!(!earned.iter().any(|m| m.id == "year-2026"));
        let past = milestones(&sessions, date(2027, 1, 2));
        let recap = past
            .iter()
            .find(|m| m.id == "year-2026")
            .expect("2026 recap");
        assert_eq!(recap.earned_on, "2027-01-01");
    }

    #[test]
    fn backlog_estimate_uses_real_recent_pace_and_says_when_data_is_missing() {
        let today = date(2026, 12, 25);
        let sessions = vec![
            session("Game", "2026-12-20T10:00:00Z", 7200),
            session("Game", "2026-12-24T10:00:00Z", 7200),
        ];
        let pace = recent_pace_seconds_per_day(&sessions, today, 28);
        assert!((pace - 14400.0 / 28.0).abs() < 0.001);
        let finish = estimate_finish(3600, 10.0, &sessions, today).expect("estimate");
        // 9h left at 14400/28 sec per day = 63 days.
        assert_eq!(finish, today + Duration::days(63));
        assert!(
            estimate_finish(0, 10.0, &[], today).is_none(),
            "no pace, no fake date"
        );
        assert!(
            estimate_finish(0, 0.0, &sessions, today).is_none(),
            "no expected length"
        );
        assert!(
            estimate_finish(36000 * 2, 10.0, &sessions, today).is_none(),
            "already reached"
        );
    }

    #[test]
    fn backlog_burn_rate_uses_dated_rows_and_real_tracked_fallback() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 27).expect("date");
        let mut extras = Extras::default();
        // Added 3 months ago, finished 1 month ago: 12 h expected.
        extras.backlog.insert(
            "hades ii".into(),
            Backlog {
                status: "finished".into(),
                expected_hours: 12.0,
                finished_on: Some("2026-11-10".into()),
                started_on: None,
                added_on: Some("2026-09-05".into()),
                target_date: None,
                hours_per_week: 0.0,
            },
        );
        // Still in the backlog today: 8 h expected, added today.
        extras.backlog.insert(
            "celeste".into(),
            Backlog {
                status: "backlog".into(),
                expected_hours: 8.0,
                finished_on: None,
                started_on: None,
                added_on: None,
                target_date: None,
                hours_per_week: 0.0,
            },
        );
        // Finished without expected hours falls back to real tracked time.
        extras.backlog.insert(
            "outer wilds".into(),
            Backlog {
                status: "finished".into(),
                expected_hours: 0.0,
                finished_on: Some("2026-12-12".into()),
                started_on: None,
                added_on: Some("2026-10-01".into()),
                target_date: None,
                hours_per_week: 0.0,
            },
        );
        let session = session("Outer Wilds", "2026-12-01T10:00:00Z", 7200);
        let report = backlog_burn_rate(&extras, &[session], today);
        assert_eq!(report.months.len(), 6);
        assert!(report.dated);
        let added: f64 = report.months.iter().map(|row| row.added_hours).sum();
        let finished: f64 = report.months.iter().map(|row| row.finished_hours).sum();
        assert_eq!(
            added, 12.0,
            "12 h added in the window; the older row has no date"
        );
        assert_eq!(finished, 14.0, "12 h expected + 2 h tracked fallback");
        assert_eq!(report.remaining_hours, 8.0);
        assert!(report.line.contains("Will you ever finish this pile?"));
        assert!(report.line.contains("clears around"), "{}", report.line);
        let clear = report.clear_on.expect("clear date");
        assert!(clear > today);
    }

    #[test]
    fn backlog_burn_rate_says_when_the_pile_is_growing_or_has_no_history() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 27).expect("date");
        let mut extras = Extras::default();
        extras.backlog.insert(
            "big rpg".into(),
            Backlog {
                status: "backlog".into(),
                expected_hours: 100.0,
                finished_on: None,
                started_on: None,
                added_on: Some("2026-12-01".into()),
                target_date: None,
                hours_per_week: 0.0,
            },
        );
        let growing = backlog_burn_rate(&extras, &[], today);
        assert!(growing.clear_on.is_none());
        assert!(
            growing.line.contains("Not at this pace"),
            "{}",
            growing.line
        );
        let mut old = Extras::default();
        old.backlog.insert(
            "old game".into(),
            Backlog {
                status: "backlog".into(),
                expected_hours: 10.0,
                finished_on: None,
                started_on: None,
                added_on: None,
                target_date: None,
                hours_per_week: 0.0,
            },
        );
        let empty = backlog_burn_rate(&old, &[], today);
        assert!(!empty.dated);
        assert!(
            empty.line.contains("Not enough dated backlog history"),
            "{}",
            empty.line
        );
        assert!(empty.clear_on.is_none());
    }

    #[test]
    fn adding_a_backlog_game_dates_it_once_and_finishes_dated() {
        let day1 = NaiveDate::from_ymd_opt(2026, 12, 1).expect("date");
        let day2 = NaiveDate::from_ymd_opt(2026, 12, 10).expect("date");
        let mut extras = Extras::default();
        assert!(extras.add_backlog("Hades II", 15.0, day1));
        assert_eq!(
            extras.backlog["hades ii"].added_on.as_deref(),
            Some("2026-12-01")
        );
        assert!(extras.add_backlog("Hades II", 20.0, day2));
        assert_eq!(
            extras.backlog["hades ii"].added_on.as_deref(),
            Some("2026-12-01"),
            "adding again keeps the real first date"
        );
        assert_eq!(extras.backlog["hades ii"].expected_hours, 20.0);
        assert!(extras.set_backlog_status("Hades II", "finished", day2));
        assert_eq!(
            extras.backlog["hades ii"].finished_on.as_deref(),
            Some("2026-12-10")
        );
        assert_eq!(
            extras.backlog["hades ii"].added_on.as_deref(),
            Some("2026-12-01")
        );
    }

    #[test]
    fn yearly_goal_counts_distinct_finished_games_once() {
        let mut extras = Extras {
            yearly_goal: 12,
            ..Extras::default()
        };
        let mut done = session("Hades II", "2026-12-01T10:00:00Z", 60);
        done.extra.insert("finished".into(), json!(true));
        let mut again = session("Hades II", "2026-12-02T10:00:00Z", 60);
        again.extra.insert("finished".into(), json!(true));
        let sessions = vec![done, again];
        extras.set_backlog_hours("Hades II", 20.0);
        extras.set_backlog_status("Celeste", "finished", date(2026, 12, 20));
        assert_eq!(
            extras.backlog["hades ii"].status, "backlog",
            "session finish stays separate"
        );
        let finished = finished_games_in_year(&extras, &sessions, 2026);
        assert_eq!(finished.len(), 2);
        assert!(finished.contains("hades ii"));
        assert!(finished.contains("celeste"));
        let mut moved = extras.clone();
        moved.set_backlog_status("Celeste", "dropped", date(2026, 12, 20));
        assert_eq!(finished_games_in_year(&moved, &sessions, 2026).len(), 1);
    }

    #[test]
    fn session_counters_default_to_zero_and_never_go_negative() {
        let mut entry = session("Hades II", "2026-12-01T10:00:00Z", 60);
        assert_eq!((entry.deaths(), entry.bosses()), (0, 0));
        entry.set_counters(3, 1);
        assert_eq!((entry.deaths(), entry.bosses()), (3, 1));
        entry.set_counters(-5, 0);
        assert_eq!((entry.deaths(), entry.bosses()), (0, 0));
        assert!(!entry.extra.contains_key("deaths"));
        assert!(!entry.extra.contains_key("bosses"));
    }

    #[test]
    fn shelves_create_add_reorder_and_keep_games_unique() {
        let mut extras = Extras::default();
        let first = extras.create_shelf("Favourites").expect("shelf");
        assert!(
            extras.create_shelf("favourites").is_none(),
            "duplicate name refused"
        );
        assert!(extras.create_shelf("   ").is_none());
        let second = extras.create_shelf("Co-op").expect("second shelf");
        extras.add_to_shelf(&first, "Hades II").unwrap();
        extras.add_to_shelf(&first, "Celeste").unwrap();
        assert_eq!(extras.shelf_of("celeste"), Some("Favourites"));
        assert!(
            extras.add_to_shelf(&second, "Hades II").is_err(),
            "one shelf at most"
        );
        assert!(extras.add_to_shelf(&first, "  ").is_err());
        assert!(extras.reorder_shelf(&first, 1, 0));
        let shelf = extras
            .shelves
            .iter()
            .find(|shelf| shelf.id == first)
            .unwrap();
        assert_eq!(
            shelf.games,
            vec!["Celeste".to_string(), "Hades II".to_string()]
        );
        assert!(extras.rename_shelf(&first, "All-time"));
        assert_eq!(extras.shelf_of("Hades II"), Some("All-time"));
        assert!(extras.remove_from_shelf(&first, "Hades II"));
        assert!(extras.delete_shelf(&second));
        assert_eq!(extras.shelves.len(), 1);
    }

    #[test]
    fn tier_list_assigns_moves_and_reorders_real_games() {
        let mut extras = Extras::default();
        assert_eq!(extras.tiers.rows.len(), 5);
        assert!(extras.tiers.assign("Hades II", "s"));
        assert!(extras.tiers.assign("Celeste", "s"));
        assert!(
            extras.tiers.assign("Hades II", "a"),
            "moving removes the old row"
        );
        assert_eq!(extras.tiers.rows[0].games, vec!["Celeste".to_string()]);
        assert_eq!(extras.tiers.label_for("Hades II"), Some("A"));
        assert!(!extras.tiers.reorder_row_games(Some("S"), 0, 0));
        // Unknown row id must not silently drop the game: assign checks the row.
        assert!(!extras.tiers.assign("Celeste", "nope"));
        assert_eq!(extras.tiers.label_for("Celeste"), Some("S"));
        assert!(!extras.tiers.assign("Celeste", "unknown-tier"));
        // Round-trip through JSON and normalize removes duplicates across rows.
        let json = serde_json::to_string(&extras).expect("json");
        let mut loaded: Extras = serde_json::from_str(&json).expect("load");
        assert_eq!(loaded.tiers, extras.tiers);
        assert!(loaded.tiers.reorder_rows(0, 1));
        assert_eq!(loaded.tiers.rows[0].label, "A");
    }

    #[test]
    fn favourites_toggle_and_clean_games_stay_unique() {
        let mut extras = Extras::default();
        assert!(!extras.is_favourite("Hades II"));
        assert!(extras.set_favourite("Hades II", true));
        assert!(extras.is_favourite(" hades ii "));
        assert!(extras.set_favourite("Hades II", true));
        assert_eq!(extras.favourites.len(), 1);
        assert!(!extras.set_favourite("Hades II", false));
        assert!(extras.favourites.is_empty());
        assert!(!extras.set_favourite("   ", true));
    }

    #[test]
    fn shelves_and_tiers_round_trip_through_extras_file() {
        let root = std::env::temp_dir().join(format!("gh-shelves-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).expect("dir");
        let path = root.join("extras.json");
        let mut extras = Extras::default();
        let shelf = extras.create_shelf("Backlog picks").unwrap();
        extras.add_to_shelf(&shelf, "Hades II").unwrap();
        extras.tiers.assign("Celeste", "s");
        extras.save(&path).expect("save");
        let loaded = Extras::load(&path);
        assert_eq!(loaded.shelves, extras.shelves);
        assert_eq!(loaded.tiers, extras.tiers);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn dated_base_hours_are_labelled_before_game_hours_and_kept_apart() {
        let mut extras = Extras::default();
        let id = extras.upsert_baseline(
            Baseline {
                id: String::new(),
                game: "Final Fantasy X".into(),
                platform: "Console".into(),
                seconds: 7200,
                source: "manual".into(),
                added: "2026-12-27".into(),
                played_on: "2013-11-15".into(),
            },
            "2026-12-27",
        );
        assert_eq!(
            extras.before_game_label("final fantasy x").as_deref(),
            Some("2h 00m before Game Hours (2013-11-15)")
        );
        assert_eq!(extras.baseline_seconds("Final Fantasy X"), 7200);
        // A re-import or sync upsert with no date must not wipe the date or double count.
        extras.upsert_baseline(
            Baseline {
                id,
                game: "Final Fantasy X".into(),
                platform: "Console".into(),
                seconds: 7200,
                source: "manual".into(),
                added: String::new(),
                played_on: String::new(),
            },
            "2026-12-28",
        );
        assert_eq!(
            extras.before_game_label("Final Fantasy X").as_deref(),
            Some("2h 00m before Game Hours (2013-11-15)")
        );
        assert_eq!(extras.baseline_total(), 7200);
        // A real session for the same game stays separate in summaries.
        let sessions = vec![session("Final Fantasy X", "2026-12-01T10:00:00Z", 3600)];
        let rows = game_summaries(&sessions, &extras);
        assert_eq!(rows[0].tracked_seconds, 3600);
        assert_eq!(rows[0].imported_seconds, 7200);
        assert_eq!(rows[0].total_seconds, 10800);
        // Invalid or missing dates are honest, never invented.
        let mut undated = Extras::default();
        undated.upsert_baseline(
            Baseline {
                id: String::new(),
                game: "Old Game".into(),
                platform: "Other".into(),
                seconds: 60,
                source: "steam".into(),
                added: String::new(),
                played_on: "not-a-date".into(),
            },
            "2026-12-27",
        );
        assert!(undated.baselines[0].played_on.is_empty());
        assert!(undated
            .before_game_label("Old Game")
            .unwrap()
            .contains("date not set"));
        assert!(valid_before_date("2013-11-15"));
        assert!(!valid_before_date("2013-02-30"));
    }

    #[test]
    fn extras_round_trip_through_json() {
        let root = std::env::temp_dir().join(format!("gh-extras-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).expect("dir");
        let path = root.join("extras.json");
        let mut extras = Extras {
            yearly_goal: 5,
            ..Extras::default()
        };
        extras.upsert_baseline(
            Baseline {
                id: String::new(),
                game: "Hades II".into(),
                platform: "Console".into(),
                seconds: 3600,
                source: "manual".into(),
                added: "2026-12-25".into(),
                played_on: String::new(),
            },
            "2026-12-25",
        );
        extras.set_backlog_status("Hades II", "playing", date(2026, 12, 25));
        extras.set_tag("Hades II", "Console");
        extras.save(&path).expect("save");
        let loaded = Extras::load(&path);
        assert_eq!(loaded.yearly_goal, 5);
        assert_eq!(loaded.baseline_total(), 3600);
        assert_eq!(loaded.backlog["hades ii"].status, "playing");
        assert_eq!(
            loaded.platforms_for("Hades II"),
            vec!["Console".to_string()]
        );
        let _ = fs::remove_dir_all(root);
    }
}

#[cfg(test)]
mod status_date_tests {
    use super::*;
    #[test]
    fn statuses_keep_started_and_finished_dates_for_the_full_list() {
        let mut extras = Extras::default();
        let d1 = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        let d2 = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        assert!(extras.set_backlog_status("Hades II", "playing", d1));
        let plan = &extras.backlog["hades ii"];
        assert_eq!(plan.started_on.as_deref(), Some("2026-12-20"));
        assert_eq!(plan.finished_on, None);
        assert!(extras.set_backlog_status("Hades II", "on_hold", d2));
        assert_eq!(
            extras.backlog["hades ii"].started_on.as_deref(),
            Some("2026-12-20")
        );
        assert!(extras.set_backlog_status("Hades II", "completed", d2));
        assert_eq!(
            extras.backlog["hades ii"].finished_on.as_deref(),
            Some("2026-12-22")
        );
        assert!(extras.set_backlog_status("Hades II", "backlog", d2));
        assert_eq!(extras.backlog["hades ii"].finished_on, None);
        assert!(extras.set_backlog_status("Hades II", "finished", d2));
        assert_eq!(extras.backlog["hades ii"].status, "finished");
        assert!(is_finished_status("finished"));
        assert!(is_finished_status("completed"));
        assert_eq!(BACKLOG_STATUSES.len(), 6);
    }
}

#[cfg(test)]
mod game_review_tests {
    use super::*;
    #[test]
    fn half_star_rating_verdict_and_notes_round_trip_and_clean_up() {
        let mut extras = Extras::default();
        assert!(extras.set_game_review("Hades II", 9, "  Great bosses  ", " Finish the epilogue "));
        let review = extras.game_review("hades ii").expect("review");
        assert_eq!(review.half_stars, 9);
        assert_eq!(review.stars(), 4.5);
        assert_eq!(review.stars_label(), "4.5 / 5 stars");
        assert_eq!(review.verdict, "Great bosses");
        assert_eq!(review.notes, "Finish the epilogue");
        assert!(extras.set_game_review("Hades II", 11, "", ""));
        assert_eq!(extras.game_review("Hades II").unwrap().half_stars, 10);
        let json = serde_json::to_string(&extras).unwrap();
        let loaded: Extras = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.game_review("Hades II").unwrap().half_stars, 10);
        assert!(extras.set_game_review("Hades II", 0, "  ", " "));
        assert!(extras.game_review("Hades II").is_none());
        assert!(!extras.set_game_review("  ", 5, "x", "y"));
    }
}

#[cfg(test)]
mod library_view_batch_tests {
    use super::*;

    #[test]
    fn saved_views_round_trip_and_remove_by_name() {
        let mut extras = Extras::default();
        assert!(!extras.save_library_view(LibraryView::default()));
        assert!(extras.save_library_view(LibraryView {
            name: "  Steam short  ".into(),
            store: " Steam ".into(),
            genre: "RPG".into(),
            year: "2024".into(),
            length: "20".into(),
            status: "backlog".into(),
        }));
        assert_eq!(extras.library_views.len(), 1);
        assert_eq!(extras.library_views[0].name, "Steam short");
        assert!(extras.save_library_view(LibraryView {
            name: "steam short".into(),
            store: "Epic".into(),
            ..LibraryView::default()
        }));
        assert_eq!(extras.library_views.len(), 1);
        assert_eq!(extras.library_views[0].store, "Epic");
        assert!(extras.remove_library_view("STEAM SHORT"));
        assert!(extras.library_views.is_empty());
    }

    #[test]
    fn batch_names_split_dedupe_and_skip_existing_backlog_without_double_add() {
        assert_eq!(
            batch_game_names("Hades II, Celeste\n hAdeS ii ;  ; Portal 2"),
            vec!["Hades II", "Celeste", "Portal 2"]
        );
        let mut extras = Extras::default();
        let day = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        extras.add_backlog("Celeste", 12.0, day);
        let (added, already) = extras.add_batch_backlog("Hades II, Celeste\nPortal 2\n,", day);
        assert_eq!(added, 2);
        assert_eq!(already, vec!["Celeste".to_string()]);
        assert!(extras.has_backlog("Hades II"));
        assert_eq!(extras.backlog.len(), 3);
    }
}

#[cfg(test)]
mod manual_watch_tests {
    use super::*;
    #[test]
    fn manual_entries_keep_cover_and_platform_and_watchlist_round_trips() {
        let mut extras = Extras::default();
        let day = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        assert!(extras.add_manual_game("  ", "Console", "", day).is_err());
        extras
            .add_manual_game(
                "Mother 3 (fan patch)",
                "Console",
                r"C:\covers\mother3.png",
                day,
            )
            .unwrap();
        extras
            .add_manual_game("Mother 3 (fan patch)", "Emulator", "", day)
            .unwrap();
        assert_eq!(extras.manual_games.len(), 1);
        assert_eq!(extras.manual_games[0].platform, "Emulator");
        assert!(extras.remove_manual_game("mother 3 (fan patch)"));
        assert!(extras.manual_games.is_empty());
        let entry = crate::watchlist::WatchEntry {
            appid: "1145360".into(),
            name: "Hades II".into(),
            release_date: "2027-02-12".into(),
            coming_soon: true,
            fetched_at: "2026-12-27".into(),
        };
        assert!(extras.add_watch_entry(entry));
        assert_eq!(extras.watchlist.len(), 1);
        assert!(extras.remove_watch_entry("1145360"));
        assert!(extras.watchlist.is_empty());
    }
}

#[cfg(test)]
mod source_row_tests {
    use super::*;
    #[test]
    fn source_rows_show_tracked_and_each_real_baseline_source() {
        let mut extras = Extras::default();
        let mut row = Baseline {
            game: "Hades II".into(),
            platform: "Console".into(),
            seconds: 7200,
            source: "manual".into(),
            played_on: "2019-06-01".into(),
            ..Baseline::default()
        };
        extras.baselines.push(row.clone());
        row.id = "two".into();
        row.source = "steam".into();
        row.platform = "Steam".into();
        row.seconds = 3600;
        extras.baselines.push(row);
        let rows = extras.source_rows("hades ii", 5400);
        assert_eq!(rows.len(), 3);
        assert!(rows[0].contains("Game Hours tracked: 1h 30m"));
        assert!(rows
            .iter()
            .any(|line| line.contains("Added by hand: 2h") && line.contains("2019-06-01")));
        assert!(rows
            .iter()
            .any(|line| line.contains("Steam local files: 1h")));
        assert_eq!(extras.source_rows("Unknown", 0).len(), 1);
    }
}

#[cfg(test)]
mod unplayed_price_tests {
    use super::*;

    #[test]
    fn entered_prices_round_to_cents_clear_and_clean_local_extras() {
        assert_eq!(parse_price_value(0.0), None);
        assert_eq!(parse_price_value(-5.0), None);
        assert_eq!(parse_price_value(f64::INFINITY), None);
        assert_eq!(parse_price_value(f64::NAN), None);
        assert_eq!(parse_price_value(19.999), Some(20.0));
        assert_eq!(parse_price_value(12.345), Some(12.35));
        assert_eq!(parse_price_value(500_000.0), Some(100_000.0));

        let mut extras = Extras::default();
        assert!(extras.set_game_price(" Celeste ", Some(19.999)));
        assert_eq!(extras.game_price("celeste"), Some(20.0));
        assert!(!extras.set_game_price("CELESTE", Some(20.0)));
        assert!(extras.set_game_price("Celeste", Some(0.0)));
        assert_eq!(extras.game_price("Celeste"), None);
        assert!(!extras.set_game_price("  ", Some(12.0)));
        assert!(extras.set_game_price("Portal 2", Some(9.99)));

        let mut dirty = Extras::default();
        dirty.game_prices.insert("bad".into(), f64::NAN);
        dirty.game_prices.insert("".into(), 15.0);
        dirty.game_prices.insert("negative".into(), -3.0);
        dirty.normalize();
        assert!(dirty.game_prices.is_empty());

        let json = serde_json::to_string(&extras).unwrap();
        let mut loaded: Extras = serde_json::from_str(&json).unwrap();
        loaded.normalize();
        assert_eq!(loaded.game_price("Portal 2"), Some(9.99));
        assert_eq!(loaded.game_prices.len(), 1);
    }
}

#[cfg(test)]
mod finish_by_plan_tests {
    use super::*;

    fn day(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).expect("date")
    }

    fn played(game: &str, hours: i64) -> Session {
        Session {
            game: game.into(),
            duration: hours * 3600,
            ..Session::default()
        }
    }

    #[test]
    fn finish_by_plan_projects_dates_and_moves_them_with_real_tracked_time() {
        let today = day(2026, 12, 31);
        let mut extras = Extras::default();
        extras.add_backlog("Skyrim", 20.0, today);
        extras.set_backlog_target_date("Skyrim", "2027-01-28");
        extras.add_backlog("Celeste", 10.0, today);
        extras.set_backlog_hours_per_week("Celeste", 5.0);
        extras.add_backlog("Hades II", 12.0, today);
        extras.set_backlog_status("Hades II", "playing", today);
        extras.add_backlog("No Length", 40.0, today);
        extras.set_backlog_target_date("No Length", "2027-02-28");
        extras.set_backlog_hours("No Length", 0.0);
        extras.add_backlog("Unplanned", 8.0, today);
        extras.add_backlog("Done", 8.0, today);
        extras.set_backlog_status("Done", "finished", today);
        extras.add_backlog("Dropped", 8.0, today);
        extras.set_backlog_status("Dropped", "dropped", today);

        let plans = finish_by_plan(&extras, &[], today);
        let games: Vec<&str> = plans.iter().map(|plan| plan.game.as_str()).collect();
        assert_eq!(
            games,
            vec!["celeste", "skyrim", "no length", "hades ii", "unplanned"]
        );
        let skyrim = plans.iter().find(|p| p.game == "skyrim").unwrap();
        assert_eq!(skyrim.remaining_hours, 20.0);
        assert_eq!(skyrim.finish_on, Some(day(2027, 1, 28)));
        assert!((skyrim.required_hours_per_week.unwrap() - 5.0).abs() < 1e-9);
        assert!(!skyrim.past_target);
        let celeste = plans.iter().find(|p| p.game == "celeste").unwrap();
        assert_eq!(celeste.hours_per_week, 5.0);
        assert_eq!(celeste.target_date, None);
        assert_eq!(celeste.finish_on, Some(day(2027, 1, 14)));
        let no_length = plans.iter().find(|p| p.game == "no length").unwrap();
        assert_eq!(no_length.finish_on, Some(day(2027, 2, 28)));
        assert_eq!(no_length.required_hours_per_week, None);
        let hades = plans.iter().find(|p| p.game == "hades ii").unwrap();
        assert_eq!(hades.status, "playing");
        assert_eq!(hades.finish_on, None);

        let mut deleted = played("Celeste", 1);
        deleted.deleted = true;
        let sessions = vec![
            played("Skyrim", 8),
            played("Celeste", 5),
            played("Hades II", 12),
            deleted,
            Session {
                game: "Celeste".into(),
                duration: 0,
                ..Session::default()
            },
        ];
        let plans = finish_by_plan(&extras, &sessions, today);
        let skyrim = plans.iter().find(|p| p.game == "skyrim").unwrap();
        assert_eq!(skyrim.tracked_seconds, 8 * 3600);
        assert_eq!(skyrim.remaining_hours, 12.0);
        assert!((skyrim.required_hours_per_week.unwrap() - 3.0).abs() < 1e-9);
        let celeste = plans.iter().find(|p| p.game == "celeste").unwrap();
        assert_eq!(celeste.tracked_seconds, 5 * 3600);
        assert_eq!(celeste.remaining_hours, 5.0);
        assert_eq!(celeste.finish_on, Some(day(2027, 1, 7)));
        let hades = plans.iter().find(|p| p.game == "hades ii").unwrap();
        assert_eq!(hades.remaining_hours, 0.0);
        assert_eq!(hades.finish_on, None);
    }

    #[test]
    fn finish_by_plan_handles_zero_remaining_and_unmet_fixed_targets() {
        let today = day(2026, 12, 31);
        let mut extras = Extras::default();
        extras.add_backlog("Weekly Done", 10.0, today);
        extras.set_backlog_hours_per_week("Weekly Done", 4.0);
        extras.add_backlog("Late", 10.0, today);
        extras.set_backlog_target_date("Late", "2026-12-20");
        extras.add_backlog("Due Today", 10.0, today);
        extras.set_backlog_target_date("Due Today", "2026-12-31");
        extras.add_backlog("Met Early", 10.0, today);
        extras.set_backlog_target_date("Met Early", "2026-12-20");

        let sessions = vec![played("Weekly Done", 12), played("Met Early", 10)];
        let plans = finish_by_plan(&extras, &sessions, today);
        let weekly = plans.iter().find(|p| p.game == "weekly done").unwrap();
        assert_eq!(weekly.remaining_hours, 0.0);
        assert_eq!(weekly.finish_on, Some(today));
        let late = plans.iter().find(|p| p.game == "late").unwrap();
        assert!(late.past_target);
        assert_eq!(late.required_hours_per_week, None);
        assert_eq!(late.finish_on, Some(day(2026, 12, 20)));
        let due = plans.iter().find(|p| p.game == "due today").unwrap();
        assert!(due.past_target);
        assert_eq!(due.required_hours_per_week, None);
        let met = plans.iter().find(|p| p.game == "met early").unwrap();
        assert!(!met.past_target);
        assert_eq!(met.required_hours_per_week, None);
        assert_eq!(met.finish_on, Some(day(2026, 12, 20)));
    }

    #[test]
    fn target_date_and_weekly_hours_are_mutually_exclusive_and_saved_locally() {
        let mut extras = Extras::default();
        assert!(!extras.set_backlog_target_date("Bad Date", "2026-02-30"));
        assert!(!extras.has_backlog("Bad Date"));
        assert!(extras.set_backlog_target_date("Hades II", " 2027-01-28 "));
        assert_eq!(
            extras.backlog["hades ii"].target_date.as_deref(),
            Some("2027-01-28")
        );
        assert_eq!(extras.backlog["hades ii"].hours_per_week, 0.0);
        assert!(extras.set_backlog_hours_per_week("Hades II", 7.5));
        assert_eq!(extras.backlog["hades ii"].target_date, None);
        assert_eq!(extras.backlog["hades ii"].hours_per_week, 7.5);
        assert!(extras.set_backlog_target_date("Hades II", "2027-02-01"));
        assert_eq!(extras.backlog["hades ii"].hours_per_week, 0.0);
        assert!(extras.clear_backlog_finish_plan("Hades II"));
        assert_eq!(extras.backlog["hades ii"].target_date, None);
        assert!(!extras.clear_backlog_finish_plan("Hades II"));

        let entry = extras.backlog.get_mut("hades ii").unwrap();
        entry.target_date = Some("not-a-date".into());
        entry.hours_per_week = 500.0;
        extras.normalize();
        let entry = &extras.backlog["hades ii"];
        assert_eq!(entry.target_date, None);
        assert_eq!(entry.hours_per_week, 168.0);

        let old: Backlog =
            serde_json::from_str(r#"{"status":"backlog","expected_hours":10.0}"#).unwrap();
        assert_eq!(old.target_date, None);
        assert_eq!(old.hours_per_week, 0.0);
        let json = serde_json::to_string(&extras).unwrap();
        let loaded: Extras = serde_json::from_str(&json).unwrap();
        assert_eq!(loaded.backlog["hades ii"].hours_per_week, 168.0);
    }

    #[test]
    fn month_grid_uses_monday_first_real_calendar_dates() {
        let december = month_grid(2026, 12);
        assert_eq!(december.len(), 5);
        assert_eq!(december[0][0], None);
        assert_eq!(december[0][1], Some(day(2026, 12, 1)));
        assert_eq!(december[0][6], Some(day(2026, 12, 6)));
        assert_eq!(december[4][3], Some(day(2026, 12, 31)));
        assert_eq!(december[4][4], None);
        let total = december
            .iter()
            .flatten()
            .filter(|slot| slot.is_some())
            .count();
        assert_eq!(total, 31);

        let february = month_grid(2027, 2);
        assert_eq!(february.len(), 4);
        assert_eq!(february[0][0], Some(day(2027, 2, 1)));
        assert_eq!(february[3][6], Some(day(2027, 2, 28)));
        assert!(february.iter().flatten().all(|slot| slot.is_some()));
        assert!(month_grid(2026, 13).is_empty());
        assert!(month_grid(2026, 0).is_empty());
    }
}
