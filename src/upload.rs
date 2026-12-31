//! Laptop upload for the Game Hours web dashboard.
//!
//! The first time the app runs on a machine it makes one random key and keeps
//! it in `identity.json` next to its data. Only the SHA-256 hash of that key
//! leaves the machine. The hash is made the same way as the web page does it
//! in `web/functions/api/summary.js`: trim, lower case, collapse whitespace to
//! one space, then SHA-256 as lower-case hex. Generated keys are plain ASCII,
//! so the web page's NFKC step changes nothing.
//!
//! Games and sessions go to `/api/upload` on the Game Hours site at app start
//! and when a session ends. Each session keeps its local id, so sending it
//! twice updates the same row. Sessions that could not be sent stay in
//! `upload_queue.json` on disk and are sent again at the next start.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::Duration;

use log::{info, warn};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::apprules::{dir_pattern, exe_name, path_pattern, AppRule};
use crate::config::{write_json, Config};
use crate::shared::{
    session_exe_key, session_exe_path, session_install_dir, session_store, Snapshot,
};
use crate::store::{write_atomic, Session, SessionStore};

const USER_AGENT: &str = "GameHours/2.0 (+rust)";
const DEFAULT_ENDPOINT: &str = "https://gamehours.pages.dev/api/upload";
const IDENTITY_FILE: &str = "identity.json";
const QUEUE_FILE: &str = "upload_queue.json";
const DELETED_GAMES_FILE: &str = "upload_deleted_games.json";
/// Stay well below the server limits (20,000 sessions and 5,000 deletes per
/// request), so a large history goes in several safe requests.
const MAX_SESSIONS_PER_REQUEST: usize = 2000;
const MAX_DELETES_PER_REQUEST: usize = 1000;
/// No 0, 1, i, l or o, so a key is easy to read from one screen and type on
/// a phone.
const KEY_ALPHABET: &[u8] = b"23456789abcdefghjkmnpqrstuvwxyz";
const KEY_GROUPS: usize = 4;
const KEY_GROUP_LEN: usize = 4;

/// The machine-local account: one random key and one device id per install.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Identity {
    pub key: String,
    pub device_id: String,
    pub device_name: String,
}

impl Identity {
    fn generate() -> Self {
        let mut pool: Vec<u8> = Vec::new();
        while pool.len() < KEY_GROUPS * KEY_GROUP_LEN {
            pool.extend_from_slice(&Uuid::new_v4().into_bytes());
        }
        let mut key = String::new();
        for (group, chunk) in pool.chunks(KEY_GROUP_LEN).take(KEY_GROUPS).enumerate() {
            if group > 0 {
                key.push('-');
            }
            for &byte in chunk {
                key.push(KEY_ALPHABET[byte as usize % KEY_ALPHABET.len()] as char);
            }
        }
        Self {
            key,
            device_id: Uuid::new_v4().to_string(),
            device_name: device_name(),
        }
    }

    /// A new key for this same install. The device id and name stay the same,
    /// so the account keeps its one device row after a web key reset.
    pub fn regenerated_key(&self) -> Self {
        let mut next = Self::generate();
        next.device_id = self.device_id.clone();
        next.device_name = self.device_name.clone();
        next
    }

    /// Load the key made on first run, or make it now. The bool is true only
    /// when this call made the key, which is when the window shows it once.
    /// A damaged file is kept as `identity.json.bak` before it is replaced,
    /// so the old key is never lost.
    pub fn load_or_create(path: &Path) -> (Self, bool) {
        let mut corrupt = false;
        if let Ok(text) = fs::read_to_string(path) {
            if let Ok(identity) = serde_json::from_str::<Identity>(&text) {
                if valid_identity(&identity) {
                    return (identity, false);
                }
            }
            corrupt = true;
        } else if path.exists() {
            corrupt = true;
        }
        if corrupt {
            let mut backup_name = path.as_os_str().to_os_string();
            backup_name.push(".bak");
            let backup = PathBuf::from(backup_name);
            match fs::copy(path, &backup) {
                Ok(_) => {
                    restrict_permissions(&backup);
                    warn!(
                        "{} could not be read; the old file is kept as {}",
                        path.display(),
                        backup.display()
                    );
                }
                Err(err) => warn!(
                    "{} could not be read and no backup was kept: {err}",
                    path.display()
                ),
            }
        }
        let identity = Identity::generate();
        if let Err(err) = write_json(path, &identity) {
            warn!("could not save {}: {err}", path.display());
        } else {
            restrict_permissions(path);
        }
        (identity, true)
    }
}

fn valid_identity(identity: &Identity) -> bool {
    let key = normalize_key(&identity.key);
    !key.is_empty() && key.len() <= 200 && Uuid::parse_str(&identity.device_id).is_ok()
}

fn device_name() -> String {
    let raw = sysinfo::System::host_name().unwrap_or_default();
    let clean = raw
        .trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(80)
        .collect::<String>();
    if clean.is_empty() {
        "This PC".into()
    } else {
        clean
    }
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) {}

