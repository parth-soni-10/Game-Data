//! Co-op match: games you and a Steam friend both own where neither has
//! recorded play time. Reads the real Steam friends list and public games XML
//! with the user's own Steam Web API key and SteamID64; private friends or
//! profiles are reported, never guessed.

use std::time::Duration;

use crate::imports::StoreGame;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoopMatch {
    pub game: String,
    pub appid: String,
    pub friends: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoopScan {
    pub matches: Vec<CoopMatch>,
    pub friends_checked: usize,
    pub friends_skipped: usize,
    pub note: String,
}

pub fn friends_url(api_key: &str, steam_id: &str) -> Result<String, String> {
    let key = api_key.trim();
    let id = steam_id.trim();
    if key.is_empty() {
        return Err(
            "Add a Steam Web API key in config.json to read your Steam friends list.".into(),
        );
    }
    if id.len() != 17 || !id.chars().all(|ch| ch.is_ascii_digit()) {
        return Err("Add a numeric 17-digit SteamID64 in config.json.".into());
    }
    Ok(format!(
        "https://api.steampowered.com/ISteamUser/GetFriendList/v1/?key={key}&steamid={id}&relationship=friend"
    ))
}

/// Parse Steam's real GetFriendList response. Only 17-digit SteamIDs count.
pub fn parse_friends_list(body: &str) -> Result<Vec<String>, String> {
    let value: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| "Steam returned an unreadable friends list.".to_string())?;
    if let Some(response) = value.get("response") {
        if response.get("friends").is_none() {
            // A private friends list has an empty response object.
            if response
                .as_object()
                .map(|map| map.is_empty())
                .unwrap_or(false)
            {
                return Err("Steam friends list is private or empty.".into());
            }
        }
    }
    let mut out = Vec::new();
    let friend_rows = value
        .get("friendslist")
        .and_then(|list| list.get("friends"))
        .and_then(|rows| rows.as_array())
        .or_else(|| {
            value
                .get("response")
                .and_then(|r| r.get("friends"))
                .and_then(|rows| rows.as_array())
        })
        .cloned()
        .unwrap_or_default();
    for row in friend_rows {
        let id = row
            .get("steamid")
            .or_else(|| row.get("steamid64"))
            .and_then(|value| value.as_str())
            .unwrap_or_default()
            .trim();
        if id.len() == 17
            && id.chars().all(|ch| ch.is_ascii_digit())
            && !out.iter().any(|old| old == id)
        {
            out.push(id.to_string());
        }
    }
    if out.is_empty() {
        return Err("Steam returned no public friends for this account.".into());
    }
    Ok(out)
}

fn key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Games both own with no recorded play time on either side. A friend can
/// appear only once per game.
pub fn coop_matches(
    own: &[StoreGame],
    friends: &[(String, Vec<StoreGame>)],
    locally_played: &[String],
) -> Vec<CoopMatch> {
    let mut played: Vec<String> = locally_played.iter().map(|name| key(name)).collect();
    played.sort();
    played.dedup();
    let mut own_unstarted: Vec<(&str, &str)> = own
        .iter()
        .filter(|game| game.hours.unwrap_or(0.0) <= 0.0)
        .filter(|game| !played.binary_search(&key(&game.name)).is_ok())
        .map(|game| (game.name.as_str(), game.appid.as_str()))
        .collect();
    own_unstarted.sort_by_key(|(name, _)| name.to_lowercase());
    let mut out: Vec<CoopMatch> = Vec::new();
    for (name, appid) in own_unstarted {
        let wanted = key(name);
        let mut who = Vec::new();
        for (friend_id, library) in friends {
            if library
                .iter()
                .any(|game| key(&game.name) == wanted && game.hours.unwrap_or(0.0) <= 0.0)
            {
                who.push(friend_id.clone());
            }
        }
        if !who.is_empty() {
            if let Some(existing) = out.iter_mut().find(|row| key(&row.game) == wanted) {
                for id in who {
                    if !existing.friends.contains(&id) {
                        existing.friends.push(id);
                    }
                }
            } else {
                out.push(CoopMatch {
                    game: name.to_string(),
                    appid: appid.to_string(),
                    friends: who,
                });
            }
        }
    }
    out.sort_by_key(|row| row.game.to_lowercase());
    out
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(20))
        .user_agent("GameHours/2 (+https://gamehours.pages.dev)")
        .build()
}

