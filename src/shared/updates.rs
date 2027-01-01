use super::*;

use std::path::Path;

use chrono::{DateTime, Duration as ChronoDuration, Utc};
use serde::{Deserialize, Serialize};

use crate::timeutil::parse_iso;

const UPDATE_STATE_FILE: &str = "update_state.json";
const AUTO_UPDATE_AFTER_DAYS: i64 = 3;
/// The morning auto-update runs at 08:00 local time (or the first idle moment
/// after 08:00 that day, if a game was running at 08:00).
pub const MORNING_UPDATE_HOUR: u32 = 8;
const UPDATE_WATCH_INTERVAL: Duration = Duration::from_secs(1);
const AUTO_UPDATE_RETRY_AFTER: Duration = Duration::from_secs(60 * 60);
const UPDATE_RECHECK_AFTER: Duration = Duration::from_secs(24 * 60 * 60);
const UPDATE_RETRY_AFTER_FAILURE: Duration = Duration::from_secs(15 * 60);

/// Saved update notice state. The first-seen time belongs to one release
/// version, so a later release starts a fresh three-day count.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UpdateState {
    pub version: String,
    pub first_seen: String,
    pub updated_to: Option<String>,
    /// Local date (YYYY-MM-DD) of the last morning auto-update attempt, so a
    /// failure cannot loop and the attempt runs at most once a day.
    pub last_morning_attempt: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoUpdateDecision {
    None,
    NotDue,
    Busy,
    Install,
}

/// What the morning auto-update should do now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MorningUpdateAction {
    /// The Automatic updates setting is off: nothing installs by itself.
    Off,
    /// Before 08:00 local time today.
    Wait,
    /// Already attempted once today; a failure does not loop.
    DoneToday,
    /// 08:00 has passed, but a game session is being tracked. Wait for it to
    /// end, then run the update the same day.
    Busy,
    /// 08:00 has passed, no game is tracked, and no attempt was made today.
    Check,
}

/// Decide the morning auto-update step at local time `now` when the app is
/// running. `idle` means no game session is being tracked. `last_attempt` is
/// the local date (YYYY-MM-DD) of the last attempt.
pub fn morning_update_action(
    now: chrono::NaiveDateTime,
    last_attempt: Option<&str>,
    idle: bool,
    enabled: bool,
) -> MorningUpdateAction {
    if !enabled {
        return MorningUpdateAction::Off;
    }
    use chrono::Timelike;
    if now.hour() < MORNING_UPDATE_HOUR {
        return MorningUpdateAction::Wait;
    }
    let today = now.format("%Y-%m-%d").to_string();
    if last_attempt == Some(today.as_str()) {
        return MorningUpdateAction::DoneToday;
    }
    if !idle {
        return MorningUpdateAction::Busy;
    }
    MorningUpdateAction::Check
}

/// The older 3-day fallback rule may install only when Automatic updates is
/// on and today's morning attempt has not already run.
fn fallback_auto_install_allowed(enabled: bool, attempted_today: bool) -> bool {
    enabled && !attempted_today
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InstallAttempt {
    Installed,
    Busy,
}

fn state_path(root: &Path) -> std::path::PathBuf {
    root.join(UPDATE_STATE_FILE)
}

pub(super) fn load_state(root: &Path) -> UpdateState {
    let path = state_path(root);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return UpdateState::default();
    };
    match serde_json::from_str::<UpdateState>(&text) {
        Ok(state) => state,
        Err(err) => {
            warn!("ignoring bad {}: {err}", UPDATE_STATE_FILE);
            UpdateState::default()
        }
    }
}

pub(super) fn save_state(root: &Path, state: &UpdateState) {
    let path = state_path(root);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(err) = std::fs::write(
        path,
        serde_json::to_string_pretty(state).unwrap_or_default(),
    ) {
        warn!("could not save {UPDATE_STATE_FILE}: {err}");
    }
}

