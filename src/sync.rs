use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use log::{info, warn};
use serde_json::{json, Map, Value};

use crate::config::{Config, GithubConfig};
use crate::store::{canonical_records, Session, SessionStore};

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
        Self::start_with_spawn(sessions, config, |job| {
            thread::Builder::new().name("sync".into()).spawn(job)
        })
    }

    fn start_with_spawn<F>(
        sessions: Arc<SessionStore>,
        config: Arc<Mutex<Config>>,
        spawn: F,
    ) -> Self
    where
        F: FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<thread::JoinHandle<()>>,
    {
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
            let job: Box<dyn FnOnce() + Send> = Box::new(move || run_worker(worker, rx));
            if let Err(err) = spawn(job) {
                warn!("sync worker did not start: {err}");
                if let Ok(mut guard) = status.lock() {
                    *guard = format!("Sync unavailable: could not start the sync worker ({err})");
                }
                return Self {
                    tx,
                    status,
                    enabled: false,
                };
            }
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
            self.set_status("Not configured");
            return true;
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

    fn refuse_corrupt(&self, err: &str) -> bool {
        let message = format!("Sync refused: {err}");
        warn!("{message}");
        self.set_status(message);
        false
    }

    fn github_pull_sessions(&self, config: &Config) -> bool {
        let path = if config.github.path.trim().is_empty() {
            "sessions.json"
        } else {
            config.github.path.trim()
        };
        match self.github_fetch(&config.github, path) {
            Ok(remote) if !remote.missing => {
                let sessions = match parse_remote_sessions(&remote.value) {
                    Ok(sessions) => sessions,
                    Err(err) => return self.refuse_corrupt(&err),
                };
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
                if err.contains("not JSON") || err.contains("base64") {
                    self.refuse_corrupt(&err);
                } else {
                    warn!("session pull failed: {err}");
                }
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
                Err(err) => {
                    if err.contains("not JSON") || err.contains("base64") {
                        self.refuse_corrupt(&err);
                    } else {
                        warn!("session push failed: {err}");
                    }
                    return false;
                }
            };
            let remote_sessions = if remote.missing {
                Vec::new()
            } else {
                match parse_remote_sessions(&remote.value) {
                    Ok(sessions) => sessions,
                    Err(err) => return self.refuse_corrupt(&err),
                }
            };
            let remote_sessions = visible_to_sync(remote_sessions, config);
            self.sessions.merge(remote_sessions.clone());
            if !self.sessions.conflicts().is_empty() {
                self.refresh_conflict_status();
                return true;
            }
            let local = visible_to_sync(self.sessions.records(), config);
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
                let sessions = visible_to_sync(
                    parse_sessions(payload.get("sessions").unwrap_or(&Value::Null)),
                    config,
                );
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
        let local = visible_to_sync(self.sessions.records(), config);
        let body = json!({ "sessions": local });
        match self
            .agent
            .post(&self.cloud_endpoint(config))
            .set("Authorization", &format!("Bearer {}", config.cloud.token))
            .send_json(body)
        {
            Ok(response) => {
                let payload = response.into_json::<Value>().unwrap_or(Value::Null);
                let sessions = visible_to_sync(
                    parse_sessions(payload.get("sessions").unwrap_or(&Value::Null)),
                    config,
                );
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

    fn folder_remote(&self, config: &Config) -> Result<Option<Vec<Session>>, String> {
        let path = self.folder_path(config);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(format!("could not read sessions.json: {err}")),
        };
        let value: Value = serde_json::from_str(&text)
            .map_err(|err| format!("remote sessions.json is not valid JSON: {err}"))?;
        parse_remote_sessions(&value).map(Some)
    }

    fn folder_pull(&self, config: &Config) -> bool {
        match self.folder_remote(config) {
            Ok(Some(sessions)) => {
                if self.sessions.merge(visible_to_sync(sessions, config)) {
                    info!("pulled folder sessions");
                }
                self.synced();
                true
            }
            Ok(None) => true,
            Err(err) => self.refuse_corrupt(&err),
        }
    }

    fn folder_push(&self, config: &Config) -> bool {
        let path = self.folder_path(config);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        // Read and merge first so two devices do not clobber each other. A
        // damaged remote file is left untouched and nothing is pushed over it.
        let remote_sessions = match self.folder_remote(config) {
            Ok(Some(sessions)) => sessions,
            Ok(None) => Vec::new(),
            Err(err) => return self.refuse_corrupt(&err),
        };
        let remote_sessions = visible_to_sync(remote_sessions, config);
        if self.sessions.merge(remote_sessions) {
            info!("pulled folder sessions before push");
        }
        if !self.sessions.conflicts().is_empty() {
            self.refresh_conflict_status();
            return true;
        }
        let local = visible_to_sync(self.sessions.records(), config);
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

/// Per-game private mode is excluded from every remote/push payload in both
/// directions, so private hours and last-played times never leave this PC.
fn visible_to_sync(records: Vec<Session>, config: &Config) -> Vec<Session> {
    records
        .into_iter()
        .filter(|session| !config.is_game_private(&session.game))
        .collect()
}

struct RemoteFile {
    value: Value,
    sha: Option<String>,
    missing: bool,
}

/// Strict parser for sync files. A damaged file must stop the sync, not turn
/// into an empty list that the next push overwrites.
fn parse_remote_sessions(value: &Value) -> Result<Vec<Session>, String> {
    let items = value
        .as_array()
        .or_else(|| value.get("sessions").and_then(Value::as_array));
    let Some(items) = items else {
        return Err("remote sessions.json has no session list".into());
    };
    let mut sessions = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let session: Session = serde_json::from_value(item.clone())
            .map_err(|err| format!("remote session {} is invalid: {err}", index + 1))?;
        let session = Session::normalize(session)
            .ok_or_else(|| format!("remote session {} has invalid start or end", index + 1))?;
        sessions.push(session);
    }
    Ok(sessions)
}

fn parse_sessions(value: &Value) -> Vec<Session> {
    let items = if let Some(items) = value.as_array() {
        items.clone()
    } else if let Some(items) = value.get("sessions").and_then(Value::as_array) {
        items.clone()
    } else {
        Vec::new()
    };
    let total = items.len();
    let sessions = items
        .into_iter()
        .filter_map(|item| serde_json::from_value::<Session>(item).ok())
        .filter_map(Session::normalize)
        .collect::<Vec<_>>();
    if sessions.len() < total {
        log::warn!(
            "ignored {} invalid remote session(s)",
            total - sessions.len()
        );
    }
    sessions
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
    use crate::config::{CloudConfig, Config, GithubConfig};
    use crate::store::SessionStore;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    struct RecordedRequest {
        method: String,
        path: String,
        headers: String,
        body: Vec<u8>,
    }

    impl RecordedRequest {
        fn header(&self, name: &str) -> String {
            let wanted = name.to_lowercase();
            self.headers
                .lines()
                .find_map(|line| {
                    let (key, value) = line.split_once(':')?;
                    if key.trim().to_lowercase() == wanted {
                        Some(value.trim().to_string())
                    } else {
                        None
                    }
                })
                .unwrap_or_default()
        }
    }

    fn read_http_request(stream: &mut std::net::TcpStream) -> RecordedRequest {
        let mut data = Vec::new();
        let mut buf = [0u8; 4096];
        let mut header_end = None;
        let mut content_len = 0usize;
        loop {
            let read = stream.read(&mut buf).unwrap_or(0);
            if read == 0 {
                break;
            }
            data.extend_from_slice(&buf[..read]);
            if header_end.is_none() {
                if let Some(pos) = data.windows(4).position(|window| window == b"\r\n\r\n") {
                    header_end = Some(pos + 4);
                    let headers = String::from_utf8_lossy(&data[..pos]).to_lowercase();
                    for line in headers.lines() {
                        if let Some(value) = line.strip_prefix("content-length:") {
                            content_len = value.trim().parse().unwrap_or(0);
                        }
                    }
                }
            }
            if let Some(end) = header_end {
                if data.len() >= end + content_len {
                    break;
                }
            }
        }
        let end = header_end.unwrap_or(data.len());
        let head = String::from_utf8_lossy(&data[..end]).to_string();
        let (first_line, headers) = head.split_once("\r\n").unwrap_or(("", ""));
        let mut parts = first_line.split_whitespace();
        RecordedRequest {
            method: parts.next().unwrap_or_default().to_string(),
            path: parts.next().unwrap_or_default().to_string(),
            headers: headers.to_string(),
            body: data[end..].to_vec(),
        }
    }

    /// Local HTTP server that answers a fixed list of requests in order and
    /// keeps each request for the test to check.
    fn scripted_server(
        responses: Vec<(u16, String)>,
    ) -> (String, thread::JoinHandle<Vec<RecordedRequest>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.set_nonblocking(true).expect("nonblocking");
        let addr = listener.local_addr().expect("addr");
        let handle = thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            let mut requests = Vec::new();
            while requests.len() < responses.len() && std::time::Instant::now() < deadline {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                        let request = read_http_request(&mut stream);
                        let (status, body) = &responses[requests.len()];
                        let response = format!(
                            "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(response.as_bytes());
                        let _ = stream.flush();
                        requests.push(request);
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
            requests
        });
        (format!("http://{addr}"), handle)
    }

    fn test_session(id: &str, game: &str) -> Session {
        Session {
            id: id.into(),
            game: game.into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        }
    }

    fn test_worker(sessions: Arc<SessionStore>, config: Arc<Mutex<Config>>) -> Worker {
        Worker {
            sessions,
            config,
            status: Arc::new(Mutex::new(String::new())),
            agent: ureq::AgentBuilder::new().build(),
        }
    }

    fn github_config(api_url: String) -> Arc<Mutex<Config>> {
        Arc::new(Mutex::new(Config {
            sync_mode: "github".into(),
            github: GithubConfig {
                username: "owner".into(),
                repo: "repo".into(),
                branch: "main".into(),
                path: "sessions.json".into(),
                token: "gh-token".into(),
                api_url,
                ..GithubConfig::default()
            },
            ..Config::default()
        }))
    }

    fn cloud_config(api_url: String) -> Arc<Mutex<Config>> {
        Arc::new(Mutex::new(Config {
            sync_mode: "cloud".into(),
            cloud: CloudConfig {
                api_url,
                token: "cloud-token".into(),
                ..CloudConfig::default()
            },
            ..Config::default()
        }))
    }

    #[test]
    fn private_games_are_kept_out_of_sync_payloads_in_both_directions() {
        let mut config = Config::default();
        config.set_game_private("Secret Game", true);
        let public = Session {
            id: "pub".into(),
            game: "Hades II".into(),
            start: "2026-12-27T10:00:00Z".into(),
            end: "2026-12-27T11:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: serde_json::Map::new(),
        };
        let secret = Session {
            id: "sec".into(),
            game: "Secret Game".into(),
            ..public.clone()
        };
        let visible = visible_to_sync(vec![public.clone(), secret], &config);
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].game, "Hades II");
        config.set_game_private("Secret Game", false);
        assert_eq!(visible_to_sync(vec![public], &config).len(), 1);
    }

    #[test]
    fn failed_sync_thread_start_shows_error_and_disables_sync() {
        let dir = std::env::temp_dir().join(format!("gh-sync-fail-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let config = Arc::new(Mutex::new(Config {
            sync_mode: "folder".into(),
            sync_folder: dir.to_string_lossy().to_string(),
            ..Config::default()
        }));
        let sessions = Arc::new(SessionStore::load(dir.join("local.json")));
        let handle = SyncHandle::start_with_spawn(sessions, config, |_job| {
            Err(std::io::Error::other("no threads"))
        });
        assert!(!handle.enabled, "a failed worker must not look enabled");
        let status = handle.status();
        assert!(
            status.to_lowercase().contains("could not start"),
            "{status}"
        );
        assert!(status.to_lowercase().contains("unavailable"), "{status}");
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
        sessions.add_session(Session {
            id: "s1".into(),
            game: "Game".into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        });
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

    #[test]
    fn folder_sync_refuses_a_corrupt_remote_and_keeps_it() {
        let dir = std::env::temp_dir().join(format!("gh-corrupt-sync-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let remote = dir.join("sessions.json");
        let config = Arc::new(Mutex::new(Config {
            sync_mode: "folder".into(),
            sync_folder: dir.to_string_lossy().to_string(),
            ..Config::default()
        }));
        let sessions = Arc::new(SessionStore::load(dir.join("local.json")));
        sessions.add_session(Session {
            id: "s1".into(),
            game: "Game".into(),
            start: "2026-01-01T00:00:00Z".into(),
            end: "2026-01-01T01:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        });
        let status = Arc::new(Mutex::new(String::new()));
        let worker = Worker {
            sessions: sessions.clone(),
            config: config.clone(),
            status: status.clone(),
            agent: ureq::AgentBuilder::new().build(),
        };

        for corrupt in ["{ not json", r#"{"unexpected": true}"#] {
            std::fs::write(&remote, corrupt).expect("seed corrupt remote");
            assert!(!worker.folder_pull(&worker.config()));
            assert!(!worker.folder_push(&worker.config()));
            assert_eq!(std::fs::read_to_string(&remote).expect("remote"), corrupt);
            assert!(status.lock().unwrap().to_lowercase().contains("refused"));
            assert_eq!(sessions.records().len(), 1);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn remote_sessions_must_be_a_valid_list() {
        assert!(parse_remote_sessions(&json!([])).unwrap().is_empty());
        assert_eq!(
            parse_remote_sessions(&json!({ "sessions": [] }))
                .unwrap()
                .len(),
            0
        );
        assert!(parse_remote_sessions(&Value::Null).is_err());
        assert!(parse_remote_sessions(&json!({ "other": [] })).is_err());
        assert!(parse_remote_sessions(&json!([{ "id": "bad" }])).is_err());
    }

    #[test]
    fn github_sync_pushes_and_pulls_sessions() {
        let dir = std::env::temp_dir().join(format!("gh-github-sync-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let sessions = Arc::new(SessionStore::load(dir.join("local.json")));
        sessions.add_session(test_session("s1", "Game"));
        let (url, server) = scripted_server(vec![(404, "{}".into()), (200, "{}".into())]);
        let worker = test_worker(sessions, github_config(url));
        assert!(worker.github_push_sessions(&worker.config()));
        let requests = server.join().expect("server");
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].method, "GET");
        assert!(requests[0]
            .path
            .starts_with("/repos/owner/repo/contents/sessions.json"));
        assert!(requests[0].path.contains("ref=main"));
        assert_eq!(requests[0].header("authorization"), "Bearer gh-token");
        assert_eq!(requests[1].method, "PUT");
        assert!(requests[1]
            .path
            .starts_with("/repos/owner/repo/contents/sessions.json"));
        assert_eq!(requests[1].header("authorization"), "Bearer gh-token");
        let body: Value = serde_json::from_slice(&requests[1].body).expect("put body");
        assert_eq!(body["branch"], "main");
        assert!(body["message"]
            .as_str()
            .unwrap_or_default()
            .contains("GameHours"));
        let content = BASE64
            .decode(body["content"].as_str().expect("content"))
            .expect("base64 content");
        let sent: Vec<Session> = serde_json::from_slice(&content).expect("sent sessions");
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].id, "s1");
        assert!(worker.status.lock().unwrap().starts_with("Synced"));

        let remote = serde_json::to_vec(&vec![test_session("s2", "Remote Game")]).expect("json");
        let response = json!({
            "sha": "abc123",
            "encoding": "base64",
            "content": BASE64.encode(&remote),
        })
        .to_string();
        let (url, server) = scripted_server(vec![(200, response)]);
        let other = Arc::new(SessionStore::load(dir.join("other.json")));
        let worker = test_worker(other.clone(), github_config(url));
        assert!(worker.github_pull_sessions(&worker.config()));
        let requests = server.join().expect("server");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, "GET");
        assert_eq!(requests[0].header("authorization"), "Bearer gh-token");
        assert_eq!(other.records().len(), 1);
        assert_eq!(other.records()[0].game, "Remote Game");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn github_pull_uses_the_blob_api_for_a_large_file() {
        let dir = std::env::temp_dir().join(format!("gh-github-blob-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let remote = serde_json::to_vec(&vec![test_session("s3", "Big Game")]).expect("json");
        let response = json!({
            "sha": "blob123",
            "encoding": "none",
            "content": "",
        })
        .to_string();
        let blob = json!({ "content": BASE64.encode(&remote) }).to_string();
        let (url, server) = scripted_server(vec![(200, response), (200, blob)]);
        let sessions = Arc::new(SessionStore::load(dir.join("local.json")));
        let worker = test_worker(sessions.clone(), github_config(url));
        assert!(worker.github_pull_sessions(&worker.config()));
        let requests = server.join().expect("server");
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[1].path, "/repos/owner/repo/git/blobs/blob123");
        assert_eq!(sessions.records().len(), 1);
        assert_eq!(sessions.records()[0].game, "Big Game");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cloud_sync_pushes_and_pulls_sessions() {
        let dir = std::env::temp_dir().join(format!("gh-cloud-sync-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let sessions = Arc::new(SessionStore::load(dir.join("local.json")));
        sessions.add_session(test_session("s1", "Game"));
        let remote = vec![test_session("s2", "Remote Game")];
        let response = json!({ "sessions": remote }).to_string();
        let (url, server) = scripted_server(vec![(200, response)]);
        let worker = test_worker(sessions.clone(), cloud_config(url));
        assert!(worker.cloud_push(&worker.config()));
        let requests = server.join().expect("server");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, "POST");
        assert_eq!(requests[0].path, "/api/sessions");
        assert_eq!(requests[0].header("authorization"), "Bearer cloud-token");
        let body: Value = serde_json::from_slice(&requests[0].body).expect("push body");
        let sent = body["sessions"].as_array().expect("sessions array");
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["id"], "s1");
        assert!(worker.status.lock().unwrap().starts_with("Synced"));
        assert_eq!(sessions.records().len(), 2);

        let response = json!({ "sessions": [test_session("s3", "Cloud Game")] }).to_string();
        let (url, server) = scripted_server(vec![(200, response)]);
        let other = Arc::new(SessionStore::load(dir.join("other.json")));
        let worker = test_worker(other.clone(), cloud_config(url));
        assert!(worker.cloud_pull(&worker.config()));
        let requests = server.join().expect("server");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, "GET");
        assert_eq!(requests[0].path, "/api/sessions");
        assert_eq!(requests[0].header("authorization"), "Bearer cloud-token");
        assert_eq!(other.records().len(), 1);
        assert_eq!(other.records()[0].game, "Cloud Game");
        let _ = std::fs::remove_dir_all(dir);
    }
}
