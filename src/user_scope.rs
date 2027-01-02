//! Per-Windows-account local data roots.
//!
//! The Windows account is the identity. Each account gets its own folder under
//! `<base>/users/<account-key>/`, where `<base>` is the app data folder chosen
//! by `AppPaths::base` (portable exe folder, `%APPDATA%\GameHours`,
//! `%LOCALAPPDATA%\GameHours` or `GAMEHOURS_HOME`). On Windows the key comes
//! from the current token's user SID, so two accounts never share a folder.
//!
//! Existing single-user data stays in place at `<base>` and is claimed by the
//! first account that starts after this change. A small `users/legacy-owner.txt`
//! marker records that account key; other accounts get their own folders. No
//! play data is copied between accounts.

use std::env;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub const USERS_DIR: &str = "users";
pub const LEGACY_OWNER_FILE: &str = "legacy-owner.txt";

/// Files and folders that mark a pre-existing single-user data root. The new
/// `users` folder is not included, so an empty profile folder never claims the
/// legacy root.
const LEGACY_FILES: &[&str] = &[
    "config.json",
    "sessions.db",
    "sessions.json",
    "games.json",
    "extras.json",
    "identity.json",
    "identity.json.bak",
    "profiles.json",
    "upload_queue.json",
    "upload_deleted_games.json",
    "active_sessions.json",
    "active_manual.json",
    "session_journal.json",
    "alerts.json",
    "imports.json",
    "lengths.json",
    "details.json",
    "play_order.json",
    "reconcile.json",
    "window.json",
    "whats_new.json",
    "wrapped_notice.json",
    "posters.json",
    "achievements.json",
    "trust_log.jsonl",
    "emulators.json",
];

const LEGACY_DIRS: &[&str] = &[
    "profiles",
    "covers",
    "screenshots",
    "backups",
    "logs",
    "game-icons",
    "wrapped",
];

fn key_from_bytes(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::from("u-");
    for byte in digest.iter().take(8) {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

/// Stable folder key for a text identity such as `PC\Alice`. Case and outer
/// spaces do not change the key, and the hash keeps unsafe path characters out.
pub fn account_key(identity: &str) -> String {
    key_from_bytes(identity.trim().to_lowercase().as_bytes())
}

fn env_identity() -> String {
    #[cfg(windows)]
    {
        let user = env::var("USERNAME").unwrap_or_default().trim().to_string();
        let domain = env::var("USERDOMAIN")
            .unwrap_or_default()
            .trim()
            .to_string();
        if !user.is_empty() {
            return if domain.is_empty() {
                user
            } else {
                format!("{domain}\\{user}")
            };
        }
        if let Ok(profile) = env::var("USERPROFILE") {
            let profile = profile.trim();
            if !profile.is_empty() {
                return profile.to_string();
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(user) = env::var("USER") {
            let user = user.trim();
            if !user.is_empty() {
                return user.to_string();
            }
        }
        if let Ok(user) = env::var("USERNAME") {
            let user = user.trim();
            if !user.is_empty() {
                return user.to_string();
            }
        }
    }
    "default-user".to_string()
}

#[cfg(windows)]
fn windows_sid_bytes() -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetLengthSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token: HANDLE = std::ptr::null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    let mut needed = 0u32;
    unsafe {
        GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut needed);
    }
    if needed == 0 {
        unsafe { CloseHandle(token) };
        return None;
    }
    let mut buffer = vec![0u8; needed as usize];
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    };
    unsafe { CloseHandle(token) };
    if ok == 0 {
        return None;
    }
    let info = unsafe { &*(buffer.as_ptr() as *const TOKEN_USER) };
    let sid = info.User.Sid;
    if sid.is_null() {
        return None;
    }
    let len = unsafe { GetLengthSid(sid) };
    if len == 0 {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(sid as *const u8, len as usize) };
    Some(bytes.to_vec())
}

/// Folder key for the Windows account running this process. On Windows this
/// uses the account SID from the process token; if the token cannot be read it
/// falls back to the domain and user name from the environment.
pub fn current_key() -> String {
    #[cfg(windows)]
    {
        if let Some(sid) = windows_sid_bytes() {
            return key_from_bytes(&sid);
        }
    }
    account_key(&env_identity())
}

fn has_legacy_data(base: &Path) -> bool {
    LEGACY_FILES.iter().any(|name| base.join(name).is_file())
        || LEGACY_DIRS.iter().any(|name| base.join(name).is_dir())
}

/// Data folder for one account key. If legacy data sits at the base root and
/// no account has claimed it, the first key claims it in place. Later keys get
/// `<base>/users/<key>`.
pub fn root_for_key(base: &Path, key: &str) -> PathBuf {
    let users = base.join(USERS_DIR);
    let marker = users.join(LEGACY_OWNER_FILE);
    if let Ok(owner) = fs::read_to_string(&marker) {
        return if owner.trim() == key {
            base.to_path_buf()
        } else {
            users.join(key)
        };
    }
    if has_legacy_data(base) {
        let _ = fs::create_dir_all(&users);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&marker)
        {
            Ok(mut file) => {
                if file.write_all(format!("{key}\n").as_bytes()).is_err() {
                    let _ = fs::remove_file(&marker);
                    return base.to_path_buf();
                }
                return base.to_path_buf();
            }
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {
                if let Ok(owner) = fs::read_to_string(&marker) {
                    if owner.trim() == key {
                        return base.to_path_buf();
                    }
                }
                return users.join(key);
            }
            Err(_) => return base.to_path_buf(),
        }
    }
    users.join(key)
}