/// Remember when the user was first told about this version. Returns true
/// when the state changed and must be saved.
pub fn record_notified(state: &mut UpdateState, version: &str, now: DateTime<Utc>) -> bool {
    if version.trim().is_empty() {
        return false;
    }
    if state.version == version && parse_iso(&state.first_seen).is_some() {
        return false;
    }
    state.version = version.to_string();
    state.first_seen = format_iso(now);
    true
}

fn auto_update_due(state: &UpdateState, version: &str, now: DateTime<Utc>) -> bool {
    if state.version != version {
        return false;
    }
    let Some(first_seen) = parse_iso(&state.first_seen) else {
        return false;
    };
    now >= first_seen + ChronoDuration::days(AUTO_UPDATE_AFTER_DAYS)
}

/// Decide what the update watcher should do. It only installs after three
/// full days from the first notice and only while tracking is idle.
pub fn auto_update_decision(
    info: Option<&UpdateInfo>,
    state: &UpdateState,
    now: DateTime<Utc>,
    idle: bool,
) -> AutoUpdateDecision {
    let Some(info) = info else {
        return AutoUpdateDecision::None;
    };
    if !auto_update_due(state, &info.version, now) {
        return AutoUpdateDecision::NotDue;
    }
    if !idle {
        return AutoUpdateDecision::Busy;
    }
    AutoUpdateDecision::Install
}

fn remember_available(
    state: &std::sync::Mutex<UpdateState>,
    update: &std::sync::Mutex<Option<UpdateInfo>>,
    root: &Path,
    info: &UpdateInfo,
    now: DateTime<Utc>,
) {
    if let Ok(mut guard) = state.lock() {
        if record_notified(&mut guard, &info.version, now) {
            save_state(root, &guard);
        }
    }
    if let Ok(mut slot) = update.lock() {
        *slot = Some(info.clone());
    }
}

/// Plain line under the update notice about the automatic install.
pub fn auto_update_note(info: &UpdateInfo, _state: &UpdateState, _now: DateTime<Utc>) -> String {
    format!(
        "It can install itself at 08:00 each morning when no game is running, if Automatic updates is on. Update {} is ready.",
        info.version
    )
}

impl Shared {
    pub fn check_updates(&self) {
        self.check_updates_with(|job| {
            thread::Builder::new()
                .name("update-check".into())
                .spawn(job)
        });
    }

    pub(super) fn check_updates_with<F>(&self, spawn: F)
    where
        F: FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<thread::JoinHandle<()>>,
    {
        if updater::updates_managed_by_store() {
            self.update_check_failed.store(false, Ordering::SeqCst);
            if let Ok(mut status) = self.update_status.lock() {
                *status = updater::STORE_UPDATE_NOTE.into();
            }
            return;
        }
        if let Ok(mut status) = self.update_status.lock() {
            *status = "Checking for updates…".into();
        }
        let update = self.update.clone();
        let status = self.update_status.clone();
        let state = self.update_state.clone();
        let failed = self.update_check_failed.clone();
        let root = self.paths.root.clone();
        let job: Box<dyn FnOnce() + Send> = Box::new(move || {
            let result = updater::check();
            failed.store(result.is_err(), Ordering::SeqCst);
            let message = match result {
                Ok(Some(info)) => {
                    let version = info.version.clone();
                    info!("update available: {version}");
                    remember_available(&state, &update, &root, &info, utcnow());
                    format!("Update {version} available")
                }
                Ok(None) => {
                    info!("update check: up to date");
                    "Game Hours is up to date".into()
                }
                Err(err) => {
                    warn!("update check failed: {err}");
                    err
                }
            };
            if let Ok(mut guard) = status.lock() {
                *guard = message;
            }
        });
        if let Err(err) = spawn(job) {
            self.update_check_failed.store(true, Ordering::SeqCst);
            warn!("update check did not start: {err}");
            if let Ok(mut guard) = self.update_status.lock() {
                *guard = format!("Update check failed: could not start the check ({err})");
            }
        }
    }

    pub fn update_info(&self) -> Option<UpdateInfo> {
        self.update.lock().ok().and_then(|guard| guard.clone())
    }

