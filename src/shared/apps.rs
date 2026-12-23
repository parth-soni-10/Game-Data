use super::*;

/// One app row in the Tracked apps list. It groups live saved sessions by the
/// app that made them, so two apps with the same title but different exe paths
/// stay apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackedApp {
    /// Stable identity used only by the Tracked apps list.
    pub key: String,
    pub name: String,
    pub exe_path: String,
    pub install_dir: String,
    pub exe_key: String,
    pub sessions: usize,
    pub total_seconds: i64,
    /// True when the app is currently marked not a game.
    pub ignored: bool,
    /// True when the app was answered "yes, a game" after a prompt.
    pub allowed: bool,
    /// Latest session end (or start) saved for this app, ISO time.
    pub last_played: Option<String>,
    /// Plain label of the rule that matched this app, when one matched.
    pub matched_rule: Option<String>,
}

/// The last app Game Hours saved a session for, used by the tray menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastTrackedApp {
    pub name: String,
    pub exe_path: String,
    pub install_dir: String,
}

/// One app candidate for "this is a game" and tray Start playing.
#[allow(dead_code)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentApp {
    pub name: String,
    pub exe_path: String,
    pub install_dir: String,
}

/// What a short Undo can reverse after an app-level action.
#[derive(Clone, Debug)]
pub enum AppUndo {
    NotAGame {
        rule: crate::apprules::AppRule,
        name: String,
    },
    DeletedSessions {
        ids: Vec<String>,
        name: String,
    },
}

/// Sibling files suggested after an app is marked not a game.
#[derive(Clone, Debug)]
pub struct SiblingSuggestion {
    pub app: String,
    pub siblings: Vec<crate::apprules::AppRule>,
}

/// Stable key for one app identity. A saved exe path wins; an old session
/// without a path uses its exe key, then its title.
pub fn tracked_app_key(name: &str, exe_path: &str, exe_key: &str) -> String {
    let path = crate::apprules::normalize_path(exe_path);
    if !path.is_empty() {
        return format!("exe:{path}");
    }
    let key = exe_key.trim().to_lowercase();
    if !key.is_empty() {
        return format!("key:{key}");
    }
    format!("name:{}", crate::nongames::norm(name))
}

/// True when a saved session belongs to the app named by these values. A
/// different saved exe path never matches, even when the titles are equal, so
/// deleting one app can never delete another app's sessions. Old sessions
/// without a path match by exe key first, then by title.
pub fn session_matches_app(record: &Session, name: &str, exe_path: &str, exe_key: &str) -> bool {
    let target_path = crate::apprules::normalize_path(exe_path);
    let record_path = crate::apprules::normalize_path(&session_exe_path(record));
    let target_key = exe_key.trim().to_lowercase();
    let record_key = session_exe_key(record).trim().to_lowercase();
    let same_name = {
        let left = crate::nongames::norm(name);
        let right = crate::nongames::norm(&record.game);
        !left.is_empty() && left == right
    };
    match (target_path.is_empty(), record_path.is_empty()) {
        (false, false) => target_path == record_path,
        (true, false) => false,
        (false, true) | (true, true) => {
            if !target_key.is_empty() && !record_key.is_empty() {
                target_key == record_key
            } else {
                same_name
            }
        }
    }
}

