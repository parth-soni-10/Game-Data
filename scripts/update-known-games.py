#!/usr/bin/env python3
"""Build the local known-games database from Discord's public detectable list.

The desktop app ships `assets/known_games.json` compiled into the executable, so
it never calls the network while checking games. Run this script only when the
list should be refreshed:

    python3 scripts/update-known-games.py

Only the single source below is used. Each entry keeps its canonical name,
aliases and Windows executable names; nothing is invented or added.
"""

from __future__ import annotations

import datetime
import json
import pathlib
import sys
import urllib.request

SOURCE = "https://discord.com/api/v9/applications/detectable"
OUTPUT = pathlib.Path(__file__).resolve().parent.parent / "assets" / "known_games.json"


def main() -> int:
    request = urllib.request.Request(
        SOURCE,
        headers={
            "Accept": "application/json",
            "User-Agent": "GameHours-known-games-builder",
        },
    )
    with urllib.request.urlopen(request, timeout=60) as response:
        status = response.status
        raw = response.read()
    if status != 200:
        print(f"Discord returned HTTP {status}", file=sys.stderr)
        return 1
    source = json.loads(raw)
    if not isinstance(source, list):
        print("Discord list is not a JSON array", file=sys.stderr)
        return 1
    games = []
    for item in source:
        if not isinstance(item, dict):
            continue
        name = str(item.get("name") or "").strip()
        if not name:
            continue
        aliases = []
        for alias in item.get("aliases") or []:
            if isinstance(alias, str):
                alias = alias.strip()
                if alias and alias not in aliases:
                    aliases.append(alias)
        executables = []
        for executable in item.get("executables") or []:
            if not isinstance(executable, dict) or executable.get("os") != "win32":
                continue
            exe = str(executable.get("name") or "").strip()
            if exe and exe not in executables:
                executables.append(exe)
        games.append(
            {
                "name": name,
                "aliases": aliases,
                "executables": executables,
            }
        )
    output = {
        "source": SOURCE,
        "retrieved": datetime.datetime.now(datetime.timezone.utc).date().isoformat(),
        "count": len(games),
        "games": games,
    }
    text = json.dumps(output, ensure_ascii=False, separators=(",", ":")) + "\n"
    OUTPUT.write_text(text, encoding="utf-8")
    print(f"Wrote {len(games)} games ({len(text.encode('utf-8'))} bytes) to {OUTPUT}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