    pub fn update_status(&self) -> String {
        self.update_status
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|_| "Update status unavailable".into())
    }

    pub fn update_state(&self) -> UpdateState {
        self.update_state
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn update_auto_note(&self, info: &UpdateInfo, now: DateTime<Utc>) -> String {
        auto_update_note(info, &self.update_state(), now)
    }

    /// Record a release and save its first-seen time in tests.
    #[cfg(test)]
    pub(super) fn remember_update_available(&self, info: &UpdateInfo, now: DateTime<Utc>) {
        remember_available(
            &self.update_state,
            &self.update,
            &self.paths.root,
            info,
            now,
        );
    }

    pub fn auto_update_decision_at(&self, now: DateTime<Utc>, idle: bool) -> AutoUpdateDecision {
        let info = self.update_info();
        let state = self.update_state();
        auto_update_decision(info.as_ref(), &state, now, idle)
    }

    /// Morning auto-update step at local time `now_local`, when the app is
    /// running and `idle` means no game session is being tracked.
    pub fn morning_update_action_at(
        &self,
        now_local: chrono::NaiveDateTime,
        idle: bool,
    ) -> MorningUpdateAction {
        let enabled = self.config().enabled(Setting::AutoUpdate);
        let state = self.update_state();
        morning_update_action(
            now_local,
            state.last_morning_attempt.as_deref(),
            idle,
            enabled,
        )
    }

    /// Remember that today's morning update was attempted, so it cannot loop.
    pub fn mark_morning_attempt_at(&self, date: &str) {
        if let Ok(mut state) = self.update_state.lock() {
            state.last_morning_attempt = Some(date.to_string());
            save_state(&self.paths.root, &state);
        }
    }

    fn tracking_idle_with(&self, require_ready: bool) -> bool {
        if self.manual_active().is_some() {
            return false;
        }
        let snapshot = self.snapshot();
        // Only a game process that is really running now, or a manual session,
        // blocks an update. `snapshot.detected` keeps auto-detected games for
        // 15 minutes after they close, and `snapshot.live` can still hold a
        // just-ended automatic session for a tick; neither means a game is
        // running, so both must not cause the "game is being tracked" error.
        (!require_ready || snapshot.tracking_ready) && !snapshot.game_running
    }

    /// True only when no running tracked game or manual session is active. It
    /// also stays false until the tracker has completed its first scan after
    /// launch.
    pub fn tracking_idle(&self) -> bool {
        self.tracking_idle_with(true)
    }

    /// Idle check used just before an already-installed update closes the app.
    /// It still blocks while a game is playing, but does not wait for a tracker
    /// scan that may have failed to start.
    pub fn tracking_idle_for_close(&self) -> bool {
        self.tracking_idle_with(false)
    }

    pub fn take_update_restart_note(&self) -> Option<String> {
        let mut state = self.update_state.lock().ok()?;
        let version = state.updated_to.take()?;
        save_state(&self.paths.root, &state);
        Some(format!("Game Hours updated to {version} and restarted."))
    }

    pub fn update_quit_pending(&self) -> bool {
        self.update_quit.load(Ordering::SeqCst)
    }

    pub fn take_update_quit(&self) -> bool {
        self.update_quit.swap(false, Ordering::SeqCst)
    }

    pub(super) fn install_update_attempt(
        &self,
        require_ready: bool,
    ) -> Result<InstallAttempt, String> {
        if updater::updates_managed_by_store() {
            return Err(updater::STORE_UPDATE_NOTE.into());
        }
        if self.update_installing.swap(true, Ordering::SeqCst) {
            return Err("An update is already installing.".into());
        }
        let result = (|| {
            let info = self
                .update_info()
                .ok_or_else(|| "No update available".to_string())?;
            if !self.tracking_idle_with(require_ready) {
                return Ok(InstallAttempt::Busy);
            }
            if let Ok(mut status) = self.update_status.lock() {
                *status = format!("Downloading update {}…", info.version);
            }
            let downloaded = updater::download(&info)?;
            // A game may have started while the file downloaded. Do not
            // interrupt it; the watcher will try again when tracking is idle.
            if !self.tracking_idle_with(require_ready) {
                return Ok(InstallAttempt::Busy);
            }
            updater::install_and_restart(&downloaded)?;
            if let Ok(mut state) = self.update_state.lock() {
                state.updated_to = Some(info.version.clone());
                save_state(&self.paths.root, &state);
            }
            if let Ok(mut status) = self.update_status.lock() {
                *status = format!("Update {} installed — restarting…", info.version);
            }
            self.update_quit.store(true, Ordering::SeqCst);
            Ok(InstallAttempt::Installed)
        })();
        if !matches!(result, Ok(InstallAttempt::Installed)) {
            self.update_installing.store(false, Ordering::SeqCst);
        }
        if matches!(result, Ok(InstallAttempt::Busy)) {
            if let Ok(mut status) = self.update_status.lock() {
                *status = "Update will install when no game is running.".into();
            }
        }
        result
    }

    /// Manual Update now. It refuses to install while a game is tracked, and
    /// uses the same download, checksum and restart path as the automatic one.
    pub fn install_update(&self) -> Result<(), String> {
        match self.install_update_attempt(false)? {
            InstallAttempt::Installed => Ok(()),
            InstallAttempt::Busy => {
                Err("A game is being tracked. Try Update now again when no game is running.".into())
            }
        }
    }

    /// One-click rollback to the copy saved by the last update. It refuses
    /// while a game is tracked and does not offer beta or preview channels.
    pub fn rollback_update(&self) -> Result<(), String> {
        if updater::updates_managed_by_store() {
            return Err(updater::STORE_UPDATE_NOTE.into());
        }
        if self.update_installing.swap(true, Ordering::SeqCst) {
            return Err("An update is already running.".into());
        }
        let result = (|| {
            if !self.tracking_idle_for_close() {
                return Err(
                    "A game is being tracked. Try the rollback again when no game is running."
                        .into(),
                );
            }
            updater::rollback_and_restart()?;
            if let Ok(mut status) = self.update_status.lock() {
                *status = "Rolling back to the last version - restarting.".into();
            }
            self.update_quit.store(true, Ordering::SeqCst);
            Ok(())
        })();
        if result.is_err() {
            self.update_installing.store(false, Ordering::SeqCst);
        }
        result
    }

    pub fn open_release_notes(&self) -> Result<(), String> {
        let info = self
            .update_info()
            .ok_or_else(|| "No update available".to_string())?;
        let url = if info.release_url.trim().is_empty() {
            format!(
                "{}/releases",
                env!("CARGO_PKG_REPOSITORY").trim_end_matches(".git")
            )
        } else {
            info.release_url
        };
        open::that(url).map_err(|err| format!("Could not open release notes: {err}"))
    }

    pub fn spawn_update_watcher(self: &Arc<Self>) -> Option<JoinHandle<()>> {
        if updater::updates_managed_by_store() {
            return None;
        }
        let shared = self.clone();
        match thread::Builder::new()
            .name("update-watch".into())
            .spawn(move || update_watcher_loop(shared))
        {
            Ok(handle) => Some(handle),
            Err(err) => {
                warn!("update watcher did not start: {err}");
                None
            }
        }
    }

    pub fn open_data_folder(&self) {
        let _ = open::that(&self.paths.root);
    }

    /// The web dashboard link with this device's key, or `None` when there is
    /// no key yet.
    pub fn web_dashboard_url(&self) -> Option<String> {
        crate::qr::dashboard_url(&self.upload.key())
    }

    /// Open the web dashboard in the default browser, already signed in.
    pub fn open_web_dashboard(&self) -> Result<(), String> {
        let url = self
            .web_dashboard_url()
            .ok_or_else(|| "No account key yet".to_string())?;
        open::that(&url).map_err(|err| err.to_string())
    }

    /// Stop the tracker and sync worker, giving them a moment to flush.
    pub fn shutdown(&self, wait: Duration) {
        self.touch_manual();
        self.stop.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + wait;
        while Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
        }
        let _ = self.sync.flush(Duration::from_secs(2));
        let _ = self.upload.flush(Duration::from_secs(2));
    }
}