/// The same normalisation as the web page: trim, lower case, and one space
/// between words.
pub fn normalize_key(raw: &str) -> String {
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// SHA-256 of the normalised key, lower-case hex.
pub fn hash_key(raw: &str) -> String {
    let key = normalize_key(raw);
    let mut hasher = Sha256::new();
    hasher.update(key.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn endpoint() -> String {
    std::env::var("GAMEHOURS_UPLOAD_URL")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_ENDPOINT.to_string())
}

/// Session ids that still have to reach the server. The list is written to
/// disk before any network call, so a closed app or a dead network never
/// loses a session.
struct Queue {
    path: PathBuf,
    ids: Vec<String>,
    /// Per-id version. A new edit bumps it, so an upload that was already in
    /// flight cannot remove the id when it finishes.
    versions: HashMap<String, u64>,
    next_version: u64,
}

impl Queue {
    fn load(path: PathBuf) -> Self {
        let ids = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
            .unwrap_or_default();
        let versions = ids.iter().map(|id| (id.clone(), 0)).collect();
        Self {
            path,
            ids,
            versions,
            next_version: 1,
        }
    }

    fn save(&self) {
        let text = serde_json::to_string_pretty(&self.ids).unwrap_or_else(|_| "[]".into()) + "\n";
        if let Err(err) = write_atomic(&self.path, &text) {
            warn!("could not save {}: {err}", self.path.display());
        }
    }

    /// Add a new id, or mark an id already in the queue as changed. Returns
    /// true whenever the id needs another upload.
    fn add(&mut self, id: &str) -> bool {
        if id.trim().is_empty() {
            return false;
        }
        if !self.ids.iter().any(|item| item == id) {
            self.ids.push(id.to_string());
        }
        let version = self.next_version;
        self.next_version = self.next_version.saturating_add(1);
        self.versions.insert(id.to_string(), version);
        true
    }

    fn snapshot(&self) -> Vec<(String, u64)> {
        self.ids
            .iter()
            .map(|id| (id.clone(), self.versions.get(id).copied().unwrap_or(0)))
            .collect()
    }

    /// Remove only the ids that did not change after the upload started.
    fn finish(&mut self, done: &[(String, u64)]) -> bool {
        let before = self.ids.len();
        let mut removed = HashSet::new();
        for (id, version) in done {
            if self.versions.get(id).copied().unwrap_or(0) == *version {
                removed.insert(id.clone());
            }
        }
        self.ids.retain(|id| !removed.contains(id));
        for id in &removed {
            self.versions.remove(id);
        }
        self.ids.len() != before
    }
}

/// Names of apps deleted from the library for good, waiting to reach the
/// server. Kept on disk so an offline delete is sent at the next start.
struct DeletedGames {
    path: PathBuf,
    names: Vec<String>,
}

impl DeletedGames {
    fn load(path: PathBuf) -> Self {
        let names = fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
            .unwrap_or_default();
        Self { path, names }
    }

    fn save(&self) {
        let text = serde_json::to_string_pretty(&self.names).unwrap_or_else(|_| "[]".into()) + "\n";
        if let Err(err) = write_atomic(&self.path, &text) {
            warn!("could not save {}: {err}", self.path.display());
        }
    }

    fn add(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        self.names.retain(|item| !item.eq_ignore_ascii_case(name));
        self.names.push(name.to_string());
        self.save();
        true
    }

    fn clear(&mut self) {
        if !self.names.is_empty() {
            self.names.clear();
            self.save();
        }
    }
}

enum Request {
    Flush,
    SyncNow(Sender<()>),
}

/// Handle used by the rest of the app. Cloning it gives the same queue.
#[derive(Clone)]
pub struct UploadHandle {
    tx: Option<Sender<Request>>,
    queue: Arc<Mutex<Queue>>,
    deleted_games: Arc<Mutex<DeletedGames>>,
    new_key: Arc<Mutex<Option<String>>>,
    identity: Arc<RwLock<Identity>>,
    identity_path: PathBuf,
}

impl UploadHandle {
    pub fn start(
        root: &Path,
        sessions: Arc<SessionStore>,
        config: Arc<Mutex<Config>>,
        revision: Arc<AtomicU64>,
        snapshot: Arc<Mutex<Snapshot>>,
    ) -> Self {
        let identity_path = root.join(IDENTITY_FILE);
        let (identity, created) = Identity::load_or_create(&identity_path);
        let created_key = created.then(|| identity.key.clone());
        let identity = Arc::new(RwLock::new(identity));
        let new_key = Arc::new(Mutex::new(created_key));
        let queue = Arc::new(Mutex::new(Queue::load(root.join(QUEUE_FILE))));
        let deleted_games = Arc::new(Mutex::new(DeletedGames::load(
            root.join(DELETED_GAMES_FILE),
        )));
        // Unit tests never call the real site. They drive `Worker` directly
        // against a local mock server.
        if cfg!(test) {
            return Self {
                tx: None,
                queue,
                deleted_games,
                new_key,
                identity,
                identity_path,
            };
        }
        let worker = Worker {
            root: root.to_path_buf(),
            sessions,
            config,
            revision,
            snapshot,
            identity: identity.clone(),
            queue: queue.clone(),
            deleted_games: deleted_games.clone(),
            endpoint: endpoint(),
            agent: ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(20))
                .user_agent(USER_AGENT)
                .build(),
        };
        let (tx, rx) = mpsc::channel();
        let started = thread::Builder::new()
            .name("upload".into())
            .spawn(move || run_worker(worker, rx))
            .is_ok();
        Self {
            tx: started.then_some(tx),
            queue,
            deleted_games,
            new_key,
            identity,
            identity_path,
        }
    }

    /// The public key hash used by the poster endpoint. The raw key never leaves.
    pub fn key_hash(&self) -> String {
        self.identity
            .read()
            .map(|identity| hash_key(&identity.key))
            .unwrap_or_default()
    }

    pub fn device_name(&self) -> String {
        self.identity
            .read()
            .map(|identity| identity.device_name.clone())
            .unwrap_or_default()
    }

    /// Copy of the current identity for a key reset request.
    pub fn identity_snapshot(&self) -> Option<Identity> {
        self.identity.read().ok().map(|identity| identity.clone())
    }

    /// Write an identity to disk before a reset request. It is not used by the
    /// worker until `adopt_identity` is called, and the caller restores the old
    /// file when the server rejects the reset.
    pub fn stage_identity(&self, next: &Identity) -> Result<(), String> {
        write_json(&self.identity_path, next).map_err(|err| err.to_string())?;
        restrict_permissions(&self.identity_path);
        Ok(())
    }

    /// Make a staged identity the live one used by uploads and the UI.
    pub fn adopt_identity(&self, next: Identity) {
        if let Ok(mut guard) = self.identity.write() {
            *guard = next;
        }
    }

    /// Send the whole history and current game metadata in the background.
    pub fn request_sync(&self) {
        if let Some(tx) = &self.tx {
            let (ack_tx, _ack_rx) = mpsc::channel();
            let _ = tx.send(Request::SyncNow(ack_tx));
        }
    }

    /// True while this run still has a key to show the person.
    pub fn has_new_key(&self) -> bool {
        self.new_key
            .lock()
            .map(|guard| guard.is_some())
            .unwrap_or(false)
    }

    /// The key made on this first run, returned once.
    pub fn take_new_key(&self) -> Option<String> {
        self.new_key.lock().ok().and_then(|mut guard| guard.take())
    }

    /// The account key for the web dashboard, kept local to this machine.
    pub fn key(&self) -> String {
        self.identity
            .read()
            .map(|identity| identity.key.clone())
            .unwrap_or_default()
    }

    /// Queue one session id on disk, then ask the worker to send it now.
    pub fn request_session(&self, id: &str) {
        if id.trim().is_empty() {
            return;
        }
        if let Ok(mut queue) = self.queue.lock() {
            if queue.add(id) {
                queue.save();
            }
        }
        if let Some(tx) = &self.tx {
            let _ = tx.send(Request::Flush);
        }
    }

    /// Send the per-app rules now (a mark, an undo or a delete).
    pub fn request_rules(&self) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(Request::Flush);
        }
    }

    /// Queue session ids that were removed locally in bulk (for example by a
    /// backup restore), so the next sync sends them as deletes.
    pub fn request_delete_ids(&self, ids: &[String]) {
        if let Ok(mut queue) = self.queue.lock() {
            let mut changed = false;
            for id in ids {
                if queue.add(id) {
                    changed = true;
                }
            }
            if changed {
                queue.save();
            }
        }
        if let Some(tx) = &self.tx {
            let _ = tx.send(Request::Flush);
        }
    }

    /// Queue a deleted app's session ids and name, then send them now. The
    /// server removes the game row, its sessions and its rules.
    pub fn request_app_delete(&self, name: &str, session_ids: &[String]) {
        if let Ok(mut queue) = self.queue.lock() {
            let mut changed = false;
            for id in session_ids {
                if queue.add(id) {
                    changed = true;
                }
            }
            if changed {
                queue.save();
            }
        }
        if let Ok(mut deleted) = self.deleted_games.lock() {
            deleted.add(name);
        }
        if let Some(tx) = &self.tx {
            let _ = tx.send(Request::Flush);
        }
    }

    /// Send everything once and wait for the worker to finish, up to `timeout`.
    pub fn flush(&self, timeout: Duration) -> bool {
        let Some(tx) = &self.tx else {
            return true;
        };
        let (ack_tx, ack_rx) = mpsc::channel();
        if tx.send(Request::SyncNow(ack_tx)).is_err() {
            return false;
        }
        ack_rx.recv_timeout(timeout).is_ok()
    }
}

struct Worker {
    root: PathBuf,
    sessions: Arc<SessionStore>,
    config: Arc<Mutex<Config>>,
    revision: Arc<AtomicU64>,
    snapshot: Arc<Mutex<Snapshot>>,
    identity: Arc<RwLock<Identity>>,
    queue: Arc<Mutex<Queue>>,
    deleted_games: Arc<Mutex<DeletedGames>>,
    endpoint: String,
    agent: ureq::Agent,
}

impl Worker {
    #[cfg(test)]
    fn enqueue(&self, id: &str) {
        if let Ok(mut queue) = self.queue.lock() {
            if queue.add(id) {
                queue.save();
            }
        }
    }

    fn queue_snapshot(&self) -> Vec<(String, u64)> {
        self.queue
            .lock()
            .map(|guard| guard.snapshot())
            .unwrap_or_default()
    }

    #[cfg(test)]
    fn queue_ids(&self) -> Vec<String> {
        self.queue_snapshot()
            .into_iter()
            .map(|(id, _)| id)
            .collect()
    }

    fn finish(&self, done: &[(String, u64)]) {
        if let Ok(mut queue) = self.queue.lock() {
            if queue.finish(done) {
                queue.save();
            }
        }
    }

    fn deleted_names(&self) -> Vec<String> {
        self.deleted_games
            .lock()
            .map(|guard| guard.names.clone())
            .unwrap_or_default()
    }

    fn clear_deleted_games(&self) {
        if let Ok(mut guard) = self.deleted_games.lock() {
            guard.clear();
        }
    }

    fn ignored_rules(&self) -> Vec<AppRule> {
        self.config
            .lock()
            .map(|guard| guard.ignored_apps.clone())
            .unwrap_or_default()
    }

    /// The same filters as `Shared::included_sessions()`.
    fn uploadable(&self, record: &Session) -> bool {
        if crate::nongames::is_non_game_title(&record.game) {
            return false;
        }
        let Ok(config) = self.config.lock() else {
            return true;
        };
        if config.is_hidden_title(&record.game) || config.is_game_private(&record.game) {
            return false;
        }
        if config.is_session_ignored(
            &record.game,
            &session_exe_path(record),
            &session_exe_key(record),
        ) {
            return false;
        }
        if config.is_app_removed(
            &record.game,
            &session_exe_path(record),
            &session_install_dir(record),
        ) {
            return false;
        }
        let store = session_store(record);
        !config
            .disabled_stores
            .iter()
            .any(|item| crate::stores::normalize(item) == store)
    }

    /// Game names that have hidden sessions and no visible session left.
    /// Names covered by an active "not a game" rule stay, because deleting a
    /// game row on the server also drops its rules.
    fn deleted_games_with(
        &self,
        excluded_names: &[String],
        live_names: &HashSet<String>,
    ) -> Vec<String> {
        let mut out = self.deleted_names();
        let rule_names = self
            .config
            .lock()
            .map(|config| {
                config
                    .ignored_apps
                    .iter()
                    .filter(|rule| !rule.deleted)
                    .map(|rule| crate::nongames::norm(&rule.name))
                    .collect::<HashSet<_>>()
            })
            .unwrap_or_default();
        for name in excluded_names {
            let clean = name.trim();
            if clean.is_empty() || live_names.contains(&clean.to_lowercase()) {
                continue;
            }
            if rule_names.contains(&crate::nongames::norm(clean)) {
                continue;
            }
            if out.iter().any(|item| item.eq_ignore_ascii_case(clean)) {
                continue;
            }
            out.push(clean.to_string());
        }
        out
    }

