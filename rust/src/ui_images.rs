use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use eframe::egui::{self, TextureHandle, TextureOptions};
use sha1::{Digest, Sha1};

pub struct ImageCache {
    cache_dir: PathBuf,
    textures: HashMap<String, TextureHandle>,
    pending: HashSet<String>,
    failed: HashSet<String>,
    tx: Sender<(String, Result<Vec<u8>, String>)>,
    rx: Receiver<(String, Result<Vec<u8>, String>)>,
}

impl ImageCache {
    pub fn new(cache_dir: &Path) -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            cache_dir: cache_dir.to_path_buf(),
            textures: HashMap::new(),
            pending: HashSet::new(),
            failed: HashSet::new(),
            tx,
            rx,
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        let mut loaded_any = false;
        while let Ok((url, result)) = self.rx.try_recv() {
            self.pending.remove(&url);
            match result {
                Ok(bytes) => {
                    if self.load(ctx, &url, &bytes).is_some() {
                        loaded_any = true;
                    } else {
                        self.failed.insert(url);
                    }
                }
                Err(_) => {
                    self.failed.insert(url);
                }
            }
        }
        if loaded_any {
            ctx.request_repaint();
        }
    }

    pub fn texture(&mut self, ctx: &egui::Context, url: &str, _name: &str) -> Option<TextureHandle> {
        let url = url.trim();
        if url.is_empty() {
            return None;
        }
        if let Some(texture) = self.textures.get(url) {
            return Some(texture.clone());
        }
        if url.starts_with("http://") || url.starts_with("https://") {
            let cache = self.cache_file(url);
            if cache.exists() {
                if let Ok(bytes) = fs::read(&cache) {
                    return self.load(ctx, url, &bytes);
                }
            }
            if !self.pending.contains(url) && !self.failed.contains(url) {
                self.request(url.to_string(), cache);
            }
            return None;
        }
        let path = PathBuf::from(url);
        if path.exists() {
            if let Ok(bytes) = fs::read(&path) {
                return self.load(ctx, url, &bytes);
            }
        }
        None
    }

    fn cache_file(&self, url: &str) -> PathBuf {
        let mut hasher = Sha1::new();
        hasher.update(url.as_bytes());
        self.cache_dir
            .join(format!("{:x}.img", hasher.finalize()))
    }

    fn request(&mut self, url: String, cache: PathBuf) {
        self.pending.insert(url.clone());
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = (|| -> Result<Vec<u8>, String> {
                let response = ureq::AgentBuilder::new()
                    .timeout(Duration::from_secs(20))
                    .user_agent("GameHours/2.0 (+rust)")
                    .build()
                    .get(&url)
                    .call()
                    .map_err(|err| format!("download failed: {err}"))?;
                let mut bytes = Vec::new();
                use std::io::Read;
                response
                    .into_reader()
                    .read_to_end(&mut bytes)
                    .map_err(|err| format!("read failed: {err}"))?;
                if let Some(parent) = cache.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::write(&cache, &bytes);
                Ok(bytes)
            })();
            let _ = tx.send((url, result));
        });
    }

    fn load(&mut self, ctx: &egui::Context, url: &str, bytes: &[u8]) -> Option<TextureHandle> {
        let image = image::load_from_memory(bytes).ok()?.to_rgba8();
        let (width, height) = image.dimensions();
        let color = egui::ColorImage::from_rgba_unmultiplied(
            [width as usize, height as usize],
            image.as_raw(),
        );
        let texture = ctx.load_texture(
            format!("cover-{}", url),
            color,
            TextureOptions::LINEAR,
        );
        self.textures.insert(url.to_string(), texture.clone());
        Some(texture)
    }
}
