//! Optional Cleaner: empty the normal Windows Recycle Bin at app startup.
//!
//! The cleaner only calls the Windows Recycle Bin API. It never walks or
//! deletes files in other folders. Each check writes one line to
//! `cleaner-log.txt` so a skipped or failed run can be seen later.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const LOG_FILE: &str = "cleaner-log.txt";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BinInfo {
    pub items: u64,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Cleaned { items: u64, bytes: u64 },
    Skipped { reason: String },
    Failed { error: String },
}

impl Outcome {
    pub fn is_failed(&self) -> bool {
        matches!(self, Outcome::Failed { .. })
    }
}

/// Injectable backend so tests can check the decision logic without touching
/// the real Recycle Bin.
pub struct Backend {
    inspect: Box<dyn Fn() -> Result<BinInfo, String>>,
    empty: Box<dyn Fn() -> Result<(), String>>,
}

impl Backend {
    pub fn new(
        inspect: impl Fn() -> Result<BinInfo, String> + 'static,
        empty: impl Fn() -> Result<(), String> + 'static,
    ) -> Self {
        Self {
            inspect: Box::new(inspect),
            empty: Box::new(empty),
        }
    }
}

pub fn log_path(root: &Path) -> PathBuf {
    root.join(LOG_FILE)
}

/// Read the last cleaner log line for the Settings card.
pub fn last_log_line(root: &Path) -> Option<String> {
    let text = fs::read_to_string(log_path(root)).ok()?;
    text.lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map(str::to_string)
}

/// Run the Cleaner once at app startup. Off by default: when the setting is
/// off this only records a skipped line.
pub fn run_startup(enabled: bool, root: &Path) -> Outcome {
    let backend = system_backend();
    run(enabled, root, &backend)
}

/// Decision and log line for one Cleaner check.
pub fn run(enabled: bool, root: &Path, backend: &Backend) -> Outcome {
    let outcome = if !enabled {
        Outcome::Skipped {
            reason: "auto-clean Recycle Bin is off".into(),
        }
    } else {
        match (backend.inspect)() {
            Err(error) => Outcome::Failed {
                error: format!("could not read Windows Recycle Bin: {error}"),
            },
            Ok(info) if info.items == 0 => Outcome::Skipped {
                reason: "Windows Recycle Bin has nothing to clean".into(),
            },
            Ok(info) => match (backend.empty)() {
                Ok(()) => Outcome::Cleaned {
                    items: info.items,
                    bytes: info.bytes,
                },
                Err(error) => Outcome::Failed {
                    error: format!(
                        "could not empty Windows Recycle Bin ({} items, {} bytes): {error}",
                        info.items, info.bytes
                    ),
                },
            },
        }
    };
    let line = log_line(&outcome, chrono::Utc::now());
    if let Some(parent) = log_path(root).parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path(root))
    {
        let _ = writeln!(file, "{line}");
    }
    if outcome.is_failed() {
        log::warn!("cleaner: {line}");
    } else {
        log::info!("cleaner: {line}");
    }
    outcome
}

fn log_line(outcome: &Outcome, now: chrono::DateTime<chrono::Utc>) -> String {
    let at = now.format("%Y-%m-%dT%H:%M:%SZ");
    match outcome {
        Outcome::Cleaned { items, bytes } => format!(
            "[{at}] cleaner cleaned — emptied Windows Recycle Bin: {items} items, {bytes} bytes"
        ),
        Outcome::Skipped { reason } => format!("[{at}] cleaner skipped — {reason}"),
        Outcome::Failed { error } => format!("[{at}] cleaner failed — {error}"),
    }
}

fn system_backend() -> Backend {
    #[cfg(windows)]
    {
        Backend::new(query_recycle_bin, empty_recycle_bin)
    }
    #[cfg(not(windows))]
    {
        Backend::new(
            || Err("Windows Recycle Bin is only available on Windows".to_string()),
            || Err("Windows Recycle Bin is only available on Windows".to_string()),
        )
    }
}

#[cfg(windows)]
fn query_recycle_bin() -> Result<BinInfo, String> {
    use windows_sys::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};
    let mut info = SHQUERYRBINFO {
        cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
        i64Size: 0,
        i64NumItems: 0,
    };
    let hr = unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut info) };
    if hr < 0 {
        return Err(hresult_error("SHQueryRecycleBinW", hr));
    }
    Ok(BinInfo {
        items: info.i64NumItems.max(0) as u64,
        bytes: info.i64Size.max(0) as u64,
    })
}

