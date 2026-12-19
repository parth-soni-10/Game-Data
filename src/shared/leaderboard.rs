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
                        let message = match &change {
                            AccountChange::SetUsername(_) => {
                                format!("Username saved as {}", state.display_name)
                            }
                            AccountChange::SetOptIn(true) => format!(
                                "You are on the public leaderboard as {}",
                                state.display_name
                            ),
                            AccountChange::SetOptIn(false) => {
                                "You are off the public leaderboard".into()
                            }
                        };
                        info!("{message}");
                        if let Ok(mut slot) = shared.account_message.lock() {
                            *slot = Some(message);
                        }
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
        if self.account_busy.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Ok(mut slot) = self.account_message.lock() {
            *slot = Some("Resetting the web key…".into());
        }
        let shared = Arc::clone(self);
        let spawned = thread::Builder::new()
            .name("key-reset".into())
            .spawn(move || {
                let result = shared.perform_key_reset();
                if let Ok(mut slot) = shared.account_message.lock() {
                    *slot = Some(match result {
                        Ok(message) => message,
                        Err(err) => err,
                    });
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
}
