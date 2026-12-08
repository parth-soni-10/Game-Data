"""Process listing: what is running now, and what is worth offering in "Add a game"."""

from __future__ import annotations

import os
from dataclasses import dataclass
from pathlib import Path

import psutil

# Windows processes that are never games. Names are compared lower-case.
SYSTEM_NAMES = {
    "system",
    "system idle process",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "fontdrvhost.exe",
    "dwm.exe",
    "explorer.exe",
    "sihost.exe",
    "taskhostw.exe",
    "ctfmon.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
    "searchhost.exe",
    "searchindexer.exe",
    "searchprotocolhost.exe",
    "searchfilterhost.exe",
    "runtimebroker.exe",
    "dllhost.exe",
    "conhost.exe",
    "backgroundtaskhost.exe",
    "applicationframehost.exe",
    "textinputhost.exe",
    "lockapp.exe",
    "useroauth2.exe",
    "msedgewebview2.exe",
    "audiodg.exe",
    "spoolsv.exe",
    "wmiprvse.exe",
    "securityhealthservice.exe",
    "securityhealthsystray.exe",
    "widgets.exe",
    "widgetservice.exe",
    "shelldllhost.exe",
    "gamebar.exe",
    "gamebarftserver.exe",
    "gamingservices.exe",
    "gamingservicesnet.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "windowsterminal.exe",
    "bash.exe",
    "conemu.exe",
    # never offer to track ourselves
    "python.exe",
    "pythonw.exe",
    "py.exe",
    "gamehours.exe",
    "gamehours",
}

SYSTEM_PATH_PREFIXES = (
    "c:\\windows\\",
    "c:\\programdata\\microsoft\\windows defender\\",
)

POSIX_SYSTEM_PREFIXES = ("/usr/", "/bin/", "/sbin/", "/system/", "/lib", "/opt/")


@dataclass(frozen=True)
class Candidate:
    name: str
    path: str


def scan() -> tuple[dict[str, set[int]], list[str]]:
    """One pass over the process list.

    Returns ``({name: pids}, [exe paths])``. The paths are what makes Steam
    detection possible: a game is recognised by the folder its .exe runs from,
    which works even when its executable name is nothing like the game name.
    Processes whose path cannot be read (protected/elevated) are still counted
    by name; they just contribute no path.
    """
    running: dict[str, set[int]] = {}
    paths: list[str] = []
    for process in psutil.process_iter(["pid", "name", "exe"]):
        try:
            info = process.info
            name = (info.get("name") or "").strip()
            pid = info.get("pid")
            exe_path = (info.get("exe") or "").strip()
        except (psutil.NoSuchProcess, psutil.AccessDenied):
            continue
        if not name or pid is None:
            continue
        running.setdefault(name.lower(), set()).add(pid)
        if exe_path:
            paths.append(exe_path)
    return running, paths


def snapshot() -> dict[str, set[int]]:
    """Map lower-case process name -> PIDs currently using it."""
    return scan()[0]


def _is_system(name: str, exe_path: str) -> bool:
    lowered = name.lower()
    if lowered in SYSTEM_NAMES:
        return True
    if "\\" in exe_path or ":" in exe_path:
        path = exe_path.lower()
        if any(path.startswith(prefix) for prefix in SYSTEM_PATH_PREFIXES):
            return True
        # Anything under Windows\System32 / SysWOW64 / WinSxS, which the prefix covers.
    elif exe_path:
        if any(exe_path.startswith(prefix) for prefix in POSIX_SYSTEM_PREFIXES):
            return True
    return False


def candidates(include_system: bool = False) -> list[Candidate]:
    """Running programs, de-duplicated by name, system noise removed."""
    own_pids = {os.getpid()}
    try:
        own_pids.add(os.getppid())
    except Exception:
        pass
    seen: set[str] = set()
    found: list[Candidate] = []
    for process in psutil.process_iter(["pid", "name", "exe"]):
        try:
            info = process.info
            pid = info.get("pid")
            name = (info.get("name") or "").strip()
            exe_path = info.get("exe") or ""
        except (psutil.NoSuchProcess, psutil.AccessDenied):
            continue
        if not name or pid in own_pids:
            continue
        key = name.lower()
        if key in seen:
            continue
        if not include_system and _is_system(name, exe_path):
            continue
        if exe_path and Path(exe_path).name.lower() == "gamehours.exe":
            continue
        seen.add(key)
        found.append(Candidate(name=name, path=exe_path))
    return sorted(found, key=lambda c: c.name.lower())
