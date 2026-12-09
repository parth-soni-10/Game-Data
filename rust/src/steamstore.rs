use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

const SEARCH_URL: &str = "https://store.steampowered.com/api/storesearch/";
const DETAILS_URL: &str = "https://store.steampowered.com/api/appdetails";
const USER_AGENT: &str = "GameHours/2.0 (+rust)";

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(12))
        .user_agent(USER_AGENT)
        .build()
}

pub fn cover_url(appid: &str) -> String {
    let appid = appid.trim();
    if appid.is_empty() || !appid.chars().all(|c| c.is_ascii_digit()) {
        return String::new();
    }
    format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{appid}/library_600x900.jpg")
}

pub fn header_url(appid: &str) -> String {
    let appid = appid.trim();
    if appid.is_empty() || !appid.chars().all(|c| c.is_ascii_digit()) {
        return String::new();
    }
    format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{appid}/header.jpg")
}

pub fn store_page(appid: &str) -> String {
    format!("https://store.steampowered.com/app/{}/", appid.trim())
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SearchHit {
    pub appid: String,
    pub name: String,
    pub price: String,
    pub cover: String,
    pub tiny_image: String,
    pub metascore: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Movie {
    pub name: String,
    pub thumbnail: String,
    pub webm: String,
    pub mp4: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Details {
    pub appid: String,
    pub name: String,
    pub description: String,
    pub genres: Vec<String>,
    pub year: String,
    pub released: String,
    pub coming_soon: bool,
    pub cover: String,
    pub header: String,
    pub movies: Vec<Movie>,
    pub developers: Vec<String>,
    pub publishers: Vec<String>,
    pub store_page: String,
}

fn price_text(item: &Value) -> String {
    let price = item.get("price").cloned().unwrap_or(Value::Null);
    if !price.is_object() {
        return String::new();
    }
    let final_price = price.get("final").and_then(Value::as_i64);
    let initial = price.get("initial").and_then(Value::as_i64);
    if final_price.unwrap_or(0) == 0 && initial.unwrap_or(0) == 0 {
        return "Free".into();
    }
    if let Some(formatted) = price.get("final_formatted").and_then(Value::as_str) {
        if !formatted.trim().is_empty() {
            return formatted.to_string();
        }
    }
    final_price
        .map(|value| format!("{:.2}", value as f64 / 100.0))
        .unwrap_or_default()
}

pub fn search(term: &str, limit: usize) -> Vec<SearchHit> {
    let term = term.trim();
    if term.is_empty() {
        return Vec::new();
    }
    let response = agent()
        .get(SEARCH_URL)
        .query("term", term)
        .query("cc", "us")
        .query("l", "en")
        .call();
    let Ok(response) = response else { return Vec::new() };
    let Ok(payload) = response.into_json::<Value>() else {
        return Vec::new();
    };
    let Some(items) = payload.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut hits = Vec::new();
    for item in items {
        let appid = item
            .get("id")
            .and_then(Value::as_i64)
            .map(|id| id.to_string())
            .unwrap_or_default();
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        if appid.is_empty() || name.is_empty() {
            continue;
        }
        hits.push(SearchHit {
            appid: appid.clone(),
            name,
            price: price_text(item),
            cover: cover_url(&appid),
            tiny_image: item
                .get("tiny_image")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            metascore: item
                .get("metascore")
                .map(|value| value.to_string())
                .unwrap_or_default(),
        });
        if hits.len() >= limit {
            break;
        }
    }
    hits
}

fn clean_release(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        return String::new();
    }
    for format in ["%d %b, %Y", "%d %B, %Y", "%b %d, %Y", "%B %d, %Y", "%d %b %Y", "%b %d %Y"] {
        if let Ok(date) = chrono::NaiveDate::parse_from_str(text, format) {
            return date.format("%Y-%m-%d").to_string();
        }
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return date.format("%Y-%m-%d").to_string();
    }
    if let Ok(year) = text.parse::<i32>() {
        return format!("{year:04}-01-01");
    }
    if let Some(caps) = regex::Regex::new(r"(\d{4})").ok().and_then(|re| re.captures(text)) {
        if let Some(year) = caps.get(1).and_then(|m| m.as_str().parse::<i32>().ok()) {
            return format!("{year:04}-01-01");
        }
    }
    String::new()
}

pub fn details(appid: &str) -> Option<Details> {
    let appid = appid.trim();
    if appid.is_empty() || !appid.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let response = agent()
        .get(DETAILS_URL)
        .query("appids", appid)
        .query("cc", "us")
        .query("l", "en")
        .call()
        .ok()?;
    let payload = response.into_json::<Value>().ok()?;
    let entry = payload.get(appid)?;
    if !entry.get("success").and_then(Value::as_bool).unwrap_or(false) {
        return None;
    }
    let data = entry.get("data")?;
    let name = data.get("name").and_then(Value::as_str).unwrap_or("").to_string();
    if name.is_empty() {
        return None;
    }
    let genres = data
        .get("genres")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("description").and_then(Value::as_str))
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();
    let movies = data
        .get("movies")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|movie| Movie {
                    name: movie.get("name").and_then(Value::as_str).unwrap_or("Trailer").to_string(),
                    thumbnail: movie
                        .get("thumbnail")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    webm: movie
                        .get("webm")
                        .and_then(|v| v.get("max").or_else(|| v.get("480")))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    mp4: movie
                        .get("mp4")
                        .and_then(|v| v.get("max").or_else(|| v.get("480")))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                })
                .collect()
        })
        .unwrap_or_default();
    let release_date = data
        .get("release_date")
        .and_then(|value| value.get("date"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let released = clean_release(release_date);
    let year = released.get(0..4).unwrap_or("").to_string();
    let description = data
        .get("short_description")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let header = data
        .get("header_image")
        .and_then(Value::as_str)
        .map(ToString::to_string)
        .unwrap_or_else(|| header_url(appid));
    Some(Details {
        appid: appid.to_string(),
        name,
        description,
        genres,
        year,
        released,
        coming_soon: data
            .get("release_date")
            .and_then(|value| value.get("coming_soon"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        cover: cover_url(appid),
        header,
        movies,
        developers: string_list(data.get("developers")),
        publishers: string_list(data.get("publishers")),
        store_page: store_page(appid),
    })
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default()
}

pub fn lookup(name: &str) -> Option<Details> {
    for hit in search(name, 8) {
        if let Some(details) = details(&hit.appid) {
            return Some(details);
        }
    }
    None
}
