pub const ALL: [&str; 12] = [
    "Steam",
    "Epic",
    "GOG",
    "Xbox",
    "Amazon Games",
    "Riot",
    "Ubisoft",
    "EA",
    "Battle.net",
    "itch",
    "Manual",
    "Other",
];

pub fn normalize(value: &str) -> String {
    let text = value.trim().to_lowercase();
    let store = match text.as_str() {
        "steam" | "steamworks" => "Steam",
        "epic" | "epic games" | "epic games store" => "Epic",
        "gog" | "gog galaxy" | "gog.com" => "GOG",
        "xbox" | "xbox app" | "xbox games" | "microsoft store" | "windows store" | "game pass"
        | "pc game pass" => "Xbox",
        "amazon" | "amazon games" | "amazon games app" => "Amazon Games",
        "riot" | "riot games" => "Riot",
        "ubisoft" | "ubisoft connect" | "uplay" => "Ubisoft",
        "ea" | "ea app" | "origin" | "origin games" => "EA",
        "battle.net" | "battlenet" | "blizzard" => "Battle.net",
        "itch" | "itch.io" => "itch",
        "manual" | "pc" | "local" | "desktop" => "Manual",
        "other" | "other store" => "Other",
        _ => return value.trim().to_string(),
    };
    store.to_string()
}

/// A real store id is not the folder identity this app uses for a plain
/// folder. `dir:name` only keeps two picked folders apart.
pub fn is_store_appid(appid: &str) -> bool {
    let appid = appid.trim();
    !appid.is_empty() && !appid.to_lowercase().starts_with("dir:")
}

/// A store manifest or app-id file inside a game folder. This is the general
/// fact that lets a copied game prove it came from a store, without knowing
/// the person's drive letters or store install paths.
pub fn has_store_manifest(dir: &std::path::Path) -> bool {
    let dir = if dir.is_file() {
        match dir.parent() {
            Some(parent) => parent,
            None => return false,
        }
    } else {
        dir
    };
    if dir.join("__Installer").is_dir() {
        return true;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        matches!(
            name.as_str(),
            "steam_appid.txt"
                | "steam_appid"
                | "microsoftgame.config"
                | "appxmanifest.xml"
                | "uplay_install.manifest"
        ) || name.starts_with("goggame-") && name.ends_with(".info")
            || name.ends_with(".item")
    })
}

/// The app id a game folder carries. Files win over the folder name.
pub fn appid_from_dir(dir: &std::path::Path) -> Option<String> {
    let dir = if dir.is_file() { dir.parent()? } else { dir };
    for name in ["steam_appid.txt", "steam_appid"] {
        if let Ok(text) = std::fs::read_to_string(dir.join(name)) {
            if let Some(id) = text.lines().next().map(str::trim) {
                if is_store_appid(id) && id.chars().all(|ch| ch.is_ascii_digit()) {
                    return Some(id.to_string());
                }
            }
        }
    }
    for name in ["MicrosoftGame.config", "MicrosoftGame.Config"] {
        if let Ok(text) = std::fs::read_to_string(dir.join(name)) {
            if let Some(id) = xbox_appid_from_config(&text) {
                return Some(id);
            }
        }
    }
    if let Ok(text) = std::fs::read_to_string(dir.join("uplay_install.manifest")) {
        if let Some(id) = uplay_appid_from_manifest(&text) {
            return Some(id);
        }
    }
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.starts_with("goggame-") && name.ends_with(".info") {
                if let Some(id) = gog_appid_from_file(&entry.path()) {
                    return Some(id);
                }
            }
            if name.ends_with(".item") {
                if let Ok(text) = std::fs::read_to_string(entry.path()) {
                    if let Some(id) = epic_appid_from_json(&text) {
                        return Some(id);
                    }
                }
            }
        }
    }
    None
}

/// Epic `.item` manifests can be in ProgramData or next to a copied install.
/// `AppName` is the stable store id; `CatalogItemId` is a fallback.
pub fn epic_appid_from_json(text: &str) -> Option<String> {
    let value = serde_json::from_str::<serde_json::Value>(text).ok()?;
    ["AppName", "CatalogItemId", "MainGameAppName"]
        .iter()
        .find_map(|key| {
            value
                .get(*key)
                .and_then(|item| item.as_str())
                .map(str::trim)
                .filter(|id| is_store_appid(id))
                .map(str::to_string)
        })
}

/// GOG galaxy info files are named `goggame-<id>.info`. Some copies only
/// carry the id in the JSON body.
pub fn gog_appid_from_file(path: &std::path::Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    let stem = name.strip_prefix("goggame-")?.strip_suffix(".info")?.trim();
    if is_store_appid(stem) {
        return Some(stem.to_string());
    }
    let text = std::fs::read_to_string(path).ok()?;
    let value = serde_json::from_str::<serde_json::Value>(&text).ok()?;
    ["gameId", "gameID", "id"]
        .iter()
        .find_map(|key| value.get(*key).map(|item| item.to_string()))
        .map(|id| id.trim_matches('"').to_string())
        .filter(|id| is_store_appid(id))
}

