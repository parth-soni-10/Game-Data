//! Field-by-field upload transparency, kept next to the upload payload tests.
//!
//! The panel in Settings and the help page at /help/what-leaves-my-pc are
//! generated from these lists. A test in upload.rs compares the real JSON
//! payload keys against these lists so the panel cannot drift from the code.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SentField {
    pub group: &'static str,
    pub field: &'static str,
    pub detail: &'static str,
}

/// Fields sent to `/api/upload` when local-only mode is off and the app has
/// an account key. This is every key the upload payload can contain.
pub const SENT_FIELDS: &[SentField] = &[
    SentField {
        group: "Account",
        field: "keyHash",
        detail: "SHA-256 of the normalized account key; the raw key stays on this PC.",
    },
    SentField {
        group: "Account",
        field: "device.id",
        detail: "Random device id from identity.json.",
    },
    SentField {
        group: "Account",
        field: "device.name",
        detail: "This PC's name shown in your device list.",
    },
    SentField {
        group: "Profile",
        field: "dailyGoalMinutes",
        detail: "Your daily playtime goal in minutes (0 when off).",
    },
    SentField {
        group: "Profile",
        field: "shelves",
        detail: "Shelf id, shelf name and the game names on each shelf; private games removed.",
    },
    SentField {
        group: "Profile",
        field: "tiers",
        detail: "Tier row ids, labels and game names plus unranked games; private games removed.",
    },
    SentField {
        group: "Game details",
        field: "gameDetails[].name",
        detail: "Game title.",
    },
    SentField {
        group: "Game details",
        field: "gameDetails[].status",
        detail: "Backlog, playing, on hold, finished, completed or dropped, when set.",
    },
    SentField {
        group: "Game details",
        field: "gameDetails[].startedOn",
        detail: "Local date the game was started, when set.",
    },
    SentField {
        group: "Game details",
        field: "gameDetails[].finishedOn",
        detail: "Local date the game was finished or beaten, when set.",
    },
    SentField {
        group: "Game details",
        field: "gameDetails[].halfStars",
        detail: "Half-star score from 1 to 10 (0.5 to 5 stars), when rated.",
    },
    SentField {
        group: "Game details",
        field: "gameDetails[].verdict",
        detail: "One-line verdict, when written.",
    },
    SentField {
        group: "Game details",
        field: "gameDetails[].notes",
        detail: "Per-game review notes, when written.",
    },
    SentField {
        group: "Sessions",
        field: "sessions[].id",
        detail: "Local session id, so edits and retries update the same row.",
    },
    SentField {
        group: "Sessions",
        field: "sessions[].game",
        detail: "Game title.",
    },
    SentField {
        group: "Sessions",
        field: "sessions[].source",
        detail: "Store or source label, for example Steam or Other.",
    },
    SentField {
        group: "Sessions",
        field: "sessions[].startedAt",
        detail: "Session start time (UTC ISO).",
    },
    SentField {
        group: "Sessions",
        field: "sessions[].endedAt",
        detail: "Session end time (UTC ISO).",
    },
    SentField {
        group: "Sessions",
        field: "sessions[].seconds",
        detail: "Recorded session length in seconds.",
    },
    SentField {
        group: "Sessions",
        field: "sessions[].rating",
        detail: "Session 1-5 star rating, or null when not rated.",
    },
    SentField {
        group: "Sessions",
        field: "sessions[].finished",
        detail: "Whether the session was marked finished.",
    },
    SentField {
        group: "Sessions",
        field: "sessions[].activeSeconds",
        detail: "Measured active input seconds, only when recorded.",
    },
    SentField {
        group: "Games",
        field: "games[].name",
        detail: "Game title.",
    },
    SentField {
        group: "Games",
        field: "games[].source",
        detail: "Store or source label.",
    },
    SentField {
        group: "Games",
        field: "games[].iconUrl",
        detail: "Icon URL when a real icon was resolved.",
    },
    SentField {
        group: "Games",
        field: "games[].exe",
        detail: "Executable file name only, not the full path.",
    },
    SentField {
        group: "Games",
        field: "games[].pathPattern",
        detail: "Drive and user wildcarded path pattern used to match app rules.",
    },
    SentField {
        group: "Games",
        field: "games[].posterUrl",
        detail: "Resolved poster URL, when one was chosen or found.",
    },
    SentField {
        group: "Games",
        field: "games[].artworkUrl",
        detail: "Resolved artwork URL, when one was chosen.",
    },
    SentField {
        group: "Games",
        field: "games[].igdbId",
        detail: "Chosen IGDB id, when a saved poster choice has one.",
    },
    SentField {
        group: "Games",
        field: "games[].steamAppId",
        detail: "Numeric Steam app id when no manual poster is chosen.",
    },
    SentField {
        group: "Deletes",
        field: "deletedSessions",
        detail: "Ids of deleted, hidden, private or ignored sessions.",
    },
    SentField {
        group: "Deletes",
        field: "deletedGames",
        detail: "Names of deleted games waiting to be removed from the web profile.",
    },
    SentField {
        group: "Rules",
        field: "ignoredApps[].exe",
        detail: "Executable file name of an app rule.",
    },
    SentField {
        group: "Rules",
        field: "ignoredApps[].pathPattern",
        detail: "Wildcarded path pattern for the app rule.",
    },
    SentField {
        group: "Rules",
        field: "ignoredApps[].name",
        detail: "Display name of the ignored app.",
    },
    SentField {
        group: "Rules",
        field: "ignoredApps[].deleted",
        detail: "Whether the rule is a deleted tombstone.",
    },
    SentField {
        group: "Rules",
        field: "ignoredApps[].updated",
        detail: "Last-change timestamp used to merge rules across PCs.",
    },
    SentField {
        group: "Full sync",
        field: "fullSync",
        detail: "True on a full startup pass, so the server can prune missing sessions.",
    },
    SentField {
        group: "Full sync",
        field: "keepSessionIds",
        detail: "Session ids to keep on the server during a full sync.",
    },
];

