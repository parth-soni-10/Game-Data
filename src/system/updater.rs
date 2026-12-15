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

pub fn download(info: &UpdateInfo) -> Result<PathBuf, String> {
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
    if let Some(sha_url) = &info.sha_url {
        let text = agent()
            .get(sha_url)
            .call()
            .map_err(|err| format!("checksum download failed: {err}"))?
            .into_string()
            .map_err(|err| format!("checksum read failed: {err}"))?;
        let expected = text
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_string();
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        let actual = hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        if !expected.is_empty() && !expected.eq_ignore_ascii_case(&actual) {
            return Err(format!(
                "checksum mismatch (expected {expected}, got {actual})"
            ));
        }
    }
    std::fs::write(&target, &bytes).map_err(|err| err.to_string())?;
    Ok(target)
}

fn result_path() -> PathBuf {
    std::env::temp_dir()
        .join("gamehours-update")
        .join("result.txt")
}

/// Read the result that the update script left after it tried to replace the
/// file. `None` means no update ran since the last start.
pub fn take_install_result() -> Option<Result<(), String>> {
    let path = result_path();
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    Some(parse_install_result(&text))
}

fn parse_install_result(text: &str) -> Result<(), String> {
    let text = text.trim();
    if text == "ok" {
        Ok(())
    } else if let Some(reason) = text.strip_prefix("failed: ") {
        Err(reason.to_string())
    } else {
        Err(format!("the update script left an unknown result: {text}"))
    }
}

pub fn install_and_restart(downloaded: &Path) -> Result<(), String> {
    let current = std::env::current_exe().map_err(|err| err.to_string())?;
    let dir = std::env::temp_dir().join("gamehours-update");
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let script = dir.join("gamehours-update.cmd");
    // The script writes `ok` only after the move worked. If the file cannot be
    // replaced, it writes the reason and starts the old build, so the next
    // start can say that the update failed.
    let body = format!(
        "@echo off\r\nset \"RESULT=%~dp0result.txt\"\r\nset TRIES=0\r\n:retry\r\nset /a TRIES+=1\r\nif %TRIES% GTR 60 goto failed\r\ntimeout /t 1 /nobreak >nul\r\nmove /Y \"{}\" \"{}\" >nul 2>&1\r\nif errorlevel 1 goto retry\r\n> \"%RESULT%\" echo ok\r\nstart \"\" \"{}\"\r\ndel \"%~f0\"\r\nexit /b 0\r\n:failed\r\n> \"%RESULT%\" echo failed: could not replace the running file\r\nstart \"\" \"{}\"\r\ndel \"%~f0\"\r\nexit /b 1\r\n",
        downloaded.display(),
        current.display(),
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
    fn an_update_result_is_ok_only_when_the_script_said_ok() {
        assert!(parse_install_result("ok\r\n").is_ok());
        let error = parse_install_result("failed: could not replace the running file")
            .expect_err("a failed replace must be an error");
        assert!(error.contains("could not replace"), "{error}");
        assert!(parse_install_result("").is_err());
    }

    #[test]
    fn parses_release_tags() {
        assert_eq!(parse_version("v2.1.0-build.4"), Some((2, 1, 0)));
        assert_eq!(parse_version("2.0.1"), Some((2, 0, 1)));
        assert_eq!(parse_version("junk"), None);
        assert!(repo_slug().contains("Game-Data"));
    }
}