/// Xbox installs carry `MicrosoftGame.config` with an `Identity Name`.
pub fn xbox_appid_from_config(text: &str) -> Option<String> {
    let re = regex::Regex::new(r#"(?is)<Identity\b[^>]*\bName\s*=\s*"([^"]+)""#).ok()?;
    let id = re.captures(text)?.get(1)?.as_str().trim();
    is_store_appid(id).then(|| id.to_string())
}

/// Ubisoft installers carry a `game_code` in `uplay_install.manifest`.
pub fn uplay_appid_from_manifest(text: &str) -> Option<String> {
    let re = regex::Regex::new(r#"(?is)<game_code>\s*([^<]+?)\s*</game_code>"#).ok()?;
    let id = re.captures(text)?.get(1)?.as_str().trim();
    is_store_appid(id).then(|| id.to_string())
}

pub fn from_path(path: &str) -> String {
    let lower = path.to_lowercase();
    if lower.contains("\\steamapps\\") || lower.contains("\\steam\\") {
        "Steam".into()
    } else if lower.contains("\\epic games\\") {
        "Epic".into()
    } else if lower.contains("\\gog games\\") || lower.contains("\\gog galaxy\\") {
        "GOG".into()
    } else if lower.contains("\\xboxgames\\") || lower.contains("\\windowsapps\\") {
        "Xbox".into()
    } else if lower.contains("\\amazon games\\") {
        "Amazon Games".into()
    } else if lower.contains("\\riot games\\") {
        "Riot".into()
    } else if lower.contains("\\ubisoft") {
        "Ubisoft".into()
    } else if lower.contains("\\ea games\\") || lower.contains("\\origin games\\") {
        "EA".into()
    } else if lower.contains("\\battle.net\\") {
        "Battle.net".into()
    } else if lower.contains("\\itch") {
        "itch".into()
    } else {
        "Other".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn make_dir() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("gh-store-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("fixture folder");
        dir
    }

    #[test]
    fn a_folder_can_prove_its_steam_app_id() {
        let dir = make_dir();
        fs::write(dir.join("steam_appid.txt"), "900001").expect("appid");
        assert!(has_store_manifest(&dir));
        assert_eq!(appid_from_dir(&dir).as_deref(), Some("900001"));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn gog_and_epic_manifests_give_real_app_ids() {
        let dir = make_dir();
        let gog = dir.join("goggame-1207658924.info");
        fs::write(&gog, r#"{"gameId": "1207658924"}"#).expect("gog info");
        assert_eq!(gog_appid_from_file(&gog).as_deref(), Some("1207658924"));
        let epic = make_dir();
        let item = epic.join("Fixture.item");
        fs::write(
            &item,
            r#"{"DisplayName":"Fixture Game","InstallLocation":"D:\\Epic Games\\Fixture","AppName":"FixtureApp"}"#,
        )
        .expect("epic item");
        assert_eq!(appid_from_dir(&epic).as_deref(), Some("FixtureApp"));
        let _ = fs::remove_dir_all(dir);
        let _ = fs::remove_dir_all(epic);
    }

    #[test]
    fn amazon_games_and_xbox_paths_keep_their_real_store() {
        assert_eq!(normalize("amazon games"), "Amazon Games");
        assert_eq!(normalize("Xbox app"), "Xbox");
        assert_eq!(
            from_path(r"D:\Amazon Games\Library\Hades II\Hades2.exe"),
            "Amazon Games"
        );
        assert_eq!(
            from_path(r"C:\XboxGames\Forza Horizon 5\Content\ForzaHorizon5.exe"),
            "Xbox"
        );
        assert_eq!(
            from_path(r"C:\Program Files\WindowsApps\Microsoft.Game_1.0\game.exe"),
            "Xbox"
        );
        assert!(ALL.contains(&"Amazon Games"));
    }

    #[test]
    fn xbox_and_ubisoft_configs_give_ids() {
        assert_eq!(
            xbox_appid_from_config(
                r#"<Game><Identity Name="FixtureXbox" Publisher="Fixture" /></Game>"#
            )
            .as_deref(),
            Some("FixtureXbox")
        );
        assert_eq!(
            uplay_appid_from_manifest("<installer><game_code>FixtureUplay</game_code></installer>")
                .as_deref(),
            Some("FixtureUplay")
        );
    }

    #[test]
    fn an_installer_folder_is_store_evidence_without_an_id() {
        let dir = make_dir();
        fs::create_dir_all(dir.join("__Installer")).expect("installer folder");
        assert!(has_store_manifest(&dir));
        assert_eq!(appid_from_dir(&dir), None);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_plain_folder_has_no_store_evidence() {
        let dir = make_dir();
        fs::write(dir.join("readme.txt"), "plain").expect("readme");
        assert!(!has_store_manifest(&dir));
        assert_eq!(appid_from_dir(&dir), None);
        let _ = fs::remove_dir_all(dir);
    }
}
