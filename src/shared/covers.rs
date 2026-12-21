use super::*;

impl Shared {
    pub fn cover_path(&self, appid: &str) -> std::path::PathBuf {
        crate::covers::cache_path(&self.paths.root, appid)
    }

    /// Resolve and cache one small game icon in the app data folder: the
    /// executable's own icon first, then a Steam capsule when an app id is
    /// known. The UI falls back to initials when no icon can be produced.
    pub fn ensure_icon(&self, game: &str, exe: Option<&str>, appid: Option<&str>) {
        let game = game.trim();
        if game.is_empty() {
            return;
        }
        let target = crate::icons::cache_path(&self.paths.root, game);
        if target.exists() {
            return;
        }
        let source = crate::icons::pick_icon_source(exe, appid);
        if matches!(source, crate::icons::IconSource::Initials) {
            return;
        }
        let marker = format!("icon:{}", crate::covers::title_key(game));
        if self
            .cover_failed
            .lock()
            .map(|set| set.contains(&marker))
            .unwrap_or(false)
        {
            return;
        }
        {
            let mut inflight = match self.cover_inflight.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            if !inflight.insert(marker.clone()) {
                return;
            }
        }
        let failed = self.cover_failed.clone();
        let inflight = self.cover_inflight.clone();
        let _ = thread::Builder::new()
            .name("icon-fetch".into())
            .spawn(move || {
                let result = (|| -> Result<(), String> {
                    match source {
                        crate::icons::IconSource::Exe(path) => {
                            let image = crate::icons::extract_exe_icon(&path)?;
                            crate::icons::save_icon_png(&target, &image)
                        }
                        crate::icons::IconSource::Steam(appid) => {
                            let agent = ureq::AgentBuilder::new()
                                .timeout(Duration::from_secs(15))
                                .user_agent("GameHours-Icons")
                                .build();
                            let response = agent
                                .get(&crate::icons::steam_icon_url(&appid))
                                .call()
                                .map_err(|err| format!("icon download failed: {err}"))?;
                            let mut bytes = Vec::new();
                            std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes)
                                .map_err(|err| err.to_string())?;
                            if bytes.is_empty() {
                                return Err("empty icon download".into());
                            }
                            let image = crate::icons::decode_icon_bytes(&bytes)?;
                            crate::icons::save_icon_png(&target, &image)
                        }
                        crate::icons::IconSource::Initials => Ok(()),
                    }
                })();
                if let Err(err) = result {
                    log::debug!("icon {marker}: {err}");
                    if let Ok(mut set) = failed.lock() {
                        set.insert(marker.clone());
                    }
                }
                if let Ok(mut set) = inflight.lock() {
                    set.remove(&marker);
                }
            });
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

    /// Cover art for a game that is not in the Steam library: look the title
    /// up once with trailing edition words stripped, keep the app id, then
    /// download the largest poster and cache it. A cached empty app id is
    /// retried once per run, never trusted forever.
    pub fn ensure_cover_for_title(&self, title: &str) {
        let key = crate::covers::cover_title(title);
        if key.is_empty() {
            return;
        }
        // The exact existing file, or the stripped title's cover file already
        // on disk (for example title-734a6230cdd67fcb.jpg for
        // "Euro Truck Simulator 2 Latest"), is enough. No search is needed.
        if crate::covers::existing_cover_path(&self.paths.root, title).is_some() {
            return;
        }
        let target = crate::covers::name_cache_path(&self.paths.root, &key);
        let marker = format!("title:{key}");
        if self
            .cover_failed
            .lock()
            .map(|set| set.contains(&marker))
            .unwrap_or(false)
        {
            return;
        }
        let cached = self
            .cover_titles
            .lock()
            .map(|map| crate::covers::cached_title(&map, title))
            .unwrap_or(crate::covers::CachedTitle::Missing);
        match cached {
            crate::covers::CachedTitle::Found(appid) => {
                self.queue_cover(&marker, &target, Some(appid));
            }
            // Retry an empty legacy value instead of leaving the placeholder.
            crate::covers::CachedTitle::Retry | crate::covers::CachedTitle::Missing => {
                self.queue_cover(&marker, &target, None);
            }
        }
    }

    /// True when the lookup found no certain match, but Steam returned a real
    /// candidate the Library can offer as "did you mean".
    pub fn cover_suggestion(&self, title: &str) -> Option<(String, String)> {
        let key = crate::covers::cover_title(title);
        if key.is_empty() {
            return None;
        }
        self.cover_suggestions
            .lock()
            .ok()
            .and_then(|map| map.get(&key).cloned())
    }

    /// Forget a failed lookup and its suggestion so the title can be tried
    /// again right away, for example after a rename.
    pub fn clear_cover_lookup(&self, title: &str) {
        let key = crate::covers::cover_title(title);
        if key.is_empty() {
            return;
        }
        let marker = format!("title:{key}");
        if let Ok(mut set) = self.cover_failed.lock() {
            set.remove(&marker);
        }
        if let Ok(mut map) = self.cover_suggestions.lock() {
            map.remove(&key);
        }
    }

    /// Clear the old failure state, then look the cover up under this title.
    pub fn refresh_cover_for_title(&self, title: &str) {
        self.clear_cover_lookup(title);
        self.ensure_cover_for_title(title);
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
        let suggestions = self.cover_suggestions.clone();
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
                    Some(appid) => {
                        if let Ok(mut map) = suggestions.lock() {
                            map.remove(&marker);
                        }
                        Some(appid)
                    }
                    None => {
                        let title = marker.trim_start_matches("title:").to_string();
                        let lookup = crate::covers::lookup_title(&agent, &title);
                        if let Ok(mut map) = titles.lock() {
                            crate::covers::remember_title(
                                &mut map,
                                &title,
                                lookup.appid.as_deref(),
                            );
                            let _ = crate::covers::save_index(&root, &map);
                        }
                        if let Ok(mut map) = suggestions.lock() {
                            match &lookup.suggestion {
                                Some(candidate) => {
                                    map.insert(title.clone(), candidate.clone());
                                }
                                None => {
                                    map.remove(&title);
                                }
                            }
                        }
                        lookup.appid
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
