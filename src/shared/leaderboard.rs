use super::*;

use crate::leaderboard::{AccountChange, AccountState, LeaderboardData};

impl Shared {
    /// Copy the account state from the server into `config.json`.
    pub fn apply_account_state(&self, state: &AccountState) {
        let mut next = self.config();
        if crate::leaderboard::apply_account_state(&mut next, state) {
            self.save_config(next);
        }
    }

    /// Change the username or the leaderboard opt-in on the web account. The
    /// request runs on its own thread; the result message is picked up by the
    /// window on the next frame. Other devices see the change at their next
    /// upload answer or account request.
    pub fn request_account_change(self: &Arc<Self>, change: AccountChange) {
        if self.config().local_only {
            if let Ok(mut slot) = self.account_message.lock() {
                *slot = Some(
                    "Local-only mode is on. Turn it off in Settings to change your web profile."
                        .into(),
                );
            }
            return;
        }
        if self.account_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let shared = Arc::clone(self);
        let spawned = thread::Builder::new()
            .name("account".into())
            .spawn(move || {
                let hash = shared.upload.key_hash();
                let url = crate::leaderboard::account_endpoint();
                match crate::leaderboard::send_account_change(&url, &hash, &change) {
                    Ok(state) => {
                        shared.apply_account_state(&state);
                        info!("account change saved");
                        shared.refresh_leaderboard();
                    }
                    Err(err) => {
                        if let Ok(mut slot) = shared.account_message.lock() {
                            *slot = Some(err);
                        }
                    }
                }
                shared.account_busy.store(false, Ordering::SeqCst);
            });
        if let Err(err) = spawned {
            warn!("account request did not start: {err}");
            self.account_busy.store(false, Ordering::SeqCst);
            if let Ok(mut slot) = self.account_message.lock() {
                *slot = Some("Could not start the account request. Try again.".into());
            }
        }
    }

    /// Replace the web key for this account. A new key is made on this PC and
    /// only its hash goes to the server. The profile keeps its id, so sessions,
    /// devices, username, leaderboard and daily goal stay on the account. The
    /// new key file is written first and put back if the server refuses, so a
    /// failed reset keeps the old working key.
    pub fn request_key_reset(self: &Arc<Self>) {
        if self.config().local_only {
            if let Ok(mut slot) = self.account_message.lock() {
                *slot = Some(
                    "Local-only mode is on. Turn it off in Settings to reset the web key.".into(),
                );
            }
            return;
        }
        if self.account_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let shared = Arc::clone(self);
        let spawned = thread::Builder::new()
            .name("key-reset".into())
            .spawn(move || {
                match shared.perform_key_reset() {
                    Ok(message) => info!("{message}"),
                    Err(err) => {
                        if let Ok(mut slot) = shared.account_message.lock() {
                            *slot = Some(err);
                        }
                    }
                }
                shared.account_busy.store(false, Ordering::SeqCst);
            });
        if let Err(err) = spawned {
            warn!("key reset request did not start: {err}");
            self.account_busy.store(false, Ordering::SeqCst);
            if let Ok(mut slot) = self.account_message.lock() {
                *slot = Some("Could not start the key reset. Try again.".into());
            }
        }
    }

    fn perform_key_reset(&self) -> Result<String, String> {
        if self.config().local_only {
            return Err(
                "Local-only mode is on. Turn it off in Settings to reset the web key.".into(),
            );
        }
        self.perform_key_reset_at(&crate::leaderboard::account_endpoint())
    }

    pub(crate) fn perform_key_reset_at(&self, url: &str) -> Result<String, String> {
        let old = self
            .upload
            .identity_snapshot()
            .ok_or_else(|| "No account key yet. Try again.".to_string())?;
        let next = old.regenerated_key();
        let old_hash = crate::upload::hash_key(&old.key);
        let new_hash = crate::upload::hash_key(&next.key);
        self.upload.stage_identity(&next).map_err(|err| {
            format!("Could not save the new key. The old key is still in use. ({err})")
        })?;
        match crate::leaderboard::send_key_rotation(url, &old_hash, &new_hash) {
            Ok(()) => {
                self.upload.adopt_identity(next);
                self.bump();
                self.upload.request_sync();
                info!("web key reset; history stays on the same account");
                Ok("New key active. The old key no longer works. History stays on this account.".into())
            }
            Err(err) => match self.upload.stage_identity(&old) {
                Ok(()) => Err(format!("{err} The old key is still in use.")),
                Err(restore_err) => Err(format!(
                    "{err} Could not put the old key file back ({restore_err}). Restart Game Hours to reload the key."
                )),
            },
        }
    }

    /// The last account result, returned once.
    pub fn take_account_message(&self) -> Option<String> {
        self.account_message
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }

    pub fn account_busy(&self) -> bool {
        self.account_busy.load(Ordering::SeqCst)
    }

