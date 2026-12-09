"""Universal game detection — catch every game, not just the ones we know.

Steam manifests and ``games.json`` can only see what they have been told about.
This module watches the process list and decides, from evidence the game itself
leaves behind, whether a process is a game:

* a window that covers a whole monitor (fullscreen / borderless fullscreen);
* a game-class window (Unity, Unreal, SDL, GLFW…);
* 3D engine modules loaded in the process (D3D, Vulkan, UnityPlayer, UE4/UE5);
* Steamworks, anti-cheat and overlay modules;
* a path under a known games folder — including repack / crack folders;
* memory, CPU and executable size;
* the version resource's product name and company.

The scoring is deliberately generous because the goal is *every* game, cracked
or not. False positives are handled by the user: removing a detected game from
the tray adds its path to ``ignored_paths`` and it is never tracked again.
"""

from __future__ import annotations

import ctypes
import hashlib
import os
import re
import sys
import threading
import time
from dataclasses import dataclass
from functools import lru_cache
from pathlib import Path
from typing import Iterable

import psutil

IS_WINDOWS = sys.platform.startswith("win")

# ---------------------------------------------------------------- exclusions
# Process names that are never games. Compared against the stem, lower-case.
NON_GAME_NAMES = {
    # browsers
    "chrome", "msedge", "firefox", "brave", "opera", "opera_gx", "vivaldi", "iexplore",
    "chromium", "arc", "thorium", "waterfox", "librewolf", "floorp", "zen",
    # chat / social / streaming
    "discord", "discordcanary", "discordptb", "slack", "teams", "ms-teams", "zoom",
    "skype", "telegram", "whatsapp", "signal", "element", "messenger", "guilded",
    "mumble", "ts3client_win64", "ts3client_win32", "zoomtext",
    # media / capture / creative
    "spotify", "vlc", "mpv", "potplayermini64", "potplayermini", "wmplayer", "itunes",
    "musicbee", "foobar2000", "plex", "plexmediaplayer", "obs64", "obs32",
    "obs-browser-page", "streamlabs obs", "handbrake", "resolve", "photoshop",
    "illustrator", "aftereffects", "premiere pro", "audition", "lightroom",
    # development / office
    "code", "cursor", "windsurf", "sublime_text", "notepad++", "idea64", "pycharm64",
    "webstorm64", "rider64", "clion64", "studio64", "devenv", "eclipse",
    "androidstudio64", "postman", "insomnia", "winword", "excel", "powerpoint",
    "outlook", "onenote", "msaccess", "mspub", "visio", "acrobat", "acrord32",
    "foxitreader", "notepad", "wordpad", "explorer", "taskmgr", "regedit", "mmc",
    "control", "systemsettings",
    # launchers and platform clients
    "steam", "steamwebhelper", "steamservice", "steamerrorreporter",
    "epicgameslauncher", "epicwebhelper", "riotclientservices", "riotclientux",
    "riotclientcrashhandler", "battle.net", "battle.net helper", "agent", "origin",
    "eaapp", "eadesktop", "ubisoftconnect", "upc", "uplay", "galaxyclient",
    "galaxyclienthelper", "goggalaxy", "itch", "rockstarlauncher", "socialclub",
    "playnite", "amazon games", "bethesdanetlauncher", "launcher",
    # system / overlays / utilities
    "rundll32", "dllhost", "sihost", "conhost", "gamebar", "gamebarftserver",
    "nvidia share", "nvcontainer", "amdow", "radeonsoftware", "rtkngui64",
    "igfxem", "ctfmon", "lockapp", "logonui", "dwm", "securityhealthsystray",
    "wallpaper32", "wallpaper64", "rainmeter", "lightshot", "sharex",
    "everything", "7zfm", "winrar", "explorer", "searchhost",
    "gamingservices", "gamingservicesnet", "crossdeviceservice", "widgetservice",
    "microsoftstartfeedprovider", "snippingtool", "quickassist", "todo", "rtkuwp",
    "nahimic3", "nahimicservice", "systemsettings", "applicationframehost",
    # anti-cheat services (the game itself is detected through its modules)
    "easyanticheat", "easyanticheat_eos", "easyanticheat_setup", "beservice",
    "battleye", "vgc", "vgk", "vgtray", "riotvanguard", "anticheatexpert",
    # crash / install helpers
    "crashpad_handler", "crashreporter", "werfault", "dxsetup", "vcredist_x64",
    "vcredist_x86", "msiexec", "unins000", "uninstall", "setup", "installer",
    "update", "updater", "patcher", "launcher_installer",
    # ourselves
    "python", "pythonw", "py", "gamehours",
}

