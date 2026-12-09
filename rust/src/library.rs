use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rand::Rng;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::timeutil::parse_iso;
use crate::store::now_iso;

fn is_false(value: &bool) -> bool {
    !*value
}

pub const STATUSES: [(&str, &str); 8] = [
    ("playing", "Playing"),
    ("played", "Played"),
    ("completed", "Completed"),
    ("shelved", "Shelved"),
    ("dropped", "Dropped"),
    ("retired", "Retired"),
    ("backlog", "Backlog"),
    ("wishlist", "Wishlist"),
];

pub const PLATFORMS: [&str; 7] = [
    "PC",
    "PlayStation",
    "Xbox",
    "Nintendo Switch",
    "Retro",
    "Mobile",
    "Other",
];

pub const MOODS: [(&str, &str); 8] = [
    ("anything", "Anything"),
    ("focused", "Focused"),
    ("relaxed", "Relaxed"),
    ("story", "Story night"),
    ("challenge", "Challenge me"),
    ("social", "Social"),
    ("spooky", "Something spooky"),
    ("short", "Short & sweet"),
];

pub const BADGES: [(&str, &str, &str); 8] = [
    ("collector", "Collector", "10 games on the shelf"),
    ("curator", "Curator", "25 games on the shelf"),
    ("critic", "Critic", "10 reviews written"),
    ("completionist", "Completionist", "10 games completed"),
    ("marathon", "Marathon", "A 4-hour session"),
    ("explorer", "Explorer", "3 platforms tracked"),
    ("tastemaker", "Tastemaker", "5 games rated 4.5+"),
    ("centurion", "Centurion", "100 tracked hours"),
];

pub fn status_label(key: &str) -> &'static str {
    STATUSES
        .iter()
        .find(|(status, _)| *status == key)
        .map(|(_, label)| *label)
        .unwrap_or("Backlog")
}

pub fn status_order(key: &str) -> usize {
    STATUSES
        .iter()
        .position(|(status, _)| *status == key)
        .unwrap_or(99)
}

pub fn normalize_status(value: &str) -> String {
    let text = value.trim().to_lowercase();
    let text = match text.as_str() {
        "in progress" | "currently playing" => "playing",
        "done" | "finished" | "beaten" => "completed",
        "paused" | "on hold" => "shelved",
        "abandoned" | "quit" => "dropped",
        "want to play" | "owned" | "up next" => "backlog",
        "wish" => "wishlist",
        other => other,
    };
    if STATUSES.iter().any(|(key, _)| *key == text) {
        text.to_string()
    } else {
        "backlog".into()
    }
}

pub fn normalize_rating(value: f64) -> f64 {
    let clamped = value.clamp(0.0, 5.0);
    (clamped * 2.0).round() / 2.0
}

pub fn as_list(value: Option<&Value>) -> Vec<String> {
    let mut result = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut add = |part: &str| {
        let item = part.trim();
        if !item.is_empty() && seen.insert(item.to_lowercase()) {
            result.push(item.to_string());
        }
    };
    match value {
        Some(Value::String(text)) => {
            for part in text.split(|c| c == ',' || c == ';' || c == '\n') {
                add(part);
            }
        }
        Some(Value::Array(items)) => {
            for item in items {
                if let Some(text) = item.as_str() {
                    add(text);
                }
            }
        }
        Some(other) if !other.is_null() => add(&other.to_string()),
        _ => {}
    }
    result
}

fn deserialize_string_list<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(as_list(Some(&value)))
}