    /// App start: send every visible local session and game, so a session that
    /// missed an earlier upload is sent again. Local tombstones always go as
    /// deletes, so a delete that lost its queue entry still reaches the server.
    /// The final request also carries `fullSync` and `keepSessionIds`, so the
    /// server can remove sessions for this device that are no longer local.
    /// True when the live config asks local-only mode. A poisoned config lock
    /// fails closed so nothing leaves the PC.
    fn local_only(&self) -> bool {
        self.config
            .lock()
            .map(|config| config.local_only)
            .unwrap_or(true)
    }

    fn sync_all(&self) -> bool {
        if self.local_only() {
            info!("local-only mode: sync skipped, nothing sent");
            return true;
        }
        // Read the queue before the records. A delete that lands between these
        // two reads is then either in the snapshot or in the records, so it
        // cannot be cleared from the queue without being sent.
        let snapshot = self.queue_snapshot();
        let records = self.sessions.records();
        let mut live = Vec::new();
        let mut live_names = HashSet::new();
        let mut excluded_names = Vec::new();
        let mut deleted = Vec::new();
        for record in &records {
            if record.deleted {
                if !deleted.contains(&record.id) {
                    deleted.push(record.id.clone());
                }
                continue;
            }
            if self.uploadable(record) {
                live_names.insert(record.game.trim().to_lowercase());
                live.push(record.clone());
            } else {
                deleted.push(record.id.clone());
                excluded_names.push(record.game.clone());
            }
        }
        let keep_session_ids = live
            .iter()
            .map(|record| record.id.clone())
            .collect::<Vec<_>>();
        let live_ids = keep_session_ids.iter().cloned().collect::<HashSet<_>>();
        let queued = snapshot
            .iter()
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        for id in queued {
            if !live_ids.contains(&id) && !deleted.contains(&id) {
                deleted.push(id);
            }
        }
        let deleted_games = self.deleted_games_with(&excluded_names, &live_names);
        if self.send_with_keep(&live, &deleted, &deleted_games, Some(&keep_session_ids)) {
            self.finish(&snapshot);
            self.clear_deleted_games();
            true
        } else {
            false
        }
    }

    /// Send only what is waiting in the queue, used after a session ends or
    /// when a rule changes. Rules go along every time so account sync works
    /// even when no session is waiting.
    fn flush_pending(&self) -> bool {
        if self.local_only() {
            info!("local-only mode: pending upload skipped, nothing sent");
            return true;
        }
        let snapshot = self.queue_snapshot();
        let pending = snapshot
            .iter()
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>();
        let queued_deleted_games = self.deleted_names();
        let has_rules = !self.ignored_rules().is_empty();
        let records = self.sessions.records();
        let has_tombstones = records.iter().any(|record| record.deleted);
        if pending.is_empty() && queued_deleted_games.is_empty() && !has_rules && !has_tombstones {
            return true;
        }
        let by_id = records
            .iter()
            .map(|record| (record.id.as_str(), record))
            .collect::<HashMap<_, _>>();
        let mut live_names = HashSet::new();
        let mut excluded_names = Vec::new();
        let mut deleted = Vec::new();
        for record in &records {
            if record.deleted {
                if !deleted.contains(&record.id) {
                    deleted.push(record.id.clone());
                }
                continue;
            }
            if self.uploadable(record) {
                live_names.insert(record.game.trim().to_lowercase());
            } else {
                deleted.push(record.id.clone());
                excluded_names.push(record.game.clone());
            }
        }
        let mut live = Vec::new();
        for id in &pending {
            match by_id.get(id.as_str()) {
                Some(record) if !record.deleted && self.uploadable(record) => {
                    live.push((*record).clone())
                }
                _ => {
                    if !deleted.contains(id) {
                        deleted.push(id.clone());
                    }
                }
            }
        }
        let deleted_games = self.deleted_games_with(&excluded_names, &live_names);
        if self.send(&live, &deleted, &deleted_games) {
            self.finish(&snapshot);
            self.clear_deleted_games();
            true
        } else {
            false
        }
    }

    fn payload(
        &self,
        sessions: &[Session],
        deleted: &[String],
        deleted_games: &[String],
        keep_session_ids: Option<&[String]>,
    ) -> Value {
        let mut games: BTreeMap<String, (String, String, String, Option<String>, String)> =
            BTreeMap::new();
        let mut rows = Vec::with_capacity(sessions.len());
        let posters = crate::posters::PosterIndex::load(self.root.join("posters.json"));
        // The cover the app already resolved: a Steam app id from the library
        // or one saved by the title lookup in covers/titles.json.
        let steam_by_name = self
            .snapshot
            .lock()
            .map(|snapshot| snapshot.steam_appids.clone())
            .unwrap_or_default();
        let title_appids = crate::covers::load_index(&self.root);
        for record in sessions {
            let name = record.game.trim();
            if name.is_empty() {
                continue;
            }
            let source = session_store(record);
            let exe_path = session_exe_path(record);
            let install_dir = session_install_dir(record);
            let is_exe = exe_path.to_lowercase().ends_with(".exe");
            let exe = if is_exe {
                exe_name(&exe_path)
            } else {
                String::new()
            };
            let pattern = if is_exe {
                path_pattern(&exe_path)
            } else if !install_dir.is_empty() {
                dir_pattern(&install_dir)
            } else {
                String::new()
            };
            let resolved_appid = crate::covers::appid_for_record(record, &steam_by_name)
                .or_else(|| steam_by_name.get(&name.to_lowercase()).cloned())
                .or_else(|| match crate::covers::cached_title(&title_appids, name) {
                    crate::covers::CachedTitle::Found(appid) => Some(appid),
                    _ => None,
                });
            let slot = games.entry(name.to_string()).or_insert_with(|| {
                (
                    source.clone(),
                    String::new(),
                    String::new(),
                    None,
                    String::new(),
                )
            });
            if slot.1.is_empty() && !exe.is_empty() {
                slot.1 = exe;
            }
            if slot.2.is_empty() && !pattern.is_empty() {
                slot.2 = pattern;
            }
            if slot.3.is_none() {
                slot.3 = resolved_appid.filter(|appid| crate::covers::is_appid(appid));
            }
            if slot.4.is_empty() && is_exe {
                slot.4 = exe_path.clone();
            }
            let mut row = Map::new();
            row.insert("id".into(), json!(record.id));
            row.insert("game".into(), json!(name));
            row.insert("source".into(), json!(source));
            row.insert("startedAt".into(), json!(record.start));
            row.insert("endedAt".into(), json!(record.end));
            row.insert("seconds".into(), json!(record.duration.max(0)));
            // Always send both entry keys. Null and false clear an entry,
            // while an older client that omits the keys keeps the saved
            // values on the server.
            row.insert("rating".into(), json!(record.rating()));
            row.insert("finished".into(), json!(record.is_finished()));
            if let Some(active) = record.active_seconds() {
                row.insert("activeSeconds".into(), json!(active));
            }
            rows.push(Value::Object(row));
        }
        let game_rows = games
            .iter()
            .map(|(name, (source, exe, pattern, appid, exe_path))| {
                let mut row = Map::new();
                row.insert("name".into(), json!(name));
                row.insert("source".into(), json!(source));
                if let Some(icon_url) = crate::icons::icon_url_for_upload(
                    &self.root,
                    name,
                    Some(exe_path),
                    appid.as_deref(),
                ) {
                    row.insert("iconUrl".into(), json!(icon_url));
                }
                if !exe.is_empty() {
                    row.insert("exe".into(), json!(exe));
                }
                if !pattern.is_empty() {
                    row.insert("pathPattern".into(), json!(pattern));
                }
                let mut has_manual_poster = false;
                if let Some(choice) = posters.get(name) {
                    if !choice.poster_url.is_empty() {
                        has_manual_poster = true;
                        row.insert("posterUrl".into(), json!(choice.poster_url));
                    }
                    if !choice.artwork_url.is_empty() {
                        row.insert("artworkUrl".into(), json!(choice.artwork_url));
                    }
                    if let Some(igdb_id) = choice.igdb_id {
                        row.insert("igdbId".into(), json!(igdb_id));
                    }
                }
                if !has_manual_poster {
                    if let Some(id) = appid
                        .as_deref()
                        .filter(|appid| crate::covers::is_appid(appid))
                    {
                        if let Ok(number) = id.parse::<u64>() {
                            row.insert("steamAppId".into(), json!(number));
                            row.insert("posterUrl".into(), json!(crate::covers::poster_url(id)));
                        }
                    }
                }
                Value::Object(row)
            })
            .collect::<Vec<_>>();
        let rule_rows = self
            .ignored_rules()
            .iter()
            .map(|rule| {
                json!({
                    "exe": rule.exe,
                    "pathPattern": rule.path,
                    "name": rule.name,
                    "deleted": rule.deleted,
                    "updated": rule.updated,
                })
            })
            .collect::<Vec<_>>();
        let daily_goal_minutes = self
            .config
            .lock()
            .map(|config| config.daily_goal_minutes.min(1440))
            .unwrap_or(0);
        let identity = self
            .identity
            .read()
            .map(|identity| identity.clone())
            .unwrap_or_else(|_| Identity {
                key: String::new(),
                device_id: String::new(),
                device_name: String::new(),
            });
        let extras = crate::extras::Extras::load(&self.root.join("extras.json"));
        let private = |name: &str| {
            self.config
                .lock()
                .map(|config| config.is_game_private(name))
                .unwrap_or(true)
        };
        let shelves = extras
            .shelves
            .iter()
            .map(|shelf| {
                let mut shelf = shelf.clone();
                shelf.games.retain(|game| !private(game));
                shelf
            })
            .collect::<Vec<_>>();
        let mut tiers = extras.tiers.clone();
        tiers.unranked.retain(|game| !private(game));
        for row in &mut tiers.rows {
            row.games.retain(|game| !private(game));
        }
        let mut titles_by_key = BTreeMap::new();
        for name in games.keys() {
            titles_by_key.insert(name.trim().to_lowercase(), name.clone());
        }
        let detail_keys: std::collections::BTreeSet<String> = extras
            .backlog
            .keys()
            .chain(extras.game_reviews.keys())
            .cloned()
            .collect();
        let mut game_details = Vec::new();
        for key in detail_keys {
            let name = titles_by_key
                .get(&key)
                .cloned()
                .unwrap_or_else(|| key.clone());
            if private(&name) || private(&key) {
                continue;
            }
            let mut row = Map::new();
            row.insert("name".into(), json!(name));
            if let Some(plan) = extras.backlog.get(&key) {
                if !plan.status.trim().is_empty() {
                    row.insert("status".into(), json!(plan.status));
                }
                if let Some(date) = plan
                    .started_on
                    .as_deref()
                    .map(str::trim)
                    .filter(|date| !date.is_empty())
                {
                    row.insert("startedOn".into(), json!(date));
                }
                if let Some(date) = plan
                    .finished_on
                    .as_deref()
                    .map(str::trim)
                    .filter(|date| !date.is_empty())
                {
                    row.insert("finishedOn".into(), json!(date));
                }
            }
            if let Some(review) = extras.game_reviews.get(&key) {
                if review.half_stars > 0 {
                    row.insert("halfStars".into(), json!(review.half_stars.min(10)));
                }
                if !review.verdict.trim().is_empty() {
                    row.insert("verdict".into(), json!(review.verdict.trim()));
                }
                if !review.notes.trim().is_empty() {
                    row.insert("notes".into(), json!(review.notes.trim()));
                }
            }
            if row.len() > 1 {
                game_details.push(Value::Object(row));
            }
        }
        let mut out = json!({
            "keyHash": hash_key(&identity.key),
            "device": {
                "id": identity.device_id,
                "name": identity.device_name,
            },
            "dailyGoalMinutes": daily_goal_minutes,
            "games": game_rows,
            "sessions": rows,
            "deletedSessions": deleted,
            "deletedGames": deleted_games,
            "ignoredApps": rule_rows,
            "shelves": shelves,
            "tiers": tiers,
            "gameDetails": game_details,
        });
        if let (Some(ids), Some(map)) = (keep_session_ids, out.as_object_mut()) {
            map.insert("fullSync".into(), json!(true));
            map.insert("keepSessionIds".into(), json!(ids));
        }
        out
    }

