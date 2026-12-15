use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use log::{info, warn};
use serde_json::{json, Map, Value};

use crate::config::{Config, GithubConfig};
use crate::store::{canonical, Session, SessionStore};

const USER_AGENT: &str = "GameHours/2.0 (+rust)";

pub enum Request {
    Push,
    SyncNow(Sender<()>),
}

#[derive(Clone)]
pub struct SyncHandle {
    tx: Sender<Request>,
    status: Arc<Mutex<String>>,
    enabled: bool,
}

impl SyncHandle {
    pub fn start(sessions: Arc<SessionStore>, config: Arc<Mutex<Config>>) -> Self {
        let mode = config
            .lock()
            .map(|guard| guard.sync_mode.clone())
            .unwrap_or_else(|_| "local".into());
        let enabled = if mode.eq_ignore_ascii_case("cloud") {
            config
                .lock()
                .map(|guard| guard.cloud.configured())
                .unwrap_or(false)
        } else if mode.eq_ignore_ascii_case("github") {
            config
                .lock()
                .map(|guard| guard.github.configured())
                .unwrap_or(false)
        } else if mode.eq_ignore_ascii_case("folder") {
            config
                .lock()
                .map(|guard| !guard.sync_folder.trim().is_empty())
                .unwrap_or(false)
        } else {
            false
        };
        let (tx, rx) = mpsc::channel();
        let status = Arc::new(Mutex::new(if enabled {
            "Ready".to_string()
        } else {
            "Local only".to_string()
        }));
        if enabled {
            let worker = Worker {
                sessions,
                config,
                status: status.clone(),
                agent: ureq::AgentBuilder::new()
                    .timeout(Duration::from_secs(25))
                    .user_agent(USER_AGENT)
                    .build(),
            };
            thread::Builder::new()
                .name("sync".into())
                .spawn(move || run_worker(worker, rx))
                .ok();
        }
        Self {
            tx,
            status,
            enabled,
        }
    }

    pub fn request_push(&self) {
        if self.enabled {
            let _ = self.tx.send(Request::Push);
        }
    }

    pub fn request_sync(&self) {
        if self.enabled {
            let (ack, _rx) = mpsc::channel();
            let _ = self.tx.send(Request::SyncNow(ack));
        }
    }

    pub fn status(&self) -> String {
        self.status
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|_| "Sync error".into())
    }

    fn set_status(&self, text: impl Into<String>) {
        if let Ok(mut guard) = self.status.lock() {
            *guard = text.into();
        }
    }

    pub fn flush(&self, timeout: Duration) -> bool {
        if !self.enabled {
            return true;
        }
        let (ack_tx, ack_rx) = mpsc::channel();
        if self.tx.send(Request::SyncNow(ack_tx)).is_err() {
            self.set_status("Sync did not start at exit");
            warn!("sync worker stopped before the exit flush");
            return false;
        }
        match ack_rx.recv_timeout(timeout) {
            Ok(()) => true,
            Err(_) => {
                self.set_status("Sync did not finish at exit");
                warn!("sync did not finish within {timeout:?} at exit");
                false
            }
        }
    }
}

struct Worker {
    sessions: Arc<SessionStore>,
    config: Arc<Mutex<Config>>,
    status: Arc<Mutex<String>>,
    agent: ureq::Agent,
}