pub fn normalize_date(value: &str) -> String {
    let text = value.trim();
    if text.is_empty() {
        return String::new();
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return date.format("%Y-%m-%d").to_string();
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(text, "%Y-%m") {
        return date.format("%Y-%m-01").to_string();
    }
    if let Ok(year) = text.parse::<i32>() {
        if (1900..=2200).contains(&year) {
            return format!("{year:04}-01-01");
        }
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(text) {
        return dt.date_naive().format("%Y-%m-%d").to_string();
    }
    String::new()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Game {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub rating: f64,
    #[serde(default)]
    pub verdict: String,
    #[serde(default)]
    pub review: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub review_spoiler: bool,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub store: String,
    #[serde(default, deserialize_with = "deserialize_string_list")]
    pub genres: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_string_list")]
    pub tags: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_string_list")]
    pub mood_tags: Vec<String>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub released: String,
    #[serde(default)]
    pub steam_appid: String,
    #[serde(default)]
    pub steam_minutes: i64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub favorite: bool,
    #[serde(default)]
    pub session_minutes: i64,
    #[serde(default)]
    pub cover: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub pace: String,
    #[serde(default)]
    pub effort: String,
    #[serde(default)]
    pub tone: String,
    #[serde(default)]
    pub focus: String,
    #[serde(default)]
    pub added: String,
    #[serde(default)]
    pub updated: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub deleted: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Game {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().simple().to_string(),
            name: String::new(),
            status: "backlog".into(),
            rating: 0.0,
            verdict: String::new(),
            review: String::new(),
            review_spoiler: false,
            platform: "PC".into(),
            store: "Manual".into(),
            genres: Vec::new(),
            tags: Vec::new(),
            mood_tags: Vec::new(),
            year: None,
            released: String::new(),
            steam_appid: String::new(),
            steam_minutes: 0,
            favorite: false,
            session_minutes: 0,
            cover: String::new(),
            notes: String::new(),
            source: "manual".into(),
            pace: String::new(),
            effort: String::new(),
            tone: String::new(),
            focus: String::new(),
            added: String::new(),
            updated: String::new(),
            deleted: false,
            extra: Map::new(),
        }
    }
}

impl Game {
    pub fn normalize(mut self) -> Option<Self> {
        self.name = self.name.trim().to_string();
        if self.name.is_empty() {
            return None;
        }
        if self.id.trim().is_empty() {
            self.id = Uuid::new_v4().simple().to_string();
        }
        self.status = normalize_status(&self.status);
        self.rating = normalize_rating(self.rating);
        self.platform = if self.platform.trim().is_empty() {
            "PC".into()
        } else {
            self.platform.trim().to_string()
        };
        self.store = if self.store.trim().is_empty() {
            if self.steam_appid.trim().is_empty() && self.source != "steam" {
                "Manual".into()
            } else {
                "Steam".into()
            }
        } else {
            crate::stores::normalize(&self.store)
        };
        self.released = normalize_date(&self.released);
        self.year = self.year.filter(|year| (1900..=2200).contains(year));
        self.steam_minutes = self.steam_minutes.max(0);
        self.session_minutes = self.session_minutes.max(0);
        self.steam_appid = self.steam_appid.trim().to_string();
        if self.added.is_empty() {
            self.added = now_iso();
        }
        if self.updated.is_empty() {
            self.updated = now_iso();
        }
        Some(self)
    }

    pub fn cover_url(&self) -> Option<String> {
        if !self.cover.trim().is_empty() {
            return Some(self.cover.clone());
        }
        if self.steam_appid.chars().all(|c| c.is_ascii_digit()) && !self.steam_appid.is_empty() {
            return Some(crate::steamstore::cover_url(&self.steam_appid));
        }
        None
    }

    pub fn search_text(&self) -> String {
        format!(
            "{} {} {} {} {} {} {} {}",
            self.name,
            self.genres.join(" "),
            self.tags.join(" "),
            self.mood_tags.join(" "),
            self.pace,
            self.effort,
            self.tone,
            self.focus
        )
        .to_lowercase()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct ListEntry {
    #[serde(default)]
    pub game_id: String,
    #[serde(default)]
    pub note: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShelfList {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub ranked: bool,
    #[serde(default)]
    pub entries: Vec<ListEntry>,
    #[serde(default)]
    pub updated: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub deleted: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for ShelfList {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4().simple().to_string(),
            name: "Untitled list".into(),
            ranked: false,
            entries: Vec::new(),
            updated: now_iso(),
            deleted: false,
            extra: Map::new(),
        }
    }
}

impl ShelfList {
    pub fn normalize(mut self) -> Option<Self> {
        self.name = if self.name.trim().is_empty() {
            "Untitled list".into()
        } else {
            self.name.trim().to_string()
        };
        if self.id.trim().is_empty() {
            self.id = Uuid::new_v4().simple().to_string();
        }
        let mut seen = std::collections::HashSet::new();
        self.entries.retain(|entry| {
            !entry.game_id.is_empty() && seen.insert(entry.game_id.clone())
        });
        if self.updated.is_empty() {
            self.updated = now_iso();
        }
        Some(self)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LibraryData {
    #[serde(default = "one")]
    pub version: u32,
    #[serde(default)]
    pub games: Vec<Game>,
    #[serde(default)]
    pub lists: Vec<ShelfList>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn one() -> u32 {
    1
}

impl Default for LibraryData {
    fn default() -> Self {
        Self {
            version: 1,
            games: Vec::new(),
            lists: Vec::new(),
            extra: Map::new(),
        }
    }
}

#[derive(Debug)]
pub struct LibraryStore {
    path: PathBuf,
    data: Mutex<LibraryData>,
}

impl LibraryStore {
    pub fn load(path: PathBuf) -> Self {
        let data = Self::read_file(&path);
        Self {
            path,
            data: Mutex::new(data),
        }
    }

    fn read_file(path: &Path) -> LibraryData {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(_) => return LibraryData::default(),
        };
        let value: Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(_) => return LibraryData::default(),
        };
        if value.is_array() {
            let games = value
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .cloned()
                        .filter_map(|item| serde_json::from_value::<Game>(item).ok())
                        .filter_map(Game::normalize)
                        .collect()
                })
                .unwrap_or_default();
            return LibraryData {
                games,
                ..LibraryData::default()
            };
        }
        let mut data = LibraryData::default();
        if let Some(version) = value.get("version").and_then(Value::as_u64) {
            data.version = version as u32;
        }
        if let Some(items) = value.get("games").and_then(Value::as_array) {
            for item in items {
                if let Ok(game) = serde_json::from_value::<Game>(item.clone()) {
                    if let Some(game) = game.normalize() {
                        data.games.push(game);
                    }
                }
            }
        }
        if let Some(items) = value.get("lists").and_then(Value::as_array) {
            for item in items {
                if let Ok(list) = serde_json::from_value::<ShelfList>(item.clone()) {
                    if let Some(list) = list.normalize() {
                        data.lists.push(list);
                    }
                }
            }
        }
        if let Some(object) = value.as_object() {
            for (key, item) in object {
                if !matches!(key.as_str(), "version" | "games" | "lists") {
                    data.extra.insert(key.clone(), item.clone());
                }
            }
        }
        data
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn payload(&self) -> LibraryData {
        self.data.lock().map(|guard| guard.clone()).unwrap_or_default()
    }

    pub fn games(&self, include_deleted: bool) -> Vec<Game> {
        self.payload()
            .games
            .into_iter()
            .filter(|game| include_deleted || !game.deleted)
            .collect()
    }

    pub fn lists(&self, include_deleted: bool) -> Vec<ShelfList> {
        self.payload()
            .lists
            .into_iter()
            .filter(|list| include_deleted || !list.deleted)
            .collect()
    }

    pub fn get(&self, id: &str) -> Option<Game> {
        self.games(true)
            .into_iter()
            .find(|game| game.id == id && !game.deleted)
    }

    pub fn find(&self, name: &str) -> Option<Game> {
        let needle = name.trim().to_lowercase();
        if needle.is_empty() {
            return None;
        }
        self.games(false)
            .into_iter()
            .find(|game| game.name.to_lowercase() == needle)
    }

    pub fn get_list(&self, id: &str) -> Option<ShelfList> {
        self.lists(true)
            .into_iter()
            .find(|list| list.id == id && !list.deleted)
    }

    fn save_locked(&self, data: &mut LibraryData) {
        data.games.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then(a.id.cmp(&b.id))
        });
        data.lists.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then(a.id.cmp(&b.id))
        });
        let text = serde_json::to_string_pretty(&*data).unwrap_or_else(|_| "{}".into()) + "\n";
        let _ = crate::store::write_atomic(&self.path, &text);
    }

    pub fn upsert(&self, raw: Game) -> Option<Game> {
        let supplied_id = raw.id.trim().to_string();
        let mut clean = raw.normalize()?;
        let mut guard = self.data.lock().ok()?;
        let mut existing_index = if supplied_id.is_empty() {
            None
        } else {
            guard.games.iter().position(|game| game.id == supplied_id)
        };
        if existing_index.is_none() {
            existing_index = guard.games.iter().position(|game| {
                game.name.eq_ignore_ascii_case(&clean.name)
                    && game.platform.eq_ignore_ascii_case(&clean.platform)
            });
        }
        let now = now_iso();
        if let Some(index) = existing_index {
            clean.id = guard.games[index].id.clone();
            clean.added = if guard.games[index].added.is_empty() {
                clean.added
            } else {
                guard.games[index].added.clone()
            };
            clean.updated = now;
            guard.games[index] = clean.clone();
        } else {
            clean.updated = now;
            guard.games.push(clean.clone());
        }
        self.save_locked(&mut guard);
        Some(clean)
    }

    pub fn ensure_game(&self, name: &str, status: &str, source: &str, store: &str) -> Option<Game> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        if let Some(existing) = self.find(name) {
            if status == "playing" && matches!(existing.status.as_str(), "backlog" | "wishlist") {
                let mut next = existing.clone();
                next.status = "playing".into();
                next.updated = now_iso();
                let incoming = crate::stores::normalize(store);
                let incoming_specific = incoming != "Other" && incoming != "Manual";
                if next.store.trim().is_empty()
                    || next.store == "Other"
                    || (next.store == "Manual" && incoming_specific)
                {
                    next.store = incoming;
                }
                return self.upsert(next);
            }
            return Some(existing);
        }
        if let Some(deleted) = self
            .games(true)
            .into_iter()
            .find(|game| game.deleted && game.name.eq_ignore_ascii_case(name))
        {
            return Some(deleted);
        }
        let mut game = Game::default();
        game.name = name.to_string();
        game.status = normalize_status(status);
        game.source = source.into();
        game.store = crate::stores::normalize(store);
        self.upsert(game)
    }

    pub fn update(&self, id: &str, fields: impl FnOnce(&mut Game)) -> Option<Game> {
        let mut game = self.get(id)?;
        fields(&mut game);
        self.upsert(game)
    }

    pub fn set_status(&self, id: &str, status: &str) -> Option<Game> {
        self.update(id, |game| game.status = normalize_status(status))
    }

    pub fn rate(&self, id: &str, rating: f64) -> Option<Game> {
        self.update(id, |game| game.rating = normalize_rating(rating))
    }

    pub fn remove_game(&self, id: &str) -> bool {
        let mut guard = match self.data.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        let mut found = false;
        for game in guard.games.iter_mut() {
            if game.id == id && !game.deleted {
                game.deleted = true;
                game.updated = now_iso();
                found = true;
            }
        }
        if found {
            for list in guard.lists.iter_mut() {
                list.entries.retain(|entry| entry.game_id != id);
                list.updated = now_iso();
            }
            self.save_locked(&mut guard);
        }
        found
    }

    pub fn save_list(&self, raw: ShelfList) -> Option<ShelfList> {
        let mut clean = raw.normalize()?;
        let mut guard = self.data.lock().ok()?;
        if let Some(index) = guard.lists.iter().position(|list| list.id == clean.id) {
            clean.id = guard.lists[index].id.clone();
            clean.updated = now_iso();
            guard.lists[index] = clean.clone();
        } else {
            clean.updated = now_iso();
            guard.lists.push(clean.clone());
        }
        self.save_locked(&mut guard);
        Some(clean)
    }

    pub fn remove_list(&self, id: &str) -> bool {
        let mut guard = match self.data.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        for list in guard.lists.iter_mut() {
            if list.id == id && !list.deleted {
                list.deleted = true;
                list.updated = now_iso();
                self.save_locked(&mut guard);
                return true;
            }
        }
        false
    }

    pub fn add_to_list(&self, list_id: &str, game_id: &str, note: &str) -> bool {
        let mut guard = match self.data.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        for list in guard.lists.iter_mut() {
            if list.id != list_id || list.deleted {
                continue;
            }
            if list.entries.iter().any(|entry| entry.game_id == game_id) {
                return false;
            }
            list.entries.push(ListEntry {
                game_id: game_id.into(),
                note: note.into(),
                extra: Map::new(),
            });
            list.updated = now_iso();
            self.save_locked(&mut guard);
            return true;
        }
        false
    }

    pub fn merge(&self, remote: LibraryData) -> bool {
        let mut guard = match self.data.lock() {
            Ok(guard) => guard,
            Err(_) => return false,
        };
        let mut changed = false;
        let mut games: BTreeMap<String, Game> = guard
            .games
            .iter()
            .cloned()
            .map(|game| (game.id.clone(), game))
            .collect();
        for raw in remote.games {
            let Some(incoming) = raw.normalize() else { continue };
            match games.get(&incoming.id) {
                Some(current) => {
                    if newer_game(current, &incoming) {
                        if !same_json(current, &incoming) {
                            changed = true;
                        }
                        games.insert(incoming.id.clone(), incoming);
                    }
                }
                None => {
                    games.insert(incoming.id.clone(), incoming);
                    changed = true;
                }
            }
        }
        let mut lists: BTreeMap<String, ShelfList> = guard
            .lists
            .iter()
            .cloned()
            .map(|list| (list.id.clone(), list))
            .collect();
        for raw in remote.lists {
            let Some(incoming) = raw.normalize() else { continue };
            match lists.get(&incoming.id) {
                Some(current) => {
                    if newer_list(current, &incoming) {
                        if !same_json(current, &incoming) {
                            changed = true;
                        }
                        lists.insert(incoming.id.clone(), incoming);
                    }
                }
                None => {
                    lists.insert(incoming.id.clone(), incoming);
                    changed = true;
                }
            }
        }
        if changed {
            guard.games = games.into_values().collect();
            guard.lists = lists.into_values().collect();
            self.save_locked(&mut guard);
        }
        changed
    }

    pub fn canonical(&self) -> Option<String> {
        let data = self.payload();
        canonical_data(&data)
    }
}

