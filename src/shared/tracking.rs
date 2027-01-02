use super::*;

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::posters::PosterChoice;
use crate::timeutil::parse_iso;

const ACTIVE_MANUAL_FILE: &str = "active_manual.json";

/// A manual session started from the Track screen. It is saved to
/// `active_manual.json` while it runs, so a crash or update restart can offer
/// to save or discard it at the next launch. Stop writes it to the same
/// session ledger as automatic ones.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ManualSession {
    pub id: String,
    pub game: String,
    pub start: String,
    #[serde(default)]
    pub last_seen: String,
    /// True when this manual session runs through a cloud gaming client.
    #[serde(default)]
    pub streamed: bool,
    /// Stable cloud client key when one is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream_client: Option<String>,
}

fn manual_path(root: &Path) -> std::path::PathBuf {
    root.join(ACTIVE_MANUAL_FILE)
}

fn save_manual_file(root: &Path, manual: &ManualSession) -> Result<(), String> {
    let text = serde_json::to_string_pretty(manual)
        .map_err(|err| format!("Could not encode the manual session: {err}"))?;
    crate::store::write_atomic(&manual_path(root), &(text + "\n"))
        .map_err(|err| format!("Could not save the manual session: {err}"))
}

fn remove_manual_file(root: &Path) {
    let _ = std::fs::remove_file(manual_path(root));
}

