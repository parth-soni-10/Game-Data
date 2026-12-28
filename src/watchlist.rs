//! Unreleased game release watch with real Steam release dates and calendar export.
//!
//! Dates come only from Steam's public appdetails endpoint. A game with no
//! real date is refused instead of inventing one. The calendar export writes a
//! plain iCalendar file with all-day events for entries that have a full date.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct WatchEntry {
    pub appid: String,
    pub name: String,
    /// ISO date (YYYY-MM-DD) or the exact Steam text when it is not a full date.
    pub release_date: String,
    pub coming_soon: bool,
    pub fetched_at: String,
}

fn clean_appid(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 12 || !trimmed.chars().all(|ch| ch.is_ascii_digit()) {
        return Err("Enter a numeric Steam app id, for example 1145360.".into());
    }
    if trimmed == "0" {
        return Err("Enter a real Steam app id.".into());
    }
    Ok(trimmed.to_string())
}

/// Convert Steam's common release date strings into a full ISO date when one
/// is present. Partial strings such as "2026" stay as Steam wrote them.
pub fn parse_release_date(raw: &str) -> Option<String> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    for format in ["%d %b, %Y", "%d %B, %Y", "%b %d, %Y", "%B %d, %Y"] {
        if let Ok(date) = chrono::NaiveDate::parse_from_str(text, format) {
            return Some(date.format("%Y-%m-%d").to_string());
        }
    }
    if chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok() {
        return Some(text.to_string());
    }
    if text.eq_ignore_ascii_case("coming soon") || text.eq_ignore_ascii_case("to be announced") {
        return None;
    }
    Some(text.to_string())
}

/// Parse the real Steam appdetails answer for one app id.
pub fn parse_appdetails(json: &str, appid: &str, fetched_at: &str) -> Result<WatchEntry, String> {
    let appid = clean_appid(appid)?;
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|_| "Steam returned an unreadable release date answer.".to_string())?;
    let entry = value
        .get(&appid)
        .ok_or_else(|| "Steam returned no entry for that app id.".to_string())?;
    if entry.get("success").and_then(|value| value.as_bool()) != Some(true) {
        return Err("Steam has no public app details for that app id.".into());
    }
    let data = entry
        .get("data")
        .ok_or_else(|| "Steam returned no details for that app.".to_string())?;
    let name = data
        .get("name")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .trim()
        .to_string();
    if name.is_empty() {
        return Err("Steam returned no name for that app.".into());
    }
    let coming_soon = data
        .get("release_date")
        .and_then(|value| value.get("coming_soon"))
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    let raw_date = data
        .get("release_date")
        .and_then(|value| value.get("date"))
        .and_then(|value| value.as_str())
        .unwrap_or_default();
    let Some(release_date) = parse_release_date(raw_date) else {
        return Err("Steam has no real release date for this game yet.".into());
    };
    Ok(WatchEntry {
        appid,
        name,
        release_date,
        coming_soon,
        fetched_at: fetched_at.to_string(),
    })
}

/// Read the release date for one app id from Steam's public store API.
pub fn fetch_steam_release(appid: &str) -> Result<WatchEntry, String> {
    let appid = clean_appid(appid)?;
    let url = format!("https://store.steampowered.com/api/appdetails?appids={appid}&cc=us&l=en");
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("GameHours/2 (+https://gamehours.pages.dev)")
        .build();
    let response = agent.get(&url).call().map_err(|err| match err {
        ureq::Error::Status(code, _) => format!("Steam release lookup failed (HTTP {code})."),
        _ => "Steam release lookup is offline. Check the connection and try again.".to_string(),
    })?;
    let body = response
        .into_string()
        .map_err(|_| "Steam returned an unreadable release date answer.".to_string())?;
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    parse_appdetails(&body, &appid, &today)
}

fn ics_escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace(['\r', '\n'], " ")
}

/// Build a real iCalendar feed for entries that have a full ISO date.
pub fn calendar_ics(entries: &[WatchEntry]) -> String {
    let mut out = String::from(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Game Hours//Release Watch//EN\r\nCALSCALE:GREGORIAN\r\n",
    );
    let mut written = 0usize;
    for entry in entries {
        let Ok(date) = chrono::NaiveDate::parse_from_str(entry.release_date.trim(), "%Y-%m-%d")
        else {
            continue;
        };
        let start = date.format("%Y%m%d").to_string();
        let next = (date + chrono::Duration::days(1))
            .format("%Y%m%d")
            .to_string();
        let uid = format!(
            "gamehours-release-{}-{}@gamehours.pages.dev",
            entry.appid, start
        );
        out.push_str("BEGIN:VEVENT\r\n");
        out.push_str(&format!("UID:{uid}\r\n"));
        out.push_str(&format!("DTSTAMP:{start}T000000Z\r\n"));
        out.push_str(&format!("DTSTART;VALUE=DATE:{start}\r\n"));
        out.push_str(&format!("DTEND;VALUE=DATE:{next}\r\n"));
        out.push_str(&format!("SUMMARY:{}\r\n", ics_escape(&entry.name)));
        out.push_str("END:VEVENT\r\n");
        written += 1;
    }
    if written == 0 {
        out.push_str("X-GAMEHOURS-NOTE:No dated release entries\r\n");
    }
    out.push_str("END:VCALENDAR\r\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_appdetails_parser_keeps_real_dates_and_rejects_missing_ones() {
        let json = r#"{
            "1145360": {"success": true, "data": {
                "name": "Hades II",
                "release_date": {"coming_soon": true, "date": "12 Feb, 2027"}
            }}
        }"#;
        let entry = parse_appdetails(json, "1145360", "2026-12-27").expect("entry");
        assert_eq!(entry.name, "Hades II");
        assert_eq!(entry.release_date, "2027-02-12");
        assert!(entry.coming_soon);
        let tba = r#"{"1":{"success":true,"data":{"name":"Mystery","release_date":{"coming_soon":true,"date":"To be announced"}}}}"#;
        assert!(parse_appdetails(tba, "1", "2026-12-27").is_err());
        assert!(parse_appdetails(r#"{"1":{"success":false}}"#, "1", "2026-12-27").is_err());
        assert!(parse_appdetails("not json", "1", "2026-12-27").is_err());
        assert!(clean_appid("abc").is_err());
        assert!(clean_appid("0").is_err());
        assert_eq!(parse_release_date("2026").as_deref(), Some("2026"));
    }

    #[test]
    fn calendar_export_writes_all_day_events_and_skips_partial_dates() {
        let entries = vec![
            WatchEntry {
                appid: "1145360".into(),
                name: "Hades II, Deluxe".into(),
                release_date: "2027-02-12".into(),
                coming_soon: true,
                fetched_at: "2026-12-27".into(),
            },
            WatchEntry {
                appid: "2".into(),
                name: "No full date".into(),
                release_date: "2027".into(),
                ..WatchEntry::default()
            },
        ];
        let ics = calendar_ics(&entries);
        assert!(ics.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n"));
        assert!(ics.contains("DTSTART;VALUE=DATE:20270212"));
        assert!(ics.contains("DTEND;VALUE=DATE:20270213"));
        assert!(ics.contains("SUMMARY:Hades II\\, Deluxe"));
        assert!(!ics.contains("No full date"));
        assert!(ics.contains("END:VCALENDAR"));
        let empty = calendar_ics(&[]);
        assert!(empty.contains("No dated release entries"));
    }
}