#[cfg(windows)]
fn empty_recycle_bin() -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{
        SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
    };
    let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
    let hr = unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), flags) };
    if hr < 0 {
        Err(hresult_error("SHEmptyRecycleBinW", hr))
    } else {
        Ok(())
    }
}

#[cfg(windows)]
fn hresult_error(call: &str, hr: i32) -> String {
    let code = hr as u32;
    let win32 = code & 0xffff;
    let detail = std::io::Error::from_raw_os_error(win32 as i32).to_string();
    if win32 == 0 || detail.to_lowercase().contains("unknown") {
        format!("{call} failed with Windows error 0x{code:08X}")
    } else {
        format!("{call} failed with Windows error 0x{code:08X}: {detail}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    fn temp_root(label: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("gh-cleaner-{label}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).expect("temp root");
        root
    }

    #[test]
    fn setting_off_is_skipped_and_does_not_touch_the_bin() {
        let root = temp_root("off");
        let inspected = Rc::new(Cell::new(false));
        let emptied = Rc::new(Cell::new(false));
        let inspected_flag = inspected.clone();
        let emptied_flag = emptied.clone();
        let backend = Backend::new(
            move || {
                inspected_flag.set(true);
                Ok(BinInfo {
                    items: 3,
                    bytes: 300,
                })
            },
            move || {
                emptied_flag.set(true);
                Ok(())
            },
        );
        let outcome = run(false, &root, &backend);
        assert_eq!(
            outcome,
            Outcome::Skipped {
                reason: "auto-clean Recycle Bin is off".into()
            }
        );
        assert!(!inspected.get(), "off must not even query the bin");
        assert!(!emptied.get(), "off must never empty the bin");
        let log = fs::read_to_string(log_path(&root)).expect("cleaner log");
        assert_eq!(log.lines().count(), 1, "one log line for a skip");
        assert!(log.contains("cleaner skipped"));
        assert!(log.contains("off"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn setting_on_with_nothing_to_clean_is_skipped_with_a_log_line() {
        let root = temp_root("empty");
        let emptied = Rc::new(Cell::new(false));
        let emptied_flag = emptied.clone();
        let backend = Backend::new(
            || Ok(BinInfo { items: 0, bytes: 0 }),
            move || {
                emptied_flag.set(true);
                Ok(())
            },
        );
        let outcome = run(true, &root, &backend);
        assert_eq!(
            outcome,
            Outcome::Skipped {
                reason: "Windows Recycle Bin has nothing to clean".into()
            }
        );
        assert!(!emptied.get(), "an empty bin is not emptied again");
        let log = fs::read_to_string(log_path(&root)).expect("cleaner log");
        assert_eq!(log.lines().count(), 1, "one log line for an empty skip");
        assert!(log.contains("cleaner skipped"));
        assert!(log.contains("nothing to clean"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn failed_empty_is_reported_as_failed_with_the_real_error() {
        let root = temp_root("failed");
        let backend = Backend::new(
            || {
                Ok(BinInfo {
                    items: 2,
                    bytes: 2048,
                })
            },
            || Err("Access is denied (test error)".into()),
        );
        let outcome = run(true, &root, &backend);
        assert_eq!(
            outcome,
            Outcome::Failed {
                error: "could not empty Windows Recycle Bin (2 items, 2048 bytes): Access is denied (test error)".into()
            }
        );
        assert!(outcome.is_failed());
        let log = fs::read_to_string(log_path(&root)).expect("cleaner log");
        assert_eq!(log.lines().count(), 1, "one log line for a failure");
        assert!(log.contains("cleaner failed"));
        assert!(log.contains("Access is denied (test error)"));
        assert!(
            !log.contains("cleaned —"),
            "a failure is never called success"
        );
        assert_eq!(
            last_log_line(&root).as_deref(),
            log.lines().last(),
            "Settings sees the same failure line"
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn successful_empty_logs_one_cleaned_line_with_the_count() {
        let root = temp_root("ok");
        let emptied = Rc::new(Cell::new(false));
        let emptied_flag = emptied.clone();
        let backend = Backend::new(
            || {
                Ok(BinInfo {
                    items: 4,
                    bytes: 4096,
                })
            },
            move || {
                emptied_flag.set(true);
                Ok(())
            },
        );
        let outcome = run(true, &root, &backend);
        assert_eq!(
            outcome,
            Outcome::Cleaned {
                items: 4,
                bytes: 4096
            }
        );
        assert!(emptied.get());
        let log = fs::read_to_string(log_path(&root)).expect("cleaner log");
        assert_eq!(log.lines().count(), 1);
        assert!(log.contains("cleaner cleaned"));
        assert!(log.contains("4 items, 4096 bytes"));
        let _ = fs::remove_dir_all(root);
    }
}
