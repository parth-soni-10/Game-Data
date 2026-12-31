//! Global pause/resume hotkey (default Ctrl+Alt+P) and local screenshot hotkey
//! (default Ctrl+Alt+S) on Windows.
//!
//! Both shortcuts can be changed in Settings by pressing the new key
//! combination. The chosen keys are saved in `config.json` (`hotkey_pause`,
//! `hotkey_screenshot`); an empty value means the default. A change is saved
//! only when Windows accepts the new keys for registration. If another app or
//! this app's other shortcut already holds them, the old keys stay registered
//! and in config. A combination may include the Windows key (`Win`).
//!
//! The app's own shortcuts (Dashboard, Settings, Sessions and search, Library,
//! Reload local data, Quit) can also be rebound in Settings and are saved in
//! `config.json` (`shortcut_*`). An empty value means the default.
//!
//! Registering a system-wide key grab needs a platform API. Windows uses
//! RegisterHotKey. `supported()` reports whether this build can register a
//! system-wide hotkey. Each shortcut only acts while the Global shortcut
//! setting is on.

use std::sync::Arc;

use crate::config::{Config, Setting};
use crate::shared::Shared;

/// Default pause shortcut shown in Settings.
pub const HOTKEY_LABEL: &str = "Ctrl+Alt+P";

/// Default screenshot shortcut shown in Settings.
pub const SCREENSHOT_HOTKEY_LABEL: &str = "Ctrl+Alt+S";

/// Which global shortcut a key combination belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Pause,
    Screenshot,
}

impl Slot {
    pub fn other(self) -> Slot {
        match self {
            Slot::Pause => Slot::Screenshot,
            Slot::Screenshot => Slot::Pause,
        }
    }

    /// Plain word for the Settings message.
    pub fn title(self) -> &'static str {
        match self {
            Slot::Pause => "pause",
            Slot::Screenshot => "screenshot",
        }
    }
}

/// Which app shortcut can be rebound in Settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppAction {
    Home,
    Settings,
    Search,
    Library,
    Reload,
    Quit,
}

impl AppAction {
    pub const ALL: [AppAction; 6] = [
        AppAction::Home,
        AppAction::Settings,
        AppAction::Search,
        AppAction::Library,
        AppAction::Reload,
        AppAction::Quit,
    ];

    /// Name shown in the Keyboard shortcuts card and in messages.
    pub fn title(self) -> &'static str {
        match self {
            AppAction::Home => "Dashboard",
            AppAction::Settings => "Settings",
            AppAction::Search => "Sessions and search",
            AppAction::Library => "Library",
            AppAction::Reload => "Reload local data",
            AppAction::Quit => "Quit",
        }
    }

    /// The built-in combination for this app shortcut.
    pub fn default_label(self) -> &'static str {
        match self {
            AppAction::Home => "Ctrl+D",
            AppAction::Settings => "Ctrl+S",
            AppAction::Search => "Ctrl+F",
            AppAction::Library => "Ctrl+L",
            AppAction::Reload => "Ctrl+R",
            AppAction::Quit => "Ctrl+Q",
        }
    }
}

/// One shortcut the user can rebind: a global hotkey or an in-app shortcut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Global(Slot),
    App(AppAction),
}

/// One key combination: at least one of Ctrl, Alt, Shift or Win plus a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Windows virtual-key code.
    pub vk: u32,
}

impl Hotkey {
    /// Text shown in Settings and saved in config, such as "Ctrl+Alt+F9" or
    /// "Win+Shift+S".
    pub fn label(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.win {
            parts.push("Win".into());
        }
        if self.ctrl {
            parts.push("Ctrl".into());
        }
        if self.alt {
            parts.push("Alt".into());
        }
        if self.shift {
            parts.push("Shift".into());
        }
        parts.push(key_label(self.vk).to_string());
        parts.join("+")
    }
}

/// Read a combination such as "Ctrl+Alt+P", "Ctrl+Shift+F9" or "Win+Shift+S".
/// Returns None for an empty text, a key without Ctrl/Alt/Shift/Win, or a key
/// the app does not name.
pub fn parse(text: &str) -> Option<Hotkey> {
    let parts: Vec<&str> = text
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut win = false;
    let mut key: Option<u32> = None;
    for (index, part) in parts.iter().enumerate() {
        let lower = part.to_ascii_lowercase();
        let last = index + 1 == parts.len();
        match lower.as_str() {
            "ctrl" | "control" => {
                if last || ctrl {
                    return None;
                }
                ctrl = true;
            }
            "alt" => {
                if last || alt {
                    return None;
                }
                alt = true;
            }
            "shift" => {
                if last || shift {
                    return None;
                }
                shift = true;
            }
            "win" | "windows" | "super" => {
                if last || win {
                    return None;
                }
                win = true;
            }
            _ => {
                if !last || key.is_some() {
                    return None;
                }
                key = Some(key_code(&lower)?);
            }
        }
    }
    let vk = key?;
    if !(ctrl || alt || shift || win) {
        return None;
    }
    Some(Hotkey {
        ctrl,
        alt,
        shift,
        win,
        vk,
    })
}

