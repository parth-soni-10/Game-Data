use super::*;

use chrono::Duration;

use crate::timeutil::parse_iso;

/// A session longer than this (2 hours) can show the gentle break note when
/// the setting is on.
pub const LONG_SESSION_SECONDS: i64 = 7200;
/// Idle time (no keyboard or mouse input) that triggers the long-session check.
pub const LONG_IDLE_SECONDS: i64 = 3600;

/// A long session with no input waiting for count-all / trim-idle / discard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LongSessionPrompt {
    pub session_id: String,
    pub game: String,
    pub duration: i64,
    pub active_seconds: i64,
}

/// What the one-click long-session check does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LongSessionChoice {
    CountAll,
    TrimIdle,
    Discard,
}
/// A gap at least this long (15 minutes) is an idle gap a session can be split at.
pub const SPLIT_GAP_SECONDS: i64 = 900;
/// A timed pause from the tray lasts one hour.
pub const PAUSE_MINUTES: u64 = 60;

#[allow(dead_code)]
impl Shared {
    /// One switch for one app: on means tracked as a game, off means not a
    /// game. Off does the same as "Not a game"; on does the same as Restore in
    /// Ignored apps, including sync. It never brings deleted sessions back.
    pub fn set_app_as_game(
        &self,
        name: &str,
        exe_path: &str,
        exe_key: &str,
        install_dir: &str,
        on: bool,
    ) {
        if !on {
            self.mark_not_a_game(name, exe_path, install_dir);
            return;
        }
        let rule = crate::apprules::rule_for_app(name, exe_path, install_dir);
        let key_exe = crate::apprules::exe_name(exe_key);
        let has_key = !key_exe.is_empty();
        let mut changed = false;
        self.update_config(|config| {
            for existing in config.ignored_apps.clone() {
                if existing.deleted {
                    continue;
                }
                let same_app = existing.matches_app(name, exe_path, install_dir)
                    || (has_key && existing.exe == key_exe);
                if same_app {
                    let mut tombstone = existing.clone();
                    tombstone.deleted = true;
                    config.set_app_ignored(tombstone, false);
                    changed = true;
                }
            }
            let before_removed = config.removed_apps.len();
            config.removed_apps.retain(|item| {
                !(item.matches_app(name, exe_path, install_dir) || (has_key && item.exe == key_exe))
            });
            if config.removed_apps.len() != before_removed {
                changed = true;
            }
            config.set_app_allowed(rule.clone());
            let already_allowed = config
                .allowed_apps
                .iter()
                .any(|item| !item.deleted && item.key() == rule.key());
            if !already_allowed {
                changed = true;
            }
        });
        self.steam_dirty.store(true, Ordering::SeqCst);
        if changed {
            self.sync.request_push();
            self.upload.request_sync();
        }
        self.bump();
    }

    /// Pause tracking for a number of minutes. Nothing is recorded until the
    /// pause ends or the user resumes tracking.
    pub fn pause_tracking_for_minutes(&self, minutes: u64) {
        let until = format_iso(utcnow() + Duration::minutes(minutes as i64));
        let _ = self.stop_manual();
        self.update_config(|config| {
            config.paused = true;
            config.pause_until = Some(until);
        });
        self.bump();
    }

    /// Pause tracking until the user turns it back on.
    pub fn pause_tracking_until_resumed(&self) {
        let _ = self.stop_manual();
        self.update_config(|config| {
            config.paused = true;
            config.pause_until = None;
        });
        self.bump();
    }

    /// Turn tracking back on after a pause.
    pub fn resume_tracking(&self) {
        self.update_config(|config| {
            config.paused = false;
            config.pause_until = None;
        });
        self.bump();
    }

    /// Global shortcut and a single toggle: pause until resumed, or resume.
    /// Returns true when tracking is paused after the toggle.
    pub fn toggle_pause_tracking(&self) -> bool {
        if self.is_tracking_paused() {
            self.resume_tracking();
            false
        } else {
            self.pause_tracking_until_resumed();
            true
        }
    }

