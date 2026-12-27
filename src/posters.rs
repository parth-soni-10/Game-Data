//! Chosen posters and poster search.
//!
//! Poster choices live in `posters.json` beside `games.json`. They never go
//! into `sessions.json`, so the GitHub session sync keeps its format. Each
//! choice can hold the IGDB image URLs, the IGDB id and the local file names.
//! IGDB is called only through our Cloudflare poster endpoint; no Twitch
//! secret is stored or read on the desktop.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};

pub const USER_AGENT: &str = "GameHours/2.7 (+rust)";

pub fn key(game: &str) -> String {
    game.trim().to_lowercase()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PosterChoice {
    pub name: String,
    pub igdb_id: Option<i64>,
    pub poster_url: String,
    pub artwork_url: String,
    pub local_poster: String,
    pub local_artwork: String,
    pub source: String,
}

impl PosterChoice {
    pub fn poster_path(&self, root: &Path) -> Option<PathBuf> {
        local_path(root, &self.local_poster)
    }

    pub fn artwork_path(&self, root: &Path) -> Option<PathBuf> {
        local_path(root, &self.local_artwork)
    }
}

fn local_path(root: &Path, file: &str) -> Option<PathBuf> {
    if file.trim().is_empty() {
        return None;
    }
    let name = Path::new(file).file_name()?.to_string_lossy().to_string();
    if name != file {
        return None;
    }
    let path = root.join("covers").join(name);
    path.exists().then_some(path)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PosterMatch {
    #[serde(rename = "igdbId")]
    pub igdb_id: i64,
    pub name: String,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub platforms: Vec<String>,
    #[serde(rename = "posterUrl", default)]
    pub poster_url: String,
    #[serde(rename = "artworkUrl", default)]
    pub artwork_url: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub rating: Option<f64>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(rename = "firstReleaseDate", default)]
    pub first_release_date: Option<i64>,
    /// "igdb" or "steam", filled from the endpoint answer.
    #[serde(default)]
    pub provider: String,
}

#[derive(Clone, Debug, Default)]
pub struct PosterIndex {
    pub path: PathBuf,
    pub entries: BTreeMap<String, PosterChoice>,
}

impl PosterIndex {
    pub fn load(path: PathBuf) -> Self {
        let entries = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<BTreeMap<String, PosterChoice>>(&text).ok())
            .unwrap_or_default();
        Self { path, entries }
    }

    pub fn get(&self, game: &str) -> Option<PosterChoice> {
        self.entries.get(&key(game)).cloned()
    }

    pub fn save(&self) -> Result<(), String> {
        crate::config::write_json(&self.path, &self.entries).map_err(|err| err.to_string())
    }

    pub fn set(&mut self, game: &str, choice: PosterChoice) -> Result<(), String> {
        let old = self.entries.insert(key(game), choice);
        match self.save() {
            Ok(()) => Ok(()),
            Err(err) => {
                // Keep the last saved state in memory when the file write fails.
                if let Some(old) = old {
                    self.entries.insert(key(game), old);
                } else {
                    self.entries.remove(&key(game));
                }
                Err(err)
            }
        }
    }
}

pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .user_agent(USER_AGENT)
        .build()
}

/// The poster endpoint shares the upload base URL. Only the public key hash
/// is sent, the same hash the upload uses.
pub fn search_endpoint() -> String {
    if let Ok(value) = std::env::var("GAMEHOURS_POSTERS_URL") {
        let value = value.trim().to_string();
        if !value.is_empty() {
            return value;
        }
    }
    let upload = crate::upload::endpoint();
    if let Some(base) = upload.strip_suffix("/api/upload") {
        return format!("{base}/api/posters");
    }
    "https://gamehours.pages.dev/api/posters".into()
}

pub fn search(
    agent: &ureq::Agent,
    endpoint: &str,
    key_hash: &str,
    name: &str,
) -> Result<(String, Vec<PosterMatch>), String> {
    let response = agent
        .post(endpoint)
        .set("Accept", "application/json")
        .send_json(serde_json::json!({
            "keyHash": key_hash,
            "name": name,
        }))
        .map_err(|err| match err {
            ureq::Error::Status(503, _) => {
                "Poster search is not set up on the server yet.".to_string()
            }
            ureq::Error::Status(401, _) => "Poster search could not check this key.".to_string(),
            ureq::Error::Status(code, _) => format!("Poster search failed (HTTP {code})."),
            _ => "Poster search is offline. Check your connection.".to_string(),
        })?;
    let value = response
        .into_json::<Value>()
        .map_err(|_| "Poster search returned an unreadable answer.".to_string())?;
    let query = value
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or(name)
        .to_string();
    let provider = value
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let mut results = value
        .get("results")
        .cloned()
        .and_then(|raw| serde_json::from_value::<Vec<PosterMatch>>(raw).ok())
        .unwrap_or_default();
    for item in &mut results {
        if item.provider.is_empty() {
            item.provider = provider.clone();
        }
    }
    Ok((query, results))
}