fn key_code(lower: &str) -> Option<u32> {
    let bytes = lower.as_bytes();
    if bytes.len() == 1 && bytes[0].is_ascii_alphanumeric() {
        let ch = bytes[0].to_ascii_uppercase();
        if ch.is_ascii_uppercase() || ch.is_ascii_digit() {
            return Some(ch as u32);
        }
    }
    if let Some(rest) = lower.strip_prefix('f') {
        if let Ok(number) = rest.parse::<u32>() {
            if (1..=24).contains(&number) {
                return Some(0x70 + number - 1);
            }
        }
    }
    match lower {
        "space" => Some(0x20),
        "tab" => Some(0x09),
        "backspace" => Some(0x08),
        "enter" => Some(0x0D),
        "insert" => Some(0x2D),
        "delete" => Some(0x2E),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" => Some(0x21),
        "pagedown" => Some(0x22),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        _ => None,
    }
}

fn key_label(vk: u32) -> &'static str {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => match vk {
            0x30 => "0",
            0x31 => "1",
            0x32 => "2",
            0x33 => "3",
            0x34 => "4",
            0x35 => "5",
            0x36 => "6",
            0x37 => "7",
            0x38 => "8",
            0x39 => "9",
            0x41 => "A",
            0x42 => "B",
            0x43 => "C",
            0x44 => "D",
            0x45 => "E",
            0x46 => "F",
            0x47 => "G",
            0x48 => "H",
            0x49 => "I",
            0x4A => "J",
            0x4B => "K",
            0x4C => "L",
            0x4D => "M",
            0x4E => "N",
            0x4F => "O",
            0x50 => "P",
            0x51 => "Q",
            0x52 => "R",
            0x53 => "S",
            0x54 => "T",
            0x55 => "U",
            0x56 => "V",
            0x57 => "W",
            0x58 => "X",
            0x59 => "Y",
            _ => "Z",
        },
        0x70 => "F1",
        0x71 => "F2",
        0x72 => "F3",
        0x73 => "F4",
        0x74 => "F5",
        0x75 => "F6",
        0x76 => "F7",
        0x77 => "F8",
        0x78 => "F9",
        0x79 => "F10",
        0x7A => "F11",
        0x7B => "F12",
        0x7C => "F13",
        0x7D => "F14",
        0x7E => "F15",
        0x7F => "F16",
        0x80 => "F17",
        0x81 => "F18",
        0x82 => "F19",
        0x83 => "F20",
        0x84 => "F21",
        0x85 => "F22",
        0x86 => "F23",
        0x87 => "F24",
        0x20 => "Space",
        0x09 => "Tab",
        0x08 => "Backspace",
        0x0D => "Enter",
        0x2D => "Insert",
        0x2E => "Delete",
        0x24 => "Home",
        0x23 => "End",
        0x21 => "PageUp",
        0x22 => "PageDown",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        _ => "?",
    }
}

/// The built-in combination for one shortcut.
pub fn default_for(slot: Slot) -> Hotkey {
    let text = match slot {
        Slot::Pause => HOTKEY_LABEL,
        Slot::Screenshot => SCREENSHOT_HOTKEY_LABEL,
    };
    parse(text).unwrap_or(Hotkey {
        ctrl: true,
        alt: true,
        shift: false,
        win: false,
        vk: 'P' as u32,
    })
}

/// The saved text for one shortcut in config, empty when nothing is saved.
fn saved_text(config: &Config, slot: Slot) -> &str {
    match slot {
        Slot::Pause => config.hotkey_pause.trim(),
        Slot::Screenshot => config.hotkey_screenshot.trim(),
    }
}

/// The combination in use now: the saved keys, or the default when nothing
/// valid is saved.
pub fn current(config: &Config, slot: Slot) -> Hotkey {
    parse(saved_text(config, slot)).unwrap_or_else(|| default_for(slot))
}

/// Text for the Settings note: the keys chosen for this shortcut.
pub fn shortcut_label(config: &Config, slot: Slot) -> String {
    current(config, slot).label()
}

fn set_saved(config: &mut Config, slot: Slot, key: Hotkey) {
    match slot {
        Slot::Pause => config.hotkey_pause = key.label(),
        Slot::Screenshot => config.hotkey_screenshot = key.label(),
    }
}

