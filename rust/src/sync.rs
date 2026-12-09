use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use log::{info, warn};
use serde_json::{json, Map, Value};

use crate::config::{Config, GithubConfig};
use crate::library::{canonical_data, LibraryData, LibraryStore};
use crate::store::{canonical_records, Session, SessionStore};

const USER_AGENT: &str = "GameHours/2.0 (+rust)";

pub enum Request {
    Push,
    SyncNow(Sender<()>),
    Stop,
}

#[derive(Clone)]
pub struct SyncHandle {
    tx: Sender<Request>,
    status: Arc<Mutex<String>>,
    enabled: bool,
}

impl SyncHandle {
    pub fn start(
        sessions: Arc<SessionStore>,
        library: Arc<LibraryStore>,
        config: Arc<Mutex<Config>>,
    ) -> Self {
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
                library,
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
        Self { tx, status, enabled }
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

    pub fn flush(&self, timeout: Duration) -> bool {
        if !self.enabled {
            return true;
        }
        let (ack_tx, ack_rx) = mpsc::channel();
        if self.tx.send(Request::SyncNow(ack_tx)).is_err() {
            return false;
        }
        ack_rx.recv_timeout(timeout).is_ok()
    }
}

struct Worker {
    sessions: Arc<SessionStore>,
    library: Arc<LibraryStore>,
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
        } else {
            config.github.configured()
        }
    }

    fn set_status(&self, text: impl Into<String>) {
        if let Ok(mut guard) = self.status.lock() {
            *guard = text.into();
        }
    }

    fn synced(&self) {
        self.set_status(format!("Synced {}", chrono::Local::now().format("%H:%M")));
    }

    fn pull(&self) -> bool {
        let config = self.config();
        if config.sync_mode.eq_ignore_ascii_case("cloud") {
            self.cloud_pull(&config)
        } else {
            self.github_pull_sessions(&config) && self.github_pull_library(&config)
        }
    }

    fn push(&self) -> bool {
        let config = self.config();
        if !self.configured() {
            self.set_status("Not configured");
            return true;
        }
        if config.sync_mode.eq_ignore_ascii_case("cloud") {
            self.cloud_push(&config)
        } else {
            self.github_push_sessions(&config) && self.github_push_library(&config)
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
                let content = payload
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .replace(['\n', '\r', ' '], "");
                let bytes = BASE64
                    .decode(content)
                    .map_err(|err| format!("bad base64: {err}"))?;
                let value = if bytes.is_empty() {
                    Value::Null
                } else {
                    serde_json::from_slice::<Value>(&bytes)
                        .map_err(|err| format!("remote file is not JSON: {err}"))?
                };
                Ok(RemoteFile {
                    value,
                    sha: payload
                        .get("sha")
                        .and_then(Value::as_str)
                        .map(ToString::to_string),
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
                let sessions = parse_sessions(&remote.value);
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

    fn github_pull_library(&self, config: &Config) -> bool {
        let path = if config.github.library_path.trim().is_empty() {
            "library.json"
        } else {
            config.github.library_path.trim()
        };
        match self.github_fetch(&config.github, path) {
            Ok(remote) if !remote.missing => {
                let data = parse_library(&remote.value);
                if self.library.merge(data) {
                    info!("pulled remote shelf");
                }
                true
            }
            Ok(_) => true,
            Err(err) => {
                warn!("shelf pull failed: {err}");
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
            let remote_sessions = parse_sessions(&remote.value);
            self.sessions.merge(remote_sessions.clone());
            let local = self.sessions.records();
            if canonical_records(&local) == canonical_records(&remote_sessions) {
                self.synced();
                return true;
            }
            let value = serde_json::to_value(&local).unwrap_or(Value::Null);
            match self.github_put(
                &config.github,
                path,
                &value,
                remote.sha,
                &format!("GameHours: update sessions ({})", chrono::Local::now().format("%Y-%m-%d %H:%M")),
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

    fn github_push_library(&self, config: &Config) -> bool {
        let path = if config.github.library_path.trim().is_empty() {
            "library.json"
        } else {
            config.github.library_path.trim()
        };
        for attempt in 0..3 {
            let remote = match self.github_fetch(&config.github, path) {
                Ok(remote) => remote,
                Err(_) => return false,
            };
            let remote_data = parse_library(&remote.value);
            self.library.merge(remote_data.clone());
            let local = self.library.payload();
            if self.library.canonical() == canonical_data(&remote_data) {
                return true;
            }
            let value = serde_json::to_value(&local).unwrap_or(Value::Null);
            match self.github_put(
                &config.github,
                path,
                &value,
                remote.sha,
                &format!("GameHours: update shelf ({})", chrono::Local::now().format("%Y-%m-%d %H:%M")),
            ) {
                Ok(()) => return true,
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
                let sessions = parse_sessions(payload.get("sessions").unwrap_or(&Value::Null));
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
                let sessions = parse_sessions(payload.get("sessions").unwrap_or(&Value::Null));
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
}

struct RemoteFile {
    value: Value,
    sha: Option<String>,
    missing: bool,
}

fn parse_sessions(value: &Value) -> Vec<Session> {
    let items = if let Some(items) = value.as_array() {
        items.clone()
    } else if let Some(items) = value.get("sessions").and_then(Value::as_array) {
        items.clone()
    } else {
        Vec::new()
    };
    items
        .into_iter()
        .filter_map(|item| serde_json::from_value::<Session>(item).ok())
        .filter_map(Session::normalize)
        .collect()
}

fn parse_library(value: &Value) -> LibraryData {
    if value.is_array() {
        let games = value
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .cloned()
                    .filter_map(|item| serde_json::from_value::<crate::library::Game>(item).ok())
                    .collect()
            })
            .unwrap_or_default();
        return LibraryData {
            games,
            ..LibraryData::default()
        };
    }
    serde_json::from_value::<LibraryData>(value.clone()).unwrap_or_default()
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
                Ok(Request::Stop) => {
                    worker.push();
                    break;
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
                Ok(Request::Stop) => break,
                Err(_) => break,
            }
        }
    }
}