/// Load an unfinished manual session left by a previous run. The file stays
/// on disk until the person saves or discards the session.
pub(super) fn load_recovered_manual(root: &Path) -> Option<ManualSession> {
    let text = std::fs::read_to_string(manual_path(root)).ok()?;
    let Ok(mut manual) = serde_json::from_str::<ManualSession>(&text) else {
        warn!("ignoring unreadable {ACTIVE_MANUAL_FILE}");
        return None;
    };
    manual.id = manual.id.trim().to_string();
    manual.game = manual.game.trim().to_string();
    if manual.id.is_empty() || manual.game.is_empty() {
        return None;
    }
    let start = parse_iso(&manual.start)?;
    // A damaged or missing last-seen time falls back to the start time, so a
    // recovered session never runs backwards or longer than known.
    let last_seen = parse_iso(&manual.last_seen)
        .map(|seen| seen.max(start))
        .unwrap_or(start);
    manual.start = format_iso(start);
    manual.last_seen = format_iso(last_seen);
    let stream_client = if manual.streamed {
        manual
            .stream_client
            .as_deref()
            .and_then(crate::streaming::CloudClient::from_key)
            .map(|client| client.key().to_string())
    } else {
        None
    };
    manual.stream_client = stream_client;
    Some(manual)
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

    /// A manual session left open by a previous run, waiting for a choice.
    pub fn manual_recovered(&self) -> Option<ManualSession> {
        self.manual_recovered
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
    }

    /// Update the saved last-seen time while the manual session runs. A crash
    /// leaves this time on disk for recovery.
    pub fn touch_manual(&self) {
        self.touch_manual_at(utcnow());
    }

    pub fn touch_manual_at(&self, now: chrono::DateTime<chrono::Utc>) {
        let Ok(mut guard) = self.manual.lock() else {
            return;
        };
        let Some(manual) = guard.as_mut() else {
            return;
        };
        let start = parse_iso(&manual.start).unwrap_or(now);
        let stamp = format_iso(now.max(start));
        if manual.last_seen == stamp {
            return;
        }
        manual.last_seen = stamp;
        if let Err(err) = save_manual_file(&self.paths.root, manual) {
            warn!("{err}");
        }
    }

    pub fn start_manual(&self, game: &str) -> Result<(), String> {
        self.start_manual_streamed(game, false, None)
    }

    /// Start a manual session and mark it as cloud gaming when `streamed` is
    /// set. With no client chosen, a running GeForce NOW or Steam Link client
    /// is named from the real process list. Xbox Cloud Gaming is never
    /// guessed: the player names it when they choose it.
    pub fn start_manual_streamed(
        &self,
        game: &str,
        streamed: bool,
        client: Option<crate::streaming::CloudClient>,
    ) -> Result<(), String> {
        let game = game.trim();
        if game.is_empty() {
            return Err("Type or pick the game you are playing.".into());
        }
        if self
            .manual_recovered
            .lock()
            .map(|guard| guard.is_some())
            .unwrap_or(false)
        {
            return Err("Save or discard the recovered manual session first.".into());
        }
        let mut guard = self
            .manual
            .lock()
            .map_err(|_| "Track screen is busy".to_string())?;
        if guard.is_some() {
            return Err("A manual session is already running. Stop it first.".into());
        }
        let stream_client = if streamed {
            client.or_else(|| {
                let mut system = sysinfo::System::new().ok()?;
                let snapshot = crate::procs::scan(&mut system);
                crate::streaming::detect_running(&snapshot)
            })
        } else {
            None
        };
        let start = format_iso(utcnow());
        let manual = ManualSession {
            id: uuid::Uuid::new_v4().simple().to_string(),
            game: game.to_string(),
            start: start.clone(),
            last_seen: start,
            streamed,
            stream_client: stream_client.map(|client| client.key().to_string()),
        };
        save_manual_file(&self.paths.root, &manual)?;
        *guard = Some(manual);
        drop(guard);
        self.bump();
        Ok(())
    }

    fn commit_manual(
        &self,
        manual: &ManualSession,
        end: chrono::DateTime<chrono::Utc>,
    ) -> Option<Session> {
        let start = parse_iso(&manual.start).unwrap_or(end);
        let end = end.max(start);
        let mut extra = serde_json::Map::new();
        extra.insert("store".into(), serde_json::Value::String("Manual".into()));
        extra.insert("manual".into(), serde_json::Value::Bool(true));
        if manual.streamed {
            extra.insert("streamed".into(), serde_json::Value::Bool(true));
            if let Some(client) = manual
                .stream_client
                .as_deref()
                .and_then(crate::streaming::CloudClient::from_key)
            {
                extra.insert(
                    "streamClient".into(),
                    serde_json::Value::String(client.key().into()),
                );
            }
        }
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
            self.note_tracked_app_visible(saved);
            self.record_last_tracked(saved);
            self.sync.request_push();
            self.upload.request_session(&saved.id);
            if saved.duration >= super::tracker::REVIEW_MIN_SECONDS {
                self.queue_review(&saved.id);
            }
        }
        saved
    }

    /// Add a finished manual session directly from the tray quick-add window.
    /// Unlike Stop on the Track screen, this does not open the dashboard or
    /// queue a review prompt; the session is saved and synced quietly.
    pub fn stop_manual(&self) -> Option<Session> {
        let manual = self.manual.lock().ok().and_then(|mut guard| guard.take())?;
        remove_manual_file(&self.paths.root);
        // The tracker thread writes the manual session into `snapshot.live`
        // while it runs. Clear that entry now, so the Track screen does not
        // show the stopped manual time as an automatic session until the next
        // tracker tick.
        if let Ok(mut snapshot) = self.snapshot.lock() {
            snapshot
                .live
                .retain(|live| !(live.game == manual.game && live.start == manual.start));
        }
        let start = parse_iso(&manual.start).unwrap_or_else(utcnow);
        let end = utcnow().max(start);
        self.commit_manual(&manual, end)
    }

    /// End a running manual session at its last saved sighting when the PC
    /// sleeps, hibernates or closes its lid. The time while asleep is not
    /// counted and the session is in the ledger like a normal Stop.
    pub fn trim_manual_on_power(&self) -> Option<Session> {
        let manual = self.manual.lock().ok().and_then(|mut guard| guard.take())?;
        remove_manual_file(&self.paths.root);
        if let Ok(mut snapshot) = self.snapshot.lock() {
            snapshot
                .live
                .retain(|live| !(live.game == manual.game && live.start == manual.start));
        }
        let end = parse_iso(&manual.last_seen).unwrap_or_else(utcnow);
        self.commit_manual(&manual, end)
    }

    /// Save the recovered session with its last known end time.
    pub fn save_recovered_manual(&self) -> Option<Session> {
        let manual = self
            .manual_recovered
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())?;
        remove_manual_file(&self.paths.root);
        let start = parse_iso(&manual.start).unwrap_or_else(utcnow);
        let end = parse_iso(&manual.last_seen)
            .map(|seen| seen.max(start))
            .unwrap_or(start);
        self.commit_manual(&manual, end)
    }

    /// Drop the recovered session without adding it to the ledger.
    pub fn discard_recovered_manual(&self) -> bool {
        let had = self
            .manual_recovered
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
            .is_some();
        if had {
            remove_manual_file(&self.paths.root);
            self.bump();
        }
        had
    }

    pub fn queue_review(&self, session_id: &str) {
        if let Ok(mut queue) = self.pending_review.lock() {
            if !queue.iter().any(|id| id == session_id) {
                queue.push(session_id.to_string());
            }
        }
    }

    /// Minutes a review waits after "Remind me later".
    pub const REVIEW_SNOOZE_MINUTES: i64 = 30;

    /// Put one review off for a short time. The session stays saved and the
    /// prompt comes back after the wait.
    pub fn snooze_review(&self, session_id: &str, minutes: i64) {
        let until = format_iso(utcnow() + chrono::Duration::minutes(minutes.max(1)));
        if let Ok(mut snoozed) = self.snoozed_reviews.lock() {
            snoozed.insert(session_id.to_string(), until);
        }
        self.queue_review(session_id);
    }

    /// Return the next session that needs a review, or nothing. A snoozed
    /// review waits until its time and lets other queued reviews go first.
    pub fn take_pending_review(&self) -> Option<String> {
        let now = utcnow();
        let mut queue = self.pending_review.lock().ok()?;
        let mut snoozed = self.snoozed_reviews.lock().ok()?;
        snoozed.retain(|_, until| parse_iso(until).map(|when| when > now).unwrap_or(false));
        let position = queue.iter().position(|id| !snoozed.contains_key(id))?;
        Some(queue.remove(position))
    }

    /// Hold a closed unknown-app session in memory until the user answers the
    /// in-app question. The tracker calls this instead of saving directly.
    pub fn queue_unknown_app(&self, session: Session) {
        let key = session_exe_key(&session);
        let exe_path = session_exe_path(&session);
        let install_dir = {
            let saved = session_install_dir(&session);
            if saved.is_empty() {
                crate::confirm::install_dir(&exe_path)
            } else {
                saved
            }
        };
        let question = super::UnknownAppQuestion {
            key,
            name: session.game.clone(),
            exe_path,
            install_dir,
            session,
        };
        if let Ok(mut queue) = self.pending_unknown_apps.lock() {
            if !queue
                .iter()
                .any(|item| item.session.id == question.session.id)
            {
                queue.push(question);
            }
        }
    }

    /// Return the oldest closed unknown-app session, if one is waiting and
    /// was not skipped for now.
    pub fn take_unknown_app(&self) -> Option<super::UnknownAppQuestion> {
        let skipped = self
            .skipped_unknown_apps
            .lock()
            .map(|set| set.clone())
            .unwrap_or_default();
        let mut queue = self.pending_unknown_apps.lock().ok()?;
        let index = queue
            .iter()
            .position(|item| !skipped.contains(&item.session.id))?;
        Some(queue.remove(index))
    }

    /// Skip the question for now. The session stays unconfirmed and out of
    /// totals, charts and streaks; the dialog will not reopen in this run.
    pub fn snooze_unknown_app(&self, question: super::UnknownAppQuestion) {
        if let Ok(mut skipped) = self.skipped_unknown_apps.lock() {
            skipped.insert(question.session.id.clone());
        }
        if let Ok(mut queue) = self.pending_unknown_apps.lock() {
            if !queue
                .iter()
                .any(|item| item.session.id == question.session.id)
            {
                queue.push(question);
            }
        }
    }

    /// Apply the user's answer after the app closed. Yes remembers the app and
    /// saves the waiting session (and any other queued session for that app).
    /// No marks it not a game and drops those waiting sessions.
    pub fn answer_unknown_app(&self, question: super::UnknownAppQuestion, yes: bool) {
        if yes {
            let rule = crate::apprules::rule_for_app(
                &question.name,
                &question.exe_path,
                &question.install_dir,
            );
            self.update_config(|config| {
                config.set_app_allowed(rule);
            });
            log::info!(
                "unknown app confirmed after close: {} ({})",
                question.name,
                question.exe_path
            );
            let mut extra_sessions = Vec::new();
            if let Ok(mut queue) = self.pending_unknown_apps.lock() {
                let mut index = 0;
                while index < queue.len() {
                    if queue[index].key == question.key {
                        extra_sessions.push(queue.remove(index).session);
                    } else {
                        index += 1;
                    }
                }
            }
            // The review dialog already carried this question, so saving the
            // session must not queue a second review prompt.
            super::tracker::finish_session_without_review(self, question.session);
            for session in extra_sessions {
                super::tracker::finish_session_without_review(self, session);
            }
        } else {
            log::warn!(
                "unknown app excluded after close: {} ({})",
                question.name,
                question.exe_path
            );
            self.mark_not_a_game(&question.name, &question.exe_path, &question.install_dir);
            if let Ok(mut queue) = self.pending_unknown_apps.lock() {
                queue.retain(|item| item.key != question.key);
            }
        }
    }

    /// Mark or clear the cloud-gaming flag on one saved session.
    pub fn update_streamed(
        &self,
        id: &str,
        streamed: bool,
        client: Option<crate::streaming::CloudClient>,
    ) -> bool {
        let result = self.sessions.update_streamed(id, streamed, client);
        if result {
            self.bump();
            self.sync.request_push();
        }
        result
    }

    /// Save the optional entry on one session. An empty rating and a false
    /// finished flag remove the fields instead of storing fake values.
    pub fn update_review(&self, id: &str, rating: Option<u8>, finished: bool) -> bool {
        let result = self.sessions.update_review(id, rating, finished);
        if result {
            self.bump();
            self.sync.request_push();
            self.upload.request_session(id);
        }
        result
    }
}