pub fn invalid_message() -> String {
    format!(
        "That is not a shortcut. Use Ctrl, Alt, Shift or Win with a letter, digit, arrow or F-key, for example {HOTKEY_LABEL}."
    )
}

/// Move one shortcut to the combination typed in Settings. `register` asks
/// Windows (or a test stand-in) to grab the keys and returns false when they
/// are taken. On failure the old combination is registered again and stays in
/// config, so the app never ends up with no shortcut.
pub fn rebind(
    config: &mut Config,
    slot: Slot,
    text: &str,
    mut register: impl FnMut(Slot, Hotkey) -> bool,
) -> Result<Hotkey, String> {
    let next = parse(text.trim()).ok_or_else(invalid_message)?;
    let old = current(config, slot);
    let other = current(config, slot.other());
    if next == other {
        return Err(format!(
            "{} is already used by the {} shortcut. Kept {}.",
            next.label(),
            slot.other().title(),
            old.label()
        ));
    }
    if next == old {
        set_saved(config, slot, next);
        return Ok(next);
    }
    if !register(slot, next) {
        register(slot, old);
        return Err(format!(
            "{} is already taken by another app. Kept {}.",
            next.label(),
            old.label()
        ));
    }
    set_saved(config, slot, next);
    Ok(next)
}

/// True when this build can register a system-wide hotkey. Linux and macOS
/// report false instead of a silent no-op.
/// Settings should hide or disable the shortcut row when this is false.
pub fn supported() -> bool {
    cfg!(windows)
}