pub fn canonical_data(data: &LibraryData) -> Option<String> {
    let mut games = data
        .games
        .iter()
        .cloned()
        .filter_map(Game::normalize)
        .collect::<Vec<_>>();
    games.sort_by(|a, b| a.id.cmp(&b.id));
    let mut lists = data
        .lists
        .iter()
        .cloned()
        .filter_map(ShelfList::normalize)
        .collect::<Vec<_>>();
    lists.sort_by(|a, b| a.id.cmp(&b.id));
    serde_json::to_string(&serde_json::json!({
        "games": games,
        "lists": lists,
    }))
    .ok()
}

fn same_json<T: Serialize>(a: &T, b: &T) -> bool {
    serde_json::to_value(a).ok() == serde_json::to_value(b).ok()
}

fn newer_game(current: &Game, incoming: &Game) -> bool {
    if current.deleted != incoming.deleted {
        return incoming.deleted;
    }
    let current_ts = parse_iso(&current.updated).map(|d| d.timestamp()).unwrap_or(0);
    let incoming_ts = parse_iso(&incoming.updated).map(|d| d.timestamp()).unwrap_or(0);
    incoming_ts >= current_ts
}

fn newer_list(current: &ShelfList, incoming: &ShelfList) -> bool {
    if current.deleted != incoming.deleted {
        return incoming.deleted;
    }
    let current_ts = parse_iso(&current.updated).map(|d| d.timestamp()).unwrap_or(0);
    let incoming_ts = parse_iso(&incoming.updated).map(|d| d.timestamp()).unwrap_or(0);
    incoming_ts >= current_ts
}