    /// True while tracking is paused now. A finished timed pause counts as on.
    pub fn is_tracking_paused(&self) -> bool {
        self.config().is_tracking_paused(utcnow())
    }

    /// Short plain status for the tray tooltip and dashboard header.
    pub fn pause_status_label(&self) -> String {
        let config = self.config();
        if !config.is_tracking_paused(utcnow()) {
            return "Tracking".into();
        }
        match config.pause_until.as_deref().and_then(parse_iso) {
            Some(until) => {
                let local = until.with_timezone(&chrono::Local);
                format!("Paused until {}", local.format("%H:%M"))
            }
            None => "Paused".into(),
        }
    }

    /// The last app that got a saved session, for the tray "Not a game" item.
    pub fn last_tracked_app(&self) -> Option<LastTrackedApp> {
        self.last_tracked_app
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
    }

    pub(super) fn record_last_tracked(&self, session: &Session) {
        let app = LastTrackedApp {
            name: session.game.clone(),
            exe_path: session_exe_path(session),
            install_dir: session_install_dir(session),
        };
        if let Ok(mut slot) = self.last_tracked_app.lock() {
            *slot = Some(app);
        }
    }

    /// Remember an exe as a game without asking: the app is allowed, any old
    /// ignore rule for it is undone (with sync), and it leaves the removed list.
    pub fn allow_exe_as_game(
        &self,
        name: &str,
        exe_path: &str,
        install_dir: &str,
    ) -> crate::apprules::AppRule {
        let rule = crate::apprules::rule_for_app(name, exe_path, install_dir);
        let key_exe = crate::apprules::exe_name(exe_path);
        self.update_config(|config| {
            for existing in config.ignored_apps.clone() {
                if existing.deleted {
                    continue;
                }
                if existing.matches_app(name, exe_path, install_dir)
                    || (!key_exe.is_empty() && existing.exe == key_exe)
                {
                    let mut tombstone = existing.clone();
                    tombstone.deleted = true;
                    config.set_app_ignored(tombstone, false);
                }
            }
            config.removed_apps.retain(|item| {
                !(item.matches_app(name, exe_path, install_dir)
                    || (!key_exe.is_empty() && item.exe == key_exe))
            });
            config.set_app_allowed(rule.clone());
        });
        self.steam_dirty.store(true, Ordering::SeqCst);
        self.bump();
        self.upload.request_sync();
        self.sync.request_push();
        rule
    }

    /// Short list of apps the person can pick from in "Add a game yourself":
    /// apps detected now plus apps already in the Tracked apps list.
    pub fn recent_apps(&self) -> Vec<RecentApp> {
        let mut out: Vec<RecentApp> = Vec::new();
        let mut seen = HashSet::new();
        for game in self.snapshot().detected {
            let dir = crate::confirm::install_dir(&game.exe_path);
            let key = format!(
                "{}|{}",
                game.name.to_lowercase(),
                game.exe_path.to_lowercase()
            );
            if seen.insert(key) {
                out.push(RecentApp {
                    name: game.name,
                    exe_path: game.exe_path,
                    install_dir: dir,
                });
            }
        }
        for app in self.tracked_apps() {
            let key = format!(
                "{}|{}",
                app.name.to_lowercase(),
                app.exe_path.to_lowercase()
            );
            if seen.insert(key) {
                out.push(RecentApp {
                    name: app.name,
                    exe_path: app.exe_path,
                    install_dir: app.install_dir,
                });
            }
        }
        out
    }

    /// Manual "start playing now" for a game whose window is not detected.
    pub fn start_game_now(&self, name: &str) -> Result<(), String> {
        self.start_manual(name)
    }

    /// Manual start with the optional cloud-gaming flag.
    pub fn start_game_now_streamed(
        &self,
        name: &str,
        streamed: bool,
        client: Option<crate::streaming::CloudClient>,
    ) -> Result<(), String> {
        self.start_manual_streamed(name, streamed, client)
    }

