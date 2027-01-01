use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};

/// The message shown in Settings when Windows manages updates for an MSIX
/// package. The Store replaces self-updates for packaged apps.
pub const STORE_UPDATE_NOTE: &str = "Updates are managed by Microsoft Store.";

/// True when this process runs with MSIX package identity. A packaged app
/// cannot replace its own executable inside WindowsApps, so Store updates are
/// used instead of the GitHub self-updater.
pub fn updates_managed_by_store() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
        use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;

        let mut length = 0u32;
        let result = unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) };
        result == ERROR_INSUFFICIENT_BUFFER
    }
    #[cfg(not(windows))]
    {
        false
    }
}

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

fn format_app_version(version: &str, build: Option<&str>) -> String {
    match build.map(str::trim).filter(|value| !value.is_empty()) {
        Some(number) => format!("{version}-build.{number}"),
        None => version.to_string(),
    }
}

/// Full app version for display: `2.12.0-build.N` when the release build
/// number is set at compile time, or plain `2.12.0` for a local build.
pub fn app_version() -> String {
    format_app_version(
        env!("CARGO_PKG_VERSION"),
        option_env!("GAMEHOURS_BUILD_NUMBER"),
    )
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

fn latest_release_url() -> String {
    format!(
        "https://api.github.com/repos/{}/releases/latest",
        repo_slug()
    )
}

pub fn check() -> Result<Option<UpdateInfo>, String> {
    let url = latest_release_url();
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

const UPDATE_DIR_NAME: &str = "gamehours-update";
const UPDATE_PAYLOAD_NAME: &str = "gamehours.exe";
const UPDATE_SCRIPT_NAME: &str = "gamehours-update.cmd";
const ROLLBACK_SCRIPT_NAME: &str = "gamehours-rollback.cmd";
const PREVIOUS_EXE_NAME: &str = "gamehours.previous.exe";

/// Files the updater itself writes inside its temp folder. Cleanup removes
/// only these names. Anything else in that folder stays.
const UPDATE_TEMP_FILES: [&str; 3] = [
    UPDATE_PAYLOAD_NAME,
    UPDATE_SCRIPT_NAME,
    ROLLBACK_SCRIPT_NAME,
];

/// The app folder holds the running program and user data. Cleanup never
/// removes these names, even if the temp folder points at the app folder.
const KEEP_IN_APP_FOLDER: [&str; 20] = [
    "gamehours.exe",
    "gamehours.previous.exe",
    "config.json",
    "config.json.bak",
    "identity.json",
    "identity.json.bak",
    "games.json",
    "sessions.db",
    "sessions.db-wal",
    "sessions.db-shm",
    "sessions.db-journal",
    "sessions.json",
    "active_sessions.json",
    "upload_queue.json",
    "update_state.json",
    "window.json",
    "non-games-removed.txt",
    "backups",
    "covers",
    "logs",
];

fn update_dir() -> PathBuf {
    std::env::temp_dir().join(UPDATE_DIR_NAME)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct CleanupReport {
    pub removed_files: usize,
    pub removed_dirs: usize,
    pub failed: usize,
}

fn is_kept_app_path(app_root: &Path, candidate: &Path) -> bool {
    let Ok(rel) = candidate.strip_prefix(app_root) else {
        return false;
    };
    let Some(first) = rel.components().next() else {
        return false;
    };
    let name = first.as_os_str().to_string_lossy();
    KEEP_IN_APP_FOLDER
        .iter()
        .any(|keep| keep.eq_ignore_ascii_case(&name))
}

/// Remove leftovers that the updater wrote to its temp folder. Only the files
/// the updater creates there are removed, and the folder is removed only when
/// it is empty. A locked file is left for the next start. Safe to run twice.
pub fn cleanup_update_leftovers(app_root: &Path) -> CleanupReport {
    cleanup_update_dir(&update_dir(), app_root)
}

fn cleanup_update_dir(dir: &Path, app_root: &Path) -> CleanupReport {
    let mut report = CleanupReport::default();
    if !dir.is_dir() {
        return report;
    }
    for name in UPDATE_TEMP_FILES {
        let path = dir.join(name);
        if is_kept_app_path(app_root, &path) {
            continue;
        }
        let is_file = std::fs::symlink_metadata(&path)
            .map(|meta| meta.is_file())
            .unwrap_or(false);
        if !is_file {
            continue;
        }
        match std::fs::remove_file(&path) {
            Ok(()) => report.removed_files += 1,
            Err(_) => report.failed += 1,
        }
    }
    if dir != app_root
        && std::fs::read_dir(dir)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false)
    {
        match std::fs::remove_dir(dir) {
            Ok(()) => report.removed_dirs += 1,
            Err(_) => report.failed += 1,
        }
    }
    report
}

pub fn download(info: &UpdateInfo) -> Result<PathBuf, String> {
    // An update without its checksum file cannot be checked, so do not
    // download or install it.
    let sha_url = info
        .sha_url
        .as_deref()
        .filter(|url| !url.trim().is_empty())
        .ok_or_else(|| "the release has no checksum file".to_string())?;
    let dir = update_dir();
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let target = dir.join(UPDATE_PAYLOAD_NAME);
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
        "@echo off\r\ncopy /Y \"{}\" \"{}\" >nul 2>&1\r\nset tries=0\r\n:retry\r\nset /a tries+=1\r\n%SystemRoot%\\System32\\ping.exe -n 2 127.0.0.1 >nul\r\nmove /Y \"{}\" \"{}\" >nul 2>&1\r\nif not errorlevel 1 goto moved\r\nif %tries% GEQ 30 exit /b 1\r\ngoto retry\r\n:moved\r\nstart \"\" \"{}\"\r\nstart \"\" /b \"%SystemRoot%\\System32\\cmd.exe\" /c del /f /q \"%~f0\"\r\n",
        current.display(),
        previous_exe_for(current).display(),
        downloaded.display(),
        current.display(),
        current.display()
    )
}

/// Path of the saved copy of the version before the most recent update.
pub fn previous_exe_for(current: &Path) -> PathBuf {
    current.with_file_name(PREVIOUS_EXE_NAME)
}

/// True when the last update saved the previous version and it is not empty.
pub fn rollback_available_for(current: &Path) -> bool {
    let backup = previous_exe_for(current);
    std::fs::metadata(&backup)
        .map(|meta| meta.is_file() && meta.len() > 0)
        .unwrap_or(false)
}

/// True when this install has a real saved previous version to restore.
pub fn rollback_available() -> bool {
    std::env::current_exe()
        .map(|current| rollback_available_for(&current))
        .unwrap_or(false)
}

fn rollback_script(current: &Path, backup: &Path) -> String {
    format!(
        "@echo off\r\nset tries=0\r\n:retry\r\nset /a tries+=1\r\n%SystemRoot%\\System32\\ping.exe -n 2 127.0.0.1 >nul\r\ncopy /Y \"{}\" \"{}\" >nul 2>&1\r\nif not errorlevel 1 goto restored\r\nif %tries% GEQ 30 exit /b 1\r\ngoto retry\r\n:restored\r\nstart \"\" \"{}\"\r\nstart \"\" /b \"%SystemRoot%\\System32\\cmd.exe\" /c del /f /q \"%~f0\"\r\n",
        backup.display(),
        current.display(),
        current.display()
    )
}

/// Restore the saved previous executable and restart the app. One click in
/// Settings uses this; only stable releases exist, with no beta channel.
pub fn rollback_and_restart() -> Result<(), String> {
    let current = std::env::current_exe().map_err(|err| err.to_string())?;
    let backup = previous_exe_for(&current);
    if !rollback_available_for(&current) {
        return Err(
            "No previous version is saved yet. It is saved when an update installs.".into(),
        );
    }
    let dir = update_dir();
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let script = dir.join(ROLLBACK_SCRIPT_NAME);
    let body = rollback_script(&current, &backup);
    std::fs::write(&script, body).map_err(|err| err.to_string())?;
    restart_command(&script)
        .spawn()
        .map_err(|err| format!("could not start rollback: {err}"))?;
    Ok(())
}

fn restart_command(script: &Path) -> std::process::Command {
    // Run the script directly with `/C`. `start` would launch a `.cmd` file with
    // `cmd.exe /K`, which stays open at a prompt after the update and keeps the
    // updater temp folder in use.
    let mut command = std::process::Command::new("cmd");
    command.args(["/C", script.to_string_lossy().as_ref()]);
    command
}

pub fn install_and_restart(downloaded: &Path) -> Result<(), String> {
    let current = std::env::current_exe().map_err(|err| err.to_string())?;
    let dir = update_dir();
    std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
    let script = dir.join(UPDATE_SCRIPT_NAME);
    let body = restart_script(downloaded, &current);
    std::fs::write(&script, body).map_err(|err| err.to_string())?;
    restart_command(&script)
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
    fn app_version_shows_the_release_build_number_when_present() {
        assert_eq!(
            format_app_version("2.12.0", Some("192")),
            "2.12.0-build.192"
        );
        assert_eq!(format_app_version("2.12.0", None), "2.12.0");
        assert_eq!(format_app_version("2.12.0", Some("  ")), "2.12.0");
        assert_eq!(
            format_app_version("2.12.0", Some(" 192 ")),
            "2.12.0-build.192"
        );
        assert!(app_version().starts_with(env!("CARGO_PKG_VERSION")));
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
    fn stable_channel_is_the_only_update_source() {
        let url = latest_release_url();
        assert!(url.ends_with("/releases/latest"), "{url}");
        assert!(!url.contains("beta") && !url.contains("preview") && !url.contains("prerelease"));
    }

    #[test]
    fn update_and_rollback_scripts_keep_and_restore_the_previous_exe() {
        let downloaded = Path::new("C:\\Temp\\new.exe");
        let current = Path::new("C:\\App\\gamehours.exe");
        let install = restart_script(downloaded, current);
        let backup = previous_exe_for(current);
        assert!(install.contains(&format!(
            "copy /Y \"{}\" \"{}\"",
            current.display(),
            backup.display()
        )));
        assert!(install.contains("move /Y \"C:\\Temp\\new.exe\" \"C:\\App\\gamehours.exe\""));
        let rollback = rollback_script(current, &backup);
        assert!(rollback.contains(&format!(
            "copy /Y \"{}\" \"{}\"",
            backup.display(),
            current.display()
        )));
        assert!(rollback.contains("if %tries% GEQ 30 exit /b 1"));
        assert!(rollback.contains("start \"\" \"C:\\App\\gamehours.exe\""));
        assert!(rollback.contains("del /f /q \"%~f0\""));
        assert!(!rollback_available_for(current));
    }

    #[cfg(windows)]
    #[test]
    fn rollback_script_restores_previous_bytes_and_restarts() {
        let root = std::env::temp_dir().join(format!("gh rollback test {}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("create root");
        let current = root.join("gamehours.exe");
        let backup = previous_exe_for(&current);
        let script = root.join(ROLLBACK_SCRIPT_NAME);
        let helper = Path::new(r"C:\Windows\System32\where.exe");
        std::fs::copy(helper, &backup).expect("copy backup");
        std::fs::write(&current, b"newer exe").expect("write current");
        assert!(rollback_available_for(&current));
        std::fs::write(&script, rollback_script(&current, &backup)).expect("write script");
        let output = std::process::Command::new("cmd.exe")
            .arg("/C")
            .arg(&script)
            .output()
            .expect("run rollback script");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "stderr: {stderr}");
        assert_eq!(
            std::fs::read(&current).expect("read restored"),
            std::fs::read(helper).expect("helper")
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while script.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!script.exists(), "rollback script should delete itself");
        let _ = std::fs::remove_dir_all(root);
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
        assert!(
            !body.contains("--minimized"),
            "an update restart must open the dashboard window"
        );
        assert!(body.contains("%SystemRoot%\\System32\\ping.exe -n 2 127.0.0.1 >nul"));
        assert!(!body.contains("timeout /t"));
        // The script must not delete itself in the cmd process that reads it.
        assert!(!body.contains("\r\ndel \"%~f0\""));
        assert!(body
            .contains("start \"\" /b \"%SystemRoot%\\System32\\cmd.exe\" /c del /f /q \"%~f0\""));
    }

    #[test]
    fn restart_command_runs_the_script_directly_without_leaving_a_cmd_open() {
        let script = Path::new(r"C:\Temp\gamehours-update\gamehours-update.cmd");
        let command = restart_command(script);
        assert_eq!(command.get_program(), "cmd");
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            vec!["/C".to_string(), script.to_string_lossy().into_owned()]
        );
        assert!(!args
            .iter()
            .any(|arg| arg.eq_ignore_ascii_case("start") || arg.eq_ignore_ascii_case("/K")));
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
    fn cleanup_removes_only_updater_leftovers_and_keeps_user_data() {
        let base = std::env::temp_dir().join(format!("gh cleanup {}", uuid::Uuid::new_v4()));
        let root = base.join("GameHours");
        let temp = base.join(UPDATE_DIR_NAME);
        std::fs::create_dir_all(&root).expect("create root");
        std::fs::create_dir_all(&temp).expect("create temp");
        for keep in KEEP_IN_APP_FOLDER {
            let path = root.join(keep);
            if keep.contains('.') {
                std::fs::write(&path, b"keep").expect("write kept file");
            } else {
                std::fs::create_dir_all(&path).expect("create kept folder");
                std::fs::write(path.join("item.txt"), b"keep").expect("write kept item");
            }
        }
        std::fs::write(temp.join(UPDATE_PAYLOAD_NAME), b"new exe").expect("write payload");
        std::fs::write(temp.join(UPDATE_SCRIPT_NAME), b"script").expect("write script");
        // Names the updater does not create must stay, even in its temp folder.
        for keep in ["notes.txt", "install.ps1", "gamehours-windows-x64.exe"] {
            std::fs::write(temp.join(keep), b"not ours").expect("write unknown temp file");
        }

        let first = cleanup_update_dir(&temp, &root);
        assert_eq!(
            first,
            CleanupReport {
                removed_files: 2,
                removed_dirs: 0,
                failed: 0
            }
        );
        assert!(!temp.join(UPDATE_PAYLOAD_NAME).exists());
        assert!(!temp.join(UPDATE_SCRIPT_NAME).exists());
        for keep in ["notes.txt", "install.ps1", "gamehours-windows-x64.exe"] {
            assert!(temp.join(keep).exists(), "{keep} must stay");
        }
        for keep in KEEP_IN_APP_FOLDER {
            assert!(root.join(keep).exists(), "{keep} must stay");
            let path = root.join(keep);
            if keep.contains('.') {
                assert_eq!(std::fs::read(&path).expect("read kept file"), b"keep");
            } else {
                assert_eq!(
                    std::fs::read(path.join("item.txt")).expect("read kept item"),
                    b"keep"
                );
            }
        }

        // A second run does nothing and does not fail.
        let second = cleanup_update_dir(&temp, &root);
        assert_eq!(second, CleanupReport::default());

        for keep in ["notes.txt", "install.ps1", "gamehours-windows-x64.exe"] {
            std::fs::remove_file(temp.join(keep)).expect("remove test file");
        }
        let third = cleanup_update_dir(&temp, &root);
        assert_eq!(
            third,
            CleanupReport {
                removed_files: 0,
                removed_dirs: 1,
                failed: 0
            }
        );
        assert!(!temp.exists(), "empty temp folder should be removed");
        assert_eq!(cleanup_update_dir(&temp, &root), CleanupReport::default());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn cleanup_never_deletes_the_running_exe_or_user_data() {
        let base = std::env::temp_dir().join(format!("gh cleanup root {}", uuid::Uuid::new_v4()));
        let root = base.join("GameHours");
        std::fs::create_dir_all(&root).expect("create root");
        for name in [
            "gamehours.exe",
            "config.json",
            "identity.json",
            "sessions.db",
        ] {
            std::fs::write(root.join(name), b"keep").expect("write kept file");
        }
        std::fs::write(root.join(UPDATE_SCRIPT_NAME), b"script").expect("write script");
        // Even if the temp folder points at the app folder, only updater
        // leftovers go; the running exe and user data stay.
        let report = cleanup_update_dir(&root, &root);
        assert_eq!(
            report,
            CleanupReport {
                removed_files: 1,
                removed_dirs: 0,
                failed: 0
            }
        );
        assert!(!root.join(UPDATE_SCRIPT_NAME).exists());
        for name in [
            "gamehours.exe",
            "config.json",
            "identity.json",
            "sessions.db",
        ] {
            assert!(root.join(name).exists(), "{name} must stay");
        }
        assert!(root.is_dir());
        let _ = std::fs::remove_dir_all(base);
    }

    #[cfg(windows)]
    #[test]
    fn cleanup_leaves_a_locked_file_for_the_next_start() {
        use std::os::windows::fs::OpenOptionsExt;

        let base = std::env::temp_dir().join(format!("gh cleanup lock {}", uuid::Uuid::new_v4()));
        let root = base.join("GameHours");
        let temp = base.join(UPDATE_DIR_NAME);
        std::fs::create_dir_all(&root).expect("create root");
        std::fs::create_dir_all(&temp).expect("create temp");
        let payload = temp.join(UPDATE_PAYLOAD_NAME);
        std::fs::write(&payload, b"new exe").expect("write payload");
        // A handle opened with no sharing blocks deletion until it is closed.
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&payload)
            .expect("lock payload");

        let first = cleanup_update_dir(&temp, &root);
        assert_eq!(first.removed_files, 0);
        assert_eq!(first.failed, 1);
        assert!(payload.exists(), "locked file stays for the next start");

        drop(lock);
        let second = cleanup_update_dir(&temp, &root);
        assert_eq!(
            second,
            CleanupReport {
                removed_files: 1,
                removed_dirs: 1,
                failed: 0
            }
        );
        assert!(!payload.exists());
        assert!(!temp.exists());
        let _ = std::fs::remove_dir_all(base);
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