#[derive(Clone, Debug, Default)]
pub struct TrackedStat {
    pub seconds: i64,
    pub sessions: i64,
    pub last_played: String,
    pub avg_seconds: i64,
}

pub fn tracked_stats(records: &[crate::store::Session]) -> HashMap<String, TrackedStat> {
    let mut totals: HashMap<String, TrackedStat> = HashMap::new();
    for record in records {
        if record.deleted {
            continue;
        }
        let game = if record.game.trim().is_empty() {
            "Unknown game".to_string()
        } else {
            record.game.clone()
        };
        let entry = totals.entry(game).or_default();
        entry.seconds += record.duration.max(0);
        entry.sessions += 1;
        if record.start > entry.last_played {
            entry.last_played = record.start.clone();
        }
    }
    for entry in totals.values_mut() {
        entry.avg_seconds = entry.seconds / entry.sessions.max(1);
    }
    totals
}

#[derive(Clone, Debug, Default)]
pub struct ShelfStats {
    pub total: usize,
    pub by_status: HashMap<String, usize>,
    pub rated: usize,
    pub average_rating: f64,
    pub favorites: usize,
    pub reviewed: usize,
    pub completion_rate: f64,
    pub completed: usize,
    pub platforms: HashMap<String, usize>,
    pub genres: Vec<(String, usize)>,
    pub total_tracked_seconds: i64,
    pub longest_session: i64,
    pub most_played: Vec<(String, TrackedStat)>,
    pub top_rated: Vec<Game>,
    pub live: Vec<String>,
    pub badges: Vec<String>,
    pub level: i32,
    pub xp: i32,
    pub xp_to_next: i32,
}