# Substrings that almost always mean a helper, not the game itself.
NON_GAME_SUBSTRINGS = (
    "crashhandler", "crashreport", "crashpad", "bugreport", "unins", "installer",
    "updater", "patcher", "redist", "dxsetup", "vcredist", "dotnet", "webview",
    "gamebar", "overlay", "cef", "easyanticheat", "battleye", "vgc", "vgk",
    "headless", "service",
)

# Companies that publish plenty of non-games. Only used when there is no other
# strong game evidence (a games folder, crack folder or anti-cheat module).
NON_GAME_COMPANIES = {
    "google llc", "google inc.", "mozilla corporation", "adobe inc.", "adobe systems",
    "slack technologies", "discord inc.", "zoom video communications, inc.",
    "microsoft corporation", "apple inc.", "valence media", "netflix, inc.",
    "spotify ab", "obs project", "valve corporation",
}

GAME_PATH_HINTS = (
    "\\steamapps\\common\\",
    "\\steamapps\\workshop\\",
    "\\steamapps\\downloading\\",
    "\\epic games\\",
    "\\gog games\\",
    "\\gog galaxy\\games\\",
    "\\xboxgames\\",
    "\\modifiablewindowsapps\\",
    "\\riot games\\",
    "\\ubisoft game launcher\\games\\",
    "\\ubisoft\\",
    "\\ea games\\",
    "\\origin games\\",
    "\\battle.net\\",
    "\\rockstar games\\",
    "\\amazon games\\",
    "\\itch.io\\",
    "\\my games\\",
    "\\gamelibrary\\",
    "\\game library\\",
    "\\games\\",
    "\\game\\",
    "\\yoyo games\\",
)

CRACK_HINTS = (
    "fitgirl", "dodi", "repack", "codex", "plaza", "skidrow", "empress", "razor1911",
    "reloaded", "prophet", "cpy", "goldberg", "steamemu", "onlinefix", "crack",
    "cracked", "elamigos", "masquerade", "tenoke", "gog-games", "rune", "hoodlum",
)

# Window classes that identify an engine.
GAME_WINDOW_CLASSES = (
    "unitywndclass", "unrealwindow", "sdl_app", "glfw30", "glfw40", "valve001",
    "riotwindowclass", "launchunrealuwindowsclient", "eaglwindow", "cryengine",
    "gamewindowclass", "sfml", "aalayerwindow", "bwengine",
)
NON_GAME_WINDOW_CLASSES = (
    "chrome_widgetwin_1", "mozillaWindowClass".lower(), "notepad", "cabinetwclass",
    "consolewindowclass", "pseudoconsolewindow", "cascadia_hosting_window_class",
    "mintty", "applicationframehost", "winuidesktopwin32windowclass",
)

THREE_D_MODULES = (
    "d3d9.dll", "d3d10.dll", "d3d11.dll", "d3d12.dll", "dxgi.dll", "opengl32.dll",
    "vulkan-1.dll", "d3d8.dll", "ddraw.dll",
)
ENGINE_MODULES = ("unityplayer.dll", "ue4-", "ue5-", "mono-2.0", "gameassembly.dll", "cryengine")
GAME_MODULES = (
    "steam_api.dll", "steam_api64.dll", "gameoverlayrenderer", "xinput", "bink2", "fmod",
    "wwise", "sdl2.dll", "sdl.dll", "sfml", "allegro", "godot", "libgdx", "openal32.dll",
)
ANTICHEAT_MODULES = ("easyanticheat", "battleye", "vgk", "vanguard", "nprotect", "anticheat")
NON_GAME_MODULES = ("libcef.dll", "chrome_elf.dll", "electron", "node.dll", "qt5core", "qt6core")

SYSTEM_PATH_PREFIXES = (
    "c:\\windows\\",
    "c:\\programdata\\microsoft\\windows defender\\",
    "c:\\programdata\\package cache\\",
    "c:\\program files\\common files\\",
)

GENERIC_FOLDERS = {
    "bin", "binaries", "win64", "win32", "x64", "x86", "game", "data", "content",
    "engine", "build", "release", "debug", "platforms", "assets", "shipping",
    "retail", "app", "application", "program files", "program files (x86)",
    "steamapps", "common", "games", "game files", "client",
}

