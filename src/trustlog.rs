//! Hash-linked local session history with a plain trust label.
//!
//! Every saved session is appended to `trust_log.jsonl` with the previous
//! entry hash inside the hashed payload, so a changed or removed earlier row
//! breaks the chain. This is local tamper evidence, not a server attestation.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::store::Session;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrustEntry {
    pub session_id: String,
    pub game: String,
    pub start: String,
    pub duration: i64,
    pub prev_hash: String,
    pub hash: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrustReport {
    pub entries: usize,
    pub valid: bool,
    pub label: String,
}

fn path(root: &Path) -> PathBuf {
    root.join("trust_log.jsonl")
}

fn entry_hash(entry: &TrustEntry) -> String {
    let mut hasher = Sha256::new();
    hasher.update(entry.prev_hash.as_bytes());
    hasher.update(b"|");
    hasher.update(entry.session_id.as_bytes());
    hasher.update(b"|");
    hasher.update(entry.game.as_bytes());
    hasher.update(b"|");
    hasher.update(entry.start.as_bytes());
    hasher.update(b"|");
    hasher.update(entry.duration.to_string().as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn last_hash(root: &Path) -> String {
    fs::read_to_string(path(root))
        .ok()
        .and_then(|text| {
            text.lines()
                .rev()
                .find_map(|line| serde_json::from_str::<TrustEntry>(line).ok())
                .map(|entry| entry.hash)
        })
        .unwrap_or_else(|| "genesis".into())
}

/// Append one saved session to the local hash chain.
pub fn record(root: &Path, session: &Session) -> Result<TrustEntry, String> {
    if session.id.trim().is_empty() || session.game.trim().is_empty() {
        return Err("Cannot log an empty session.".into());
    }
    let mut entry = TrustEntry {
        session_id: session.id.clone(),
        game: session.game.clone(),
        start: session.start.clone(),
        duration: session.duration,
        prev_hash: last_hash(root),
        hash: String::new(),
    };
    entry.hash = entry_hash(&entry);
    fs::create_dir_all(root).map_err(|err| err.to_string())?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path(root))
        .map_err(|err| err.to_string())?;
    writeln!(
        file,
        "{}",
        serde_json::to_string(&entry).map_err(|err| err.to_string())?
    )
    .map_err(|err| err.to_string())?;
    Ok(entry)
}

/// Verify every row in order against the previous row's hash.
pub fn verify(root: &Path) -> TrustReport {
    let Ok(text) = fs::read_to_string(path(root)) else {
        return TrustReport {
            entries: 0,
            valid: true,
            label: "No local trust log yet".into(),
        };
    };
    let mut previous = "genesis".to_string();
    let mut entries = 0usize;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let Ok(entry) = serde_json::from_str::<TrustEntry>(line) else {
            return TrustReport {
                entries,
                valid: false,
                label: "Trust log tampered: unreadable entry".into(),
            };
        };
        if entry.prev_hash != previous || entry.hash != entry_hash(&entry) {
            return TrustReport {
                entries,
                valid: false,
                label: "Trust log tampered: hash chain broken".into(),
            };
        }
        previous = entry.hash;
        entries += 1;
    }
    TrustReport {
        entries,
        valid: true,
        label: format!("Trusted local chain: {entries} linked session(s)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, game: &str, duration: i64) -> Session {
        Session {
            id: id.into(),
            game: game.into(),
            start: "2026-12-27T10:00:00Z".into(),
            end: "2026-12-27T11:00:00Z".into(),
            duration,
            ..Session::default()
        }
    }

    #[test]
    fn saved_sessions_form_a_verified_hash_chain_and_editing_breaks_it() {
        let root = std::env::temp_dir().join(format!("gh-trust-{}", uuid::Uuid::new_v4()));
        let first = record(&root, &session("a", "Hades II", 3600)).expect("first");
        let second = record(&root, &session("b", "Celeste", 1800)).expect("second");
        assert_eq!(first.prev_hash, "genesis");
        assert_eq!(second.prev_hash, first.hash);
        let report = verify(&root);
        assert!(report.valid);
        assert_eq!(report.entries, 2);
        assert_eq!(report.label, "Trusted local chain: 2 linked session(s)");
        // Editing an earlier row must be detected by the next verification.
        let text = fs::read_to_string(path(&root))
            .unwrap()
            .replacen("Hades II", "Hades III", 1);
        fs::write(path(&root), text).unwrap();
        let broken = verify(&root);
        assert!(!broken.valid);
        assert!(broken.label.contains("tampered"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn empty_trust_log_is_valid_and_empty_sessions_are_refused() {
        let root = std::env::temp_dir().join(format!("gh-trust-empty-{}", uuid::Uuid::new_v4()));
        let report = verify(&root);
        assert!(report.valid);
        assert_eq!(report.entries, 0);
        assert!(record(
            &root,
            &Session {
                id: String::new(),
                game: String::new(),
                ..Session::default()
            }
        )
        .is_err());
        let _ = fs::remove_dir_all(root);
    }
}