fn earned(key: &str, stats: &ShelfStats) -> bool {
    match key {
        "collector" => stats.total >= 10,
        "curator" => stats.total >= 25,
        "critic" => stats.reviewed >= 10,
        "completionist" => stats.completed >= 10,
        "marathon" => stats.longest_session >= 4 * 3600,
        "explorer" => stats.platforms.len() >= 3,
        "tastemaker" => {
            stats
                .top_rated
                .iter()
                .filter(|game| game.rating >= 4.5)
                .count()
                >= 5
        }
        "centurion" => stats.total_tracked_seconds >= 100 * 3600,
        _ => false,
    }
}

pub fn shelf_stats(
    games: &[Game],
    records: &[crate::store::Session],
    live_names: &[String],
) -> ShelfStats {
    let games = games
        .iter()
        .filter(|game| !game.deleted)
        .cloned()
        .collect::<Vec<_>>();
    let tracked = tracked_stats(records);
    let mut stats = ShelfStats::default();
    stats.total = games.len();
    let mut longest = 0;
    for record in records {
        if !record.deleted {
            longest = longest.max(record.duration.max(0));
        }
    }
    stats.longest_session = longest;
    let mut rated = Vec::new();
    let mut favorites = 0;
    let mut reviewed = 0;
    let mut completed = 0;
    let mut ended = 0;
    let mut total_tracked = 0;
    let mut platforms = HashMap::new();
    let mut genres = HashMap::new();
    for game in &games {
        *stats.by_status.entry(game.status.clone()).or_insert(0) += 1;
        if game.rating > 0.0 {
            rated.push(game.clone());
        }
        if game.favorite {
            favorites += 1;
        }
        if !game.review.trim().is_empty() {
            reviewed += 1;
        }
        if game.status == "completed" {
            completed += 1;
        }
        if matches!(
            game.status.as_str(),
            "completed" | "played" | "shelved" | "dropped" | "retired"
        ) {
            ended += 1;
        }
        *platforms.entry(game.platform.clone()).or_insert(0) += 1;
        for genre in &game.genres {
            *genres.entry(genre.clone()).or_insert(0) += 1;
        }
    }
    for entry in tracked.values() {
        total_tracked += entry.seconds;
    }
    stats.rated = rated.len();
    let rated_count = rated.len();
    stats.average_rating = if rated.is_empty() {
        0.0
    } else {
        rated.iter().map(|game| game.rating).sum::<f64>() / rated.len() as f64
    };
    stats.favorites = favorites;
    stats.reviewed = reviewed;
    stats.completed = completed;
    stats.completion_rate = if ended == 0 {
        0.0
    } else {
        completed as f64 / ended as f64 * 100.0
    };
    stats.platforms = platforms;
    let mut genre_vec = genres.into_iter().collect::<Vec<_>>();
    genre_vec.sort_by(|a, b| b.1.cmp(&a.1));
    stats.genres = genre_vec;
    stats.total_tracked_seconds = total_tracked;
    let mut played_vec = tracked.into_iter().collect::<Vec<_>>();
    played_vec.sort_by(|a, b| b.1.seconds.cmp(&a.1.seconds));
    stats.most_played = played_vec.into_iter().take(5).collect();
    rated.sort_by(|a, b| {
        b.rating
            .partial_cmp(&a.rating)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    stats.top_rated = rated.into_iter().take(5).collect();
    stats.live = live_names.to_vec();
    let xp = games.len() as i32 * 10
        + reviewed as i32 * 20
        + completed as i32 * 30
        + (total_tracked / 3600) as i32 * 2
        + rated_count as i32 * 5;
    stats.xp = xp;
    stats.level = 1 + xp / 250;
    stats.xp_to_next = 250 - (xp % 250);
    stats.badges = BADGES
        .iter()
        .filter(|(key, _, _)| earned(key, &stats))
        .map(|(key, _, _)| key.to_string())
        .collect();
    stats
}

pub fn rating_stars(rating: f64) -> String {
    let rating = normalize_rating(rating);
    let full = rating.floor() as usize;
    let half = rating - full as f64 >= 0.5;
    let empty = 5usize.saturating_sub(full + usize::from(half));
    format!(
        "{}{}{}",
        "★".repeat(full),
        if half { "½" } else { "" },
        "☆".repeat(empty)
    )
}

fn mood_words(mood: &str) -> &'static [&'static str] {
    match mood {
        "focused" => &[
            "focused", "focus", "strategy", "puzzle", "tactical", "soulslike",
            "roguelike", "sim",
        ],
        "relaxed" => &[
            "relaxed", "cozy", "chill", "farming", "life sim", "puzzle", "sandbox",
            "casual",
        ],
        "story" => &[
            "story", "narrative", "rpg", "adventure", "cinematic", "walking sim",
            "visual novel",
        ],
        "challenge" => &[
            "challenge", "difficult", "soulslike", "roguelike", "competitive",
            "hardcore", "action",
        ],
        "social" => &["social", "co-op", "coop", "multiplayer", "party", "mmo", "competitive"],
        "spooky" => &["horror", "spooky", "survival horror", "atmospheric", "dark"],
        "short" => &["short", "indie", "bite-sized", "arcade", "puzzle"],
        _ => &[],
    }
}

pub fn pick_game(
    games: &[Game],
    records: &[crate::store::Session],
    mood: &str,
    minutes: i64,
) -> (Option<Game>, String) {
    let games = games
        .iter()
        .filter(|game| !game.deleted)
        .cloned()
        .collect::<Vec<_>>();
    let tracked = tracked_stats(records);
    let mut candidates = games
        .iter()
        .filter(|game| game.status == "backlog")
        .cloned()
        .collect::<Vec<_>>();
    if candidates.is_empty() {
        candidates = games
            .iter()
            .filter(|game| matches!(game.status.as_str(), "playing" | "shelved" | "played"))
            .cloned()
            .collect();
    }
    if candidates.is_empty() {
        candidates = games
            .iter()
            .filter(|game| !matches!(game.status.as_str(), "wishlist" | "dropped" | "retired"))
            .cloned()
            .collect();
    }
    if candidates.is_empty() {
        return (
            None,
            "Add a game to your backlog first — the shelf has nothing to pick from.".into(),
        );
    }
    let mut rng = rand::thread_rng();
    let words = mood_words(mood);
    let mut scored = Vec::new();
    for game in candidates {
        let mut score = 1.0f64;
        let mut reasons: Vec<String> = Vec::new();
        if game.favorite {
            score += 3.0;
            reasons.push("a favourite".into());
        }
        if game.rating > 0.0 {
            score += game.rating * 0.5;
            if game.rating >= 4.5 {
                reasons.push(format!("you rated it {:.0}★", game.rating));
            }
        }
        let text = game.search_text();
        let matches = words.iter().filter(|word| text.contains(**word)).count();
        if matches > 0 {
            score += 2.0 + (matches as f64 * 0.25).min(1.0);
            let mood_label = MOODS
                .iter()
                .find(|(key, _)| *key == mood)
                .map(|(_, label)| *label)
                .unwrap_or("anything")
                .to_lowercase();
            reasons.push(format!("fits a {mood_label} mood"));
        }
        let stats = tracked.get(&game.name);
        let typical = if game.session_minutes > 0 {
            game.session_minutes
        } else {
            stats.map(|s| s.avg_seconds / 60).unwrap_or(0)
        };
        if minutes > 0 && typical > 0 {
            if typical <= minutes {
                score += 2.0;
                reasons.push(format!("fits {typical} minutes"));
            } else {
                score -= ((typical - minutes) as f64 / 30.0).min(3.0);
            }
        }
        if game.status == "playing" {
            score += 0.8;
            reasons.push("already in progress".into());
        }
        if let Some(stats) = stats {
            if let Some(last) = parse_iso(&stats.last_played) {
                let days = (chrono::Utc::now() - last).num_days();
                if days >= 14 {
                    score += 0.8;
                    reasons.push(format!("untouched for {days} days"));
                }
            }
        }
        if game.session_minutes > 0 {
            reasons.push(format!("~{}m sessions", game.session_minutes));
        }
        score += rng.gen::<f64>() * 0.6;
        scored.push((score, game, reasons));
    }
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let pool = scored.into_iter().take(3).collect::<Vec<_>>();
    let index = rng.gen_range(0..pool.len());
    let (_, game, mut reasons) = pool[index].clone();
    if game.status == "backlog" {
        reasons.insert(0, "picked from your backlog".into());
    }
    reasons.dedup();
    let reason = if reasons.is_empty() {
        "it was next on the shelf".to_string()
    } else {
        reasons.join(" · ")
    };
    (Some(game), reason)
}

pub fn badge_labels(keys: &[String]) -> Vec<(String, String, String)> {
    BADGES
        .iter()
        .filter(|(key, _, _)| keys.iter().any(|item| item == key))
        .map(|(key, label, rule)| (key.to_string(), label.to_string(), rule.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path() -> PathBuf {
        std::env::temp_dir().join(format!("gh-library-{}.json", Uuid::new_v4()))
    }

    #[test]
    fn shelf_respects_removal_and_resurrection() {
        let path = temp_path();
        let store = LibraryStore::load(path.clone());
        let game = store
            .ensure_game("Elden Ring", "backlog", "auto", "Other")
            .expect("game");
        store.remove_game(&game.id);
        assert!(store.games(false).is_empty());
        let deleted = store
            .ensure_game("Elden Ring", "playing", "auto", "Other")
            .expect("deleted");
        assert!(deleted.deleted);
        let mut explicit = Game::default();
        explicit.name = "Elden Ring".into();
        explicit.status = "completed".into();
        let resurrected = store.upsert(explicit).expect("resurrected");
        assert_eq!(resurrected.status, "completed");
        assert_eq!(store.games(false).len(), 1);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn reads_string_genres_from_hand_edits() {
        let path = temp_path();
        std::fs::write(
            &path,
            r#"[{"name":"Hand Edited","status":"backlog","genres":"RPG, Action","mood_tags":"focused; epic"}]"#,
        )
        .expect("write");
        let store = LibraryStore::load(path.clone());
        let games = store.games(false);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].genres, vec!["RPG", "Action"]);
        assert_eq!(games[0].mood_tags, vec!["focused", "epic"]);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn skips_only_malformed_shelf_entries() {
        let path = temp_path();
        std::fs::write(
            &path,
            r#"{"version":1,"games":[{"name":"Good","status":"backlog"},{"name":"Bad","year":"not-a-number"}],"lists":[]}"#,
        )
        .expect("write");
        let store = LibraryStore::load(path.clone());
        let games = store.games(false);
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].name, "Good");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn upsert_by_name_does_not_duplicate() {
        let path = temp_path();
        let store = LibraryStore::load(path.clone());
        let first = store
            .upsert(Game {
                name: "Celeste".into(),
                status: "backlog".into(),
                ..Game::default()
            })
            .expect("first");
        let second = store
            .upsert(Game {
                name: "Celeste".into(),
                status: "completed".into(),
                ..Game::default()
            })
            .expect("second");
        assert_eq!(first.id, second.id);
        assert_eq!(store.games(false).len(), 1);
        assert_eq!(store.get(&first.id).expect("game").status, "completed");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn merge_uses_newer_updated_and_tombstones() {
        let path = temp_path();
        let store = LibraryStore::load(path.clone());
        let game = store.upsert(Game {
            name: "Hades".into(),
            status: "backlog".into(),
            updated: "2026-01-01T00:00:00Z".into(),
            ..Game::default()
        }).expect("game");
        let mut remote = game.clone();
        remote.status = "completed".into();
        remote.updated = "2027-01-01T00:00:00Z".into();
        assert!(store.merge(LibraryData {
            games: vec![remote],
            ..LibraryData::default()
        }));
        assert_eq!(store.get(&game.id).expect("game").status, "completed");
        let mut tombstone = game.clone();
        tombstone.deleted = true;
        tombstone.updated = "2028-01-01T00:00:00Z".into();
        assert!(store.merge(LibraryData {
            games: vec![tombstone],
            ..LibraryData::default()
        }));
        assert!(store.get(&game.id).is_none());
        assert!(store.games(true).iter().any(|game| game.deleted));
        let _ = std::fs::remove_file(path);
    }
}

pub fn all_badges() -> Vec<(String, String, String)> {
    BADGES
        .iter()
        .map(|(key, label, rule)| (key.to_string(), label.to_string(), rule.to_string()))
        .collect()
}