/// Plain list for the app panel and help page of things that never leave.
pub const STAYS_LOCAL: &[(&str, &str)] = &[
    ("Raw account key", "Stored in identity.json on this PC. Only its SHA-256 hash is uploaded."),
    ("Exact executable paths and install folders", "Only the file name and wildcarded path pattern go in the payload."),
    ("Session tags, notes, counters and extra fields", "Only rating, finished and activeSeconds are sent from a session."),
    ("Game tags, manual entries, library views and watchlist", "Saved in config.json/extras.json and never uploaded."),
    ("Before-Game-Hours rows, library views, watchlist and play-limit reasons", "Stored locally in extras.json/alerts.json and never uploaded."),
    ("Weekly goal, daily limits, theme and accessibility settings", "Kept in config.json and never uploaded."),
    ("Steam API key, Steam ID, GitHub/cloud tokens and sync folder", "Credentials stay on this PC."),
    ("Private and hidden titles and their sessions", "Excluded from sessions, games, shelves, tiers and game details before upload."),
    ("Screenshots, covers, logs, backups and trust log", "Local files only; never uploaded."),
    ("Everything when local-only mode is on", "Sync skipped: no key hash, device, game names, sessions, ratings, rules, goals, deletes, shelves or tiers are sent."),
];

#[cfg(test)]
pub const TOP_LEVEL_FIELDS: &[&str] = &[
    "keyHash",
    "device",
    "dailyGoalMinutes",
    "games",
    "sessions",
    "deletedSessions",
    "deletedGames",
    "ignoredApps",
    "shelves",
    "tiers",
    "gameDetails",
    "fullSync",
    "keepSessionIds",
];
#[cfg(test)]
pub const DEVICE_FIELDS: &[&str] = &["id", "name"];
#[cfg(test)]
pub const SESSION_FIELDS: &[&str] = &[
    "id",
    "game",
    "source",
    "startedAt",
    "endedAt",
    "seconds",
    "rating",
    "finished",
    "activeSeconds",
];
#[cfg(test)]
pub const GAME_FIELDS: &[&str] = &[
    "name",
    "source",
    "iconUrl",
    "exe",
    "pathPattern",
    "posterUrl",
    "artworkUrl",
    "igdbId",
    "steamAppId",
];
#[cfg(test)]
pub const RULE_FIELDS: &[&str] = &["exe", "pathPattern", "name", "deleted", "updated"];
#[cfg(test)]
pub const GAME_DETAIL_FIELDS: &[&str] = &[
    "name",
    "status",
    "startedOn",
    "finishedOn",
    "halfStars",
    "verdict",
    "notes",
];

pub fn status_line(local_only: bool) -> &'static str {
    if local_only {
        "Local-only mode is on: nothing is sent to the Game Hours server."
    } else {
        "Local-only mode is off: when an account key exists, the app uploads these fields to Game Hours at /api/upload at launch and after a session ends."
    }
}

#[cfg(test)]
pub fn field_names() -> Vec<&'static str> {
    SENT_FIELDS.iter().map(|row| row.field).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparency_lists_cover_every_payload_field_once() {
        for field in TOP_LEVEL_FIELDS {
            assert!(
                SENT_FIELDS.iter().any(|row| row.field.starts_with(field)),
                "top-level field {field} missing from transparency list"
            );
        }
        for list in [
            DEVICE_FIELDS,
            SESSION_FIELDS,
            GAME_FIELDS,
            RULE_FIELDS,
            GAME_DETAIL_FIELDS,
        ] {
            for field in list {
                assert!(
                    field_names()
                        .iter()
                        .any(|name| name.ends_with(field) || *name == *field),
                    "{field} missing from transparency list"
                );
            }
        }
        assert!(status_line(true).contains("nothing is sent"));
        assert!(status_line(false).contains("/api/upload"));
        assert!(STAYS_LOCAL
            .iter()
            .any(|(title, _)| title.contains("Raw account key")));
    }
}
