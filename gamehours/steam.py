"""Steam library discovery: find the games installed on this PC.

Steam games are matched by **install folder**, not by executable name. Every
installed game lives in ``<library>/steamapps/common/<installdir>`` and its
manifest (``appmanifest_<appid>.acf``) records the display name, so any process
running from that folder is that game. That is what makes "open a game from
Steam and it just gets tracked" work without adding each .exe by hand.

Libraries can be on any drive; ``steamapps/libraryfolders.vdf`` lists them all.
The ACF/VDF format used here is just ``"key" "value"`` lines, so a small line
parser is enough — no third-party VDF dependency.
"""

from __future__ import annotations

import os
import re
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path

# Apps that live in steamapps but are tools, not games. Tracking them would
# record hours for a redistributable or a compatibility layer.
SKIP_APPIDS = {
    "228980",  # Steamworks Common Redistributables
    "1070560",  # Steam Linux Runtime 1.0 (scout)
    "1391110",  # Steam Linux Runtime 2.0 (soldier)
    "1628350",  # Steam Linux Runtime 3.0 (sniper)
    "1493710",  # Proton Experimental
    "2180100",  # Proton Hotfix
}
SKIP_NAME_PREFIXES = (
    "proton",
    "steam linux runtime",
    "steamworks common redistributables",
    "steamvr",
)

# Folders inside steamapps/common that are not games.
SKIP_INSTALL_DIRS = {
    "steamworks shared",
    "steam controller configs",
    "steamvr",
    "steam linux runtime",
    "steam linux runtime - soldier",
    "steam linux runtime - sniper",
}

# One ``"key" "value"`` pair per line; values may contain escaped characters.
_PAIR = re.compile(r'^\s*"((?:[^"\\]|\\.)*)"\s+"((?:[^"\\]|\\.)*)"')


def _unescape(value: str) -> str:
    return value.replace('\\"', '"').replace("\\\\", "\\")


_TOKEN = re.compile(r'"((?:[^"\\]|\\.)*)"|([{}])')


def _tokens(text: str):
    """Yield ``("str", value)`` or ``("brace", "{"|"}")``, skipping comments."""
    for match in _TOKEN.finditer(text):
        if match.group(1) is not None:
            yield "str", _unescape(match.group(1))
        elif match.group(2):
            yield "brace", match.group(2)


def _parse_vdf_tree(text: str) -> dict:
    """Minimal nested VDF parser (enough for ``localconfig.vdf``).

    The flat ``"key" "value"`` pair parser above is all the ACF manifests need.
    Steam's per-user playtime lives in nested blocks, so this keeps a stack of
    dictionaries while walking the token stream.
    """
    root: dict = {}
    stack: list[dict] = [root]
    key: str | None = None
    for kind, value in _tokens(text):
        if kind == "str":
            if key is None:
                key = value
            else:
                stack[-1][key] = value
                key = None
            continue
        if value == "{":
            child: dict = {}
            if key is not None:
                existing = stack[-1].get(key)
                if isinstance(existing, dict):
                    child = existing
                else:
                    stack[-1][key] = child
                key = None
            stack.append(child)
        elif value == "}" and len(stack) > 1:
            stack.pop()
            key = None
    return root


def _find_apps_block(node, depth: int = 0) -> dict | None:
    """Find the ``apps`` object whose children look like appid → settings."""
    if depth > 12 or not isinstance(node, dict):
        return None
    for key, value in node.items():
        if key.casefold() == "apps" and isinstance(value, dict):
            if any(isinstance(child, dict) for child in value.values()):
                return value
        found = _find_apps_block(value, depth + 1)
        if found is not None:
            return found
    return None


