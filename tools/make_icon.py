"""Regenerate assets/GameHours.ico from the tray artwork (used by build.ps1)."""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from gamehours.icons import write_ico  # noqa: E402

if __name__ == "__main__":
    target = Path(__file__).resolve().parent.parent / "assets" / "GameHours.ico"
    write_ico(target)
    print(f"wrote {target}")
