use super::*;

impl Shared {
    pub fn cover_path(&self, appid: &str) -> std::path::PathBuf {
        crate::covers::cache_path(&self.paths.root, appid)
    }

    pub fn ensure_cover(&self, appid: &str) {
        let appid = appid.to_string();
        if self.cover_path(&appid).exists() {
            return;
        }
        {
            let failed = self.cover_failed.lock();
            if failed.map(|set| set.contains(&appid)).unwrap_or(false) {
                return;
            }
        }
        {
            let mut inflight = match self.cover_inflight.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            if !inflight.insert(appid.clone()) {
                return;
            }
        }
        let root = self.paths.root.clone();
        let failed = self.cover_failed.clone();
        let inflight = self.cover_inflight.clone();
        let _ = thread::Builder::new()
            .name("cover-fetch".into())
            .spawn(move || {
                let result = (|| -> Result<(), String> {
                    let target = crate::covers::cache_path(&root, &appid);
                    if let Some(parent) = target.parent() {
                        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
                    }
                    let agent = ureq::AgentBuilder::new()
                        .timeout(Duration::from_secs(20))
                        .user_agent("GameHours-Covers")
                        .build();
                    let response = agent
                        .get(&crate::covers::url(&appid))
                        .call()
                        .map_err(|err| format!("cover download failed: {err}"))?;
                    let mut bytes = Vec::new();
                    std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes)
                        .map_err(|err| err.to_string())?;
                    if bytes.is_empty() {
                        return Err("empty cover download".into());
                    }
                    let tmp = target.with_extension("jpg.tmp");
                    std::fs::write(&tmp, &bytes).map_err(|err| err.to_string())?;
                    std::fs::rename(&tmp, &target).map_err(|err| err.to_string())?;
                    Ok(())
                })();
                if let Err(err) = result {
                    log::debug!("cover {appid}: {err}");
                    if let Ok(mut set) = failed.lock() {
                        set.insert(appid.clone());
                    }
                }
                if let Ok(mut set) = inflight.lock() {
                    set.remove(&appid);
                }
            });
    }

    /// Cover art for a game that is not in the Steam library: look the title up
    /// once, keep the app id, then download the largest poster and cache it.
    pub fn ensure_cover_for_title(&self, title: &str) {
        let key = crate::covers::normalize_title(title);
        if key.is_empty() {
            return;
        }
        let target = crate::covers::name_cache_path(&self.paths.root, &key);
        if target.exists() {
            return;
        }
        let marker = format!("title:{key}");
        if self
            .cover_failed
            .lock()
            .map(|set| set.contains(&marker))
            .unwrap_or(false)
        {
            return;
        }
        if let Some(appid) = self
            .cover_titles
            .lock()
            .ok()
            .and_then(|map| map.get(&key).cloned())
        {
            if appid.is_empty() {
                return;
            }
            self.queue_cover(&marker, &target, Some(appid));
            return;
        }
        self.queue_cover(&marker, &target, None);
    }

    fn queue_cover(&self, marker: &str, target: &std::path::Path, appid: Option<String>) {
        {
            let mut inflight = match self.cover_inflight.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            if !inflight.insert(marker.to_string()) {
                return;
            }
        }
        let root = self.paths.root.clone();
        let failed = self.cover_failed.clone();
        let inflight = self.cover_inflight.clone();
        let titles = self.cover_titles.clone();
        let marker = marker.to_string();
        let target = target.to_path_buf();
        let _ = thread::Builder::new()
            .name("cover-title".into())
            .spawn(move || {
                let agent = ureq::AgentBuilder::new()
                    .timeout(Duration::from_secs(20))
                    .user_agent("GameHours-Covers")
                    .build();
                let resolved = match appid {
                    Some(appid) => Some(appid),
                    None => {
                        let title = marker.trim_start_matches("title:").to_string();
                        let found = crate::covers::fetch_appid(&agent, &title);
                        if let Ok(mut map) = titles.lock() {
                            map.insert(title, found.clone().unwrap_or_default());
                            let _ = crate::covers::save_index(&root, &map);
                        }
                        found
                    }
                };
                let Some(appid) = resolved else {
                    if let Ok(mut set) = failed.lock() {
                        set.insert(marker.clone());
                    }
                    if let Ok(mut set) = inflight.lock() {
                        set.remove(&marker);
                    }
                    return;
                };
                let saved = crate::covers::fetch_poster(&agent, &appid, &target);
                if saved.is_err() {
                    log::debug!("cover {marker}: {saved:?}");
                    if let Ok(mut set) = failed.lock() {
                        set.insert(marker.clone());
                    }
                }
                if let Ok(mut set) = inflight.lock() {
                    set.remove(&marker);
                }
            });
    }
}
