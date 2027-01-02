//! Cloud gaming and remote play session support.
//!
//! On Windows the streaming client runs on this PC while the game runs on
//! another machine. Two clients have a separate local process that can be
//! named honestly:
//!
//! - GeForce NOW: `GeForceNOW.exe` (and its `GeForceNOWStreamer.exe` helper)
//! - Steam Link / Steam Remote Play: `streaming_client.exe`
//!
//! Xbox Cloud Gaming runs in a web browser at xbox.com/play or inside the
//! Xbox app. The Xbox app also launches local PC Game Pass games, so a local
//! process cannot prove a cloud session. The player can name it on the session
//! instead; the app never guesses it from a browser or the Xbox app.

use serde::{Deserialize, Serialize};

use crate::procs::Snapshot;

/// A streaming client that can own a cloud-gaming session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CloudClient {
    GeForceNow,
    XboxCloudGaming,
    SteamLink,
}

impl CloudClient {
    pub const ALL: [CloudClient; 3] = [Self::GeForceNow, Self::XboxCloudGaming, Self::SteamLink];

    /// Stable key saved in the session record and API output.
    pub fn key(self) -> &'static str {
        match self {
            Self::GeForceNow => "geforce-now",
            Self::XboxCloudGaming => "xbox-cloud-gaming",
            Self::SteamLink => "steam-link",
        }
    }

    /// Player-facing name.
    pub fn label(self) -> &'static str {
        match self {
            Self::GeForceNow => "GeForce Now",
            Self::XboxCloudGaming => "Xbox Cloud Gaming",
            Self::SteamLink => "Steam Link",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value
            .trim()
            .to_lowercase()
            .replace(' ', "-")
            .replace('_', "-")
            .as_str()
        {
            "geforce-now" | "geforcenow" => Some(Self::GeForceNow),
            "xbox-cloud-gaming" | "xbox-cloud" | "xcloud" => Some(Self::XboxCloudGaming),
            "steam-link" | "steamlink" | "steam-remote-play" => Some(Self::SteamLink),
            _ => None,
        }
    }

    /// The client for a real local streaming process name or path. Xbox Cloud
    /// Gaming has no separate process, so it is never returned here.
    pub fn from_process(name: &str) -> Option<Self> {
        let base = name
            .trim()
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or("")
            .trim()
            .to_lowercase();
        let stem = base.strip_suffix(".exe").unwrap_or(&base);
        match stem {
            "geforcenow" | "geforcenowstreamer" => Some(Self::GeForceNow),
            "streaming_client" => Some(Self::SteamLink),
            _ => None,
        }
    }
}

/// Detect a running cloud or remote-play client in a process snapshot.
/// GeForce NOW wins when more than one client is open.
pub fn detect_running(snapshot: &Snapshot) -> Option<CloudClient> {
    let mut found = None;
    for name in snapshot
        .entries
        .iter()
        .map(|entry| entry.name.as_str())
        .chain(snapshot.by_name.keys().map(String::as_str))
    {
        let Some(client) = CloudClient::from_process(name) else {
            continue;
        };
        if client == CloudClient::GeForceNow {
            return Some(client);
        }
        if found.is_none() {
            found = Some(client);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::procs::ProcEntry;
    use std::collections::HashSet;

    #[test]
    fn known_client_processes_are_named_and_other_apps_are_not() {
        assert_eq!(
            CloudClient::from_process("GeForceNOW.exe"),
            Some(CloudClient::GeForceNow)
        );
        assert_eq!(
            CloudClient::from_process(
                r"C:\Program Files\NVIDIA Corporation\GeForceNOW\GeForceNOW.exe"
            ),
            Some(CloudClient::GeForceNow)
        );
        assert_eq!(
            CloudClient::from_process("GeForceNOWStreamer.exe"),
            Some(CloudClient::GeForceNow)
        );
        assert_eq!(
            CloudClient::from_process("streaming_client.exe"),
            Some(CloudClient::SteamLink)
        );
        // A browser and the Xbox app are not proof of a cloud session.
        assert_eq!(CloudClient::from_process("chrome.exe"), None);
        assert_eq!(CloudClient::from_process("msedge.exe"), None);
        assert_eq!(CloudClient::from_process("XboxPcApp.exe"), None);
        assert_eq!(CloudClient::from_process("steam.exe"), None);
        assert_eq!(CloudClient::from_process(""), None);
    }

    #[test]
    fn keys_and_labels_round_trip_for_every_client() {
        for client in CloudClient::ALL {
            assert_eq!(CloudClient::from_key(client.key()), Some(client));
            assert!(!client.label().is_empty());
        }
        assert_eq!(
            CloudClient::from_key("Xbox Cloud Gaming"),
            Some(CloudClient::XboxCloudGaming)
        );
        assert_eq!(CloudClient::from_key("not a client"), None);
        assert_eq!(
            serde_json::to_string(&CloudClient::GeForceNow).unwrap(),
            "\"geforce-now\""
        );
    }

    #[test]
    fn detect_running_reads_real_process_names_and_never_guesses_xbox() {
        let empty = Snapshot::default();
        assert_eq!(detect_running(&empty), None);

        let mut browser = Snapshot::default();
        browser
            .by_name
            .insert("msedge.exe".into(), HashSet::from([10]));
        assert_eq!(detect_running(&browser), None);

        let mut by_name = Snapshot::default();
        by_name
            .by_name
            .insert("streaming_client.exe".into(), HashSet::from([12]));
        assert_eq!(detect_running(&by_name), Some(CloudClient::SteamLink));

        let mut entries = Snapshot::default();
        entries.entries.push(ProcEntry {
            pid: 20,
            name: "GeForceNOW.exe".into(),
            exe: r"C:\Users\player\AppData\Local\NVIDIA Corporation\GeForceNOW\CEF\GeForceNOW.exe"
                .into(),
            memory: 0,
            cpu: 0.0,
            start_time: 0,
            parent_pid: None,
            command_line: String::new(),
        });
        assert_eq!(detect_running(&entries), Some(CloudClient::GeForceNow));
    }
}