/// Data folder for an explicit text identity. Used by tests and by callers
/// that already have an account name; production startup uses `scoped_root`.
pub fn root_for_identity(base: &Path, identity: &str) -> PathBuf {
    root_for_key(base, &account_key(identity))
}

/// Data folder for the Windows account running this process.
pub fn scoped_root(base: &Path) -> PathBuf {
    root_for_key(base, &current_key())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, GameList};
    use crate::extras::{game_summaries, recent_pace_seconds_per_day, Extras};
    use crate::store::{Session, SessionStore};
    use chrono::NaiveDate;

    fn temp_root(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("gh-{label}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn session(id: &str, game: &str, start: &str, end: &str, duration: i64) -> Session {
        Session {
            id: id.into(),
            game: game.into(),
            start: start.into(),
            end: end.into(),
            duration,
            ..Session::default()
        }
    }

    #[test]
    fn account_keys_are_stable_safe_and_different() {
        let alice = account_key(r"PC\Alice");
        assert_eq!(alice, account_key("  pc\\alice  "));
        assert!(alice.starts_with("u-"));
        assert_eq!(alice.len(), 18);
        assert!(alice
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'));
        assert_ne!(alice, account_key(r"PC\Bob"));
        assert_ne!(account_key(""), account_key(r"PC\Alice"));
    }

    #[test]
    fn legacy_single_user_data_stays_with_the_first_account_and_other_account_starts_empty() {
        let base = temp_root("user-legacy");
        fs::write(
            base.join("config.json"),
            r#"{"daily_goal_minutes":45,"weekly_goal_minutes":300}"#,
        )
        .unwrap();
        fs::write(
            base.join("sessions.json"),
            r#"[{"id":"legacy-1","game":"Legacy Game","start":"2026-12-27T10:00:00Z","end":"2026-12-27T11:00:00Z","duration":3600}]"#,
        )
        .unwrap();
        fs::write(base.join("games.json"), r#"{"legacy.exe":"Legacy Game"}"#).unwrap();

        let alice = root_for_identity(&base, r"PC\Alice");
        assert_eq!(
            alice, base,
            "the first account reads existing data in place"
        );
        assert_eq!(
            Config::load(&alice.join("config.json")).daily_goal_minutes,
            45
        );
        let records = SessionStore::load(alice.join("sessions.json")).records();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].id, "legacy-1");
        assert_eq!(GameList::load(alice.join("games.json")).games.len(), 1);
        assert!(base.join(USERS_DIR).join(LEGACY_OWNER_FILE).is_file());

        let bob = root_for_identity(&base, r"PC\Bob");
        assert_ne!(bob, base);
        assert_eq!(bob, base.join(USERS_DIR).join(account_key(r"PC\Bob")));
        assert!(
            !bob.exists(),
            "the second account gets no copy of the old data"
        );
        assert!(!base.join("users").join(account_key(r"PC\Bob")).exists());

        // Case does not split one Windows account into two folders.
        assert_eq!(root_for_identity(&base, "pc\\alice"), base);
        assert_eq!(root_for_identity(&base, "PC\\BOB"), bob);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn legacy_shared_profile_data_still_opens_and_other_accounts_do_not_see_it() {
        let base = temp_root("user-legacy-profile");
        fs::write(
            base.join("profiles.json"),
            r#"{"version":1,"active":"p-sam","profiles":[{"id":"default","name":"Player 1"},{"id":"p-sam","name":"Sam"}]}"#,
        )
        .unwrap();
        let sam_root = base.join("profiles").join("p-sam");
        fs::create_dir_all(&sam_root).unwrap();
        fs::write(
            sam_root.join("sessions.json"),
            r#"[{"id":"sam-1","game":"Hades","start":"2026-12-27T10:00:00Z","end":"2026-12-27T11:00:00Z","duration":3600}]"#,
        )
        .unwrap();

        let alice = root_for_identity(&base, r"PC\Alice");
        assert_eq!(alice, base);
        let active = crate::profiles::active_root(&alice);
        assert_eq!(active, sam_root);
        assert_eq!(
            SessionStore::load(active.join("sessions.json"))
                .records()
                .len(),
            1
        );

        let bob = root_for_identity(&base, r"PC\Bob");
        assert_ne!(bob, base);
        assert_eq!(crate::profiles::active_root(&bob), bob);
        assert!(!crate::profiles::active_root(&bob)
            .join("sessions.json")
            .exists());
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn fresh_install_gives_each_account_its_own_folder_not_the_shared_root() {
        let base = temp_root("user-fresh");
        let alice = root_for_identity(&base, r"PC\Alice");
        let bob = root_for_identity(&base, r"PC\Bob");
        assert_ne!(alice, base);
        assert_ne!(bob, base);
        assert_ne!(alice, bob);
        assert_eq!(alice, base.join(USERS_DIR).join(account_key(r"PC\Alice")));
        assert_eq!(bob, base.join(USERS_DIR).join(account_key(r"PC\Bob")));
        assert!(!base.join("sessions.json").exists());
        assert!(!base.join(USERS_DIR).join(LEGACY_OWNER_FILE).exists());
        assert_eq!(root_for_identity(&base, r"PC\Alice"), alice);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn two_accounts_keep_separate_sessions_settings_library_summaries_and_pace() {
        let base = temp_root("user-isolate");
        let alice_root = root_for_identity(&base, r"PC\Alice");
        let bob_root = root_for_identity(&base, r"PC\Bob");
        fs::create_dir_all(&alice_root).unwrap();
        fs::create_dir_all(&bob_root).unwrap();

        Config {
            daily_goal_minutes: 45,
            weekly_goal_minutes: 300,
            ..Config::default()
        }
        .save(&alice_root.join("config.json"))
        .unwrap();
        Config {
            daily_goal_minutes: 120,
            weekly_goal_minutes: 0,
            ..Config::default()
        }
        .save(&bob_root.join("config.json"))
        .unwrap();

        let mut alice_games = GameList {
            path: alice_root.join("games.json"),
            ..GameList::default()
        };
        alice_games.add("hades2.exe", "Hades II").unwrap();
        let bob_games = GameList {
            path: bob_root.join("games.json"),
            ..GameList::default()
        };
        bob_games.save().unwrap();

        let alice_sessions = SessionStore::load(alice_root.join("sessions.json"));
        alice_sessions.add_session(session(
            "alice-1",
            "Hades II",
            "2026-12-27T10:00:00Z",
            "2026-12-27T11:00:00Z",
            3600,
        ));
        let bob_sessions = SessionStore::load(bob_root.join("sessions.json"));
        bob_sessions.add_session(session(
            "bob-1",
            "Stardew Valley",
            "2026-12-27T12:00:00Z",
            "2026-12-27T12:30:00Z",
            1800,
        ));

        let alice_config = Config::load(&alice_root.join("config.json"));
        let bob_config = Config::load(&bob_root.join("config.json"));
        assert_eq!(alice_config.daily_goal_minutes, 45);
        assert_eq!(bob_config.daily_goal_minutes, 120);
        assert_eq!(alice_config.weekly_goal_minutes, 300);
        assert_eq!(bob_config.weekly_goal_minutes, 0);

        assert_eq!(
            GameList::load(alice_root.join("games.json"))
                .games
                .get("hades2.exe")
                .map(String::as_str),
            Some("Hades II")
        );
        assert!(GameList::load(bob_root.join("games.json")).games.is_empty());

        let alice_records = SessionStore::load(alice_root.join("sessions.json")).records();
        let bob_records = SessionStore::load(bob_root.join("sessions.json")).records();
        assert_eq!(alice_records.len(), 1);
        assert_eq!(bob_records.len(), 1);
        assert_eq!(alice_records[0].id, "alice-1");
        assert_eq!(bob_records[0].id, "bob-1");
        let alice_total: i64 = alice_records.iter().map(|row| row.duration).sum();
        let bob_total: i64 = bob_records.iter().map(|row| row.duration).sum();
        assert_eq!(alice_total, 3600);
        assert_eq!(bob_total, 1800);

        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let alice_pace = recent_pace_seconds_per_day(&alice_records, today, 28);
        let bob_pace = recent_pace_seconds_per_day(&bob_records, today, 28);
        assert!(alice_pace > bob_pace, "{alice_pace} <= {bob_pace}");

        let extras = Extras::default();
        let alice_summary: Vec<String> = game_summaries(&alice_records, &extras)
            .into_iter()
            .map(|row| row.game)
            .collect();
        let bob_summary: Vec<String> = game_summaries(&bob_records, &extras)
            .into_iter()
            .map(|row| row.game)
            .collect();
        assert_eq!(alice_summary, vec!["Hades II".to_string()]);
        assert_eq!(bob_summary, vec!["Stardew Valley".to_string()]);
        let _ = fs::remove_dir_all(base);
    }
}