    /// Read the public leaderboard in the background. This needs no key.
    pub fn refresh_leaderboard(self: &Arc<Self>) {
        if self.config().local_only {
            if let Ok(mut status) = self.leaderboard_status.lock() {
                *status = crate::leaderboard::LOCAL_ONLY_NOTE.into();
            }
            return;
        }
        if self.leaderboard_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Ok(mut status) = self.leaderboard_status.lock() {
            *status = "Loading the leaderboard…".into();
        }
        let shared = Arc::clone(self);
        let spawned = thread::Builder::new()
            .name("leaderboard".into())
            .spawn(move || {
                let url = crate::leaderboard::leaderboard_endpoint();
                match crate::leaderboard::fetch_leaderboard(&url) {
                    Ok(data) => {
                        if let Ok(mut slot) = shared.leaderboard.lock() {
                            *slot = Some(data);
                        }
                        if let Ok(mut status) = shared.leaderboard_status.lock() {
                            *status = format!("Updated {}", chrono::Local::now().format("%H:%M"));
                        }
                    }
                    Err(err) => {
                        if let Ok(mut status) = shared.leaderboard_status.lock() {
                            *status = err;
                        }
                    }
                }
                shared.leaderboard_busy.store(false, Ordering::SeqCst);
            });
        if let Err(err) = spawned {
            warn!("leaderboard request did not start: {err}");
            self.leaderboard_busy.store(false, Ordering::SeqCst);
            if let Ok(mut status) = self.leaderboard_status.lock() {
                *status = "Could not load the leaderboard. Try again.".into();
            }
        }
    }

    pub fn leaderboard_snapshot(&self) -> (Option<LeaderboardData>, String) {
        let data = self.leaderboard.lock().ok().and_then(|slot| slot.clone());
        let status = self
            .leaderboard_status
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|_| "Leaderboard unavailable".into());
        (data, status)
    }

    /// Fetch one player's public profile in the background for the leaderboard
    /// popup. A name already loaded (public or private) is not fetched again
    /// until the app restarts; an error can be retried.
    pub fn request_profile(self: &Arc<Self>, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        let key = name.to_lowercase();
        {
            let Ok(mut cache) = profile_cache().lock() else {
                return;
            };
            if self.config().local_only {
                cache.insert(
                    key,
                    ProfileCacheEntry {
                        reply: None,
                        status: crate::leaderboard::LOCAL_ONLY_NOTE.into(),
                        busy: false,
                    },
                );
                return;
            }
            if let Some(entry) = cache.get(&key) {
                if entry.busy || entry.reply.is_some() {
                    return;
                }
            }
            cache.insert(
                key.clone(),
                ProfileCacheEntry {
                    reply: None,
                    status: "Loading the profile…".into(),
                    busy: true,
                },
            );
        }
        let shared = Arc::clone(self);
        let requested = name.to_string();
        let spawned = thread::Builder::new()
            .name("profile".into())
            .spawn(move || {
                let result = crate::leaderboard::fetch_profile(
                    &crate::leaderboard::profile_endpoint(),
                    &requested,
                );
                if let Ok(mut cache) = profile_cache().lock() {
                    let entry = cache.entry(key).or_insert_with(ProfileCacheEntry::default);
                    match result {
                        Ok(reply) => {
                            entry.reply = Some(reply);
                            entry.status = String::new();
                        }
                        Err(err) => {
                            entry.reply = None;
                            entry.status = err;
                        }
                    }
                    entry.busy = false;
                }
                shared.bump();
            });
        if spawned.is_err() {
            if let Ok(mut cache) = profile_cache().lock() {
                if let Some(entry) = cache.get_mut(&name.to_lowercase()) {
                    entry.busy = false;
                    entry.reply = None;
                    entry.status = "Could not load this profile. Try again.".into();
                }
            }
        }
    }

    /// Last known reply and short status for one player's popup. Returns
    /// `(reply, status)`; while loading, `reply` is None and status says so.
    pub fn profile_snapshot(name: &str) -> (Option<crate::leaderboard::ProfileReply>, String) {
        let key = name.trim().to_lowercase();
        let Ok(cache) = profile_cache().lock() else {
            return (None, "Could not load this profile.".into());
        };
        match cache.get(&key) {
            Some(entry) => (entry.reply.clone(), entry.status.clone()),
            None => (None, "Loading the profile…".into()),
        }
    }
}

#[derive(Default)]
struct ProfileCacheEntry {
    reply: Option<crate::leaderboard::ProfileReply>,
    status: String,
    busy: bool,
}

fn profile_cache() -> &'static Mutex<HashMap<String, ProfileCacheEntry>> {
    static CACHE: std::sync::OnceLock<Mutex<HashMap<String, ProfileCacheEntry>>> =
        std::sync::OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}