impl Shared {
    /// Every app Game Hours has a saved, live session for, with its session
    /// count and total play time. Apps removed from the list by hand stay out
    /// until a new session for them is saved. The list still includes apps
    /// marked not a game, so they can be restored or cleaned up from here.
    pub fn tracked_apps(&self) -> Vec<TrackedApp> {
        let config = self.config();
        let mut rows: BTreeMap<String, TrackedApp> = BTreeMap::new();
        for record in self.sessions.records() {
            if record.deleted {
                continue;
            }
            let exe_path = session_exe_path(&record);
            let exe_key = session_exe_key(&record);
            let key = tracked_app_key(&record.game, &exe_path, &exe_key);
            if config.is_tracked_app_hidden(&key) {
                continue;
            }
            let install_dir = {
                let saved = session_install_dir(&record);
                if saved.is_empty() && !exe_path.is_empty() {
                    crate::confirm::install_dir(&exe_path)
                } else {
                    saved
                }
            };
            let entry = rows.entry(key.clone()).or_insert_with(|| TrackedApp {
                key,
                name: record.game.clone(),
                exe_path: exe_path.clone(),
                install_dir: install_dir.clone(),
                exe_key: exe_key.clone(),
                sessions: 0,
                total_seconds: 0,
                ignored: config.is_session_ignored(&record.game, &exe_path, &exe_key),
                allowed: config.is_app_allowed(&record.game, &exe_path, &install_dir),
                last_played: None,
                matched_rule: crate::apprules::matching_rule_label(
                    &config.ignored_apps,
                    &record.game,
                    &exe_path,
                    &install_dir,
                ),
            });
            entry.sessions += 1;
            entry.total_seconds += record.duration.max(0);
            let when = if record.end.trim().is_empty() {
                record.start.clone()
            } else {
                record.end.clone()
            };
            if !when.trim().is_empty()
                && entry
                    .last_played
                    .as_deref()
                    .map(|seen| when.as_str() > seen)
                    .unwrap_or(true)
            {
                entry.last_played = Some(when);
            }
        }
        let mut list: Vec<TrackedApp> = rows.into_values().collect();
        list.sort_by(|a, b| {
            b.total_seconds
                .cmp(&a.total_seconds)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| a.exe_path.cmp(&b.exe_path))
        });
        list
    }

    /// Live saved sessions for one app identity.
    pub fn count_app_sessions(&self, name: &str, exe_path: &str, exe_key: &str) -> usize {
        self.sessions
            .records()
            .into_iter()
            .filter(|record| !record.deleted)
            .filter(|record| session_matches_app(record, name, exe_path, exe_key))
            .count()
    }

    /// Soft-delete every live session for one app, so a short Undo can bring
    /// them back. Other apps' sessions are never touched. Returns the ids.
    pub fn delete_app_sessions(&self, name: &str, exe_path: &str, exe_key: &str) -> Vec<String> {
        let ids = self
            .sessions
            .records()
            .into_iter()
            .filter(|record| !record.deleted)
            .filter(|record| session_matches_app(record, name, exe_path, exe_key))
            .map(|record| record.id)
            .collect::<Vec<_>>();
        let mut removed = Vec::new();
        for id in ids {
            if self.sessions.delete_session(&id) {
                self.upload.request_session(&id);
                removed.push(id);
            }
        }
        if !removed.is_empty() {
            if let Ok(mut slot) = self.last_app_undo.lock() {
                *slot = Some(AppUndo::DeletedSessions {
                    ids: removed.clone(),
                    name: name.trim().to_string(),
                });
            }
            self.bump();
            self.sync.request_push();
            log::info!("deleted {} session(s) for app {name:?}", removed.len());
        }
        removed
    }

    /// Undo one "delete all sessions for this app" action.
    pub fn restore_app_sessions(&self, ids: &[String]) -> usize {
        let mut restored = 0;
        for id in ids {
            if self.sessions.restore_session(id) {
                self.upload.request_session(id);
                restored += 1;
            }
        }
        if restored > 0 {
            self.bump();
            self.sync.request_push();
        }
        restored
    }

    /// Remove one row from the Tracked apps list only. Nothing is ignored,
    /// removed or deleted.
    pub fn hide_tracked_app_from_list(&self, key: &str) {
        self.update_config(|config| config.hide_tracked_app(key));
        self.bump();
    }

    /// A new saved session makes its app row visible again after a manual
    /// "Remove from list".
    pub(super) fn note_tracked_app_visible(&self, session: &Session) {
        let key = tracked_app_key(
            &session.game,
            &session_exe_path(session),
            &session_exe_key(session),
        );
        if self.config().is_tracked_app_hidden(&key) {
            self.update_config(|config| config.unhide_tracked_app(&key));
        }
    }

    /// Take the last app-level action for the short Undo toast.
    pub fn take_app_undo(&self) -> Option<AppUndo> {
        self.last_app_undo
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }

    /// Take the sibling suggestion left by the last "Not a game" action.
    pub fn take_sibling_suggestion(&self) -> Option<SiblingSuggestion> {
        self.sibling_suggestion
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }

    /// Keep the suggested sibling apps as not-a-game rules. The user accepts
    /// them in one click, so the folder's updater, service and helper files
    /// stop asking on their own.
    pub fn ignore_sibling_apps(&self, siblings: &[crate::apprules::AppRule]) -> usize {
        if siblings.is_empty() {
            return 0;
        }
        let mut count = 0;
        self.update_config(|config| {
            for rule in siblings {
                let already = config
                    .ignored_apps
                    .iter()
                    .any(|item| !item.deleted && item.key() == rule.key());
                if !already {
                    config.set_app_ignored(rule.clone(), true);
                    config.removed_apps.retain(|item| item.key() != rule.key());
                    count += 1;
                }
            }
        });
        if count > 0 {
            self.steam_dirty.store(true, Ordering::SeqCst);
            self.bump();
            self.upload.request_sync();
        }
        count
    }
}