    /// Same as start_game_now, and remembers the exe as a real game so the
    /// automatic tracker treats it as a game later.
    pub fn start_game_now_exe(
        &self,
        name: &str,
        exe_path: &str,
        install_dir: &str,
    ) -> Result<(), String> {
        self.allow_exe_as_game(name, exe_path, install_dir);
        self.start_manual(name)
    }

    /// Same as start_game_now_exe, with the optional cloud-gaming flag.
    pub fn start_game_now_exe_streamed(
        &self,
        name: &str,
        exe_path: &str,
        install_dir: &str,
        streamed: bool,
        client: Option<crate::streaming::CloudClient>,
    ) -> Result<(), String> {
        self.allow_exe_as_game(name, exe_path, install_dir);
        self.start_manual_streamed(name, streamed, client)
    }

    /// Total size of the files in the Game Hours data folder, in bytes.
    pub fn data_folder_bytes(&self) -> u64 {
        fn walk(dir: &Path, depth: u8, total: &mut u64, count: &mut u32) {
            if depth > 8 || *count > 20_000 {
                return;
            }
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                if *count > 20_000 {
                    return;
                }
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    walk(&entry.path(), depth + 1, total, count);
                } else if kind.is_file() {
                    if let Ok(meta) = entry.metadata() {
                        *total = total.saturating_add(meta.len());
                        *count += 1;
                    }
                }
            }
        }
        let mut total = 0u64;
        let mut count = 0u32;
        walk(&self.paths.root, 0, &mut total, &mut count);
        total
    }

    /// A gentle break note left by a long session, for the window to show once.
    pub fn take_break_note(&self) -> Option<String> {
        self.pending_break_note
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }

    pub(super) fn note_long_session(&self, name: &str, duration: i64) {
        if duration < LONG_SESSION_SECONDS {
            return;
        }
        if !self.config().enabled(Setting::LongSessionNote) {
            return;
        }
        if let Ok(mut slot) = self.pending_break_note.lock() {
            *slot = Some(format!(
                "You played {name} for {}. Take a short break.",
                crate::format::fmt_duration(duration, false)
            ));
        }
    }

    /// Queue the one-click long-session check when a session ran long with no
    /// input. Count-all keeps it, trim-idle keeps only the measured active
    /// input time, and discard removes it.
    pub(super) fn note_long_session_prompt(&self, session: &Session) {
        if session.duration < LONG_SESSION_SECONDS {
            return;
        }
        let active = session.active_seconds().unwrap_or(0).max(0);
        let idle = session.duration.saturating_sub(active);
        if idle < LONG_IDLE_SECONDS {
            return;
        }
        if let Ok(mut slot) = self.pending_long_session.lock() {
            *slot = Some(LongSessionPrompt {
                session_id: session.id.clone(),
                game: session.game.clone(),
                duration: session.duration,
                active_seconds: active,
            });
        }
    }

    pub fn take_long_session_prompt(&self) -> Option<LongSessionPrompt> {
        self.pending_long_session
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }

    /// Apply the chosen long-session action to the real saved session.
    pub fn resolve_long_session(
        &self,
        prompt: &LongSessionPrompt,
        choice: LongSessionChoice,
    ) -> bool {
        let Some(session) = self
            .sessions
            .records()
            .into_iter()
            .find(|row| row.id == prompt.session_id)
        else {
            return false;
        };
        match choice {
            LongSessionChoice::CountAll => true,
            LongSessionChoice::Discard => self.delete_session(&prompt.session_id),
            LongSessionChoice::TrimIdle => {
                let keep = session
                    .active_seconds()
                    .unwrap_or(0)
                    .min(session.duration.max(0));
                if keep <= 0 {
                    return self.delete_session(&prompt.session_id);
                }
                let Some(start) = crate::timeutil::parse_iso(&session.start) else {
                    return false;
                };
                let end = crate::timeutil::format_iso(start + Duration::seconds(keep));
                let trimmed = self.edit_session(&session.id, &session.game, &session.start, &end);
                if trimmed {
                    self.bump();
                }
                trimmed
            }
        }
    }

    /// Short note saved on one session, if any.
    pub fn session_note(&self, id: &str) -> Option<String> {
        self.sessions
            .records()
            .into_iter()
            .find(|record| record.id == id)
            .and_then(|record| {
                record
                    .extra
                    .get("note")
                    .and_then(|value| value.as_str())
                    .map(str::to_string)
            })
            .filter(|note| !note.trim().is_empty())
    }

    /// Save or clear the short note on one session. Returns true when it changed.
    pub fn set_session_note(&self, id: &str, note: &str) -> bool {
        let note = note.trim();
        let Some(mut record) = self
            .sessions
            .records()
            .into_iter()
            .find(|record| record.id == id)
        else {
            return false;
        };
        let before = record
            .extra
            .get("note")
            .and_then(|value| value.as_str())
            .unwrap_or_default()
            .to_string();
        if before == note {
            return false;
        }
        if note.is_empty() {
            record.extra.remove("note");
        } else {
            record
                .extra
                .insert("note".into(), serde_json::Value::String(note.to_string()));
        }
        record.extra.insert(
            "updated".into(),
            serde_json::Value::from(crate::apprules::now_millis()),
        );
        if self.sessions.add_session(record).is_none() {
            return false;
        }
        self.bump();
        self.sync.request_push();
        self.upload.request_session(id);
        true
    }

    /// Clean a comma-separated tag list: trim, drop empty, cap at 32 characters
    /// and keep up to eight unique tags in order.
    pub fn clean_session_tags(tags: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        for raw in tags {
            let tag: String = raw.trim().chars().take(32).collect();
            if tag.is_empty() {
                continue;
            }
            if out
                .iter()
                .any(|old: &String| old.eq_ignore_ascii_case(&tag))
            {
                continue;
            }
            out.push(tag);
            if out.len() >= 8 {
                break;
            }
        }
        out
    }

    /// Short tags saved on one session.
    pub fn session_tags(&self, id: &str) -> Vec<String> {
        self.sessions
            .records()
            .into_iter()
            .find(|record| record.id == id)
            .map(|record| record.tags())
            .unwrap_or_default()
    }

    /// Save or clear the tags on one session. Returns true when it changed.
    pub fn set_session_tags(&self, id: &str, tags: &[String]) -> bool {
        let tags = Self::clean_session_tags(tags);
        let Some(mut record) = self
            .sessions
            .records()
            .into_iter()
            .find(|record| record.id == id)
        else {
            return false;
        };
        if record.tags() == tags {
            return false;
        }
        if tags.is_empty() {
            record.extra.remove("tags");
        } else {
            record.extra.insert(
                "tags".into(),
                serde_json::Value::Array(
                    tags.iter()
                        .map(|tag| serde_json::Value::String(tag.clone()))
                        .collect(),
                ),
            );
        }
        record.extra.insert(
            "updated".into(),
            serde_json::Value::from(crate::apprules::now_millis()),
        );
        if self.sessions.add_session(record).is_none() {
            return false;
        }
        self.bump();
        self.sync.request_push();
        self.upload.request_session(id);
        true
    }

    /// Split one session at its largest recorded idle gap of 15 minutes or
    /// more. Returns the two session ids, or None when there is no such gap.
    pub fn split_session_at_gap(&self, id: &str) -> Option<(String, String)> {
        let record = self
            .sessions
            .records()
            .into_iter()
            .find(|record| record.id == id && !record.deleted)?;
        let spans = record.segment_spans()?;
        if spans.len() < 2 {
            return None;
        }
        let mut best: Option<usize> = None;
        let mut best_gap = SPLIT_GAP_SECONDS;
        for index in 0..spans.len() - 1 {
            let gap = (spans[index + 1].0 - spans[index].1).num_seconds();
            if gap >= best_gap {
                best_gap = gap;
                best = Some(index);
            }
        }
        let split = best?;
        let left = &spans[..=split];
        let right = &spans[split + 1..];
        let make = |part: &[(chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>)],
                    first: &Session|
         -> Option<Session> {
            let mut next = first.clone();
            next.id = uuid::Uuid::new_v4().simple().to_string();
            next.start = format_iso(part.first()?.0);
            next.end = format_iso(part.last()?.1);
            next.deleted = false;
            next.extra.insert(
                "segments".into(),
                serde_json::Value::Array(
                    part.iter()
                        .map(|(start, end)| {
                            serde_json::json!({
                                "start": format_iso(*start),
                                "end": format_iso(*end),
                            })
                        })
                        .collect(),
                ),
            );
            next.extra.insert(
                "updated".into(),
                serde_json::Value::from(crate::apprules::now_millis()),
            );
            self.sessions.add_session(next)
        };
        let first = make(left, &record)?;
        let second = make(right, &record)?;
        for original in self.sessions.records() {
            if original.id == id && !original.deleted && self.sessions.delete_session(id) {
                self.upload.request_session(id);
            }
        }
        for made in [&first, &second] {
            self.upload.request_session(&made.id);
        }
        if let Ok(mut slot) = self.last_app_undo.lock() {
            *slot = Some(AppUndo::DeletedSessions {
                ids: vec![id.to_string()],
                name: record.game.clone(),
            });
        }
        self.bump();
        self.sync.request_push();
        Some((first.id, second.id))
    }

    /// Merge two or more sessions of the same game into one. The saved play
    /// time stays the sum of the parts; a gap between them is not counted.
    pub fn merge_sessions(&self, ids: &[String]) -> Option<String> {
        let mut parts: Vec<Session> = self
            .sessions
            .records()
            .into_iter()
            .filter(|record| !record.deleted && ids.iter().any(|id| id == &record.id))
            .collect();
        if parts.len() < 2 {
            return None;
        }
        parts.sort_by(|a, b| a.start.cmp(&b.start));
        let name = parts[0].game.to_lowercase();
        if parts.iter().any(|part| part.game.to_lowercase() != name) {
            return None;
        }
        let mut spans: Vec<(chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>)> =
            Vec::new();
        for part in &parts {
            match part.segment_spans() {
                Some(part_spans) => spans.extend(part_spans),
                None => {
                    let start = part.start_dt()?;
                    let end = part.end_dt()?;
                    if end >= start {
                        spans.push((start, end));
                    }
                }
            }
        }
        if spans.is_empty() {
            return None;
        }
        spans.sort_by_key(|(start, _)| *start);
        let mut merged = parts[0].clone();
        merged.id = uuid::Uuid::new_v4().simple().to_string();
        merged.deleted = false;
        merged.start = format_iso(spans.first()?.0);
        merged.end = format_iso(spans.iter().map(|(_, end)| *end).max()?);
        merged.extra.insert(
            "segments".into(),
            serde_json::Value::Array(
                spans
                    .iter()
                    .map(|(start, end)| {
                        serde_json::json!({
                            "start": format_iso(*start),
                            "end": format_iso(*end),
                        })
                    })
                    .collect(),
            ),
        );
        merged.extra.insert(
            "updated".into(),
            serde_json::Value::from(crate::apprules::now_millis()),
        );
        let saved = self.sessions.add_session(merged)?;
        let mut removed_ids = Vec::new();
        for part in &parts {
            if self.sessions.delete_session(&part.id) {
                self.upload.request_session(&part.id);
                removed_ids.push(part.id.clone());
            }
        }
        self.upload.request_session(&saved.id);
        if let Ok(mut slot) = self.last_app_undo.lock() {
            *slot = Some(AppUndo::DeletedSessions {
                ids: removed_ids,
                name: saved.game.clone(),
            });
        }
        self.bump();
        self.sync.request_push();
        Some(saved.id)
    }

    /// Add one past session by hand. `start_iso` is the real start time, and
    /// `duration_seconds` its length. A bad name, time or length is refused.
    /// The game is remembered as a game, so a later unknown-app prompt is not
    /// shown for it, and the session counts in totals, charts and the list.
    pub fn add_past_session(
        &self,
        name: &str,
        start_iso: &str,
        duration_seconds: i64,
    ) -> Result<Session, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Enter the game name.".into());
        }
        if name.chars().count() > 120 {
            return Err("The game name is too long.".into());
        }
        if duration_seconds < 60 {
            return Err("Length must be at least 1 minute.".into());
        }
        if duration_seconds > 24 * 3600 {
            return Err("Length must be 24 hours or less.".into());
        }
        let start =
            parse_iso(start_iso).ok_or_else(|| "Enter a real date and time.".to_string())?;
        let end = start + Duration::seconds(duration_seconds);
        let mut extra = serde_json::Map::new();
        extra.insert("store".into(), serde_json::Value::String("Manual".into()));
        extra.insert("manual".into(), serde_json::Value::Bool(true));
        extra.insert("past".into(), serde_json::Value::Bool(true));
        let session = Session {
            id: uuid::Uuid::new_v4().simple().to_string(),
            game: name.to_string(),
            start: format_iso(start),
            end: format_iso(end),
            duration: duration_seconds,
            deleted: false,
            extra,
        };
        let saved = self
            .sessions
            .add_session(session)
            .ok_or_else(|| "Could not save that session. Try again.".to_string())?;
        self.allow_exe_as_game(name, "", "");
        self.note_tracked_app_visible(&saved);
        self.record_last_tracked(&saved);
        self.bump();
        self.sync.request_push();
        self.upload.request_session(&saved.id);
        Ok(saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared_at(root: std::path::PathBuf) -> Arc<Shared> {
        std::fs::create_dir_all(&root).expect("temp dir");
        Shared::new(
            AppPaths { root: root.clone() },
            Config::default(),
            GameList::load(root.join("games.json")),
            SessionStore::load(root.join("sessions.json")),
        )
    }

    #[test]
    fn a_past_session_is_saved_counted_and_remembered_as_a_game() {
        let root = std::env::temp_dir().join(format!("gh-past-session-{}", uuid::Uuid::new_v4()));
        let shared = shared_at(root.clone());
        let saved = shared
            .add_past_session("  Hades II  ", "2026-12-20T10:00:00Z", 5400)
            .expect("past session saved");
        assert_eq!(saved.game, "Hades II");
        assert_eq!(saved.duration, 5400);
        assert_eq!(saved.end, "2026-12-20T11:30:00Z");
        assert_eq!(shared.included_sessions().len(), 1);
        let rows = shared.tracked_apps();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "Hades II");
        assert_eq!(rows[0].total_seconds, 5400);
        assert_eq!(
            shared.last_tracked_app().map(|app| app.name).as_deref(),
            Some("Hades II")
        );
        // The title is remembered as a game, so no unknown-app prompt comes up.
        assert!(shared.config().is_app_allowed("Hades II", "", ""));
        assert!(shared.take_unknown_app().is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_past_session_refuses_bad_name_time_and_length() {
        let root = std::env::temp_dir().join(format!("gh-past-bad-{}", uuid::Uuid::new_v4()));
        let shared = shared_at(root.clone());
        assert!(shared
            .add_past_session("   ", "2026-12-20T10:00:00Z", 3600)
            .is_err());
        assert!(shared.add_past_session("Game", "not a date", 3600).is_err());
        assert!(shared
            .add_past_session("Game", "2026-12-20T10:00:00Z", 0)
            .is_err());
        assert!(shared
            .add_past_session("Game", "2026-12-20T10:00:00Z", 59)
            .is_err());
        assert!(shared
            .add_past_session("Game", "2026-12-20T10:00:00Z", 24 * 3600 + 1)
            .is_err());
        assert!(shared.sessions.records().is_empty());
        let _ = std::fs::remove_dir_all(root);
    }
}
