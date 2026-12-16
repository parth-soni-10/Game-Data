use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Clone, Debug)]
pub struct UpdateInfo {
    pub version: String,
    pub url: String,
    pub sha_url: Option<String>,
}

fn repo_slug() -> String {
    env!("CARGO_PKG_REPOSITORY")
        .trim()
        .trim_start_matches("https://github.com/")
        .trim_end_matches(".git")
        .to_string()
}

fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let core = text
        .trim()
        .trim_start_matches('v')
        .split('-')
        .next()
        .unwrap_or_default();
    let mut parts = core.split('.');
    Some((
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ))
}

fn current_version() -> (u64, u64, u64) {
    parse_version(env!("CARGO_PKG_VERSION")).unwrap_or((0, 0, 0))
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .user_agent("GameHours-Updater")
        .build()
}

pub fn check() -> Result<Option<UpdateInfo>, String> {
    let url = format!(
        "https://api.github.com/repos/{}/releases/latest",
        repo_slug()
    );
    let response = match agent()
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(response) => response,
        Err(ureq::Error::Status(code, _)) => {
            return Err(format!("update check failed (HTTP {code})"))
        }
        Err(err) => return Err(format!("update check failed: {err}")),
    };
    let payload = response
        .into_json::<Value>()
        .map_err(|err| format!("bad release JSON: {err}"))?;
    let tag = payload
        .get("tag_name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let Some(version) = parse_version(&tag) else {
        return Ok(None);
    };
    if version <= current_version() {
        return Ok(None);
    }
    let mut exe_url = None;
    let mut sha_url = None;
    if let Some(assets) = payload.get("assets").and_then(Value::as_array) {
        for asset in assets {
            let name = asset
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let url = asset
                .get("browser_download_url")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            if name.ends_with(".exe") {
                exe_url = Some(url);
            } else if name.ends_with(".sha256") {
                sha_url = Some(url);
            }
        }
    }
    let Some(url) = exe_url else {
        return Ok(None);
    };
    Ok(Some(UpdateInfo {
        version: format!("{}.{}.{}", version.0, version.1, version.2),
        url,
        sha_url,
    }))
}

fn checksum_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Check the downloaded bytes against the release's .sha256 file. An empty
/// file or a missing digest is a failure, not a pass.
fn verify_checksum(bytes: &[u8], text: &str) -> Result<(), String> {
    let expected = text.split_whitespace().next().unwrap_or_default();
    if expected.is_empty() {
        return Err("checksum file is empty".into());
    }
    let actual = checksum_hex(bytes);
    if !expected.eq_ignore_ascii_case(&actual) {
        return Err(format!(
            "checksum mismatch (expected {expected}, got {actual})"
        ));
    }
    Ok(())
}

pub fn download(info: &UpdateInfo) -> Result<PathBuf, String> {
    // An update without its checksum file cannot be checked, so do not
    // download or install it.
    let sha_url = info
        .sha_url
        .as_deref()
        .filter(|url| !url.trim().is_empty())
        .ok_or_else(|| "the release has no checksum file".to_string())?;
    let dir = std::env::temp_dir().join("gamehours-update");
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let target = dir.join("gamehours.exe");
    let response = agent()
        .get(&info.url)
        .call()
        .map_err(|err| format!("download failed: {err}"))?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut bytes)
        .map_err(|err| format!("download read failed: {err}"))?;
    let text = agent()
        .get(sha_url)
        .call()
        .map_err(|err| format!("checksum download failed: {err}"))?
        .into_string()
        .map_err(|err| format!("checksum read failed: {err}"))?;
    verify_checksum(&bytes, &text)?;
    std::fs::write(&target, &bytes).map_err(|err| err.to_string())?;
    Ok(target)
}

pub fn install_and_restart(downloaded: &Path) -> Result<(), String> {
    let current = std::env::current_exe().map_err(|err| err.to_string())?;
    let dir = std::env::temp_dir().join("gamehours-update");
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let script = dir.join("gamehours-update.cmd");
    let body = format!(
        "@echo off\r\n:retry\r\ntimeout /t 1 /nobreak >nul\r\nmove /Y \"{}\" \"{}\" >nul 2>&1\r\nif errorlevel 1 goto retry\r\nstart \"\" \"{}\"\r\ndel \"%~f0\"\r\n",
        downloaded.display(),
        current.display(),
        current.display()
    );
    std::fs::write(&script, body).map_err(|err| err.to_string())?;
    std::process::Command::new("cmd")
        .args(["/C", "start", "", "/B", script.to_string_lossy().as_ref()])
        .spawn()
        .map_err(|err| format!("could not start updater: {err}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_release_tags() {
        assert_eq!(parse_version("v2.1.0-build.4"), Some((2, 1, 0)));
        assert_eq!(parse_version("2.0.1"), Some((2, 0, 1)));
        assert_eq!(parse_version("junk"), None);
        assert!(repo_slug().contains("Game-Data"));
    }

    #[test]
    fn checksum_must_match_and_must_not_be_empty() {
        let bytes = b"update bytes";
        let digest = checksum_hex(bytes);
        assert!(verify_checksum(bytes, &format!("{digest}  gamehours-windows-x64.exe\n")).is_ok());
        assert!(verify_checksum(bytes, "").is_err());
        assert!(verify_checksum(bytes, "   \n").is_err());
        assert!(verify_checksum(bytes, &format!("{}  other", "0".repeat(64))).is_err());
    }

    #[test]
    fn download_refuses_a_release_without_a_checksum_file() {
        let info = UpdateInfo {
            version: "9.9.9".into(),
            url: "http://127.0.0.1:1/gamehours-windows-x64.exe".into(),
            sha_url: None,
        };
        let err = download(&info).expect_err("a missing checksum must stop the update");
        assert!(err.to_lowercase().contains("checksum"), "{err}");
    }
}
