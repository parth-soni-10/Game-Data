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
    pub release_url: String,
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

/// A release tag carries the Cargo version and a `build.N` suffix from the
/// workflow run number. Compare both so a newer build of the same version is
/// offered.
fn parse_release(text: &str) -> Option<(u64, u64, u64, u64)> {
    let (major, minor, patch) = parse_version(text)?;
    let mut build = 0;
    for part in text.trim().trim_start_matches('v').split('-').skip(1) {
        let mut pieces = part.split('.');
        let Some(number) = pieces.next().and_then(|piece| piece.strip_prefix("build")) else {
            continue;
        };
        if number.is_empty() {
            build = pieces
                .next()
                .and_then(|value| value.parse().ok())
                .unwrap_or(0);
        } else {
            build = number.parse().unwrap_or(0);
        }
        break;
    }
    Some((major, minor, patch, build))
}

fn current_release() -> (u64, u64, u64, u64) {
    let (major, minor, patch) = parse_version(env!("CARGO_PKG_VERSION")).unwrap_or((0, 0, 0));
    let build = option_env!("GAMEHOURS_BUILD_NUMBER")
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(0);
    (major, minor, patch, build)
}

fn is_newer(remote: (u64, u64, u64, u64), current: (u64, u64, u64, u64)) -> bool {
    remote > current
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
    let Some(version) = parse_release(&tag) else {
        return Ok(None);
    };
    if !is_newer(version, current_release()) {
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
    let version = if version.3 > 0 {
        format!(
            "{}.{}.{}-build.{}",
            version.0, version.1, version.2, version.3
        )
    } else {
        format!("{}.{}.{}", version.0, version.1, version.2)
    };
    let release_url = payload
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|url| !url.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("https://github.com/{}/releases/tag/{}", repo_slug(), tag));
    Ok(Some(UpdateInfo {
        version,
        url,
        sha_url,
        release_url,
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

fn restart_script(downloaded: &Path, current: &Path) -> String {
    // Retry the file replace for up to 30 seconds. If it still fails, stop the
    // loop instead of spinning forever with the app closed. The wait uses the
    // full path to Windows ping because a bare `timeout` can pick up Git's
    // GNU timeout on PATH, which rejects `/t` and does not wait.
    //
    // Remove this script from a separate cmd process. A plain
    // `del "%~f0"` deletes the file cmd is reading, and cmd then reports
    // "The batch file cannot be found." before it exits.
    format!(
        "@echo off\r\nset tries=0\r\n:retry\r\nset /a tries+=1\r\n%SystemRoot%\\System32\\ping.exe -n 2 127.0.0.1 >nul\r\nmove /Y \"{}\" \"{}\" >nul 2>&1\r\nif not errorlevel 1 goto moved\r\nif %tries% GEQ 30 exit /b 1\r\ngoto retry\r\n:moved\r\nstart \"\" \"{}\"\r\nstart \"\" /b \"%SystemRoot%\\System32\\cmd.exe\" /c del /f /q \"%~f0\"\r\n",
        downloaded.display(),
        current.display(),
        current.display()
    )
}

pub fn install_and_restart(downloaded: &Path) -> Result<(), String> {
    let current = std::env::current_exe().map_err(|err| err.to_string())?;
    let dir = std::env::temp_dir().join("gamehours-update");
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let script = dir.join("gamehours-update.cmd");
    let body = restart_script(downloaded, &current);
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
        assert_eq!(parse_release("v2.1.0-build.4"), Some((2, 1, 0, 4)));
        assert_eq!(parse_release("2.0.1"), Some((2, 0, 1, 0)));
        assert_eq!(parse_release("v2.1.0-build.12"), Some((2, 1, 0, 12)));
        assert_eq!(parse_release("v2.1.0"), Some((2, 1, 0, 0)));
        assert_eq!(parse_release("junk"), None);
        assert!(repo_slug().contains("Game-Data"));
    }

    #[test]
    fn new_build_with_the_same_version_is_an_update() {
        let current = (2, 6, 16, 40);
        assert!(is_newer(
            parse_release("v2.6.16-build.41").unwrap(),
            current
        ));
        assert!(!is_newer(
            parse_release("v2.6.16-build.40").unwrap(),
            current
        ));
        assert!(!is_newer(
            parse_release("v2.6.16-build.39").unwrap(),
            current
        ));
        assert!(is_newer(parse_release("v2.6.17-build.1").unwrap(), current));
        assert!(!is_newer(
            parse_release("v2.6.15-build.99").unwrap(),
            current
        ));
        assert!(is_newer(
            parse_release("v2.6.16-build.1").unwrap(),
            (2, 6, 16, 0)
        ));
        assert!(!is_newer(parse_release("v2.6.16").unwrap(), (2, 6, 16, 0)));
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
    fn restart_script_bounds_retries_and_restarts_after_the_move() {
        let body = restart_script(
            Path::new("C:\\Temp\\new.exe"),
            Path::new("C:\\App\\gamehours.exe"),
        );
        assert!(body.contains("set tries=0"));
        assert!(body.contains("set /a tries+=1"));
        assert!(body.contains("if %tries% GEQ 30 exit /b 1"));
        assert!(body.contains("if not errorlevel 1 goto moved"));
        assert!(body.contains(":moved"));
        assert!(body.contains("start \"\" \"C:\\App\\gamehours.exe\""));
        assert!(body.contains("%SystemRoot%\\System32\\ping.exe -n 2 127.0.0.1 >nul"));
        assert!(!body.contains("timeout /t"));
        // The script must not delete itself in the cmd process that reads it.
        assert!(!body.contains("\r\ndel \"%~f0\""));
        assert!(body
            .contains("start \"\" /b \"%SystemRoot%\\System32\\cmd.exe\" /c del /f /q \"%~f0\""));
    }

    #[cfg(windows)]
    #[test]
    fn restart_script_replaces_restarts_and_deletes_itself_without_a_console_error() {
        let root = std::env::temp_dir().join(format!("gh updater test {}", uuid::Uuid::new_v4()));
        let target_dir = root.join("Game Hours");
        std::fs::create_dir_all(&target_dir).expect("create target dir");
        // where.exe exits at once when started with no arguments.
        let helper = Path::new(r"C:\Windows\System32\where.exe");
        let downloaded = root.join("downloaded exe");
        let current = target_dir.join("gamehours.exe");
        let script = root.join("update script.cmd");
        std::fs::copy(helper, &downloaded).expect("copy downloaded");
        std::fs::write(&current, b"old exe").expect("write old exe");
        std::fs::write(&script, restart_script(&downloaded, &current)).expect("write script");

        let output = std::process::Command::new("cmd.exe")
            .arg("/C")
            .arg(&script)
            .output()
            .expect("run update script");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            !stderr.to_lowercase().contains("batch file cannot be found"),
            "stderr: {stderr}"
        );
        assert!(output.status.success(), "stdout: {stdout} stderr: {stderr}");
        assert_eq!(
            std::fs::read(&current).expect("read current"),
            std::fs::read(helper).expect("read helper")
        );
        assert!(!downloaded.exists(), "downloaded file should be moved");
        // The separate cleanup cmd may remove the script just after this cmd exits.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while script.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!script.exists(), "update script should delete itself");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn download_refuses_a_release_without_a_checksum_file() {
        let info = UpdateInfo {
            version: "9.9.9".into(),
            url: "http://127.0.0.1:1/gamehours-windows-x64.exe".into(),
            sha_url: None,
            release_url: "https://example.test/releases/tag/v9.9.9".into(),
        };
        let err = download(&info).expect_err("a missing checksum must stop the update");
        assert!(err.to_lowercase().contains("checksum"), "{err}");
    }
}