impl Worker {
    fn config(&self) -> Config {
        self.config
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    fn configured(&self) -> bool {
        let config = self.config();
        if config.sync_mode.eq_ignore_ascii_case("cloud") {
            config.cloud.configured()
        } else if config.sync_mode.eq_ignore_ascii_case("folder") {
            !config.sync_folder.trim().is_empty()
        } else {
            config.github.configured()
        }
    }

    fn set_status(&self, text: impl Into<String>) {
        if let Ok(mut guard) = self.status.lock() {
            *guard = text.into();
        }
    }

    #[cfg(test)]
    fn status(&self) -> String {
        self.status
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    fn synced(&self) {
        self.set_status(format!("Synced {}", chrono::Local::now().format("%H:%M")));
    }

    fn pull(&self) -> bool {
        let config = self.config();
        let ok = if config.sync_mode.eq_ignore_ascii_case("cloud") {
            self.cloud_pull(&config)
        } else if config.sync_mode.eq_ignore_ascii_case("folder") {
            self.folder_pull(&config)
        } else {
            self.github_pull_sessions(&config)
        };
        self.refresh_conflict_status();
        ok
    }

    fn refresh_conflict_status(&self) {
        let pending = self.sessions.conflicts().len();
        if pending > 0 {
            self.set_status(format!("{pending} sync conflict(s) — resolve in Settings"));
        }
    }

    fn push(&self) -> bool {
        let config = self.config();
        if !self.configured() {
            self.set_status("Not configured — sync is off");
            info!("sync push skipped: not configured");
            return false;
        }
        if !self.sessions.conflicts().is_empty() {
            self.refresh_conflict_status();
            return true;
        }
        if config.sync_mode.eq_ignore_ascii_case("cloud") {
            self.cloud_push(&config)
        } else if config.sync_mode.eq_ignore_ascii_case("folder") {
            self.folder_push(&config)
        } else {
            self.github_push_sessions(&config)
        }
    }

    // ------------------------------------------------------------- GitHub
    fn github_url(&self, gh: &GithubConfig, path: &str) -> String {
        format!(
            "{}/repos/{}/{}/contents/{}",
            gh.api(),
            gh.username,
            gh.repo,
            encode_path(path)
        )
    }

    fn github_fetch(&self, gh: &GithubConfig, path: &str) -> Result<RemoteFile, String> {
        let mut request = self
            .agent
            .get(&self.github_url(gh, path))
            .set("Authorization", &format!("Bearer {}", gh.token))
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28");
        if !gh.branch.trim().is_empty() {
            request = request.query("ref", gh.branch.trim());
        }
        match request.call() {
            Ok(response) => {
                let payload = response
                    .into_json::<Value>()
                    .map_err(|err| format!("invalid JSON: {err}"))?;
                let sha = payload
                    .get("sha")
                    .and_then(Value::as_str)
                    .map(ToString::to_string);
                let encoding = payload
                    .get("encoding")
                    .and_then(Value::as_str)
                    .unwrap_or("base64");
                let content = payload
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .replace(['\n', '\r', ' '], "");
                // GitHub's Contents API omits the body (`"encoding": "none"`)
                // for files larger than 1 MB. Fall back to the blobs API so a
                // large sessions.json is never mistaken for an empty file.
                let bytes = if encoding == "none" || content.is_empty() {
                    match sha.as_deref() {
                        Some(sha) => Some(self.github_fetch_blob(gh, sha)?),
                        None => None,
                    }
                } else {
                    Some(
                        BASE64
                            .decode(content)
                            .map_err(|err| format!("bad base64: {err}"))?,
                    )
                };
                let value = match bytes {
                    Some(bytes) if !bytes.is_empty() => serde_json::from_slice::<Value>(&bytes)
                        .map_err(|err| format!("remote file is not JSON: {err}"))?,
                    _ => Value::Null,
                };
                Ok(RemoteFile {
                    value,
                    sha,
                    missing: false,
                })
            }
            Err(ureq::Error::Status(404, _)) => Ok(RemoteFile {
                value: Value::Null,
                sha: None,
                missing: true,
            }),
            Err(ureq::Error::Status(code, _)) => {
                self.set_status(format!("Sync failed ({code})"));
                Err(format!("HTTP {code}"))
            }
            Err(err) => {
                self.set_status("Offline — will retry");
                Err(format!("network error: {err}"))
            }
        }
    }

    fn github_fetch_blob(&self, gh: &GithubConfig, sha: &str) -> Result<Vec<u8>, String> {
        let url = format!(
            "{}/repos/{}/{}/git/blobs/{}",
            gh.api(),
            gh.username,
            gh.repo,
            sha
        );
        let request = self
            .agent
            .get(&url)
            .set("Authorization", &format!("Bearer {}", gh.token))
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28");
        match request.call() {
            Ok(response) => {
                let payload = response
                    .into_json::<Value>()
                    .map_err(|err| format!("invalid blob JSON: {err}"))?;
                let content = payload
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .replace(['\n', '\r', ' '], "");
                BASE64
                    .decode(content)
                    .map_err(|err| format!("bad blob base64: {err}"))
            }
            Err(ureq::Error::Status(code, _)) => {
                self.set_status(format!("Sync failed ({code})"));
                Err(format!("blob HTTP {code}"))
            }
            Err(err) => {
                self.set_status("Offline — will retry");
                Err(format!("blob network error: {err}"))
            }
        }
    }

    fn github_put(
        &self,
        gh: &GithubConfig,
        path: &str,
        content: &Value,
        sha: Option<String>,
        message: &str,
    ) -> Result<(), String> {
        let mut body = Map::new();
        body.insert("message".into(), Value::String(message.into()));
        body.insert(
            "content".into(),
            Value::String(BASE64.encode(serde_json::to_vec_pretty(content).unwrap_or_default())),
        );
        if let Some(sha) = sha {
            body.insert("sha".into(), Value::String(sha));
        }
        if !gh.branch.trim().is_empty() {
            body.insert("branch".into(), Value::String(gh.branch.trim().to_string()));
        }
        match self
            .agent
            .put(&self.github_url(gh, path))
            .set("Authorization", &format!("Bearer {}", gh.token))
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28")
            .send_json(Value::Object(body))
        {
            Ok(_) => Ok(()),
            Err(ureq::Error::Status(code, _)) => {
                self.set_status(format!("Sync failed ({code})"));
                Err(format!("HTTP {code}"))
            }
            Err(err) => {
                self.set_status("Offline — will retry");
                Err(format!("network error: {err}"))
            }
        }
    }

    fn github_pull_sessions(&self, config: &Config) -> bool {
        let path = if config.github.path.trim().is_empty() {
            "sessions.json"
        } else {
            config.github.path.trim()
        };
        match self.github_fetch(&config.github, path) {
            Ok(remote) if !remote.missing => {
                let sessions = remote_sessions(&remote.value);
                if self.sessions.merge(sessions) {
                    info!("pulled remote sessions");
                }
                self.synced();
                true
            }
            Ok(_) => {
                self.synced();
                true
            }
            Err(err) => {
                warn!("session pull failed: {err}");
                false
            }
        }
    }

    fn github_push_sessions(&self, config: &Config) -> bool {
        let path = if config.github.path.trim().is_empty() {
            "sessions.json"
        } else {
            config.github.path.trim()
        };
        for attempt in 0..3 {
            let remote = match self.github_fetch(&config.github, path) {
                Ok(remote) => remote,
                Err(_) => return false,
            };
            let incoming = remote_sessions(&remote.value);
            self.sessions.merge(incoming.clone());
            if !self.sessions.conflicts().is_empty() {
                self.refresh_conflict_status();
                return true;
            }
            let local = self.sessions.records();
            if canonical(&local) == canonical(&incoming) {
                self.synced();
                return true;
            }
            let value = serde_json::to_value(&local).unwrap_or(Value::Null);
            match self.github_put(
                &config.github,
                path,
                &value,
                remote.sha,
                &format!(
                    "GameHours: update sessions ({})",
                    chrono::Local::now().format("%Y-%m-%d %H:%M")
                ),
            ) {
                Ok(()) => {
                    self.synced();
                    return true;
                }
                Err(_) if attempt < 2 => {
                    thread::sleep(Duration::from_millis(400 * (attempt + 1) as u64));
                }
                Err(_) => return false,
            }
        }
        false
    }

    // ------------------------------------------------------------- Cloud
    fn cloud_endpoint(&self, config: &Config) -> String {
        format!(
            "{}/api/sessions",
            config.cloud.api_url.trim().trim_end_matches('/')
        )
    }

    fn cloud_pull(&self, config: &Config) -> bool {
        match self
            .agent
            .get(&self.cloud_endpoint(config))
            .set("Authorization", &format!("Bearer {}", config.cloud.token))
            .call()
        {
            Ok(response) => {
                let payload = response.into_json::<Value>().unwrap_or(Value::Null);
                let sessions = remote_sessions(payload.get("sessions").unwrap_or(&Value::Null));
                if self.sessions.merge(sessions) {
                    info!("pulled cloud sessions");
                }
                self.synced();
                true
            }
            Err(ureq::Error::Status(code, _)) => {
                self.set_status(format!("Sync failed ({code})"));
                false
            }
            Err(err) => {
                self.set_status("Offline — will retry");
                warn!("cloud pull failed: {err}");
                false
            }
        }
    }

    fn cloud_push(&self, config: &Config) -> bool {
        let local = self.sessions.records();
        let body = json!({ "sessions": local });
        match self
            .agent
            .post(&self.cloud_endpoint(config))
            .set("Authorization", &format!("Bearer {}", config.cloud.token))
            .send_json(body)
        {
            Ok(response) => {
                let payload = response.into_json::<Value>().unwrap_or(Value::Null);
                let sessions = remote_sessions(payload.get("sessions").unwrap_or(&Value::Null));
                self.sessions.merge(sessions);
                self.synced();
                true
            }
            Err(ureq::Error::Status(code, _)) => {
                self.set_status(format!("Sync failed ({code})"));
                false
            }
            Err(err) => {
                self.set_status("Offline — will retry");
                warn!("cloud push failed: {err}");
                false
            }
        }
    }

    fn folder_path(&self, config: &Config) -> std::path::PathBuf {
        std::path::PathBuf::from(config.sync_folder.trim()).join("sessions.json")
    }

    fn folder_pull(&self, config: &Config) -> bool {
        let path = self.folder_path(config);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                self.set_status("Folder sync: no remote sessions yet");
                return true;
            }
            Err(err) => {
                self.set_status(format!(
                    "Folder sync failed: cannot read sessions.json ({err})"
                ));
                warn!("folder pull failed: {err}");
                return false;
            }
        };
        let value: Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(err) => {
                self.set_status("Folder sync failed: sessions.json is not valid JSON");
                warn!("folder pull failed: sessions.json is not valid JSON: {err}");
                return false;
            }
        };
        if self.sessions.merge(remote_sessions(&value)) {
            info!("pulled folder sessions");
        }
        self.synced();
        true
    }

    fn folder_push(&self, config: &Config) -> bool {
        let path = self.folder_path(config);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        // Merge first so two devices do not clobber each other. A remote file
        // that cannot be read is not replaced with the local list.
        if !self.folder_pull(config) {
            return false;
        }
        if !self.sessions.conflicts().is_empty() {
            self.refresh_conflict_status();
            return true;
        }
        let local = self.sessions.records();
        let value = serde_json::to_value(&local).unwrap_or(Value::Null);
        let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| "[]".into()) + "\n";
        match crate::store::write_atomic(&path, &text) {
            Ok(()) => {
                self.synced();
                true
            }
            Err(err) => {
                self.set_status(format!("Folder sync failed: {err}"));
                false
            }
        }
    }
}

