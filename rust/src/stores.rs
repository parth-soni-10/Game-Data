pub const ALL: [&str; 11] = [
    "Steam",
    "Epic",
    "GOG",
    "Xbox",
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

pub fn is_known(value: &str) -> bool {
    let normalized = normalize(value);
    ALL.iter().any(|store| *store == normalized)
}
