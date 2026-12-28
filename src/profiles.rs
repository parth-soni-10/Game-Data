//! Shared PC profiles: separate local data folders for people using one
//! Windows PC, with no account needed.
//!
//! Existing single-profile data stays exactly where it is in the data root
//! and becomes the `default` profile. Extra profiles live under
//! `profiles/<id>/`, each with its own `config.json`, sessions, goals, extras,
//! library, caches and sign-in files. The small `profiles.json` registry in
//! the data root records names and the active id; it never copies or merges
//! play data between profiles.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const DEFAULT_ID: &str = "default";
pub const DEFAULT_NAME: &str = "Player 1";
pub const STORE_FILE: &str = "profiles.json";
pub const MAX_NAME_CHARS: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileStore {
    pub version: u32,
    pub active: String,
    pub profiles: Vec<Profile>,
}

fn default_profile() -> Profile {
    Profile {
        id: DEFAULT_ID.into(),
        name: DEFAULT_NAME.into(),
        created_at: String::new(),
    }
}

pub fn default_store() -> ProfileStore {
    ProfileStore {
        version: 1,
        active: DEFAULT_ID.into(),
        profiles: vec![default_profile()],
    }
}

fn valid_id(id: &str) -> bool {
    id == DEFAULT_ID
        || (id.starts_with("p-")
            && id.len() <= 40
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
}

fn clean_store(base: &Path, mut store: ProfileStore) -> ProfileStore {
    let mut seen = HashSet::new();
    let mut profiles = Vec::new();
    for mut profile in store.profiles.drain(..) {
        profile.id = profile.id.trim().to_string();
        profile.name = profile.name.trim().to_string();
        if !valid_id(&profile.id) || !seen.insert(profile.id.clone()) {
            continue;
        }
        if profile.name.is_empty() || profile.name.chars().any(|c| c.is_control()) {
            profile.name = if profile.id == DEFAULT_ID {
                DEFAULT_NAME.into()
            } else {
                format!("Profile {}", profiles.len() + 1)
            };
        }
        profiles.push(profile);
    }
    if !seen.contains(DEFAULT_ID) {
        profiles.insert(0, default_profile());
    }
    if let Some(index) = profiles.iter().position(|p| p.id == DEFAULT_ID) {
        let default = profiles.remove(index);
        profiles.insert(0, default);
    }
    let active = store.active.trim().to_string();
    let active_exists = profiles.iter().any(|p| p.id == active)
        && (active == DEFAULT_ID || profile_root(base, &active).is_dir());
    ProfileStore {
        version: 1,
        active: if active_exists {
            active
        } else {
            DEFAULT_ID.into()
        },
        profiles,
    }
}

/// The data root holding the registry and the default profile. An extra
/// profile root is `<base>/profiles/<id>`.
pub fn base_dir(root: &Path) -> PathBuf {
    if root
        .parent()
        .and_then(Path::file_name)
        .map(|name| name == "profiles")
        .unwrap_or(false)
    {
        if let Some(base) = root.parent().and_then(Path::parent) {
            if base.join(STORE_FILE).exists() || base.join("profiles").is_dir() {
                return base.to_path_buf();
            }
        }
    }
    root.to_path_buf()
}

/// Folder for a profile id. The default profile keeps the legacy data root.
pub fn profile_root(base: &Path, id: &str) -> PathBuf {
    if id == DEFAULT_ID {
        base.to_path_buf()
    } else {
        base.join("profiles").join(id)
    }
}

pub fn load_store(base: &Path) -> ProfileStore {
    let path = base.join(STORE_FILE);
    let Ok(text) = fs::read_to_string(&path) else {
        return default_store();
    };
    let Ok(store) = serde_json::from_str::<ProfileStore>(&text) else {
        log::warn!("profiles.json unreadable; using the default profile");
        return default_store();
    };
    clean_store(base, store)
}

pub fn save_store(base: &Path, store: &ProfileStore) -> Result<(), String> {
    let path = base.join(STORE_FILE);
    fs::create_dir_all(base).map_err(|err| format!("Could not create the data folder: {err}"))?;
    let text = serde_json::to_string_pretty(store)
        .map_err(|err| format!("Could not write profiles: {err}"))?
        + "\n";
    let tmp = base.join("profiles.json.tmp");
    fs::write(&tmp, text).map_err(|err| format!("Could not write profiles: {err}"))?;
    fs::rename(&tmp, &path).map_err(|err| {
        let _ = fs::remove_file(&tmp);
        format!("Could not save profiles: {err}")
    })
}

/// The data root of the active profile, used by `AppPaths::default`.
pub fn active_root(base: &Path) -> PathBuf {
    let store = load_store(base);
    profile_root(base, &store.active)
}

pub fn active_profile(store: &ProfileStore) -> &Profile {
    store
        .profiles
        .iter()
        .find(|profile| profile.id == store.active)
        .unwrap_or_else(|| &store.profiles[0])
}

/// Display name of the active profile for a given profile root.
pub fn current_name_for_root(root: &Path) -> String {
    let base = base_dir(root);
    let store = load_store(&base);
    active_profile(&store).name.clone()
}

pub fn validate_name(
    store: &ProfileStore,
    raw: &str,
    except_id: Option<&str>,
) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("Enter a profile name.".into());
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(format!(
            "Use {MAX_NAME_CHARS} characters or fewer for a profile name."
        ));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err("Profile names cannot contain line breaks or control characters.".into());
    }
    if store.profiles.iter().any(|profile| {
        Some(profile.id.as_str()) != except_id && profile.name.eq_ignore_ascii_case(name)
    }) {
        return Err(format!("A profile named \"{name}\" already exists."));
    }
    Ok(name.to_string())
}