/// True when the daily update check is due again. The launch check runs
/// first, so the next one is one day later while the app stays open.
pub(super) fn recheck_due(last: Instant, now: Instant, interval: Duration) -> bool {
    now.saturating_duration_since(last) >= interval
}

/// Wait a full day after a completed check. A failed check retries much sooner,
/// so a short network error or rate limit cannot hide a new release for a day.
pub(super) fn recheck_interval(failed: bool) -> Duration {
    if failed {
        UPDATE_RETRY_AFTER_FAILURE
    } else {
        UPDATE_RECHECK_AFTER
    }
}

fn update_watcher_loop(shared: Arc<Shared>) {
    let mut retry_after: Option<Instant> = None;
    let mut last_check = Instant::now();
    loop {
        if shared.stop.load(Ordering::SeqCst) || shared.update_quit.load(Ordering::SeqCst) {
            break;
        }
        let now = utcnow();
        let now_local = crate::timeutil::local_naive(now);
        let today = now_local.format("%Y-%m-%d").to_string();
        let idle = shared.tracking_idle();
        // Morning auto-update: at 08:00 local time, or the first idle moment
        // after 08:00 that day if a game was being tracked at 08:00. One
        // attempt per local day; a failure waits for the next morning.
        if shared.morning_update_action_at(now_local, idle) == MorningUpdateAction::Check {
            if let Ok(mut status) = shared.update_status.lock() {
                *status = "Checking for updates…".into();
            }
            match updater::check() {
                Ok(found) => {
                    shared.update_check_failed.store(false, Ordering::SeqCst);
                    if let Some(info) = found {
                        let version = info.version.clone();
                        remember_available(
                            &shared.update_state,
                            &shared.update,
                            &shared.paths.root,
                            &info,
                            now,
                        );
                        if let Ok(mut status) = shared.update_status.lock() {
                            *status = format!("Update {version} available");
                        }
                        match shared.install_update_attempt(true) {
                            Ok(InstallAttempt::Installed) => break,
                            // A game started during the download: leave the
                            // day unmarked so it runs after that session ends.
                            Ok(InstallAttempt::Busy) => {}
                            Err(err) => {
                                shared.mark_morning_attempt_at(&today);
                                warn!("morning automatic update failed: {err}");
                                if let Ok(mut status) = shared.update_status.lock() {
                                    *status = format!(
                                        "Automatic update failed: {err}. It will try again tomorrow morning."
                                    );
                                }
                            }
                        }
                    } else {
                        shared.mark_morning_attempt_at(&today);
                        if let Ok(mut status) = shared.update_status.lock() {
                            *status = "Game Hours is up to date".into();
                        }
                    }
                }
                Err(err) => {
                    shared.update_check_failed.store(true, Ordering::SeqCst);
                    shared.mark_morning_attempt_at(&today);
                    warn!("morning update check failed: {err}");
                    if let Ok(mut status) = shared.update_status.lock() {
                        *status = format!(
                            "Update check failed: {err}. It will try again tomorrow morning."
                        );
                    }
                }
            }
            last_check = Instant::now();
        }
        let auto_on = shared.config().enabled(Setting::AutoUpdate);
        let morning_done_today =
            shared.update_state().last_morning_attempt.as_deref() == Some(today.as_str());
        let interval = recheck_interval(shared.update_check_failed.load(Ordering::SeqCst));
        if recheck_due(last_check, Instant::now(), interval) {
            shared.check_updates();
            last_check = Instant::now();
        }
        let decision = shared.auto_update_decision_at(now, idle);
        // The existing 3-day rule stays as a fallback. When Automatic updates
        // is off nothing installs by itself, and a morning attempt already
        // made today is not repeated.
        if fallback_auto_install_allowed(auto_on, morning_done_today)
            && decision == AutoUpdateDecision::Install
            && retry_after.is_none_or(|at| Instant::now() >= at)
        {
            match shared.install_update_attempt(true) {
                Ok(InstallAttempt::Installed) => break,
                Ok(InstallAttempt::Busy) => {}
                Err(err) => {
                    warn!("automatic update failed: {err}");
                    retry_after = Some(Instant::now() + AUTO_UPDATE_RETRY_AFTER);
                    if let Ok(mut status) = shared.update_status.lock() {
                        *status = format!("Automatic update failed: {err}. It will retry later.");
                    }
                }
            }
        }
        thread::sleep(UPDATE_WATCH_INTERVAL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release_info(version: &str) -> UpdateInfo {
        UpdateInfo {
            version: version.into(),
            url: "https://example.test/gamehours-windows-x64.exe".into(),
            sha_url: Some("https://example.test/gamehours-windows-x64.sha256".into()),
            release_url: "https://example.test/releases".into(),
        }
    }

    #[test]
    fn daily_recheck_is_due_after_a_full_day() {
        let start = Instant::now();
        assert!(!recheck_due(
            start,
            start + UPDATE_RECHECK_AFTER - Duration::from_secs(1),
            UPDATE_RECHECK_AFTER
        ));
        assert!(recheck_due(
            start,
            start + UPDATE_RECHECK_AFTER,
            UPDATE_RECHECK_AFTER
        ));
        assert!(recheck_due(
            start,
            start + UPDATE_RECHECK_AFTER + Duration::from_secs(3600),
            UPDATE_RECHECK_AFTER
        ));
    }

    #[test]
    fn fake_clock_waits_three_days_and_installs_only_when_idle() {
        let first = parse_iso("2026-12-18T12:00:00Z").expect("first seen");
        let info = release_info("2.7.0-build.119");
        let mut state = UpdateState::default();
        assert!(record_notified(&mut state, &info.version, first));
        // A second notice for the same version keeps the original time.
        let later = first + ChronoDuration::days(1);
        assert!(!record_notified(&mut state, &info.version, later));
        assert_eq!(parse_iso(&state.first_seen), Some(first));

        let before = first + ChronoDuration::days(3) - ChronoDuration::seconds(1);
        assert_eq!(
            auto_update_decision(Some(&info), &state, before, true),
            AutoUpdateDecision::NotDue
        );
        let due = first + ChronoDuration::days(3);
        assert_eq!(
            auto_update_decision(Some(&info), &state, due, false),
            AutoUpdateDecision::Busy
        );
        assert_eq!(
            auto_update_decision(Some(&info), &state, due, true),
            AutoUpdateDecision::Install
        );
        assert_eq!(
            auto_update_decision(None, &state, due, true),
            AutoUpdateDecision::None
        );

        // A newer release starts a new three-day count.
        assert!(record_notified(&mut state, "2.7.0-build.120", due));
        assert_eq!(
            auto_update_decision(Some(&release_info("2.7.0-build.120")), &state, due, true),
            AutoUpdateDecision::NotDue
        );
    }

    #[test]
    fn failed_update_check_retries_after_fifteen_minutes() {
        assert_eq!(recheck_interval(true), Duration::from_secs(15 * 60));
        assert_eq!(recheck_interval(false), Duration::from_secs(24 * 60 * 60));
        let start = Instant::now();
        let fourteen = start + Duration::from_secs(14 * 60);
        let fifteen = start + Duration::from_secs(15 * 60);
        assert!(!recheck_due(start, fourteen, recheck_interval(true)));
        assert!(recheck_due(start, fifteen, recheck_interval(true)));
        assert!(!recheck_due(start, fifteen, recheck_interval(false)));
    }

    #[test]
    fn update_state_round_trips_through_disk() {
        let root = std::env::temp_dir().join(format!("gh-update-state-{}", uuid::Uuid::new_v4()));
        let first = parse_iso("2026-12-18T12:00:00Z").expect("first seen");
        let mut state = UpdateState::default();
        record_notified(&mut state, "2.7.0-build.119", first);
        state.updated_to = Some("2.7.0-build.119".into());
        save_state(&root, &state);
        let loaded = load_state(&root);
        assert_eq!(loaded, state);
        std::fs::write(state_path(&root), "not json").expect("write bad state");
        assert_eq!(load_state(&root), UpdateState::default());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn update_note_mentions_morning_auto_install() {
        let first = parse_iso("2026-12-18T12:00:00Z").expect("first seen");
        let info = release_info("2.7.0-build.119");
        let mut state = UpdateState::default();
        record_notified(&mut state, &info.version, first);
        let note = auto_update_note(&info, &state, first);
        assert!(note.contains("08:00 each morning"), "{note}");
        assert!(note.contains("Automatic updates"), "{note}");
    }

    fn shared_at(root: std::path::PathBuf) -> Arc<Shared> {
        std::fs::create_dir_all(&root).expect("temp dir");
        Shared::new(
            AppPaths { root: root.clone() },
            Config::default(),
            GameList::load(root.join("games.json")),
            SessionStore::load(root.join("sessions.json")),
        )
    }

    fn local_date_time(text: &str) -> chrono::NaiveDateTime {
        chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").expect("local date time")
    }

    #[test]
    fn morning_update_waits_before_eight_and_fires_when_idle_after_eight() {
        let before = local_date_time("2026-12-23 07:59");
        let at_eight = local_date_time("2026-12-23 08:00");
        assert_eq!(
            morning_update_action(before, None, true, true),
            MorningUpdateAction::Wait
        );
        assert_eq!(
            morning_update_action(at_eight, None, true, true),
            MorningUpdateAction::Check
        );
    }

    #[test]
    fn morning_update_waits_during_a_tracked_session_then_runs_after_it_ends() {
        let at_eight = local_date_time("2026-12-23 08:00");
        let later = local_date_time("2026-12-23 08:40");
        // A game is being tracked at 08:00: do not interrupt it and do not
        // record an attempt.
        assert_eq!(
            morning_update_action(at_eight, None, false, true),
            MorningUpdateAction::Busy
        );
        // The session ends at 08:40 on the same day: the update runs now.
        assert_eq!(
            morning_update_action(later, None, true, true),
            MorningUpdateAction::Check
        );
        // If the session runs all day, the next morning is the next chance.
        assert_eq!(
            morning_update_action(local_date_time("2026-12-23 23:00"), None, false, true),
            MorningUpdateAction::Busy
        );
        assert_eq!(
            morning_update_action(local_date_time("2026-12-24 08:00"), None, true, true),
            MorningUpdateAction::Check
        );
    }

    #[test]
    fn morning_update_runs_at_most_once_a_day_even_after_a_failure() {
        let at_eight = local_date_time("2026-12-23 08:00");
        let later = local_date_time("2026-12-23 12:00");
        let next_day = local_date_time("2026-12-24 08:00");
        assert_eq!(
            morning_update_action(at_eight, None, true, true),
            MorningUpdateAction::Check
        );
        assert_eq!(
            morning_update_action(later, Some("2026-12-23"), true, true),
            MorningUpdateAction::DoneToday
        );
        // A different day gets one new attempt.
        assert_eq!(
            morning_update_action(next_day, Some("2026-12-23"), true, true),
            MorningUpdateAction::Check
        );
    }

    #[test]
    fn the_three_day_fallback_install_is_blocked_when_auto_updates_are_off() {
        assert!(fallback_auto_install_allowed(true, false));
        assert!(!fallback_auto_install_allowed(false, false));
        assert!(!fallback_auto_install_allowed(true, true));
        assert!(!fallback_auto_install_allowed(false, true));
    }

    #[test]
    fn morning_update_never_fires_when_the_setting_is_off() {
        let at_eight = local_date_time("2026-12-23 08:00");
        assert_eq!(
            morning_update_action(at_eight, None, true, false),
            MorningUpdateAction::Off
        );
        assert_eq!(
            morning_update_action(local_date_time("2026-12-23 07:00"), None, true, false),
            MorningUpdateAction::Off
        );
        assert_eq!(
            morning_update_action(at_eight, None, false, false),
            MorningUpdateAction::Off
        );
    }

    #[test]
    fn morning_attempt_is_persisted_and_respected_through_shared() {
        let root = std::env::temp_dir().join(format!("gh-morning-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let shared = shared_at(root.clone());
        assert!(shared.config().enabled(Setting::AutoUpdate));
        let at_eight = local_date_time("2026-12-23 08:00");
        assert_eq!(
            shared.morning_update_action_at(at_eight, true),
            MorningUpdateAction::Check
        );
        shared.mark_morning_attempt_at("2026-12-23");
        assert_eq!(
            shared.morning_update_action_at(at_eight, true),
            MorningUpdateAction::DoneToday
        );
        // Saved to update_state.json, so a restart the same day does not
        // attempt again.
        let reloaded = shared_at(root.clone());
        assert_eq!(
            reloaded.morning_update_action_at(at_eight, true),
            MorningUpdateAction::DoneToday
        );
        assert_eq!(
            reloaded.morning_update_action_at(local_date_time("2026-12-24 08:00"), true),
            MorningUpdateAction::Check
        );
        // Turning the setting off stops it even before 08:00 and when idle.
        shared.update_config(|config| config.set_enabled(Setting::AutoUpdate, false));
        assert_eq!(
            shared.morning_update_action_at(at_eight, true),
            MorningUpdateAction::Off
        );
        let _ = std::fs::remove_dir_all(root);
    }

    fn closed_auto_game(name: &str) -> crate::gamedetect::AutoGame {
        crate::gamedetect::AutoGame {
            key: format!("auto:{name}"),
            name: name.into(),
            window_title: name.into(),
            has_visible_window: false,
            exe_path: format!(r"C:\Games\{name}\game.exe"),
            score: 12,
            reasons: vec!["game folder".into()],
            store: "Other".into(),
        }
    }

    #[test]
    fn update_allows_no_running_game_and_waits_for_a_real_running_game() {
        let root = std::env::temp_dir().join(format!("gh-update-idle-{}", uuid::Uuid::new_v4()));
        let shared = shared_at(root.clone());
        let at_eight = local_date_time("2026-12-23 08:00");
        let first = parse_iso("2026-12-18T12:00:00Z").expect("first seen");
        let info = release_info("9.9.9-build.2");
        shared.remember_update_available(&info, first);
        let due = first + ChronoDuration::days(3) + ChronoDuration::seconds(1);

        // App open, no game running. A recently closed game stays in
        // `detected` for 15 minutes and a session may still be in `live`.
        {
            let mut snapshot = shared.snapshot.lock().expect("snapshot");
            snapshot.tracking_ready = true;
            snapshot.game_running = false;
            snapshot.detected = vec![closed_auto_game("Closed Game")];
            snapshot.live = vec![crate::detector::LiveSession {
                game: "Closed Game".into(),
                start: format_iso(first),
                session_id: "ended-a-moment-ago".into(),
                exe: "auto:Closed Game".into(),
                exe_path: String::new(),
            }];
        }
        assert!(
            shared.tracking_idle(),
            "no game is running, so tracking is idle"
        );
        assert!(shared.tracking_idle_with(false));
        assert!(shared.tracking_idle_for_close());
        assert_eq!(
            shared.auto_update_decision_at(due, shared.tracking_idle()),
            AutoUpdateDecision::Install,
            "no game is tracked, so the update is allowed"
        );
        assert_eq!(
            shared.morning_update_action_at(at_eight, shared.tracking_idle()),
            MorningUpdateAction::Check
        );

        // A game that is really running blocks the update until it ends.
        {
            let mut snapshot = shared.snapshot.lock().expect("snapshot");
            snapshot.game_running = true;
        }
        assert!(!shared.tracking_idle());
        assert!(!shared.tracking_idle_with(false));
        assert_eq!(
            shared.auto_update_decision_at(due, shared.tracking_idle()),
            AutoUpdateDecision::Busy
        );
        assert_eq!(
            shared.morning_update_action_at(at_eight, shared.tracking_idle()),
            MorningUpdateAction::Busy
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