EMULATOR_NAMES = {
    "retroarch", "retroarch_debug", "dolphin", "dolphin-emu", "pcsx2", "pcsx2-qt",
    "rpcs3", "yuzu", "yuzu-cmd", "ryujinx", "citra", "citra-qt", "ppsspp",
    "ppssppwindows", "ppssppwindows64", "project64", "project64k", "mupen64",
    "mupen64plus", "snes9x", "snes9x-x64", "mgba", "visualboyadvance",
    "visualboyadvance-m", "duckstation", "xemu", "cemu", "xenia", "vita3k",
    "shadps4", "melonds", "desmume", "flycast", "gzdoom", "zdoom", "lzdoom",
    "prboom", "chocolate-doom", "mame", "mame64", "fbneo", "mednafen",
    "sameboy", "bsnes", "higan", "ares", "kegs", "dosbox", "dosbox-x", "scummvm",
    "openemu", "rpcs3", "pcsx2",
}

_SCORE_THRESHOLD = 8
_MODULE_TTL = 90.0
_RECENT_SECONDS = 900.0


@dataclass(frozen=True)
class AutoGame:
    """One detected game. ``key`` is stable for a given .exe path."""

    key: str
    name: str
    exe_path: str
    score: int = 0
    reasons: tuple[str, ...] = ()

    @property
    def prefix(self) -> str:
        return self.exe_path.lower()


@dataclass
class WindowInfo:
    pid: int
    title: str
    class_name: str
    width: int
    height: int
    fullscreen: bool
    foreground: bool
    visible: bool


def _norm(path: str) -> str:
    return os.path.normpath(str(path)).lower()


def _stem(name: str) -> str:
    return Path(name).stem.lower()


def _is_ignored(name: str, path: str, ignored_names: set[str], ignored_paths: tuple[str, ...]) -> bool:
    lowered = name.lower()
    if lowered in ignored_names or _stem(lowered) in ignored_names:
        return True
    norm = _norm(path) if path else ""
    return any(norm == prefix or norm.startswith(prefix) for prefix in ignored_paths)


def _is_non_game_name(name: str) -> bool:
    stem = _stem(name)
    if not stem or stem in NON_GAME_NAMES:
        return True
    return any(part in stem for part in NON_GAME_SUBSTRINGS)


def _is_system_path(path: str) -> bool:
    lowered = path.lower()
    return any(lowered.startswith(prefix) for prefix in SYSTEM_PATH_PREFIXES)


def _clean_name(text: str) -> str:
    text = re.sub(r"\s*(?:\(tm\)|\(r\)|®|™|©)\s*", "", str(text), flags=re.I)
    text = re.sub(r"\s+", " ", text).strip(" .-_")
    text = re.sub(r"\s*[-–—]\s*(?:v?\d+(?:\.\d+)+.*)$", "", text, flags=re.I)
    text = re.sub(
        r"\s*[-–—]\s*(?:steam|epic|gog|directx|windowed|fullscreen|launcher|version).*$",
        "",
        text,
        flags=re.I,
    )
    if text.islower():
        text = " ".join(word[:1].upper() + word[1:] for word in text.split(" "))
    return text.strip()


def _folder_name(path: str) -> str:
    parent = Path(path).parent
    for _ in range(4):
        name = parent.name.strip()
        cleaned = _clean_name(name)
        if cleaned and cleaned.lower() not in GENERIC_FOLDERS:
            cleaned = re.sub(
                r"^(?:fitgirl(?:\s+repacks)?|dodi(?:\s+repacks)?|codex|plaza|skidrow)\s*[-–—]\s*",
                "",
                cleaned,
                flags=re.I,
            )
            return cleaned
        if parent.parent == parent:
            break
        parent = parent.parent
    return ""


