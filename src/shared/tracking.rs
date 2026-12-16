use super::*;

use crate::posters::PosterChoice;

/// A manual session started from the Track screen. It lives in memory while
/// the app runs; Stop writes it to the same session ledger as automatic ones.
#[derive(Clone, Debug)]
pub struct ManualSession {
    pub id: String,
    pub game: String,
    pub start: String,
}

impl Shared {
    pub fn poster_choice(&self, game: &str) -> Option<PosterChoice> {
        self.poster_index
            .lock()
            .ok()
            .and_then(|index| index.get(game))
    }

    pub fn set_poster_choice(&self, game: &str, choice: PosterChoice) -> Result<(), String> {
        if let Ok(mut index) = self.poster_index.lock() {
            index.set(game, choice)?;
        }
        self.bump();
        self.upload.request_sync();
        Ok(())
    }

    /// Download missing IGDB poster or hero-art files once. The UI shows the
    /// placeholder until the file is on disk, then the next repaint picks it up.
    pub fn ensure_poster_files(self: &Arc<Self>, game: &str) {
        let Some(choice) = self.poster_choice(game) else {
            return;
        };
        let root = self.paths.root.clone();
        let poster_missing = !choice.poster_url.is_empty()
            && choice.poster_path(&root).is_none()
            && choice.poster_url.starts_with("https://");
        let artwork_missing =
            !choice.artwork_url.is_empty() && choice.artwork_path(&root).is_none();
        if !poster_missing && !artwork_missing {
            return;
        }
        let marker = crate::posters::key(game);
        if let Ok(mut guard) = self.poster_inflight.lock() {
            if !guard.insert(marker.clone()) {
                return;
            }
        }
        let id_part = match choice.igdb_id {
            Some(id) => id.to_string(),
            None => choice
                .poster_url
                .chars()
                .filter(|ch| ch.is_ascii_alphanumeric())
                .rev()
                .take(12)
                .collect::<String>(),
        };
        let shared = self.clone();
        let game_name = game.to_string();
        let _ = thread::Builder::new()
            .name("poster-download".into())
            .spawn(move || {
                let agent = crate::posters::agent();
                let covers = root.join("covers");
                let mut local_poster = choice.local_poster.clone();
                let mut local_artwork = choice.local_artwork.clone();
                if poster_missing {
                    let name = format!("igdb-{id_part}.jpg");
                    if crate::posters::download_to(&agent, &choice.poster_url, &covers.join(&name))
                        .is_ok()
                    {
                        local_poster = name;
                    }
                }
                if artwork_missing {
                    let name = format!("igdb-{id_part}-art.jpg");
                    if crate::posters::download_to(&agent, &choice.artwork_url, &covers.join(&name))
                        .is_ok()
                    {
                        local_artwork = name;
                    }
                }
                if local_poster != choice.local_poster || local_artwork != choice.local_artwork {
                    if let Ok(mut index) = shared.poster_index.lock() {
                        let mut next = index.get(&game_name).unwrap_or(choice);
                        next.local_poster = local_poster;
                        next.local_artwork = local_artwork;
                        let _ = index.set(&game_name, next);
                    }
                    shared.bump();
                }
                if let Ok(mut guard) = shared.poster_inflight.lock() {
                    guard.remove(&marker);
                }
            });
    }

    pub fn manual_active(&self) -> Option<ManualSession> {
        self.manual.lock().ok().and_then(|guard| guard.clone())
    }

    pub fn start_manual(&self, game: &str) -> Result<(), String> {
        let game = game.trim();
        if game.is_empty() {
            return Err("Type or pick the game you are playing.".into());
        }
        let mut guard = self
            .manual
            .lock()
            .map_err(|_| "Track screen is busy".to_string())?;
        if guard.is_some() {
            return Err("A manual session is already running. Stop it first.".into());
        }
        *guard = Some(ManualSession {
            id: uuid::Uuid::new_v4().simple().to_string(),
            game: game.to_string(),
            start: format_iso(utcnow()),
        });
        drop(guard);
        self.bump();
        Ok(())
    }

    pub fn stop_manual(&self) -> Option<Session> {
        let manual = self.manual.lock().ok().and_then(|mut guard| guard.take())?;
        let start = crate::timeutil::parse_iso(&manual.start).unwrap_or_else(utcnow);
        let end = utcnow().max(start);
        let mut extra = serde_json::Map::new();
        extra.insert("store".into(), serde_json::Value::String("Manual".into()));
        extra.insert("manual".into(), serde_json::Value::Bool(true));
        let session = Session {
            id: manual.id.clone(),
            game: manual.game.clone(),
            start: format_iso(start),
            end: format_iso(end),
            duration: (end - start).num_seconds().max(0),
            deleted: false,
            extra,
        };
        let saved = self.sessions.add_session(session);
        self.bump();
        if let Some(saved) = &saved {
            self.sync.request_push();
            self.upload.request_session(&saved.id);
            self.queue_review(&saved.id);
        }
        saved
    }

    pub fn queue_review(&self, session_id: &str) {
        if let Ok(mut queue) = self.pending_review.lock() {
            if !queue.iter().any(|id| id == session_id) {
                queue.push(session_id.to_string());
            }
        }
    }

    /// Return the next session that needs a review, or nothing.
    pub fn take_pending_review(&self) -> Option<String> {
        self.pending_review.lock().ok().and_then(|mut queue| {
            if queue.is_empty() {
                None
            } else {
                Some(queue.remove(0))
            }
        })
    }

    /// Save the optional entry on one session. Empty rating, no moods and a
    /// false finished flag remove the fields instead of storing fake values.
    pub fn update_review(
        &self,
        id: &str,
        rating: Option<u8>,
        finished: bool,
        moods: &[String],
    ) -> bool {
        let result = self.sessions.update_review(id, rating, finished, moods);
        if result {
            self.bump();
            self.sync.request_push();
            self.upload.request_session(id);
        }
        result
    }
}