struct RemoteFile {
    value: Value,
    sha: Option<String>,
    missing: bool,
}

fn remote_sessions(value: &Value) -> Vec<Session> {
    let Some(parsed) = crate::store::parse_sessions(value) else {
        return Vec::new();
    };
    crate::store::report_dropped(
        "the remote session list",
        0,
        parsed.bad_json,
        parsed.bad_dates,
    );
    parsed.sessions
}

fn encode_path(path: &str) -> String {
    let mut out = String::new();
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn run_worker(worker: Worker, rx: Receiver<Request>) {
    let mut dirty = false;
    loop {
        if dirty {
            match rx.recv_timeout(Duration::from_secs(60)) {
                Ok(Request::Push) => {
                    dirty = !worker.push();
                }
                Ok(Request::SyncNow(ack)) => {
                    worker.pull();
                    dirty = !worker.push();
                    let _ = ack.send(());
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    dirty = !worker.push();
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(Request::Push) => {
                    dirty = !worker.push();
                }
                Ok(Request::SyncNow(ack)) => {
                    worker.pull();
                    dirty = !worker.push();
                    let _ = ack.send(());
                }
                Err(_) => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::store::SessionStore;

    #[test]
    fn a_bad_folder_json_is_reported_and_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("gh-bad-folder-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        std::fs::write(dir.join("sessions.json"), "{not json").expect("bad json");
        let config = Arc::new(Mutex::new(Config {
            sync_mode: "folder".into(),
            sync_folder: dir.to_string_lossy().to_string(),
            ..Config::default()
        }));
        let worker = Worker {
            sessions: Arc::new(SessionStore::load(dir.join("local.json"))),
            config,
            status: Arc::new(Mutex::new(String::new())),
            agent: ureq::AgentBuilder::new().build(),
        };
        assert!(!worker.folder_pull(&worker.config()));
        assert!(
            worker.status().contains("not valid JSON"),
            "{}",
            worker.status()
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("sessions.json")).expect("remote file"),
            "{not json",
            "a bad remote file must not be replaced"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_unconfigured_push_says_so() {
        let dir = std::env::temp_dir().join(format!("gh-unconfigured-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let worker = Worker {
            sessions: Arc::new(SessionStore::load(dir.join("local.json"))),
            config: Arc::new(Mutex::new(Config {
                sync_mode: "github".into(),
                ..Config::default()
            })),
            status: Arc::new(Mutex::new(String::new())),
            agent: ureq::AgentBuilder::new().build(),
        };
        assert!(!worker.push(), "a push that did not run is not a success");
        assert!(
            worker.status().contains("Not configured"),
            "{}",
            worker.status()
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn folder_sync_round_trip() {
        let dir = std::env::temp_dir().join(format!("gh-folder-sync-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let config = Arc::new(Mutex::new(Config {
            sync_mode: "folder".into(),
            sync_folder: dir.to_string_lossy().to_string(),
            ..Config::default()
        }));
        let sessions = Arc::new(SessionStore::load(dir.join("local.json")));
        let worker = Worker {
            sessions: sessions.clone(),
            config: config.clone(),
            status: Arc::new(Mutex::new(String::new())),
            agent: ureq::AgentBuilder::new().build(),
        };
        sessions
            .add_session(Session {
                id: "s1".into(),
                game: "Game".into(),
                start: "2026-01-01T00:00:00Z".into(),
                end: "2026-01-01T01:00:00Z".into(),
                duration: 3600,
                deleted: false,
                extra: Map::new(),
            })
            .expect("save");
        assert!(worker.folder_push(&worker.config()));
        assert!(dir.join("sessions.json").exists());

        let other = Arc::new(SessionStore::load(dir.join("other.json")));
        let worker2 = Worker {
            sessions: other.clone(),
            config,
            status: Arc::new(Mutex::new(String::new())),
            agent: ureq::AgentBuilder::new().build(),
        };
        assert!(worker2.folder_pull(&worker2.config()));
        assert_eq!(other.records().len(), 1);
        assert_eq!(other.records()[0].game, "Game");
        let _ = std::fs::remove_dir_all(dir);
    }
}