impl crate::shared::Shared {
    /// Read the real Steam friends list and each public friend library, then
    /// match unstarted shared games. Network failures are reported, not cached.
    pub fn coop_scan(&self) -> Result<CoopScan, String> {
        let config = self.config();
        let own = self.import_cache().games;
        if own.is_empty() {
            return Err(
                "Import your public Steam library first in Settings > Store imports.".into(),
            );
        }
        let url = friends_url(&config.steam_api_key, &config.steam_id)?;
        let body = agent()
            .get(&url)
            .call()
            .map_err(|err| format!("Steam friends list could not be fetched: {err}"))?
            .into_string()
            .map_err(|_| "Steam friends list was unreadable.".to_string())?;
        let friends = parse_friends_list(&body)?;
        let mut libraries = Vec::new();
        let mut skipped = 0usize;
        for id in friends.iter().take(25) {
            let Ok(games_url) = crate::imports::steam_games_url(id) else {
                skipped += 1;
                continue;
            };
            let text = match agent().get(&games_url).call() {
                Ok(res) => res.into_string().ok(),
                Err(_) => None,
            };
            match text {
                Some(text) => match crate::imports::parse_steam_games_xml(&text) {
                    Ok(games) => libraries.push((id.clone(), games)),
                    Err(_) => skipped += 1,
                },
                None => skipped += 1,
            }
        }
        let played: Vec<String> = self
            .sessions
            .records()
            .into_iter()
            .filter(|session| !session.deleted && session.duration > 0)
            .map(|session| session.game)
            .collect();
        let matches = coop_matches(&own, &libraries, &played);
        if matches.is_empty() && libraries.is_empty() {
            return Err("Steam returned no readable public friend libraries. Check your API key, SteamID64 and that friends have public game details.".into());
        }
        let note = format!(
            "Checked {} friend librar{}; {} could not be read (private or unavailable). Matches use public profiles only.",
            libraries.len(),
            if libraries.len() == 1 { "y" } else { "ies" },
            skipped
        );
        Ok(CoopScan {
            matches,
            friends_checked: libraries.len(),
            friends_skipped: skipped,
            note,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(appid: &str, name: &str, hours: Option<f64>) -> StoreGame {
        StoreGame {
            appid: appid.into(),
            name: name.into(),
            hours,
            hours_last_two_weeks: None,
        }
    }

    #[test]
    fn friends_url_needs_a_real_key_and_steamid64() {
        let url = friends_url("KEY", "76561198000000000").expect("url");
        assert!(url.starts_with("https://api.steampowered.com/ISteamUser/GetFriendList/v1/?key=KEY&steamid=76561198000000000"));
        assert!(friends_url("", "76561198000000000").is_err());
        assert!(friends_url("KEY", "abc").is_err());
    }

    #[test]
    fn parse_real_friends_response_and_reject_private_or_empty() {
        let body = r#"{"friendslist":{"friends":[{"steamid":"76561198000000001","relationship":"friend","friend_since":1},{"steamid":"bad"},{"steamid":"76561198000000001"}]}}"#;
        assert_eq!(
            parse_friends_list(body).unwrap(),
            vec!["76561198000000001".to_string()]
        );
        assert!(parse_friends_list(r#"{"friendslist":{"friends":[]}}"#).is_err());
        assert!(parse_friends_list(r#"{"response":{}}"#)
            .unwrap_err()
            .contains("private"));
        assert!(parse_friends_list("not json").is_err());
    }

    #[test]
    fn coop_match_finds_unstarted_shared_games_only() {
        let own = vec![
            game("1", "Hades II", None),
            game("2", "Celeste", Some(12.0)),
            game("3", "portal 2", Some(0.0)),
            game("4", "Local Played", None),
        ];
        let friends = vec![
            (
                "friend1".to_string(),
                vec![
                    game("10", "Hades II", Some(0.0)),
                    game("11", "Celeste", None),
                    game("12", "Portal 2", None),
                    game("13", "Only Friend", None),
                ],
            ),
            (
                "friend2".to_string(),
                vec![
                    game("20", "Hades II", Some(5.0)),
                    game("21", "Portal 2", None),
                ],
            ),
        ];
        let matches = coop_matches(&own, &friends, &["Local Played".to_string()]);
        assert_eq!(matches.len(), 2, "{matches:?}");
        assert_eq!(matches[0].game, "Hades II");
        assert_eq!(matches[0].friends, vec!["friend1"]);
        assert_eq!(matches[1].game, "portal 2");
        assert_eq!(matches[1].friends, vec!["friend1", "friend2"]);
    }
}
