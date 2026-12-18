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