/// Save an IGDB match: download the poster and hero art once, then keep the
/// file names and URLs in posters.json.
pub fn save_igdb_choice(
    agent: &ureq::Agent,
    root: &Path,
    _game: &str,
    found: &PosterMatch,
) -> Result<PosterChoice, String> {
    if found.name.trim().is_empty() || found.igdb_id <= 0 {
        return Err("That match has no usable name or id.".into());
    }
    let covers = root.join("covers");
    fs::create_dir_all(&covers).map_err(|err| err.to_string())?;
    let mut choice = PosterChoice {
        name: found.name.trim().to_string(),
        igdb_id: Some(found.igdb_id),
        poster_url: found.poster_url.clone(),
        artwork_url: found.artwork_url.clone(),
        local_poster: String::new(),
        local_artwork: String::new(),
        source: "igdb".into(),
    };
    if !found.poster_url.is_empty() {
        let name = format!("igdb-{}.jpg", found.igdb_id);
        if download_to(agent, &found.poster_url, &covers.join(&name)).is_ok() {
            choice.local_poster = name;
        }
    }
    if !found.artwork_url.is_empty() {
        let name = format!("igdb-{}-art.jpg", found.igdb_id);
        if download_to(agent, &found.artwork_url, &covers.join(&name)).is_ok() {
            choice.local_artwork = name;
        }
    }
    if choice.local_poster.is_empty() && choice.local_artwork.is_empty() {
        return Err("The chosen poster could not be downloaded. Try again or upload one.".into());
    }
    Ok(choice)
}

fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let tmp = path.with_extension("jpg.tmp");
    fs::write(&tmp, bytes).map_err(|err| err.to_string())?;
    fs::rename(&tmp, path).map_err(|err| err.to_string())
}

pub fn download_to(agent: &ureq::Agent, url: &str, target: &Path) -> Result<(), String> {
    if let Some(rest) = url.strip_prefix("data:image/") {
        let Some((_, data)) = rest.split_once(',') else {
            return Err("bad image data".into());
        };
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|err| err.to_string())?;
        if bytes.len() < 16 {
            return Err("empty image".into());
        }
        return write_bytes(target, &bytes);
    }
    if !url.starts_with("https://") {
        return Err("image URL must use https".into());
    }
    let response = agent.get(url).call().map_err(|err| err.to_string())?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(8 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|err| err.to_string())?;
    if bytes.len() < 256 {
        return Err("empty image".into());
    }
    write_bytes(target, &bytes)
}

/// Crop an uploaded image to 2:3, resize it to 600x900 and save one JPEG.
/// A small data URL copy goes in posters.json so the browser recap can show
/// the same poster without a separate file host.
pub fn save_custom_poster(root: &Path, game: &str, source: &Path) -> Result<PosterChoice, String> {
    let image = image::open(source).map_err(|_| {
        "That file is not a JPG or PNG image. Choose a poster image and try again.".to_string()
    })?;
    let (width, height) = (image.width().max(1), image.height().max(1));
    let target_ratio = 2.0_f32 / 3.0_f32;
    let (crop_w, crop_h) = if width as f32 / height as f32 > target_ratio {
        (((height as f32) * target_ratio).round() as u32, height)
    } else {
        (width, ((width as f32) / target_ratio).round() as u32)
    };
    let crop_w = crop_w.max(1).min(width);
    let crop_h = crop_h.max(1).min(height);
    let x = (width - crop_w) / 2;
    let y = (height - crop_h) / 2;
    let resized = image
        .crop_imm(x, y, crop_w, crop_h)
        .resize_exact(600, 900, image::imageops::FilterType::Lanczos3)
        .to_rgb8();
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(resized)
        .write_to(&mut bytes, image::ImageFormat::Jpeg)
        .map_err(|err| err.to_string())?;
    let bytes = bytes.into_inner();
    if bytes.len() > 1_400_000 {
        return Err("That poster is too large after resizing. Try a smaller image.".into());
    }
    let mut hasher = Sha1::new();
    hasher.update(format!("{}\n", key(game)).as_bytes());
    hasher.update(&bytes);
    let digest = hasher.finalize();
    let short: String = digest
        .iter()
        .take(6)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let file = format!("custom-{short}.jpg");
    let covers = root.join("covers");
    fs::create_dir_all(&covers).map_err(|err| err.to_string())?;
    write_bytes(&covers.join(&file), &bytes)?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(PosterChoice {
        name: game.trim().to_string(),
        igdb_id: None,
        poster_url: format!("data:image/jpeg;base64,{encoded}"),
        artwork_url: String::new(),
        local_poster: file,
        local_artwork: String::new(),
        source: "upload".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poster_index_round_trips_and_keeps_existing_entries() {
        let dir = std::env::temp_dir().join(format!("gh-posters-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("posters.json");
        let mut index = PosterIndex::load(path.clone());
        let choice = PosterChoice {
            name: "Hollow Knight".into(),
            igdb_id: Some(1029),
            poster_url: "https://images.igdb.com/x.jpg".into(),
            artwork_url: String::new(),
            local_poster: String::new(),
            local_artwork: String::new(),
            source: "igdb".into(),
        };
        index
            .set("Hollow Knight", choice.clone())
            .expect("save poster");
        let again = PosterIndex::load(path);
        assert_eq!(again.get(" hollow knight "), Some(choice));
        assert_eq!(again.get("Other Game"), None);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_custom_poster_is_cropped_to_two_by_three() {
        let dir = std::env::temp_dir().join(format!("gh-custom-poster-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        let source = dir.join("wide.png");
        let img = image::RgbaImage::from_pixel(120, 60, image::Rgba([20, 90, 200, 255]));
        img.save(&source).expect("png");
        let choice = save_custom_poster(&dir, "My Game", &source).expect("poster");
        assert!(choice.poster_url.starts_with("data:image/jpeg;base64,"));
        let saved = dir.join("covers").join(&choice.local_poster);
        let decoded = image::open(saved).expect("jpeg");
        assert_eq!((decoded.width(), decoded.height()), (600, 900));
        let _ = fs::remove_dir_all(dir);
    }
}