    fn send(&self, sessions: &[Session], deleted: &[String], deleted_games: &[String]) -> bool {
        self.send_with_keep(sessions, deleted, deleted_games, None)
    }

    fn send_with_keep(
        &self,
        sessions: &[Session],
        deleted: &[String],
        deleted_games: &[String],
        keep_session_ids: Option<&[String]>,
    ) -> bool {
        let session_chunks = upload_chunks(sessions, MAX_SESSIONS_PER_REQUEST);
        let deleted_chunks = upload_chunks(deleted, MAX_DELETES_PER_REQUEST);
        let total = session_chunks.len().max(deleted_chunks.len());
        for index in 0..total {
            let session_part = session_chunks.get(index).copied().unwrap_or(&[]);
            let deleted_part = deleted_chunks.get(index).copied().unwrap_or(&[]);
            // Only the last chunk prunes; earlier chunks still have sessions
            // in flight. A failed earlier chunk skips the prune too.
            let keep = if index + 1 == total {
                keep_session_ids
            } else {
                None
            };
            if !self.send_chunk(session_part, deleted_part, deleted_games, keep) {
                return false;
            }
        }
        true
    }

    fn send_chunk(
        &self,
        sessions: &[Session],
        deleted: &[String],
        deleted_games: &[String],
        keep_session_ids: Option<&[String]>,
    ) -> bool {
        // Last gate before the real HTTP request. Even a direct call cannot
        // send in local-only mode.
        if self.local_only() {
            return false;
        }
        let payload = self.payload(sessions, deleted, deleted_games, keep_session_ids);
        match self
            .agent
            .post(&self.endpoint)
            .set("Accept", "application/json")
            .send_json(payload)
        {
            Ok(response) => {
                let body = response.into_string().unwrap_or_default();
                if let Ok(value) = serde_json::from_str::<Value>(&body) {
                    if let Some(rules) = value.get("ignoredApps").and_then(Value::as_array) {
                        let remote = rules
                            .iter()
                            .filter_map(|item| serde_json::from_value::<AppRule>(item.clone()).ok())
                            .collect::<Vec<_>>();
                        let changed = self
                            .config
                            .lock()
                            .map(|mut config| {
                                let changed = config.merge_ignored_apps(&remote);
                                if changed {
                                    let path = self.root.join("config.json");
                                    if let Err(err) = config.save(&path) {
                                        warn!("could not save synced app rules: {err}");
                                    }
                                }
                                changed
                            })
                            .unwrap_or(false);
                        if changed {
                            self.revision.fetch_add(1, Ordering::SeqCst);
                        }
                    }
                    // The account's username and leaderboard opt-in follow the
                    // account. Copy them from each upload answer so every
                    // device shows the same state and turning it off hides
                    // the account on this device too.
                    if let Some(account) = value.get("account") {
                        if let Ok(state) = crate::leaderboard::parse_account_state(account) {
                            let changed = self
                                .config
                                .lock()
                                .map(|mut config| {
                                    if crate::leaderboard::apply_account_state(&mut config, &state)
                                    {
                                        let path = self.root.join("config.json");
                                        if let Err(err) = config.save(&path) {
                                            warn!("could not save synced account settings: {err}");
                                        }
                                        true
                                    } else {
                                        false
                                    }
                                })
                                .unwrap_or(false);
                            if changed {
                                self.revision.fetch_add(1, Ordering::SeqCst);
                            }
                        }
                    }
                }
                info!(
                    "upload ok: {} session(s), {} delete(s), {} deleted game(s)",
                    sessions.len(),
                    deleted.len(),
                    deleted_games.len()
                );
                true
            }
            Err(ureq::Error::Status(code, _)) => {
                warn!("upload failed (HTTP {code}); session(s) stay in the queue");
                false
            }
            Err(err) => {
                warn!("upload offline; session(s) stay in the queue: {err}");
                false
            }
        }
    }
}

fn upload_chunks<T>(items: &[T], size: usize) -> Vec<&[T]> {
    if items.is_empty() {
        return vec![&[]];
    }
    items.chunks(size).collect()
}