def localconfig_path(root: Path | None = None) -> Path | None:
    """The most recently written ``userdata/<id>/config/localconfig.vdf``."""
    root = root or steam_root()
    if root is None:
        return None
    candidates = []
    try:
        candidates = list((root / "userdata").glob("*/config/localconfig.vdf"))
    except OSError:
        return None
    if not candidates:
        return None
    try:
        return max(candidates, key=lambda path: path.stat().st_mtime)
    except OSError:
        return candidates[0]


def read_playtime(root: Path | None = None) -> dict[str, "SteamPlaytime"]:
    """Steam's own per-game playtime, from the local user config.

    ``localconfig.vdf`` stores each app as ``"<appid>" { "Playtime" "<minutes>" }``
    (plus ``LastPlayed`` as a Unix timestamp). Reading it lets the shelf import a
    Steam library with real hours, not just the games that are installed now.
    Returns ``{}`` when Steam is absent or the file cannot be parsed.
    """
    path = localconfig_path(root)
    if path is None:
        return {}
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return {}
    try:
        tree = _parse_vdf_tree(text)
    except Exception:
        return {}
    apps = _find_apps_block(tree)
    if not apps:
        return {}
    found: dict[str, SteamPlaytime] = {}
    for appid, settings in apps.items():
        if not str(appid).isdigit() or not isinstance(settings, dict):
            continue
        minutes = 0
        try:
            minutes = int(float(settings.get("Playtime") or 0))
        except (TypeError, ValueError):
            minutes = 0
        last = ""
        try:
            stamp = int(float(settings.get("LastPlayed") or 0))
            if stamp > 0:
                last = datetime.fromtimestamp(stamp, timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")
        except (TypeError, ValueError, OSError):
            last = ""
        if minutes <= 0 and not last:
            continue
        found[str(appid)] = SteamPlaytime(appid=str(appid), minutes=max(0, minutes), last_played=last)
    return found


@dataclass(frozen=True)
class SteamPlaytime:
    appid: str
    minutes: int
    last_played: str = ""

    @property
    def hours(self) -> float:
        return self.minutes / 60.0


def _pairs(text: str):
    """Yield ``(key, value)`` for the flat ``"key" "value"`` lines of a VDF/ACF file."""
    for line in text.splitlines():
        match = _PAIR.match(line)
        if match:
            yield _unescape(match.group(1)), _unescape(match.group(2))


@dataclass(frozen=True)
class SteamGame:
    """One installed Steam game."""

    appid: str
    name: str
    install_dir: Path

    @property
    def key(self) -> str:
        """Stable session key, so it never collides with a process name."""
        return f"steam:{self.appid}"

    @property
    def prefix(self) -> str:
        """Lower-case install folder plus a separator, for ``startswith`` checks."""
        return str(self.install_dir).lower().rstrip("\\/") + os.sep


def steam_root() -> Path | None:
    """The Steam installation folder, from the registry or the usual places."""
    try:
        import winreg

        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam") as key:
            value, _kind = winreg.QueryValueEx(key, "SteamPath")
        path = Path(str(value))
        if path.is_dir():
            return path
    except (OSError, ImportError, ValueError):
        pass
    for guess in (r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam"):
        candidate = Path(guess)
        if candidate.is_dir():
            return candidate
    return None


def library_folders(root: Path) -> list[Path]:
    """Every Steam library folder: the install itself plus each extra drive."""
    folders = [root]
    vdf = root / "steamapps" / "libraryfolders.vdf"
    try:
        text = vdf.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return folders
    for key, value in _pairs(text):
        if key != "path" or not value:
            continue
        candidate = Path(value)
        if candidate.is_dir() and candidate not in folders:
            folders.append(candidate)
    return folders


def _read_manifest(path: Path) -> SteamGame | None:
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None
    fields = dict(_pairs(text))
    name = (fields.get("name") or "").strip()
    installdir = (fields.get("installdir") or "").strip()
    appid = (fields.get("appid") or "").strip() or path.stem.split("_")[-1]
    if not name or not installdir or not appid:
        return None
    if appid in SKIP_APPIDS or name.lower().startswith(SKIP_NAME_PREFIXES):
        return None
    # ``steamapps`` is the manifest's own folder, so libraries stay independent.
    install_dir = path.parent / "common" / installdir
    if not install_dir.is_dir():
        return None  # manifest left behind after an uninstall
    return SteamGame(appid=appid, name=name, install_dir=install_dir)


def _contains_executable(folder: Path, max_depth: int = 5) -> bool:
    """True if the folder holds an .exe within a few levels.

    Five levels covers the usual layouts (``game/bin/win64/cs2.exe``,
    ``TslGame/Binaries/Win64/TslGame.exe``). It exits on the first hit: game
    folders can be tens of thousands of files and this runs on every rescan.
    """
    try:
        entries = list(os.scandir(folder))
    except OSError:
        return False
    for entry in entries:
        try:
            if entry.is_file() and entry.name.lower().endswith(".exe"):
                return True
        except OSError:
            continue
    if max_depth <= 1:
        return False
    for entry in entries:
        try:
            if entry.is_dir() and _contains_executable(Path(entry.path), max_depth - 1):
                return True
        except OSError:
            continue
    return False


def _folder_games(steamapps: Path, covered: set[str]) -> list[SteamGame]:
    """Games whose manifest is missing but whose folder is still installed.

    Steam sometimes leaves ``steamapps/common/<game>`` behind without the .acf
    (moved installs, cleaned metadata). The folder name is the only name left,
    so it becomes the display name.
    """
    common = steamapps / "common"
    try:
        entries = sorted(common.iterdir(), key=lambda path: path.name.lower())
    except OSError:
        return []
    found: list[SteamGame] = []
    for entry in entries:
        try:
            if not entry.is_dir():
                continue
        except OSError:
            continue
        name = entry.name
        if name.lower() in covered or name.lower() in SKIP_INSTALL_DIRS:
            continue
        if not _contains_executable(entry):
            continue
        found.append(SteamGame(appid=f"dir:{name}", name=name, install_dir=entry))
    return found


def folder_games(folders) -> list[SteamGame]:
    """Games installed outside Steam, from ``game_folders`` in config.json.

    Steam detection can only see what Steam itself installed (a manifest plus a
    ``steamapps/common/<game>`` folder). A game bought elsewhere, from another
    launcher or a repack lives somewhere like ``E:\\ELDEN RING\\Game``; listing
    that folder here makes any process running inside it count as the game, the
    same way a Steam install folder does.
    """
    found: list[SteamGame] = []
    seen: set[str] = set()
    for raw in folders or []:
        text = str(raw).strip()
        if not text:
            continue
        path = Path(text).expanduser()
        try:
            if not path.is_dir():
                continue
            path = path.resolve()
        except OSError:
            continue
        name = path.name or str(path)
        key = str(path).lower()
        if key in seen:
            continue
        seen.add(key)
        found.append(SteamGame(appid=f"dir:{name}", name=name, install_dir=path))
    return found


def games(root: Path | None = None) -> list[SteamGame]:
    """All installed Steam games, across every library folder. Never raises."""
    root = root or steam_root()
    if root is None:
        return []
    found: list[SteamGame] = []
    seen: set[str] = set()
    for library in library_folders(root):
        steamapps = library / "steamapps"
        if not steamapps.is_dir():
            continue
        covered: set[str] = set()
        try:
            manifests = sorted(steamapps.glob("appmanifest_*.acf"))
        except OSError:
            manifests = []
        for manifest in manifests:
            game = _read_manifest(manifest)
            if game is None:
                continue
            covered.add(game.install_dir.name.lower())
            if game.appid in seen:
                continue
            seen.add(game.appid)
            found.append(game)
        for game in _folder_games(steamapps, covered):
            if game.appid in seen:
                continue
            seen.add(game.appid)
            found.append(game)
    return sorted(found, key=lambda game: game.name.lower())