# --------------------------------------------------------------- Win32 layer
if IS_WINDOWS:  # pragma: no cover - exercised on Windows
    from ctypes import wintypes

    _user32 = ctypes.WinDLL("user32", use_last_error=True)
    _psapi = ctypes.WinDLL("psapi", use_last_error=True)
    _version = ctypes.WinDLL("version", use_last_error=True)

    class _RECT(ctypes.Structure):
        _fields_ = [("left", ctypes.c_long), ("top", ctypes.c_long),
                    ("right", ctypes.c_long), ("bottom", ctypes.c_long)]

    class _MONITORINFO(ctypes.Structure):
        _fields_ = [("cbSize", ctypes.c_ulong), ("rcMonitor", _RECT),
                    ("rcWork", _RECT), ("dwFlags", ctypes.c_ulong)]

    _WNDENUMPROC = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    _user32.GetWindowTextLengthW.argtypes = [wintypes.HWND]
    _user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
    _user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
    _user32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(_RECT)]
    _user32.IsWindowVisible.argtypes = [wintypes.HWND]
    _user32.IsIconic.argtypes = [wintypes.HWND]
    _user32.GetClassNameW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
    _user32.GetWindow.argtypes = [wintypes.HWND, wintypes.UINT]
    _user32.GetWindow.restype = wintypes.HWND
    _user32.GetWindowLongW.argtypes = [wintypes.HWND, ctypes.c_int]
    _user32.GetWindowLongW.restype = ctypes.c_long
    _user32.IsZoomed.argtypes = [wintypes.HWND]
    _user32.MonitorFromWindow.argtypes = [wintypes.HWND, wintypes.DWORD]
    _user32.GetMonitorInfoW.argtypes = [wintypes.HWND, ctypes.POINTER(_MONITORINFO)]
    _user32.GetForegroundWindow.restype = wintypes.HWND
    _psapi.EnumProcessModules.argtypes = [
        wintypes.HANDLE, ctypes.POINTER(ctypes.c_void_p), wintypes.DWORD,
        ctypes.POINTER(wintypes.DWORD),
    ]
    _psapi.GetModuleBaseNameW.argtypes = [
        wintypes.HANDLE, ctypes.c_void_p, wintypes.LPWSTR, wintypes.DWORD,
    ]
    _kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    _kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    _kernel32.OpenProcess.restype = wintypes.HANDLE
    _kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
    try:
        _dwmapi = ctypes.WinDLL("dwmapi", use_last_error=True)
        _dwmapi.DwmGetWindowAttribute.argtypes = [
            wintypes.HWND, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD,
        ]
    except OSError:  # pragma: no cover
        _dwmapi = None

    _PROCESS_QUERY_INFORMATION = 0x0400
    _PROCESS_VM_READ = 0x0010
    _MONITOR_DEFAULTTONEAREST = 2
    _GW_OWNER = 4
    _GWL_STYLE = -16
    _WS_CAPTION = 0x00C00000
    _WS_POPUP = 0x80000000
    _DWMWA_CLOAKED = 14


def _cloaked(hwnd) -> bool:
    if _dwmapi is None:
        return False
    cloaked = ctypes.c_int(0)
    try:
        result = _dwmapi.DwmGetWindowAttribute(
            hwnd, _DWMWA_CLOAKED, ctypes.byref(cloaked), ctypes.sizeof(cloaked)
        )
        return result == 0 and cloaked.value != 0
    except Exception:
        return False


def _collect_windows() -> dict[int, WindowInfo]:
    """pid → its largest visible window, with fullscreen detection."""
    if not IS_WINDOWS:
        return {}
    found: dict[int, WindowInfo] = {}
    foreground_pid = 0
    try:
        handle = _user32.GetForegroundWindow()
        if handle:
            pid = wintypes.DWORD()
            _user32.GetWindowThreadProcessId(handle, ctypes.byref(pid))
            foreground_pid = pid.value
    except Exception:
        pass

    def callback(hwnd, _lparam):
        try:
            if not _user32.IsWindowVisible(hwnd):
                return True
            if _cloaked(hwnd):
                return True
            # Only top-level windows (no owner); tool windows are noise.
            if _user32.GetWindow(hwnd, _GW_OWNER):
                return True
            rect = _RECT()
            if not _user32.GetWindowRect(hwnd, ctypes.byref(rect)):
                return True
            width = int(rect.right - rect.left)
            height = int(rect.bottom - rect.top)
            minimized = bool(_user32.IsIconic(hwnd))
            if (width < 200 or height < 150) and not minimized:
                return True
            pid = wintypes.DWORD()
            _user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            if not pid.value:
                return True
            length = _user32.GetWindowTextLengthW(hwnd)
            buffer = ctypes.create_unicode_buffer(length + 1)
            _user32.GetWindowTextW(hwnd, buffer, length + 1)
            title = buffer.value.strip()
            class_buffer = ctypes.create_unicode_buffer(256)
            _user32.GetClassNameW(hwnd, class_buffer, 256)
            class_name = class_buffer.value.strip()

            style = int(_user32.GetWindowLongW(hwnd, _GWL_STYLE))
            fullscreen = False
            if not minimized:
                monitor = _MONITORINFO()
                monitor.cbSize = ctypes.sizeof(_MONITORINFO)
                mon_handle = _user32.MonitorFromWindow(hwnd, _MONITOR_DEFAULTTONEAREST)
                if mon_handle and _user32.GetMonitorInfoW(mon_handle, ctypes.byref(monitor)):
                    mon_w = monitor.rcMonitor.right - monitor.rcMonitor.left
                    mon_h = monitor.rcMonitor.bottom - monitor.rcMonitor.top
                    if mon_w > 0 and mon_h > 0:
                        ratio_w = width / mon_w
                        ratio_h = height / mon_h
                        borderless = bool(style & _WS_POPUP) or not bool(style & _WS_CAPTION)
                        # A maximised window with a caption is a normal app, not a
                        # game; a borderless window covering the monitor is a game
                        # (or at least something we want to look at closely).
                        fullscreen = (
                            ratio_w >= 0.92
                            and ratio_h >= 0.92
                            and borderless
                            and not bool(_user32.IsZoomed(hwnd))
                        )
            info = WindowInfo(
                pid=int(pid.value),
                title=title,
                class_name=class_name,
                width=max(0, width),
                height=max(0, height),
                fullscreen=fullscreen,
                foreground=int(pid.value) == foreground_pid,
                visible=True,
            )
            previous = found.get(info.pid)
            if previous is None or (width * height) > (previous.width * previous.height) or info.fullscreen:
                found[info.pid] = info
        except Exception:
            pass
        return True

    try:
        _user32.EnumWindows(_WNDENUMPROC(callback), 0)
    except Exception:
        return found
    return found