/// True while a Windows key is held down. egui does not pass the Super key
/// through on Windows, so key-press recording and in-app matching ask the OS.
pub fn win_key_down() -> bool {
    #[cfg(windows)]
    {
        platform::win_key_down()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// True for the modifier keys alone. Recording waits for the main key.
pub fn is_modifier_key(key: eframe::egui::Key) -> bool {
    matches!(
        key,
        eframe::egui::Key::SuperLeft
            | eframe::egui::Key::SuperRight
            | eframe::egui::Key::ControlLeft
            | eframe::egui::Key::ControlRight
            | eframe::egui::Key::AltLeft
            | eframe::egui::Key::AltRight
            | eframe::egui::Key::ShiftLeft
            | eframe::egui::Key::ShiftRight
    )
}

/// Map one egui key to the Windows virtual-key code the app saves.
pub fn egui_key_code(key: eframe::egui::Key) -> Option<u32> {
    key_code(&key.name().to_ascii_lowercase())
}

/// Build a combination from a pressed key and the held modifiers. Returns
/// None when the key is not supported or no Ctrl, Alt, Shift or Win is held.
pub fn from_egui(
    key: eframe::egui::Key,
    mods: eframe::egui::Modifiers,
    win: bool,
) -> Option<Hotkey> {
    let vk = egui_key_code(key)?;
    if !(mods.ctrl || mods.alt || mods.shift || win) {
        return None;
    }
    Some(Hotkey {
        ctrl: mods.ctrl,
        alt: mods.alt,
        shift: mods.shift,
        win,
        vk,
    })
}

/// True when one egui key event matches this saved combination. The Win flag
/// is passed in because egui does not report the Super key on Windows.
pub fn egui_matches(
    target: Hotkey,
    key: eframe::egui::Key,
    mods: eframe::egui::Modifiers,
    win: bool,
) -> bool {
    egui_key_code(key) == Some(target.vk)
        && target.ctrl == mods.ctrl
        && target.alt == mods.alt
        && target.shift == mods.shift
        && target.win == win
}

/// True when the user pressed this combination in the app window this frame.
pub fn pressed(ctx: &eframe::egui::Context, target: Hotkey) -> bool {
    let win = win_key_down();
    ctx.input(|input| {
        input.events.iter().any(|event| match event {
            eframe::egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers,
                ..
            } => egui_matches(target, *key, *modifiers, win),
            _ => false,
        })
    })
}

fn app_saved_text(config: &Config, action: AppAction) -> &str {
    match action {
        AppAction::Home => config.shortcut_home.trim(),
        AppAction::Settings => config.shortcut_settings.trim(),
        AppAction::Search => config.shortcut_search.trim(),
        AppAction::Library => config.shortcut_library.trim(),
        AppAction::Reload => config.shortcut_reload.trim(),
        AppAction::Quit => config.shortcut_quit.trim(),
    }
}

fn app_default(action: AppAction) -> Hotkey {
    parse(action.default_label()).unwrap_or(Hotkey {
        ctrl: true,
        alt: false,
        shift: false,
        win: false,
        vk: 'Q' as u32,
    })
}

fn app_set_saved(config: &mut Config, action: AppAction, key: Hotkey) {
    let label = key.label();
    match action {
        AppAction::Home => config.shortcut_home = label,
        AppAction::Settings => config.shortcut_settings = label,
        AppAction::Search => config.shortcut_search = label,
        AppAction::Library => config.shortcut_library = label,
        AppAction::Reload => config.shortcut_reload = label,
        AppAction::Quit => config.shortcut_quit = label,
    }
}

/// The app shortcut in use now: the saved keys, or the default when nothing
/// valid is saved.
pub fn app_current(config: &Config, action: AppAction) -> Hotkey {
    parse(app_saved_text(config, action)).unwrap_or_else(|| app_default(action))
}

/// Text shown in Settings for an app shortcut.
pub fn app_label(config: &Config, action: AppAction) -> String {
    app_current(config, action).label()
}

/// Move one app shortcut to new keys. Refuses keys that another app shortcut
/// already uses; the old keys stay in config on error.
pub fn app_rebind(config: &mut Config, action: AppAction, key: Hotkey) -> Result<Hotkey, String> {
    let old = app_current(config, action);
    if let Some(other) = AppAction::ALL
        .iter()
        .copied()
        .find(|other| *other != action && app_current(config, *other) == key)
    {
        return Err(format!(
            "{} is already used by the {} shortcut. Kept {}.",
            key.label(),
            other.title(),
            old.label()
        ));
    }
    app_set_saved(config, action, key);
    Ok(key)
}

/// Save new keys for one app shortcut.
pub fn app_change(shared: &Shared, action: AppAction, key: Hotkey) -> Result<Hotkey, String> {
    let mut config = shared.config();
    let result = app_rebind(&mut config, action, key);
    if result.is_ok() {
        shared.update_config(|config| app_set_saved(config, action, key));
    }
    result
}

/// Text shown on the Settings button for any binding.
pub fn binding_label(config: &Config, binding: Binding) -> String {
    match binding {
        Binding::Global(slot) => shortcut_label(config, slot),
        Binding::App(action) => app_label(config, action),
    }
}

/// Apply recorded keys to a global hotkey or an app shortcut.
pub fn binding_apply(shared: &Shared, binding: Binding, key: Hotkey) -> Result<Hotkey, String> {
    match binding {
        Binding::Global(slot) => change(shared, slot, &key.label()),
        Binding::App(action) => app_change(shared, action, key),
    }
}

/// Toggle tracking pause using the shared pause switch. Returns true when
/// tracking is paused after the toggle.
pub fn toggle_pause(shared: &Shared) -> bool {
    if !shared.config().enabled(Setting::GlobalShortcut) {
        return shared.is_tracking_paused();
    }
    shared.toggle_pause_tracking()
}

/// Try to move one shortcut to the keys typed in Settings. The new keys are
/// saved only when Windows accepted them; on failure the old keys stay in
/// config and still work, and the error is a short plain message to show.
pub fn change(shared: &Shared, slot: Slot, text: &str) -> Result<Hotkey, String> {
    if !supported() {
        return Err("Global shortcuts are not available on this system yet.".into());
    }
    let mut config = shared.config();
    let result = rebind(&mut config, slot, text, |slot, key| {
        platform::try_register(slot, key)
    });
    if let Ok(key) = result {
        shared.update_config(|config| match slot {
            Slot::Pause => config.hotkey_pause = key.label(),
            Slot::Screenshot => config.hotkey_screenshot = key.label(),
        });
    }
    result
}

/// Register the hotkeys in a small message loop thread on Windows. Does nothing
/// on other systems.
pub fn start(shared: Arc<Shared>) {
    #[cfg(windows)]
    platform::start(shared);
    #[cfg(not(windows))]
    {
        if shared.config().enabled(Setting::GlobalShortcut) {
            log::warn!(
                "global shortcut {} is not available on this platform; use the tray or Pause button",
                HOTKEY_LABEL
            );
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::{Mutex, OnceLock};
    use std::time::Duration;

    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
        MOD_SHIFT, MOD_WIN, VK_LWIN, VK_RWIN,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetMessageW, PostThreadMessageW, MSG, WM_HOTKEY,
    };

    use super::{Hotkey, Shared, Slot};

    const PAUSE_ID: i32 = 0x4748; // "GH"
    const SCREENSHOT_ID: i32 = 0x4749;
    const WM_REBIND: u32 = 0x8000 + 0x4752; // WM_APP + "GR"

    struct Request {
        slot: Slot,
        key: Hotkey,
        reply: Sender<bool>,
    }

    static SENDER: OnceLock<Sender<Request>> = OnceLock::new();
    static RECEIVER: OnceLock<Mutex<Receiver<Request>>> = OnceLock::new();
    static THREAD_ID: OnceLock<u32> = OnceLock::new();

    fn id_for(slot: Slot) -> i32 {
        match slot {
            Slot::Pause => PAUSE_ID,
            Slot::Screenshot => SCREENSHOT_ID,
        }
    }

    fn index(slot: Slot) -> usize {
        match slot {
            Slot::Pause => 0,
            Slot::Screenshot => 1,
        }
    }

    fn register(slot: Slot, key: Hotkey) -> bool {
        let mut modifiers = MOD_NOREPEAT;
        if key.ctrl {
            modifiers |= MOD_CONTROL;
        }
        if key.alt {
            modifiers |= MOD_ALT;
        }
        if key.shift {
            modifiers |= MOD_SHIFT;
        }
        if key.win {
            modifiers |= MOD_WIN;
        }
        unsafe { RegisterHotKey(std::ptr::null_mut(), id_for(slot), modifiers, key.vk) != 0 }
    }

    pub(super) fn win_key_down() -> bool {
        let down = |vk: u32| unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 };
        down(VK_LWIN as u32) || down(VK_RWIN as u32)
    }

    fn unregister(slot: Slot) {
        unsafe {
            UnregisterHotKey(std::ptr::null_mut(), id_for(slot));
        }
    }

    pub(super) fn start(shared: std::sync::Arc<Shared>) {
        let (sender, receiver) = mpsc::channel::<Request>();
        let _ = SENDER.set(sender);
        let _ = RECEIVER.set(Mutex::new(receiver));
        let _ = std::thread::Builder::new()
            .name("hotkey".into())
            .spawn(move || run(shared));
    }

    fn run(shared: std::sync::Arc<Shared>) {
        let _ = THREAD_ID.set(unsafe { GetCurrentThreadId() });
        let config = shared.config();
        let mut registered: [Option<Hotkey>; 2] = [None, None];
        for slot in [Slot::Pause, Slot::Screenshot] {
            let key = super::current(&config, slot);
            if register(slot, key) {
                registered[index(slot)] = Some(key);
            } else {
                log::warn!(
                    "global shortcut {} ({}) could not be registered; it may be used by another app",
                    key.label(),
                    slot.title()
                );
            }
        }
        let mut message: MSG = unsafe { std::mem::zeroed() };
        loop {
            let got = unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) };
            if got <= 0 {
                break;
            }
            if message.message == WM_HOTKEY {
                let id = message.wParam as i32;
                if id == PAUSE_ID {
                    super::toggle_pause(&shared);
                } else if id == SCREENSHOT_ID {
                    let outcome = crate::screenshots::requested(&shared);
                    match &outcome {
                        crate::screenshots::CaptureOutcome::Saved(_) => {
                            log::info!("{}", outcome.log_line());
                        }
                        crate::screenshots::CaptureOutcome::Failed(_) => {
                            log::warn!("{}", outcome.log_line());
                        }
                        _ => log::debug!("{}", outcome.log_line()),
                    }
                }
            } else if message.message == WM_REBIND {
                loop {
                    let request = RECEIVER
                        .get()
                        .and_then(|receiver| receiver.lock().ok())
                        .and_then(|guard| guard.try_recv().ok());
                    let Some(request) = request else {
                        break;
                    };
                    let slot = request.slot;
                    let accepted = if registered[index(slot)] == Some(request.key) {
                        true
                    } else {
                        unregister(slot);
                        if register(slot, request.key) {
                            registered[index(slot)] = Some(request.key);
                            true
                        } else {
                            // Put the working keys back so there is never a
                            // shortcut slot left with no keys.
                            let back =
                                registered[index(slot)].unwrap_or_else(|| super::default_for(slot));
                            if register(slot, back) {
                                registered[index(slot)] = Some(back);
                            } else {
                                log::warn!(
                                    "global shortcut {} ({}) could not be registered again",
                                    back.label(),
                                    slot.title()
                                );
                            }
                            false
                        }
                    };
                    let _ = request.reply.send(accepted);
                }
            }
        }
    }

    /// Ask the hotkey thread to grab these keys and wait for the answer.
    pub(super) fn try_register(slot: Slot, key: Hotkey) -> bool {
        let (Some(sender), Some(thread_id)) = (SENDER.get(), THREAD_ID.get()) else {
            return false;
        };
        let (reply, answer) = mpsc::channel();
        if sender.send(Request { slot, key, reply }).is_err() {
            return false;
        }
        unsafe {
            PostThreadMessageW(*thread_id, WM_REBIND, 0, 0);
        }
        answer.recv_timeout(Duration::from_secs(2)).unwrap_or(false)
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{Hotkey, Slot};

    pub(super) fn try_register(_slot: Slot, _key: Hotkey) -> bool {
        false
    }

    pub(super) fn win_key_down() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_label_names_the_shortcut() {
        assert_eq!(HOTKEY_LABEL, "Ctrl+Alt+P");
    }

    #[test]
    fn screenshot_hotkey_label_names_the_shortcut() {
        assert_eq!(SCREENSHOT_HOTKEY_LABEL, "Ctrl+Alt+S");
    }

    #[test]
    fn supported_matches_the_platform_build() {
        assert_eq!(supported(), cfg!(windows));
    }

    #[test]
    fn screenshot_hotkey_does_nothing_while_the_setting_is_off() {
        let root = std::env::temp_dir().join(format!("gh-shot-hotkey-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let shared = Shared::new(
            crate::config::AppPaths { root: root.clone() },
            crate::config::Config::default(),
            crate::config::GameList::load(root.join("games.json")),
            crate::store::SessionStore::load(root.join("sessions.json")),
        );
        assert_eq!(
            crate::screenshots::requested(&shared),
            crate::screenshots::CaptureOutcome::Disabled
        );
        assert!(!matches!(
            crate::screenshots::requested(&shared),
            crate::screenshots::CaptureOutcome::Saved(_)
        ));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn toggle_does_nothing_while_the_setting_is_off() {
        let root = std::env::temp_dir().join(format!("gh-hotkey-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let shared = Shared::new(
            crate::config::AppPaths { root: root.clone() },
            crate::config::Config::default(),
            crate::config::GameList::load(root.join("games.json")),
            crate::store::SessionStore::load(root.join("sessions.json")),
        );
        assert!(!toggle_pause(&shared));
        assert!(!shared.is_tracking_paused());
        shared.update_config(|config| config.set_enabled(Setting::GlobalShortcut, true));
        assert!(toggle_pause(&shared));
        assert!(shared.is_tracking_paused());
        assert!(!toggle_pause(&shared));
        assert!(!shared.is_tracking_paused());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn defaults_stay_the_same_when_nothing_is_saved() {
        let config = Config::default();
        assert!(config.hotkey_pause.is_empty());
        assert!(config.hotkey_screenshot.is_empty());
        assert_eq!(current(&config, Slot::Pause).label(), HOTKEY_LABEL);
        assert_eq!(
            current(&config, Slot::Screenshot).label(),
            SCREENSHOT_HOTKEY_LABEL
        );
        // A saved value that does not parse falls back to the default too.
        let broken = Config {
            hotkey_pause: "not a key".into(),
            ..Config::default()
        };
        assert_eq!(current(&broken, Slot::Pause).label(), HOTKEY_LABEL);
    }

    #[test]
    fn a_saved_custom_combination_round_trips_through_config() {
        let root = std::env::temp_dir().join(format!("gh-hotkey-save-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let path = root.join("config.json");
        let mut config = Config::default();
        let mut register = |_slot: Slot, _key: Hotkey| true;
        assert_eq!(
            rebind(&mut config, Slot::Pause, "Ctrl+Alt+F9", &mut register)
                .map(|key| key.label())
                .as_deref(),
            Ok("Ctrl+Alt+F9")
        );
        assert_eq!(
            rebind(&mut config, Slot::Screenshot, "Ctrl+Shift+S", &mut register)
                .map(|key| key.label())
                .as_deref(),
            Ok("Ctrl+Shift+S")
        );
        config.save(&path).expect("save config");
        let loaded = Config::load(&path);
        assert_eq!(loaded.hotkey_pause, "Ctrl+Alt+F9");
        assert_eq!(loaded.hotkey_screenshot, "Ctrl+Shift+S");
        assert_eq!(current(&loaded, Slot::Pause).label(), "Ctrl+Alt+F9");
        assert_eq!(current(&loaded, Slot::Screenshot).label(), "Ctrl+Shift+S");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn an_invalid_or_empty_combination_is_refused_and_the_old_one_stays() {
        let mut config = Config {
            hotkey_pause: "Ctrl+Alt+F9".into(),
            ..Config::default()
        };
        let mut calls = 0;
        let mut register = |_slot: Slot, _key: Hotkey| {
            calls += 1;
            true
        };
        for bad in [
            "",
            "   ",
            "P",
            "Ctrl+Alt+Banana",
            "Ctrl+",
            "Ctrl+Alt+P+Q",
            "F9",
            "Win",
            "Win+Win+P",
        ] {
            let result = rebind(&mut config, Slot::Pause, bad, &mut register);
            assert!(result.is_err(), "{bad:?} must be refused");
            let message = result.unwrap_err();
            assert!(
                message.contains("not a shortcut"),
                "{bad:?} gave {message:?}"
            );
            assert_eq!(config.hotkey_pause, "Ctrl+Alt+F9");
            assert_eq!(current(&config, Slot::Pause).label(), "Ctrl+Alt+F9");
        }
        assert_eq!(calls, 0, "a refused text must not touch the keyboard");
    }

    #[test]
    fn the_same_key_cannot_be_used_for_both_shortcuts() {
        let mut config = Config::default();
        let mut calls = 0;
        let mut register = |_slot: Slot, _key: Hotkey| {
            calls += 1;
            true
        };
        let pause = rebind(&mut config, Slot::Pause, "Ctrl+Alt+S", &mut register);
        let message = pause.unwrap_err();
        assert!(message.contains("already used by the screenshot shortcut"));
        assert!(message.contains("Kept Ctrl+Alt+P"));
        assert_eq!(current(&config, Slot::Pause).label(), "Ctrl+Alt+P");
        assert!(config.hotkey_pause.is_empty());
        let shot = rebind(&mut config, Slot::Screenshot, "Ctrl+Alt+P", &mut register);
        let message = shot.unwrap_err();
        assert!(message.contains("already used by the pause shortcut"));
        assert!(message.contains("Kept Ctrl+Alt+S"));
        assert_eq!(current(&config, Slot::Screenshot).label(), "Ctrl+Alt+S");
        assert_eq!(calls, 0, "the other shortcut's keys must not be grabbed");
    }

    #[test]
    fn a_taken_key_leaves_the_previous_combination_active() {
        let mut config = Config {
            hotkey_pause: "Ctrl+Alt+F9".into(),
            ..Config::default()
        };
        let mut seen: Vec<(Slot, String)> = Vec::new();
        let mut register = |slot: Slot, key: Hotkey| {
            seen.push((slot, key.label()));
            // Windows refuses the new keys; the old keys can be grabbed again.
            key.label() != "Ctrl+Shift+P"
        };
        let result = rebind(&mut config, Slot::Pause, "Ctrl+Shift+P", &mut register);
        let message = result.unwrap_err();
        assert!(message.contains("already taken by another app"));
        assert!(message.contains("Kept Ctrl+Alt+F9"));
        // The new keys were tried, then the old keys were put back.
        assert_eq!(
            seen,
            vec![
                (Slot::Pause, "Ctrl+Shift+P".to_string()),
                (Slot::Pause, "Ctrl+Alt+F9".to_string()),
            ]
        );
        assert_eq!(config.hotkey_pause, "Ctrl+Alt+F9");
        assert_eq!(current(&config, Slot::Pause).label(), "Ctrl+Alt+F9");
    }

    #[test]
    fn the_settings_text_shows_the_saved_keys() {
        let mut config = Config::default();
        assert_eq!(shortcut_label(&config, Slot::Pause), "Ctrl+Alt+P");
        assert_eq!(shortcut_label(&config, Slot::Screenshot), "Ctrl+Alt+S");
        config.hotkey_pause = "Ctrl+Alt+F9".into();
        config.hotkey_screenshot = "Ctrl+Shift+F10".into();
        assert_eq!(shortcut_label(&config, Slot::Pause), "Ctrl+Alt+F9");
        assert_eq!(shortcut_label(&config, Slot::Screenshot), "Ctrl+Shift+F10");
        let source = include_str!("ui/settings.rs");
        assert!(source.contains("crate::hotkey::app_label(&config, *action)"));
        assert!(source.contains("crate::hotkey::binding_label(&self.shared.config(), binding)"));
        assert!(source.contains("crate::hotkey::from_egui("));
        assert!(source.contains("crate::hotkey::binding_apply("));
        assert!(source.contains("hotkey_recording"));
    }

    #[test]
    fn win_combinations_parse_label_and_round_trip() {
        let win_shift_s = parse("Win+Shift+S").expect("Win+Shift+S");
        assert!(win_shift_s.win);
        assert!(win_shift_s.shift);
        assert!(!win_shift_s.ctrl);
        assert_eq!(win_shift_s.label(), "Win+Shift+S");
        assert_eq!(
            parse("win + alt + F9").expect("win+alt+F9").label(),
            "Win+Alt+F9"
        );
        assert_eq!(
            parse("Ctrl+Win+P").expect("ctrl+win+p").label(),
            "Win+Ctrl+P"
        );
        assert_eq!(parse("Windows+S").expect("windows+s").label(), "Win+S");
        assert!(parse("Win").is_none());
        assert!(parse("Win+Win+P").is_none());
    }

    #[test]
    fn a_win_combination_is_saved_when_windows_accepts_it() {
        let mut config = Config::default();
        let mut seen: Vec<(Slot, String, bool)> = Vec::new();
        let mut register = |slot: Slot, key: Hotkey| {
            seen.push((slot, key.label(), key.win));
            true
        };
        let result = rebind(&mut config, Slot::Screenshot, "Win+Shift+S", &mut register);
        assert_eq!(result.map(|key| key.label()).as_deref(), Ok("Win+Shift+S"));
        assert_eq!(
            seen,
            vec![(Slot::Screenshot, "Win+Shift+S".to_string(), true)]
        );
        assert_eq!(config.hotkey_screenshot, "Win+Shift+S");
        let loaded = parse(&config.hotkey_screenshot).expect("saved win combo");
        assert!(loaded.win);
        assert_eq!(current(&config, Slot::Screenshot).label(), "Win+Shift+S");
    }

    #[test]
    fn pressing_keys_records_a_combo_including_win() {
        let mods = eframe::egui::Modifiers {
            shift: true,
            ..Default::default()
        };
        let combo = from_egui(eframe::egui::Key::S, mods, true).expect("Win+Shift+S");
        assert_eq!(combo.label(), "Win+Shift+S");
        assert!(combo.win && combo.shift);
        // A bare key with no modifier is not a shortcut.
        assert!(from_egui(eframe::egui::Key::S, eframe::egui::Modifiers::NONE, false).is_none());
        // Modifier keys alone wait for the main key.
        assert!(is_modifier_key(eframe::egui::Key::SuperLeft));
        assert!(is_modifier_key(eframe::egui::Key::ControlLeft));
        assert!(!is_modifier_key(eframe::egui::Key::S));
        // Keys without a saved name are refused instead of saved as "?".
        assert!(from_egui(eframe::egui::Key::F1, eframe::egui::Modifiers::CTRL, false).is_some());
        assert!(from_egui(
            eframe::egui::Key::Comma,
            eframe::egui::Modifiers::CTRL,
            false
        )
        .is_none());
    }

    #[test]
    fn egui_events_match_the_saved_combo_including_win() {
        let combo = parse("Win+Shift+S").expect("Win+Shift+S");
        let mods = eframe::egui::Modifiers {
            shift: true,
            ..Default::default()
        };
        assert!(egui_matches(combo, eframe::egui::Key::S, mods, true));
        assert!(!egui_matches(combo, eframe::egui::Key::S, mods, false));
        assert!(!egui_matches(
            combo,
            eframe::egui::Key::S,
            eframe::egui::Modifiers::NONE,
            true
        ));
        let quit = parse("Ctrl+Q").expect("Ctrl+Q");
        assert!(egui_matches(
            quit,
            eframe::egui::Key::Q,
            eframe::egui::Modifiers::CTRL,
            false
        ));
        assert!(!egui_matches(
            quit,
            eframe::egui::Key::Q,
            eframe::egui::Modifiers::CTRL,
            true
        ));
        assert!(!egui_matches(
            quit,
            eframe::egui::Key::R,
            eframe::egui::Modifiers::CTRL,
            false
        ));
    }

    #[test]
    fn app_shortcuts_have_defaults_and_are_rebindable_through_config() {
        let root = std::env::temp_dir().join(format!("gh-app-keys-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("temp dir");
        let path = root.join("config.json");
        let mut config = Config::default();
        for action in AppAction::ALL {
            assert_eq!(app_label(&config, action), action.default_label());
        }
        // Defaults match the real key handlers listed in Settings.
        assert_eq!(
            AppAction::ALL.map(|action| app_label(&config, action)),
            [
                "Ctrl+D".to_string(),
                "Ctrl+S".to_string(),
                "Ctrl+F".to_string(),
                "Ctrl+L".to_string(),
                "Ctrl+R".to_string(),
                "Ctrl+Q".to_string(),
            ]
        );
        let next = from_egui(
            eframe::egui::Key::D,
            eframe::egui::Modifiers {
                alt: true,
                ..Default::default()
            },
            true,
        )
        .expect("Win+Alt+D");
        assert_eq!(
            app_rebind(&mut config, AppAction::Home, next)
                .map(|key| key.label())
                .as_deref(),
            Ok("Win+Alt+D")
        );
        assert_eq!(app_label(&config, AppAction::Home), "Win+Alt+D");
        // The same keys cannot be used by two app shortcuts.
        let clash = app_rebind(&mut config, AppAction::Library, next).unwrap_err();
        assert!(clash.contains("already used by the Dashboard shortcut"));
        assert!(clash.contains("Kept Ctrl+L"));
        assert_eq!(app_label(&config, AppAction::Library), "Ctrl+L");
        config.save(&path).expect("save config");
        let loaded = Config::load(&path);
        assert_eq!(loaded.shortcut_home, "Win+Alt+D");
        assert_eq!(app_current(&loaded, AppAction::Home).label(), "Win+Alt+D");
        assert_eq!(app_label(&loaded, AppAction::Library), "Ctrl+L");
        let _ = std::fs::remove_dir_all(root);
    }
}