fn new_id(store: &ProfileStore) -> String {
    loop {
        let id = format!("p-{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
        if !store.profiles.iter().any(|profile| profile.id == id) {
            return id;
        }
    }
}

/// Add an empty profile folder. The current profile stays active until
/// `set_active` is called.
pub fn create_profile(base: &Path, raw_name: &str) -> Result<Profile, String> {
    let mut store = load_store(base);
    let name = validate_name(&store, raw_name, None)?;
    let id = new_id(&store);
    let dir = profile_root(base, &id);
    fs::create_dir_all(&dir)
        .map_err(|err| format!("Could not create the profile folder: {err}"))?;
    let profile = Profile {
        id,
        name,
        created_at: crate::timeutil::format_iso(crate::timeutil::utcnow()),
    };
    store.profiles.push(profile.clone());
    if let Err(err) = save_store(base, &store) {
        let _ = fs::remove_dir_all(&dir);
        return Err(err);
    }
    Ok(profile)
}

pub fn rename_active(base: &Path, raw_name: &str) -> Result<Profile, String> {
    let mut store = load_store(base);
    let active = store.active.clone();
    let name = validate_name(&store, raw_name, Some(&active))?;
    let Some(profile) = store.profiles.iter_mut().find(|p| p.id == active) else {
        return Err("The active profile could not be found.".into());
    };
    profile.name = name;
    let updated = profile.clone();
    save_store(base, &store)?;
    Ok(updated)
}

pub fn set_active(base: &Path, id: &str) -> Result<Profile, String> {
    let mut store = load_store(base);
    let Some(profile) = store.profiles.iter().find(|p| p.id == id).cloned() else {
        return Err("That profile no longer exists.".into());
    };
    let dir = profile_root(base, id);
    fs::create_dir_all(&dir).map_err(|err| format!("Could not open the profile folder: {err}"))?;
    store.active = id.to_string();
    save_store(base, &store)?;
    Ok(profile)
}

pub fn switch_script(exe: &Path) -> String {
    format!(
        "@echo off\r\n%SystemRoot%\\System32\\ping.exe -n 3 127.0.0.1 >nul\r\nstart \"\" \"{}\"\r\nstart \"\" /b \"%SystemRoot%\\System32\\cmd.exe\" /c del /f /q \"%~f0\"\r\n",
        exe.display()
    )
}

fn switch_command(script: &Path) -> std::process::Command {
    let mut command = std::process::Command::new("cmd");
    command.args(["/C", script.to_string_lossy().as_ref()]);
    command
}

/// Mark another profile active, then ask the running app to quit and a small
/// delayed command to start the same exe again. The new process loads the
/// selected profile from `profiles.json`; no files are copied between them.
pub fn switch_and_restart(base: &Path, id: &str) -> Result<(), String> {
    let store_before = load_store(base);
    if !store_before.profiles.iter().any(|profile| profile.id == id) {
        return Err("That profile no longer exists.".into());
    }
    let previous_active = store_before.active.clone();
    if previous_active == id {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|err| format!("Could not find Game Hours: {err}"))?;
    let dir = std::env::temp_dir().join("gamehours-profile-switch");
    fs::create_dir_all(&dir).map_err(|err| format!("Could not prepare the restart: {err}"))?;
    let script = dir.join("gamehours-profile-switch.cmd");
    fs::write(&script, switch_script(&exe))
        .map_err(|err| format!("Could not prepare the restart: {err}"))?;
    if let Err(err) = set_active(base, id) {
        let _ = fs::remove_file(&script);
        return Err(err);
    }
    if let Err(err) = switch_command(&script).spawn() {
        let mut restore = load_store(base);
        restore.active = previous_active;
        let _ = save_store(base, &restore);
        let _ = fs::remove_file(&script);
        return Err(format!("Could not restart Game Hours: {err}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::store::{Session, SessionStore};

    fn temp_root(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("gh-{label}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn legacy_single_profile_data_keeps_its_root_and_becomes_the_default_profile() {
        let base = temp_root("profiles-legacy");
        fs::write(
            base.join("sessions.json"),
            r#"[{"id":"old","game":"Hades"}]"#,
        )
        .unwrap();
        fs::write(base.join("config.json"), r#"{"daily_goal_minutes":45}"#).unwrap();
        fs::write(base.join("games.json"), r#"{"hades.exe":"Hades"}"#).unwrap();
        assert!(
            !base.join(STORE_FILE).exists(),
            "a clean legacy root has no profile registry yet"
        );
        let store = load_store(&base);
        assert_eq!(store.active, DEFAULT_ID);
        assert_eq!(store.profiles.len(), 1);
        assert_eq!(store.profiles[0].id, DEFAULT_ID);
        assert_eq!(store.profiles[0].name, DEFAULT_NAME);
        assert_eq!(active_root(&base), base, "legacy data stays in place");
        assert_eq!(
            fs::read_to_string(base.join("config.json")).unwrap(),
            r#"{"daily_goal_minutes":45}"#
        );
        assert_eq!(
            current_name_for_root(&base),
            DEFAULT_NAME,
            "the active name reads from the legacy root"
        );
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn new_profiles_have_separate_folders_and_never_share_sessions_or_goals() {
        let base = temp_root("profiles-isolate");
        fs::write(base.join("config.json"), r#"{"daily_goal_minutes":30}"#).unwrap();
        fs::write(
            base.join("sessions.json"),
            r#"[{"id":"legacy-1","game":"Legacy Game","start":"2026-12-27T10:00:00Z","end":"2026-12-27T11:00:00Z","duration":3600}]"#,
        )
        .unwrap();
        let sam = create_profile(&base, "Sam").unwrap();
        let alex = create_profile(&base, "  Alex  ").unwrap();
        assert_eq!(sam.name, "Sam");
        assert_eq!(alex.name, "Alex");
        assert_ne!(sam.id, alex.id);
        assert_ne!(sam.id, DEFAULT_ID);
        assert!(valid_id(&sam.id) && valid_id(&alex.id));
        let sam_root = profile_root(&base, &sam.id);
        let alex_root = profile_root(&base, &alex.id);
        assert!(sam_root.is_dir() && alex_root.is_dir());
        assert_ne!(sam_root, alex_root);
        assert_eq!(
            active_root(&base),
            base,
            "creating profiles does not switch"
        );
        assert!(
            !sam_root.join("sessions.json").exists() && !sam_root.join("config.json").exists(),
            "a new profile starts empty instead of copying the previous person's data"
        );
        assert!(base.join(STORE_FILE).is_file());
        assert_eq!(current_name_for_root(&base), DEFAULT_NAME);
        assert_eq!(
            current_name_for_root(&alex_root),
            DEFAULT_NAME,
            "root is still default until switched"
        );

        // Each profile saves its own goal and session ledger in its own folder.
        Config {
            daily_goal_minutes: 45,
            weekly_goal_minutes: 300,
            ..Config::default()
        }
        .save(&sam_root.join("config.json"))
        .unwrap();
        Config {
            daily_goal_minutes: 120,
            ..Config::default()
        }
        .save(&alex_root.join("config.json"))
        .unwrap();
        let sam_sessions = SessionStore::load(sam_root.join("sessions.json"));
        sam_sessions.add_session(Session {
            id: "sam-1".into(),
            game: "Hades".into(),
            start: "2026-12-27T10:00:00Z".into(),
            end: "2026-12-27T11:00:00Z".into(),
            duration: 3600,
            ..Session::default()
        });
        let alex_sessions = SessionStore::load(alex_root.join("sessions.json"));
        assert!(alex_sessions.records().is_empty());
        alex_sessions.add_session(Session {
            id: "alex-1".into(),
            game: "Stardew Valley".into(),
            start: "2026-12-27T12:00:00Z".into(),
            end: "2026-12-27T12:30:00Z".into(),
            duration: 1800,
            ..Session::default()
        });

        let switched = set_active(&base, &sam.id).unwrap();
        assert_eq!(switched.name, "Sam");
        assert_eq!(active_root(&base), sam_root);
        assert_eq!(
            base_dir(&sam_root),
            base,
            "an extra profile resolves back to the base"
        );
        assert_eq!(current_name_for_root(&sam_root), "Sam");
        let loaded_sam = Config::load(&sam_root.join("config.json"));
        assert_eq!(loaded_sam.daily_goal_minutes, 45);
        assert_eq!(loaded_sam.weekly_goal_minutes, 300);
        let sam_rows = SessionStore::load(sam_root.join("sessions.json")).records();
        assert_eq!(sam_rows.len(), 1);
        assert_eq!(sam_rows[0].id, "sam-1");

        assert_eq!(set_active(&base, &alex.id).unwrap().name, "Alex");
        assert_eq!(active_root(&base), alex_root);
        assert_eq!(
            Config::load(&alex_root.join("config.json")).daily_goal_minutes,
            120
        );
        let alex_rows = SessionStore::load(alex_root.join("sessions.json")).records();
        assert_eq!(alex_rows.len(), 1);
        assert_eq!(alex_rows[0].id, "alex-1");
        assert_eq!(
            Config::load(&base.join("config.json")).daily_goal_minutes,
            30,
            "the default profile keeps its own goal"
        );
        let legacy_rows = SessionStore::load(base.join("sessions.json")).records();
        assert_eq!(legacy_rows.len(), 1);
        assert_eq!(legacy_rows[0].id, "legacy-1");
        assert_eq!(
            SessionStore::load(base.join("sessions.json"))
                .records()
                .len(),
            1
        );
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn names_are_trimmed_validated_and_renamed_without_duplicates() {
        let base = temp_root("profiles-names");
        let store = load_store(&base);
        assert!(validate_name(&store, "", None).is_err());
        assert!(validate_name(&store, "   ", None).is_err());
        assert!(validate_name(&store, "bad\nname", None).is_err());
        assert!(validate_name(&store, &"x".repeat(MAX_NAME_CHARS + 1), None).is_err());
        assert!(
            validate_name(&store, "player 1", None).is_err(),
            "names are unique ignoring case"
        );
        assert_eq!(validate_name(&store, "  Sam  ", None).unwrap(), "Sam");
        assert_eq!(
            validate_name(&store, DEFAULT_NAME, Some(DEFAULT_ID)).unwrap(),
            DEFAULT_NAME
        );
        assert_eq!(create_profile(&base, " Sam ").unwrap().name, "Sam");
        assert!(
            create_profile(&base, "SAM").is_err(),
            "duplicate names are refused"
        );
        assert_eq!(create_profile(&base, "Alex").unwrap().name, "Alex");
        let renamed = rename_active(&base, "Parth").unwrap();
        assert_eq!(renamed.id, DEFAULT_ID);
        assert_eq!(current_name_for_root(&base), "Parth");
        assert!(
            rename_active(&base, "sam").is_err(),
            "cannot rename to another profile"
        );
        assert!(rename_active(&base, "").is_err());
        assert_eq!(load_store(&base).profiles.len(), 3);
        assert_eq!(load_store(&base).active, DEFAULT_ID);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn bad_or_incomplete_registries_fall_back_safely_without_touching_data() {
        let base = temp_root("profiles-corrupt");
        fs::write(base.join("sessions.json"), r#"[{"id":"keep"}]"#).unwrap();
        fs::write(base.join(STORE_FILE), "{not json").unwrap();
        let store = load_store(&base);
        assert_eq!(store.active, DEFAULT_ID);
        assert_eq!(store.profiles.len(), 1);
        assert_eq!(active_root(&base), base);
        assert_eq!(
            fs::read_to_string(base.join("sessions.json")).unwrap(),
            r#"[{"id":"keep"}]"#
        );

        // Missing default and unknown active profile recover to the legacy root.
        fs::write(
            base.join(STORE_FILE),
            r#"{"version":1,"active":"p-missing","profiles":[{"id":"p-other","name":"Other"}]}"#,
        )
        .unwrap();
        let recovered = load_store(&base);
        assert_eq!(recovered.active, DEFAULT_ID);
        assert!(recovered.profiles.iter().any(|p| p.id == DEFAULT_ID));
        assert_eq!(recovered.profiles[0].id, DEFAULT_ID);
        assert_eq!(active_root(&base), base);

        // A valid-looking active id without its folder falls back safely.
        fs::write(
            base.join(STORE_FILE),
            r#"{"version":1,"active":"p-ghost","profiles":[{"id":"default","name":"Player 1"},{"id":"p-ghost","name":"Ghost"}]}"#,
        )
        .unwrap();
        assert_eq!(load_store(&base).active, DEFAULT_ID);
        assert_eq!(active_root(&base), base);
        assert!(set_active(&base, "p-unknown").is_err());
        assert_eq!(load_store(&base).active, DEFAULT_ID);
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn switch_script_restarts_the_same_exe_and_deletes_itself() {
        let body = switch_script(Path::new(r"C:\Apps\Game Hours\gamehours.exe"));
        assert!(body.contains("ping.exe -n 3 127.0.0.1"));
        assert!(body.contains(r#"start "" "C:\Apps\Game Hours\gamehours.exe""#));
        assert!(body.contains(r#"del /f /q "%~f0""#));
        assert!(
            !body.contains("--minimized"),
            "switching opens the dashboard"
        );
        assert!(
            !body.contains("copy ") && !body.contains("move "),
            "no data is moved between profiles"
        );
        let script = Path::new(r"C:\Temp\gamehours-profile-switch.cmd");
        let command = switch_command(script);
        assert_eq!(command.get_program(), "cmd");
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            vec!["/C".to_string(), script.to_string_lossy().into_owned()]
        );
    }
}