fn run_worker(worker: Worker, rx: Receiver<Request>) {
    worker.sync_all();
    while let Ok(request) = rx.recv() {
        match request {
            Request::Flush => {
                worker.flush_pending();
            }
            Request::SyncNow(ack) => {
                worker.sync_all();
                let _ = ack.send(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Map;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gh-upload-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn record(id: &str, game: &str) -> Session {
        Session {
            id: id.into(),
            game: game.into(),
            start: "2026-12-15T10:00:00Z".into(),
            end: "2026-12-15T11:00:00Z".into(),
            duration: 3600,
            deleted: false,
            extra: Map::new(),
        }
    }

    fn sync_config() -> Config {
        Config {
            local_only: false,
            ..Config::default()
        }
    }

    fn worker(dir: &Path, sessions: Arc<SessionStore>, endpoint: String) -> Worker {
        let (identity, _) = Identity::load_or_create(&dir.join(IDENTITY_FILE));
        let queue = Arc::new(Mutex::new(Queue::load(dir.join(QUEUE_FILE))));
        let deleted_games = Arc::new(Mutex::new(DeletedGames::load(dir.join(DELETED_GAMES_FILE))));
        Worker {
            root: dir.to_path_buf(),
            sessions,
            config: Arc::new(Mutex::new(sync_config())),
            revision: Arc::new(AtomicU64::new(1)),
            snapshot: Arc::new(Mutex::new(Snapshot::default())),
            identity: Arc::new(RwLock::new(identity)),
            queue,
            deleted_games,
            endpoint,
            agent: ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(5))
                .user_agent(USER_AGENT)
                .build(),
        }
    }

    fn read_request(stream: &mut std::net::TcpStream) -> Vec<u8> {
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
        data
    }

    fn write_response(stream: &mut std::net::TcpStream, status: u16, body: &str) {
        let response = format!(
            "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
    }

    /// One-shot HTTP server. Returns its URL and a handle that gives the raw
    /// request (headers and body) once the app has sent it.
    fn mock_server(status: u16, body: &'static str) -> (String, thread::JoinHandle<Vec<u8>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("timeout");
            let data = read_request(&mut stream);
            write_response(&mut stream, status, body);
            data
        });
        (format!("http://{addr}/api/upload"), handle)
    }

    /// HTTP server that answers several requests in order and keeps each raw
    /// request for the test to inspect.
    fn mock_server_many(
        count: usize,
        status: u16,
        body: &'static str,
    ) -> (String, thread::JoinHandle<Vec<Vec<u8>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let handle = thread::spawn(move || {
            let mut requests = Vec::new();
            for _ in 0..count {
                let (mut stream, _) = listener.accept().expect("accept");
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .expect("timeout");
                requests.push(read_request(&mut stream));
                write_response(&mut stream, status, body);
            }
            requests
        });
        (format!("http://{addr}/api/upload"), handle)
    }

    /// HTTP server that pauses after reading the request, so a test can edit a
    /// session while the first upload is still in flight.
    fn delayed_mock_server(
        status: u16,
        body: &'static str,
    ) -> (
        String,
        Receiver<()>,
        Sender<()>,
        thread::JoinHandle<Vec<u8>>,
    ) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let (seen_tx, seen_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("timeout");
            let data = read_request(&mut stream);
            let _ = seen_tx.send(());
            let _ = release_rx.recv_timeout(Duration::from_secs(5));
            write_response(&mut stream, status, body);
            data
        });
        (
            format!("http://{addr}/api/upload"),
            seen_rx,
            release_tx,
            handle,
        )
    }

    fn sent_payload(raw: Vec<u8>) -> (String, Value) {
        let text = String::from_utf8_lossy(&raw).to_string();
        let body = text
            .split_once("\r\n\r\n")
            .map(|(_, body)| body.to_string())
            .unwrap_or_default();
        let value: Value = serde_json::from_str(&body).expect("json body");
        (text, value)
    }

    #[test]
    fn payload_carries_game_details_and_skips_private_titles() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        sessions.add_session(record("s1", "Hades II"));
        let mut extras = crate::extras::Extras::default();
        let today = chrono::NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        extras.set_backlog_status("Hades II", "playing", today);
        extras.set_game_review("Hades II", 7, "Worth it", "Great finish");
        extras.set_backlog_status("Secret Game", "completed", today);
        extras.set_game_review("Secret Game", 10, "Perfect", "Hidden");
        extras.save(&dir.join("extras.json")).expect("save extras");
        let mut config = sync_config();
        config.private_games.push("Secret Game".into());
        let w = worker(&dir, sessions, "http://127.0.0.1:1/api/upload".into());
        *w.config.lock().unwrap() = config;
        let payload = w.payload(&w.sessions.records(), &[], &[], None);
        let details = payload["gameDetails"].as_array().unwrap();
        assert_eq!(details.len(), 1, "private game details are never uploaded");
        assert_eq!(details[0]["name"], "Hades II");
        assert_eq!(details[0]["status"], "playing");
        assert_eq!(details[0]["startedOn"], "2026-12-20");
        assert_eq!(details[0]["halfStars"], 7);
        assert!(!payload.to_string().contains("Secret Game"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn payload_carries_shelves_and_tiers_from_extras() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        let mut extras = crate::extras::Extras::default();
        let shelf = extras.create_shelf("Favourites").unwrap();
        extras.add_to_shelf(&shelf, "Hades II").unwrap();
        extras.tiers.assign("Celeste", "s");
        extras.save(&dir.join("extras.json")).expect("save extras");
        let w = worker(&dir, sessions, "http://127.0.0.1:1/api/upload".into());
        let payload = w.payload(&[], &[], &[], None);
        assert_eq!(payload["shelves"][0]["name"], "Favourites");
        assert_eq!(payload["shelves"][0]["games"][0], "Hades II");
        assert_eq!(payload["tiers"]["rows"][0]["label"], "S");
        assert_eq!(payload["tiers"]["rows"][0]["games"][0], "Celeste");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn entered_unplayed_prices_stay_local_and_are_not_uploaded() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        let mut extras = crate::extras::Extras::default();
        assert!(extras.set_game_price("Celeste", Some(19.99)));
        extras.save(&dir.join("extras.json")).expect("save extras");
        let w = worker(&dir, sessions, "http://127.0.0.1:1/api/upload".into());
        let payload = w.payload(&[], &[], &[], None);
        let text = payload.to_string();
        assert!(!text.contains("19.99"), "{text}");
        assert!(!text.contains("game_prices"), "{text}");
        assert!(!text.contains("Celeste"), "{text}");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn payload_fields_match_the_upload_transparency_panel() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        let mut saved = record("s1", "Hades II");
        saved.extra.insert("rating".into(), json!(4));
        saved.extra.insert("finished".into(), json!(true));
        saved.extra.insert("activeSeconds".into(), json!(1200));
        saved
            .extra
            .insert("notes".into(), json!("private local note"));
        sessions.add_session(saved);
        let mut config = sync_config();
        config.ignored_apps.push(crate::apprules::AppRule::new(
            "Chat App",
            r"C:\Users\Parth\Chat\chat.exe",
            "",
        ));
        let mut extras = crate::extras::Extras::default();
        extras.set_backlog_status(
            "Hades II",
            "completed",
            chrono::NaiveDate::from_ymd_opt(2026, 12, 20).unwrap(),
        );
        extras.set_game_review("Hades II", 9, "Great bosses", "Finish the epilogue");
        extras.save(&dir.join("extras.json")).expect("save extras");
        let w = worker(&dir, sessions, "http://127.0.0.1:1/api/upload".into());
        *w.config.lock().unwrap() = config;
        let payload = w.payload(
            &w.sessions.records(),
            &["gone".into()],
            &["Old Game".into()],
            Some(&["s1".into()]),
        );
        let top: Vec<&str> = payload
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        for key in &top {
            assert!(
                crate::transparency::TOP_LEVEL_FIELDS.contains(key),
                "undocumented upload field {key}"
            );
        }
        for key in crate::transparency::TOP_LEVEL_FIELDS {
            assert!(top.contains(key), "documented upload field {key} missing");
        }
        let device = payload["device"].as_object().unwrap();
        assert!(device
            .keys()
            .all(|key| crate::transparency::DEVICE_FIELDS.contains(&key.as_str())));
        let session = payload["sessions"][0].as_object().unwrap();
        assert!(session
            .keys()
            .all(|key| crate::transparency::SESSION_FIELDS.contains(&key.as_str())));
        let game = payload["games"][0].as_object().unwrap();
        assert!(game
            .keys()
            .all(|key| crate::transparency::GAME_FIELDS.contains(&key.as_str())));
        let rule = payload["ignoredApps"][0].as_object().unwrap();
        assert!(rule
            .keys()
            .all(|key| crate::transparency::RULE_FIELDS.contains(&key.as_str())));
        let detail = payload["gameDetails"][0].as_object().unwrap();
        assert!(detail
            .keys()
            .all(|key| crate::transparency::GAME_DETAIL_FIELDS.contains(&key.as_str())));
        assert_eq!(detail["name"], "Hades II");
        assert_eq!(detail["status"], "completed");
        assert_eq!(detail["startedOn"], "2026-12-20");
        assert_eq!(detail["finishedOn"], "2026-12-20");
        assert_eq!(detail["halfStars"], 9);
        assert_eq!(detail["verdict"], "Great bosses");
        assert_eq!(detail["notes"], "Finish the epilogue");
        let text = payload.to_string();
        assert!(
            !text.contains("private local note"),
            "session notes must stay local"
        );
        assert!(text.contains("keyHash") && !text.contains("secret"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn key_hash_matches_the_web_page() {
        // Vector made with the same normalise + SHA-256 steps as summary.js.
        assert_eq!(normalize_key("  Lime   Otter-42\t"), "lime otter-42");
        assert_eq!(
            hash_key("  Lime   Otter-42\t"),
            "1099566b41de34de4e986f95dfbfd2951792baec19c7f657cc5e2c6afa1f23db"
        );
        assert_eq!(
            hash_key("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let hash = hash_key("ABCD-efgh-jkmn-pqrs");
        assert_eq!(hash.len(), 64);
        assert!(hash
            .chars()
            .all(|ch| ch.is_ascii_hexdigit() && !ch.is_uppercase()));
    }

    #[test]
    fn first_run_makes_one_key_and_shows_it_once() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        let config = Arc::new(Mutex::new(Config::default()));
        let revision = Arc::new(AtomicU64::new(1));
        let snapshot = Arc::new(Mutex::new(Snapshot::default()));
        let first = UploadHandle::start(
            &dir,
            sessions.clone(),
            config.clone(),
            revision.clone(),
            snapshot.clone(),
        );
        assert!(first.has_new_key());
        let key = first.take_new_key().expect("key on first run");
        assert_eq!(first.key(), key);
        assert_eq!(key.len(), 19);
        assert_eq!(key.matches('-').count(), 3);
        assert!(key
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-'));
        assert!(!first.has_new_key());
        assert!(first.take_new_key().is_none());

        let (saved, created) = Identity::load_or_create(&dir.join(IDENTITY_FILE));
        assert!(!created);
        assert_eq!(saved.key, key);
        assert!(Uuid::parse_str(&saved.device_id).is_ok());

        let second = UploadHandle::start(&dir, sessions, config, revision, snapshot);
        assert!(!second.has_new_key());
        assert!(second.take_new_key().is_none());
        let (again, created) = Identity::load_or_create(&dir.join(IDENTITY_FILE));
        assert!(!created);
        assert_eq!(again, saved);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_regenerated_key_keeps_the_device_and_is_not_live_until_adopted() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        let config = Arc::new(Mutex::new(Config::default()));
        let handle = UploadHandle::start(
            &dir,
            sessions,
            config,
            Arc::new(AtomicU64::new(1)),
            Arc::new(Mutex::new(Snapshot::default())),
        );
        let old = handle.identity_snapshot().expect("identity");
        let next = old.regenerated_key();
        assert_ne!(next.key, old.key);
        assert_eq!(next.device_id, old.device_id);
        assert_eq!(next.device_name, old.device_name);
        assert!(valid_identity(&next));

        handle.stage_identity(&next).expect("stage new key");
        assert_eq!(handle.key(), old.key, "staged key is not live yet");
        let saved: Identity =
            serde_json::from_str(&fs::read_to_string(dir.join(IDENTITY_FILE)).unwrap())
                .expect("saved identity");
        assert_eq!(saved, next);

        handle.adopt_identity(next.clone());
        assert_eq!(handle.key(), next.key);
        assert_eq!(handle.key_hash(), hash_key(&next.key));
        assert_eq!(handle.device_name(), old.device_name);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_identity_is_backed_up_before_a_new_key_is_made() {
        let dir = temp_dir();
        let path = dir.join(IDENTITY_FILE);
        fs::write(&path, "{not valid json").expect("write corrupt file");
        let (identity, created) = Identity::load_or_create(&path);
        assert!(created);
        let backup = dir.join("identity.json.bak");
        assert_eq!(
            fs::read_to_string(&backup).expect("backup file"),
            "{not valid json"
        );
        let (saved, created_again) = Identity::load_or_create(&path);
        assert!(!created_again);
        assert_eq!(saved, identity);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn offline_session_stays_queued_and_is_sent_at_next_start() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        sessions.add_session(record("s1", "Hollow Knight"));

        // First run with no network (port 1 refuses every connection).
        let offline = worker(
            &dir,
            sessions.clone(),
            "http://127.0.0.1:1/api/upload".into(),
        );
        offline.enqueue("s1");
        assert!(!offline.flush_pending());
        let queue = Queue::load(dir.join(QUEUE_FILE));
        assert_eq!(queue.ids, vec!["s1".to_string()]);

        // Next start: the app is online and sends the whole history.
        let (url, handle) = mock_server(200, r#"{"ok":true}"#);
        let online = worker(&dir, sessions.clone(), url);
        assert!(online.sync_all());
        let raw = handle.join().expect("mock server");
        let (text, payload) = sent_payload(raw);
        let (identity, _) = Identity::load_or_create(&dir.join(IDENTITY_FILE));
        assert!(!text.contains(&identity.key), "raw key must stay home");
        assert_eq!(payload["keyHash"], json!(hash_key(&identity.key)));
        assert_eq!(payload["device"]["id"], json!(identity.device_id));
        assert_eq!(payload["device"]["name"], json!(identity.device_name));
        assert_eq!(
            payload["games"],
            json!([{ "name": "Hollow Knight", "source": "Other" }])
        );
        assert_eq!(payload["sessions"].as_array().map(Vec::len), Some(1));
        assert_eq!(payload["sessions"][0]["id"], "s1");
        assert_eq!(payload["sessions"][0]["game"], "Hollow Knight");
        assert_eq!(payload["sessions"][0]["startedAt"], "2026-12-15T10:00:00Z");
        assert_eq!(payload["sessions"][0]["endedAt"], "2026-12-15T11:00:00Z");
        assert_eq!(payload["sessions"][0]["seconds"], 3600);
        assert_eq!(payload["deletedSessions"], json!([]));
        assert_eq!(payload["dailyGoalMinutes"], 0);
        assert!(Queue::load(dir.join(QUEUE_FILE)).ids.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_custom_daily_goal_is_sent_with_the_upload() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        sessions.add_session(record("s1", "Hollow Knight"));
        let (url, handle) = mock_server(200, r#"{"ok":true}"#);
        let sender = worker(&dir, sessions.clone(), url);
        sender.config.lock().expect("config").daily_goal_minutes = 95;
        assert!(sender.sync_all());
        let (_, payload) = sent_payload(handle.join().expect("mock server"));
        assert_eq!(payload["dailyGoalMinutes"], 95);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn session_end_sends_only_the_new_session() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        sessions.add_session(record("old", "Old Game"));
        let (url, handle) = mock_server(200, r#"{"ok":true}"#);
        let sender = worker(&dir, sessions.clone(), url);
        sessions.add_session(record("new", "New Game"));
        sender.enqueue("new");
        assert!(!sender.queue_ids().contains(&"old".to_string()));
        assert!(sender.flush_pending());
        let (_, payload) = sent_payload(handle.join().expect("mock server"));
        assert_eq!(payload["sessions"].as_array().map(Vec::len), Some(1));
        assert_eq!(payload["sessions"][0]["id"], "new");
        assert_eq!(
            payload["games"],
            json!([{ "name": "New Game", "source": "Other" }])
        );
        assert!(Queue::load(dir.join(QUEUE_FILE)).ids.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn deleted_session_is_removed_from_the_server() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        sessions.add_session(record("gone", "Old Game"));
        assert!(sessions.delete_session("gone"));
        let (url, handle) = mock_server(200, r#"{"ok":true}"#);
        let worker = worker(&dir, sessions.clone(), url);
        worker.enqueue("gone");
        assert!(worker.flush_pending());
        let (_, payload) = sent_payload(handle.join().expect("mock server"));
        assert_eq!(payload["sessions"], json!([]));
        assert_eq!(payload["games"], json!([]));
        assert_eq!(payload["deletedSessions"], json!(["gone"]));
        assert!(Queue::load(dir.join(QUEUE_FILE)).ids.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn restored_session_is_sent_live_again_after_a_delete() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        let mut saved = record("undo", "Hades II");
        saved.extra.insert("rating".into(), json!(4));
        sessions.add_session(saved);
        assert!(sessions.delete_session("undo"));

        // First the delete reaches the server.
        let (url, handle) = mock_server(200, r#"{"ok":true}"#);
        let first = worker(&dir, sessions.clone(), url);
        first.enqueue("undo");
        assert!(first.flush_pending());
        let (_, deleted_payload) = sent_payload(handle.join().expect("mock server"));
        assert_eq!(deleted_payload["sessions"], json!([]));
        assert_eq!(deleted_payload["deletedSessions"], json!(["undo"]));

        // Undo restores the same id with its fields, so the next upload puts
        // the session back and does not leave a tombstone.
        assert!(sessions.restore_session("undo"));
        let (url, handle) = mock_server(200, r#"{"ok":true}"#);
        let second = worker(&dir, sessions.clone(), url);
        second.enqueue("undo");
        assert!(second.flush_pending());
        let (_, restored_payload) = sent_payload(handle.join().expect("mock server"));
        assert_eq!(
            restored_payload["sessions"].as_array().map(Vec::len),
            Some(1)
        );
        assert_eq!(restored_payload["sessions"][0]["id"], "undo");
        assert_eq!(restored_payload["sessions"][0]["game"], "Hades II");
        assert_eq!(restored_payload["deletedSessions"], json!([]));

        // A delete and undo before the flush still sends only the live row.
        assert!(sessions.delete_session("undo"));
        assert!(sessions.restore_session("undo"));
        let (url, handle) = mock_server(200, r#"{"ok":true}"#);
        let third = worker(&dir, sessions.clone(), url);
        third.enqueue("undo");
        assert!(third.flush_pending());
        let (_, payload) = sent_payload(handle.join().expect("mock server"));
        assert_eq!(payload["sessions"].as_array().map(Vec::len), Some(1));
        assert_eq!(payload["deletedSessions"], json!([]));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn delete_then_full_sync_removes_the_session_without_a_queue_entry() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        sessions.add_session(record("keep", "Elden Ring"));
        sessions.add_session(record("gone", "Counter-Strike 2"));

        // First sync uploads both live sessions and marks the request as full.
        let (url, handle) = mock_server(200, r#"{"ok":true}"#);
        let first = worker(&dir, sessions.clone(), url);
        assert!(first.sync_all());
        let (_, first_payload) = sent_payload(handle.join().expect("mock server"));
        assert_eq!(first_payload["sessions"].as_array().map(Vec::len), Some(2));
        assert_eq!(first_payload["deletedSessions"], json!([]));
        assert_eq!(first_payload["fullSync"], json!(true));
        let keep: HashSet<String> = first_payload["keepSessionIds"]
            .as_array()
            .expect("keepSessionIds")
            .iter()
            .map(|value| value.as_str().unwrap_or_default().to_string())
            .collect();
        assert_eq!(keep.len(), 2);
        assert!(keep.contains("keep"));
        assert!(keep.contains("gone"));

        // Delete locally, then simulate a full sync with an empty queue (for
        // example after a queue file was lost). The tombstone still goes as a
        // delete, and the keep list no longer names it.
        assert!(sessions.delete_session("gone"));
        assert!(Queue::load(dir.join(QUEUE_FILE)).ids.is_empty());
        let (url, handle) = mock_server(200, r#"{"ok":true}"#);
        let second = worker(&dir, sessions.clone(), url);
        assert!(second.sync_all());
        let (_, payload) = sent_payload(handle.join().expect("mock server"));
        assert_eq!(payload["sessions"].as_array().map(Vec::len), Some(1));
        assert_eq!(payload["sessions"][0]["id"], "keep");
        assert_eq!(payload["deletedSessions"], json!(["gone"]));
        assert_eq!(payload["fullSync"], json!(true));
        assert_eq!(payload["keepSessionIds"], json!(["keep"]));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn flush_sends_local_tombstones_even_when_the_queue_is_empty() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        sessions.add_session(record("gone", "Old Game"));
        assert!(sessions.delete_session("gone"));
        let (url, handle) = mock_server(200, r#"{"ok":true}"#);
        let sender = worker(&dir, sessions.clone(), url);
        assert!(sender.flush_pending());
        let (_, payload) = sent_payload(handle.join().expect("mock server"));
        assert_eq!(payload["sessions"], json!([]));
        assert_eq!(payload["deletedSessions"], json!(["gone"]));
        assert_eq!(payload.get("fullSync"), None, "only a full sync prunes");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn queued_delete_ids_for_missing_sessions_are_saved_for_the_next_sync() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        let config = Arc::new(Mutex::new(Config::default()));
        let handle = UploadHandle::start(
            &dir,
            sessions,
            config,
            Arc::new(AtomicU64::new(1)),
            Arc::new(Mutex::new(Snapshot::default())),
        );
        handle.request_delete_ids(&["removed-a".into(), "removed-b".into()]);
        let ids = handle.queue.lock().expect("queue").ids.clone();
        assert_eq!(ids, vec!["removed-a".to_string(), "removed-b".to_string()]);
        assert_eq!(
            Queue::load(dir.join(QUEUE_FILE)).ids,
            vec!["removed-a".to_string(), "removed-b".to_string()]
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn rules_are_sent_and_remote_rules_are_merged_and_saved() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        let response = r#"{"ok":true,"ignoredApps":[{"exe":"vlc.exe","pathPattern":"*\\program files\\videolan\\vlc\\vlc.exe","name":"VLC","deleted":false,"updated":50}]}"#;
        let (url, handle) = mock_server(200, response);
        let worker = worker(&dir, sessions.clone(), url);
        worker.config.lock().expect("config").set_app_ignored(
            AppRule::new(
                "Discord",
                r"C:\Users\A\AppData\Local\Discord\app-1.0.9\Discord.exe",
                "",
            ),
            true,
        );
        assert!(worker.flush_pending());
        let (_, payload) = sent_payload(handle.join().expect("mock server"));
        assert_eq!(payload["ignoredApps"].as_array().map(Vec::len), Some(1));
        assert_eq!(payload["ignoredApps"][0]["exe"], "discord.exe");
        assert_eq!(
            payload["ignoredApps"][0]["pathPattern"],
            r"*\users\*\appdata\local\discord\app-*\discord.exe"
        );
        let saved = Config::load(&dir.join("config.json"));
        assert!(saved.is_app_ignored("VLC", "", ""));
        assert!(saved.is_app_ignored(
            "Discord",
            r"E:\Users\B\AppData\Local\Discord\app-2.0\Discord.exe",
            ""
        ));
        assert!(worker
            .config
            .lock()
            .expect("config")
            .is_app_ignored("VLC", "", ""));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn game_metadata_and_deleted_games_are_sent() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        let mut saved = record("s1", "Hollow Knight");
        saved.extra.insert(
            "exePath".into(),
            json!(r"C:\Games\Hollow Knight\hollow_knight.exe"),
        );
        sessions.add_session(saved);
        let (url, handle) = mock_server(200, r#"{"ok":true}"#);
        let worker = worker(&dir, sessions.clone(), url);
        worker.enqueue("s1");
        worker
            .deleted_games
            .lock()
            .expect("queue")
            .add("Hollow Knight");
        assert!(worker.flush_pending());
        let (_, payload) = sent_payload(handle.join().expect("mock server"));
        assert_eq!(payload["deletedGames"], json!(["Hollow Knight"]));
        assert_eq!(payload["games"][0]["exe"], "hollow_knight.exe");
        assert_eq!(
            payload["games"][0]["pathPattern"],
            r"*\games\hollow knight\hollow_knight.exe"
        );
        assert!(DeletedGames::load(dir.join(DELETED_GAMES_FILE))
            .names
            .is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn resolved_covers_are_sent_with_each_game() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        let mut ets = record("ets", "Euro Truck Simulator 2 Latest");
        ets.extra.insert(
            "exePath".into(),
            json!(r"C:\Games\Renamed ETS Folder\eurotrucks2.exe"),
        );
        sessions.add_session(ets);
        let mut elden = record("elden", "Elden Ring");
        elden.extra.insert(
            "exePath".into(),
            json!(r"C:\Games\Renamed Folder\eldenring.exe"),
        );
        sessions.add_session(elden);
        sessions.add_session(record("cs", "Counter-Strike 2"));
        sessions.add_session(record("test", "GameHours 2.7.0 Test"));
        sessions.add_session(record("mystery", "Mystery Game"));
        sessions.add_session(record("hades", "Hades II"));

        // One cover came from the app's saved title lookup, the others from
        // the Steam library snapshot. The manual choice must win over both.
        fs::create_dir_all(dir.join("covers")).expect("covers dir");
        fs::write(
            crate::covers::index_path(&dir),
            r#"{"euro truck simulator 2 latest":"227300"}"#,
        )
        .expect("title index");
        fs::write(
            dir.join("posters.json"),
            json!({
                "hades ii": {
                    "name": "Hades II",
                    "igdb_id": 99,
                    "poster_url": "data:image/jpeg;base64,AAAA",
                    "artwork_url": "https://images.igdb.com/x.jpg"
                }
            })
            .to_string(),
        )
        .expect("posters.json");

        let (url, handle) = mock_server(200, r#"{"ok":true}"#);
        let worker = worker(&dir, sessions, url);
        {
            let mut snapshot = worker.snapshot.lock().expect("snapshot");
            snapshot
                .steam_appids
                .insert("elden ring".into(), "1245620".into());
            snapshot
                .steam_appids
                .insert("counter-strike 2".into(), "730".into());
            snapshot.steam_appids.insert("hades ii".into(), "1".into());
        }
        assert!(worker.sync_all());
        let (_, payload) = sent_payload(handle.join().expect("mock server"));
        let games = payload["games"].as_array().expect("games");
        let game = |name: &str| {
            games
                .iter()
                .find(|row| row["name"] == name)
                .unwrap_or_else(|| panic!("missing game {name}"))
        };

        let ets = game("Euro Truck Simulator 2 Latest");
        assert_eq!(ets["steamAppId"], json!(227300));
        assert_eq!(
            ets["posterUrl"],
            json!("https://cdn.cloudflare.steamstatic.com/steam/apps/227300/library_600x900.jpg")
        );
        assert_eq!(
            ets["iconUrl"],
            json!("https://cdn.cloudflare.steamstatic.com/steam/apps/227300/capsule_231x87.jpg")
        );

        let elden = game("Elden Ring");
        assert_eq!(elden["steamAppId"], json!(1245620));
        assert_eq!(
            elden["posterUrl"],
            json!("https://cdn.cloudflare.steamstatic.com/steam/apps/1245620/library_600x900.jpg")
        );

        let cs = game("Counter-Strike 2");
        assert_eq!(cs["steamAppId"], json!(730));
        assert_eq!(
            cs["posterUrl"],
            json!("https://cdn.cloudflare.steamstatic.com/steam/apps/730/library_600x900.jpg")
        );
        assert_eq!(
            cs["iconUrl"],
            json!("https://cdn.cloudflare.steamstatic.com/steam/apps/730/capsule_231x87.jpg")
        );

        let hades = game("Hades II");
        assert_eq!(hades["posterUrl"], json!("data:image/jpeg;base64,AAAA"));
        assert_eq!(hades["igdbId"], json!(99));
        assert!(hades.get("steamAppId").is_none(), "manual cover wins");

        for name in ["GameHours 2.7.0 Test", "Mystery Game"] {
            let row = game(name);
            assert!(row.get("posterUrl").is_none(), "{name} has no cover");
            assert!(row.get("steamAppId").is_none(), "{name} has no app id");
            assert!(row.get("iconUrl").is_none(), "{name} has no icon");
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn an_edit_during_upload_is_queued_again() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        sessions.add_session(record("s1", "Old Name"));
        let (url, seen, release, server) = delayed_mock_server(200, r#"{"ok":true}"#);
        let sender = worker(&dir, sessions.clone(), url);
        sender.enqueue("s1");
        let queue = sender.queue.clone();
        let sessions_for_edit = sessions.clone();
        let flush = thread::spawn(move || sender.flush_pending());
        seen.recv_timeout(Duration::from_secs(5))
            .expect("server saw the first upload");

        // Edit and requeue the same id while its first upload is in flight.
        assert!(sessions_for_edit.update_session("s1", Some("New Name".into()), None, None));
        {
            let mut queue = queue.lock().expect("queue");
            assert!(queue.add("s1"));
            queue.save();
        }
        release.send(()).expect("release server");
        assert!(flush.join().expect("flush thread"));
        let (_, first) = sent_payload(server.join().expect("first server"));
        assert_eq!(first["sessions"][0]["game"], "Old Name");
        assert_eq!(
            Queue::load(dir.join(QUEUE_FILE)).ids,
            vec!["s1".to_string()],
            "the edited id must stay queued after the first upload finishes"
        );

        let (url, second_server) = mock_server(200, r#"{"ok":true}"#);
        let sender = worker(&dir, sessions.clone(), url);
        assert!(sender.flush_pending());
        let (_, second) = sent_payload(second_server.join().expect("second server"));
        assert_eq!(second["sessions"][0]["game"], "New Name");
        assert!(Queue::load(dir.join(QUEUE_FILE)).ids.is_empty());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn upload_reply_carries_account_state_and_settings_follow_it() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        sessions.add_session(record("s1", "Hades II"));
        let (url, server) = mock_server(
            200,
            r#"{"ok":true,"account":{"username":"Parth_7","displayName":"Parth_7","leaderboardOptIn":true}}"#,
        );
        let sender = worker(&dir, sessions, url);
        assert!(sender.send(&[record("s1", "Hades II")], &[], &[]));
        let _ = server.join().expect("server");
        {
            let config = sender.config.lock().expect("config");
            assert_eq!(config.leaderboard_username, "Parth_7");
            assert_eq!(config.leaderboard_display_name, "Parth_7");
            assert!(config.leaderboard_opt_in);
        }
        assert_eq!(sender.revision.load(Ordering::SeqCst), 2);

        // Another device turns the opt-in off. The next upload answer hides
        // the account on this device too.
        let (url, server) = mock_server(
            200,
            r#"{"ok":true,"account":{"username":"Parth_7","displayName":"Parth_7","leaderboardOptIn":false}}"#,
        );
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        let sender = worker(&dir, sessions, url);
        {
            let mut config = sender.config.lock().expect("config");
            config.leaderboard_opt_in = true;
            config.leaderboard_username = "Parth_7".into();
            config.leaderboard_display_name = "Parth_7".into();
        }
        assert!(sender.send(&[record("s1", "Hades II")], &[], &[]));
        let _ = server.join().expect("server");
        let config = sender.config.lock().expect("config");
        assert!(!config.leaderboard_opt_in);
        assert_eq!(config.leaderboard_username, "Parth_7");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_large_history_is_sent_in_chunks_under_the_server_limits() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        let (url, handle) = mock_server_many(2, 200, r#"{"ok":true}"#);
        let sender = worker(&dir, sessions, url);
        let live = (0..=MAX_SESSIONS_PER_REQUEST)
            .map(|index| record(&format!("s{index}"), "Game"))
            .collect::<Vec<_>>();
        let deleted = (0..=MAX_DELETES_PER_REQUEST)
            .map(|index| format!("d{index}"))
            .collect::<Vec<_>>();
        assert!(sender.send(&live, &deleted, &[]));
        let requests = handle.join().expect("mock server");
        assert_eq!(requests.len(), 2);
        for (index, raw) in requests.into_iter().enumerate() {
            let (_, payload) = sent_payload(raw);
            let session_count = payload["sessions"].as_array().map_or(0, Vec::len);
            let delete_count = payload["deletedSessions"].as_array().map_or(0, Vec::len);
            assert!(
                session_count <= MAX_SESSIONS_PER_REQUEST,
                "{index}: {session_count}"
            );
            assert!(
                delete_count <= MAX_DELETES_PER_REQUEST,
                "{index}: {delete_count}"
            );
            if index == 0 {
                assert_eq!(session_count, MAX_SESSIONS_PER_REQUEST);
                assert_eq!(delete_count, MAX_DELETES_PER_REQUEST);
            } else {
                assert_eq!(session_count, 1);
                assert_eq!(delete_count, 1);
            }
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn hidden_title_and_disabled_store_are_not_uploaded_and_are_tombstoned() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        sessions.add_session(record("keep", "Elden Ring"));
        sessions.add_session(record("hide", "Hollow Knight"));
        let mut epic = record("epic", "Epic Game");
        epic.extra.insert("store".into(), json!("Epic"));
        sessions.add_session(epic);
        let (url, handle) = mock_server(200, r#"{"ok":true}"#);
        let sender = worker(&dir, sessions.clone(), url);
        {
            let mut config = sender.config.lock().expect("config");
            config.set_title_hidden("Hollow Knight", true);
            config.disabled_stores.push("Epic".into());
        }
        assert!(sender.sync_all());
        let (_, payload) = sent_payload(handle.join().expect("mock server"));
        let session_ids = payload["sessions"]
            .as_array()
            .expect("sessions")
            .iter()
            .map(|row| row["id"].as_str().unwrap_or_default().to_string())
            .collect::<Vec<_>>();
        assert_eq!(session_ids, vec!["keep".to_string()]);
        let game_names = payload["games"]
            .as_array()
            .expect("games")
            .iter()
            .map(|row| row["name"].as_str().unwrap_or_default().to_string())
            .collect::<Vec<_>>();
        assert_eq!(game_names, vec!["Elden Ring".to_string()]);
        let deleted: HashSet<String> = payload["deletedSessions"]
            .as_array()
            .expect("deletedSessions")
            .iter()
            .map(|value| value.as_str().unwrap_or_default().to_string())
            .collect();
        assert!(deleted.contains("hide"));
        assert!(deleted.contains("epic"));
        let deleted_games: HashSet<String> = payload["deletedGames"]
            .as_array()
            .expect("deletedGames")
            .iter()
            .map(|value| value.as_str().unwrap_or_default().to_string())
            .collect();
        assert!(deleted_games.contains("Hollow Knight"));
        assert!(deleted_games.contains("Epic Game"));
        assert!(!deleted_games.contains("Elden Ring"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_server_answer_keeps_the_queue() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        sessions.add_session(record("s1", "Game"));
        let (url, handle) = mock_server(502, r#"{"error":"unavailable"}"#);
        let sender = worker(&dir, sessions, url);
        sender.enqueue("s1");
        assert!(!sender.flush_pending());
        let _ = handle.join();
        assert_eq!(
            Queue::load(dir.join(QUEUE_FILE)).ids,
            vec!["s1".to_string()]
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn local_only_sends_nothing_even_with_sessions_deletes_and_a_queue() {
        let dir = temp_dir();
        let sessions = Arc::new(SessionStore::load(dir.join("sessions.json")));
        let mut rated = record("s1", "Hollow Knight");
        rated.extra.insert("rating".into(), json!(5));
        sessions.add_session(rated);
        sessions.add_session(record("gone", "Old Game"));
        assert!(sessions.delete_session("gone"));
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        listener.set_nonblocking(true).expect("nonblocking");
        let mut sender = worker(&dir, sessions.clone(), format!("http://{addr}/api/upload"));
        {
            let mut config = sender.config.lock().expect("config");
            config.local_only = true;
            config.daily_goal_minutes = 95;
        }
        sender.enqueue("s1");
        assert!(sender.sync_all(), "sync is skipped and reports done");
        assert!(
            sender.flush_pending(),
            "queue retry is skipped and reports done"
        );
        assert!(
            !sender.send_chunk(&[], &[], &[], None),
            "the real send path refuses in local-only mode"
        );
        assert!(
            listener.accept().is_err(),
            "no request may reach the server in local-only mode"
        );
        assert!(
            Queue::load(dir.join(QUEUE_FILE))
                .ids
                .contains(&"s1".to_string()),
            "the local queue is kept for a later sync, not sent"
        );

        // Turning local-only off lets the same worker sync again.
        let (url, handle) = mock_server(200, r#"{"ok":true}"#);
        sender.endpoint = url;
        sender.config.lock().expect("config").local_only = false;
        assert!(sender.sync_all());
        let (_, payload) = sent_payload(handle.join().expect("mock server"));
        assert_eq!(payload["sessions"][0]["id"], "s1");
        assert_eq!(payload["sessions"][0]["rating"], 5);
        assert_eq!(payload["deletedSessions"], json!(["gone"]));
        assert_eq!(payload["dailyGoalMinutes"], 95);
        assert!(
            payload.get("keyHash").is_some(),
            "the unlocked upload sends normally"
        );
        let _ = fs::remove_dir_all(dir);
    }
}