def _loaded_modules(pid: int) -> set[str]:
    """Lower-case module file names loaded in a process (best effort)."""
    if not IS_WINDOWS:
        return set()
    handle = _kernel32.OpenProcess(_PROCESS_QUERY_INFORMATION | _PROCESS_VM_READ, False, pid)
    if not handle:
        return set()
    try:
        needed = wintypes.DWORD()
        modules = (ctypes.c_void_p * 1024)()
        if not _psapi.EnumProcessModules(
            handle, modules, ctypes.sizeof(modules), ctypes.byref(needed)
        ):
            return set()
        count = min(1024, needed.value // ctypes.sizeof(ctypes.c_void_p))
        names: set[str] = set()
        for index in range(count):
            buffer = ctypes.create_unicode_buffer(320)
            if _psapi.GetModuleBaseNameW(handle, modules[index], buffer, 320):
                names.add(buffer.value.lower())
        return names
    except Exception:
        return set()
    finally:
        _kernel32.CloseHandle(handle)


@lru_cache(maxsize=2048)
def _file_version(path: str) -> tuple[tuple[str, str], ...]:
    """ProductName / FileDescription / CompanyName / OriginalFilename, if any."""
    if not IS_WINDOWS or not path:
        return ()
    try:
        size = _version.GetFileVersionInfoSizeW(path, None)
        if not size:
            return ()
        buffer = ctypes.create_string_buffer(size)
        if not _version.GetFileVersionInfoW(path, 0, size, buffer):
            return ()
    except Exception:
        return ()

    translations: list[tuple[int, int]] = []
    pointer = ctypes.c_void_p()
    length = ctypes.c_uint()
    try:
        if _version.VerQueryValueW(
            buffer, "\\VarFileInfo\\Translation", ctypes.byref(pointer), ctypes.byref(length)
        ):
            raw = ctypes.string_at(pointer, length.value)
            for offset in range(0, len(raw) - 3, 4):
                lang = int.from_bytes(raw[offset:offset + 2], "little")
                codepage = int.from_bytes(raw[offset + 2:offset + 4], "little")
                translations.append((lang, codepage))
    except Exception:
        pass
    if not translations:
        translations = [(0x0409, 0x04B0), (0x0409, 0x04E4), (0x0000, 0x04B0)]

    values: dict[str, str] = {}
    for lang, codepage in translations:
        for key in ("ProductName", "FileDescription", "CompanyName", "OriginalFilename"):
            try:
                query = f"\\StringFileInfo\\{lang:04x}{codepage:04x}\\{key}"
                if _version.VerQueryValueW(
                    buffer, query, ctypes.byref(pointer), ctypes.byref(length)
                ):
                    text = ctypes.wstring_at(pointer.value, length.value).strip("\x00").strip()
                    if text:
                        values.setdefault(key, text)
            except Exception:
                continue
        if len(values) == 4:
            break
    return tuple(values.items())


def _version_dict(path: str) -> dict[str, str]:
    return dict(_file_version(path))


def _meaningful(text: str) -> bool:
    lowered = text.lower()
    if not (2 <= len(text) <= 90):
        return False
    return not any(
        word in lowered
        for word in (
            "microsoft", "windows", "runtime", "redistributable", "driver", "installer",
            "setup", "updater", "launcher", "steam client", "google", "mozilla",
            "electron", "node.js", "unity crash", "crash handler", "python", "java",
            "directx", "visual c++",
        )
    )


def _display_name(path: str, title: str, version: dict[str, str]) -> str:
    for key in ("ProductName", "FileDescription"):
        candidate = _clean_name(version.get(key, ""))
        if candidate and _meaningful(candidate):
            return candidate
    cleaned_title = _clean_name(title)
    if cleaned_title and len(cleaned_title) >= 2:
        return cleaned_title
    folder = _folder_name(path)
    if folder:
        return folder
    stem = _clean_name(Path(path).stem.replace("_", " ").replace(".", " "))
    stem = re.sub(r"\s+(?:win64|win32|x64|x86|shipping|client)$", "", stem, flags=re.I)
    return stem or Path(path).stem


def _crack_hint(path: str) -> bool:
    lowered = path.lower()
    return any(hint in lowered for hint in CRACK_HINTS)


def _path_hint(path: str) -> bool:
    lowered = path.lower()
    return any(hint in lowered for hint in GAME_PATH_HINTS)


@lru_cache(maxsize=4096)
def _windows_game_package(path: str) -> bool:
    """True for a Microsoft Store / Xbox PC game install.

    ``MicrosoftGame.config`` sits at the root of a game package and is the same
    marker Windows uses to treat an app as a game. It is what separates a Game
    Pass title from the dozens of UWP utilities that live in WindowsApps.
    """
    try:
        folder = Path(path).resolve().parent
    except OSError:
        return False
    for parent in [folder, *list(folder.parents)[:5]]:
        try:
            if (parent / "MicrosoftGame.config").is_file():
                return True
        except OSError:
            continue
    return False


@lru_cache(maxsize=4096)
def _is_chromium_app(path: str) -> bool:
    """Electron/Chromium app? (OpenCode, Discord, a thousand launchers.)"""
    try:
        folder = Path(path).resolve().parent
    except OSError:
        return False
    for base in (folder, folder.parent):
        try:
            if (base / "resources" / "app.asar").exists():
                return True
            if (base / "resources" / "default_app.asar").exists():
                return True
            if (base / "icudtl.dat").exists():
                return True
            if (base / "resources.pak").exists() and (base / "locales").is_dir():
                return True
        except OSError:
            continue
    return False


@lru_cache(maxsize=4096)
def _game_files_hint(path: str) -> bool:
    """Game install signatures next to the .exe, regardless of folder name.

    Unity's ``<Game>_Data``, Unreal's ``Content``/``Binaries``/``Engine``,
    Godot ``.pck``, Unity ``.assets``/``.bundle``, ``.pak`` archives and
    Steamworks DLLs are all common to games and rare in ordinary tools.
    """
    try:
        folder = Path(path).resolve().parent
    except OSError:
        return False
    for base in (folder, folder.parent):
        try:
            iterator = os.scandir(base)
        except OSError:
            continue
        with iterator:
            count = 0
            for entry in iterator:
                count += 1
                if count > 3000:
                    break
                name = entry.name.lower()
                if name in (
                    "unityplayer.dll", "steam_api.dll", "steam_api64.dll",
                    "gameassembly.dll", "baselib.dll", "fmod.dll", "wwise",
                ):
                    return True
                if name.startswith(("ue4-", "ue5-", "cri_ware")):
                    return True
                if name.endswith(
                    (
                        ".pak", ".uasset", ".umap", ".bundle", ".assets", ".wad",
                        ".pk3", ".vpk", ".pck", ".rpa", ".love", ".xp3", ".big",
                        ".ipk", ".obb",
                    )
                ):
                    return True
                try:
                    if entry.is_dir() and (
                        name in ("content", "binaries", "engine", "data", "assets", "game", "levels", "maps")
                        or name.endswith("_data")
                    ):
                        return True
                except OSError:
                    continue
    return False


class AutoDetector:
    """Stateful scanner: remembers recently seen games so the 60 s grace works."""

    def __init__(self, log=None, threshold: int = _SCORE_THRESHOLD) -> None:
        self.log = log
        self.threshold = threshold
        self._lock = threading.RLock()
        self._recent: dict[str, dict] = {}
        self._module_cache: dict[tuple[int, float], tuple[float, set[str]]] = {}
        self._cpu: dict[tuple[int, float], tuple[float, float]] = {}
        self._last_prune = 0.0

    # ------------------------------------------------------------------ public
    def games(self, ignored_names: Iterable[str] = (), ignored_paths: Iterable[str] = ()) -> list[AutoGame]:
        """Currently running games plus games seen in the last few minutes."""
        with self._lock:
            ignored = {str(name).lower() for name in ignored_names if str(name).strip()}
            paths = tuple(
                _norm(path).rstrip("\\/") + os.sep
                for path in ignored_paths
                if str(path).strip()
            )
            now = time.monotonic()
            self._scan_once(now, ignored, paths)
            self._prune(now)
            return [
                AutoGame(
                    key=item["key"],
                    name=item["name"],
                    exe_path=item["path"],
                    score=item.get("score", 0),
                    reasons=tuple(item.get("reasons", ())),
                )
                for item in self._recent.values()
            ]

    def forget(self, exe_path: str) -> None:
        with self._lock:
            lowered = _norm(exe_path)
            for key, item in list(self._recent.items()):
                if _norm(item["path"]) == lowered:
                    del self._recent[key]

    def running(self) -> list[AutoGame]:
        """Only the candidates seen in the latest pass (used by diagnostics)."""
        return [game for game in self.games() if game.score > 0]

    # ---------------------------------------------------------------- scanning
    def _scan_once(self, now: float, ignored: set[str], ignored_paths: tuple[str, ...]) -> None:
        windows = _collect_windows()
        seen_paths: set[str] = set()
        for proc in psutil.process_iter(
            ["pid", "name", "exe", "create_time", "memory_info", "cpu_times"]
        ):
            try:
                info = proc.info
                pid = int(info.get("pid") or 0)
                name = str(info.get("name") or "").strip()
                path = str(info.get("exe") or "").strip()
                created = float(info.get("create_time") or 0.0)
            except (psutil.NoSuchProcess, psutil.AccessDenied, psutil.ZombieProcess):
                continue
            if not pid or not name or pid == os.getpid():
                continue
            if _is_non_game_name(name):
                continue
            if _is_ignored(name, path, ignored, ignored_paths):
                continue
            if path and _is_system_path(path):
                continue
            if path and ("\\site-packages\\" in path.lower() or "\\node_modules\\" in path.lower()):
                continue

            window = windows.get(pid)
            memory = 0
            try:
                memory_info = info.get("memory_info")
                memory = int(getattr(memory_info, "rss", 0) or 0)
            except Exception:
                pass
            cpu = self._cpu_percent(pid, created, info.get("cpu_times"), now)
            lowered_path = path.lower()
            windows_game = _windows_game_package(path) if path else False
            if "\\windowsapps\\" in lowered_path and not windows_game:
                # Every UWP utility lives here. The MicrosoftGame.config marker
                # is the only reliable way to tell a Store game from To Do.
                continue
            path_hint = bool(path and (_path_hint(path) or windows_game))
            crack_hint = _crack_hint(path) if path else False
            has_window = bool(window and window.visible)
            fullscreen = bool(window and window.fullscreen)
            foreground = bool(window and window.foreground)
            game_files = _game_files_hint(path) if (path and (has_window or path_hint or crack_hint)) else False
            if path and _is_chromium_app(path) and not (path_hint or crack_hint):
                continue
            if not has_window:
                # Dedicated servers, install helpers and background emulators
                # are not play time. A real game has a window (even minimised).
                continue
            if not (window.title or (window.class_name.lower() in GAME_WINDOW_CLASSES) or fullscreen) and not path_hint:
                continue

            version = _version_dict(path) if path else {}
            company = version.get("CompanyName", "").strip().lower()
            if company in NON_GAME_COMPANIES and not path_hint and not crack_hint and not fullscreen:
                continue

            modules = self._modules(pid, created, now) if (has_window or path_hint or crack_hint or memory > 400 * 1024 * 1024) else set()
            if any(marker in module for module in modules for marker in NON_GAME_MODULES):
                if not (path_hint or crack_hint):
                    continue

            score = 0
            reasons: list[str] = []
            if path_hint:
                score += 5
                reasons.append("game folder")
            if crack_hint:
                score += 4
                reasons.append("repack/crack folder")
            if game_files:
                score += 3
                reasons.append("game files")
            if fullscreen:
                score += 4
                reasons.append("fullscreen")
            if window and window.class_name.lower() in GAME_WINDOW_CLASSES:
                score += 3
                reasons.append("game window")
            if window and window.class_name.lower() in NON_GAME_WINDOW_CLASSES:
                if not (path_hint or crack_hint or fullscreen):
                    continue
            if any(marker in module for module in modules for marker in THREE_D_MODULES):
                score += 4
                reasons.append("3D engine")
            if any(marker in module for module in modules for marker in ENGINE_MODULES):
                score += 2
                reasons.append("game engine")
            if any(marker in module for module in modules for marker in GAME_MODULES):
                score += 2
                reasons.append("game runtime")
            if any(marker in module for module in modules for marker in ANTICHEAT_MODULES):
                score += 5
                reasons.append("anti-cheat")
            if memory >= 3 * 1024 ** 3:
                score += 4
                reasons.append("large memory")
            elif memory >= 1500 * 1024 ** 2:
                score += 3
            elif memory >= 500 * 1024 ** 2:
                score += 2
            elif memory >= 150 * 1024 ** 2:
                score += 1
            if cpu >= 50:
                score += 2
            elif cpu >= 15:
                score += 1
            if foreground:
                score += 1
            if has_window:
                score += 1
            if foreground and not path_hint and not crack_hint and not fullscreen:
                # Unknown windowed software in front of the user: a 2D indie, a
                # Java game, an old engine. Give it a chance while keeping the
                # common tools (already excluded by name/runtime) out.
                score += 2
                if path and not lowered_path.startswith(("c:\\program files", "c:\\program files (x86)")):
                    score += 2
                reasons.append("foreground app")
            if any(key in version for key in ("ProductName", "FileDescription")):
                score += 1
            try:
                if path and os.path.getsize(path) >= 4 * 1024 * 1024:
                    score += 1
            except OSError:
                pass
            lowered_path = path.lower()
            if path and not lowered_path.startswith(("c:\\program files", "c:\\program files (x86)")):
                score += 1
            if window and window.title:
                title = window.title.casefold()
                if title and (title in name.casefold() or name.casefold().replace(".exe", "") in title):
                    score += 1

            strong = path_hint or crack_hint or game_files or fullscreen or "anti-cheat" in reasons
            threshold = 6 if (foreground and has_window) else self.threshold
            if score < threshold and not (score >= 6 and strong):
                continue
            if not path:
                # A protected process without a path can still be a game if it
                # owns a fullscreen window (or a large windowed one); key it by
                # name so it is at least recorded.
                if not has_window or (not fullscreen and memory < 700 * 1024 * 1024):
                    continue
                path = f"<protected>\\{name}"
            key = "auto:" + hashlib.sha1(_norm(path).encode("utf-8", "ignore")).hexdigest()[:16]
            display = _display_name(path, window.title if window else "", version)
            if _stem(name) in EMULATOR_NAMES and window and window.title:
                # Emulators put the ROM/WAD name in the window title; that is
                # the game being played, not "Dolphin" or "RetroArch".
                emulated = _clean_name(window.title)
                emulated = re.sub(
                    r"\s*[-–—]\s*(?:retroarch|dolphin|pcsx2|rpcs3|yuzu|ryujinx|citra|ppsspp|"
                    r"project64|mupen64|snes9x|mgba|duckstation|xemu|cemu|xenia|vita3k|shadps4|"
                    r"melonds|desmume|flycast|gzdoom|zdoom|mame|mednafen|bsnes|ares|dosbox(?:-x)?|"
                    r"scummvm)\s*$",
                    "",
                    emulated,
                    flags=re.I,
                )
                if emulated:
                    display = emulated
            item = self._recent.get(key)
            if item is None or display:
                self._recent[key] = {
                    "key": key,
                    "name": display if display else name,
                    "path": path,
                    "score": max(score, item["score"] if item else 0),
                    "reasons": tuple(dict.fromkeys(reasons)),
                    "last_seen": now,
                }
            else:
                item["last_seen"] = now
            seen_paths.add(_norm(path))

    def _cpu_percent(self, pid: int, created: float, cpu_times, now: float) -> float:
        if cpu_times is None:
            return 0.0
        total = float(getattr(cpu_times, "user", 0.0) + getattr(cpu_times, "system", 0.0))
        key = (pid, created)
        previous = self._cpu.get(key)
        self._cpu[key] = (total, now)
        if previous is None or now <= previous[1]:
            return 0.0
        return max(0.0, (total - previous[0]) / (now - previous[1]) * 100.0)

    def _modules(self, pid: int, created: float, now: float) -> set[str]:
        key = (pid, created)
        cached = self._module_cache.get(key)
        if cached and now - cached[0] < _MODULE_TTL:
            return cached[1]
        modules = _loaded_modules(pid)
        self._module_cache[key] = (now, modules)
        return modules

    def _prune(self, now: float) -> None:
        if now - self._last_prune < 60:
            return
        self._last_prune = now
        for key, item in list(self._recent.items()):
            if now - item["last_seen"] > _RECENT_SECONDS:
                del self._recent[key]
        for key in list(self._cpu):
            if now - self._cpu[key][1] > 300:
                del self._cpu[key]
        for key in list(self._module_cache):
            if now - self._module_cache[key][0] > _MODULE_TTL * 2:
                del self._module_cache[key]
