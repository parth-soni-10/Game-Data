#!/usr/bin/env python3
"""Generate the Game Hours app icon (assets/gamehours.ico, assets/icon-256.png
and the web app icons in web/assets/icon-192.png, web/assets/icon-256.png and
web/assets/icon-512.png).

Design: dark rounded square with a lime clock ring and hands, matching the
in-app tray icon. Drawn at 4x supersample and downscaled for clean edges.
Run: python scripts/gen_icon.py
"""
import io
import math
import struct
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
SS = 4
SIZE = 1024  # supersampled master
INK = (15, 17, 13, 255)      # #0F110D sidebar ink
LIME = (200, 240, 75, 255)   # #C8F04B signal lime


def render(size: int) -> Image.Image:
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    s = size / 1024.0
    # rounded-square background
    d.rounded_rectangle([8 * s, 8 * s, size - 8 * s, size - 8 * s],
                        radius=210 * s, fill=INK)
    cx = cy = size / 2
    r = 330 * s
    # clock ring
    d.ellipse([cx - r, cy - r, cx + r, cy + r], outline=LIME, width=int(86 * s))
    # hands: 12 o'clock and 3 o'clock (matches the tray icon)
    def hand(angle_deg: float, length: float, width: float) -> None:
        a = math.radians(angle_deg - 90)
        x2, y2 = cx + length * math.cos(a), cy + length * math.sin(a)
        d.line([cx, cy, x2, y2], fill=LIME, width=int(width))
        cap = width / 2
        d.ellipse([x2 - cap, y2 - cap, x2 + cap, y2 + cap], fill=LIME)

    hand(0, 235 * s, 78 * s)
    hand(90, 280 * s, 78 * s)
    # center dot
    dot = 52 * s
    d.ellipse([cx - dot, cy - dot, cx + dot, cy + dot], fill=LIME)
    return img


def main() -> None:
    master = render(SIZE)
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    pngs = []
    for px in sizes:
        img = master.resize((px, px), Image.LANCZOS)
        buf = io.BytesIO()
        img.save(buf, format="PNG")
        pngs.append((px, buf.getvalue()))

    # 256px PNG source asset
    master.resize((256, 256), Image.LANCZOS).save(ROOT / "assets" / "icon-256.png")

    # Web app manifest icons
    web_assets = ROOT / "web" / "assets"
    for px in (192, 256, 512):
        master.resize((px, px), Image.LANCZOS).save(web_assets / f"icon-{px}.png")

    # Pack PNG-compressed ICO (supported by Windows Vista+ / all modern shells)
    header = struct.pack("<HHH", 0, 1, len(pngs))
    offset = len(header) + 16 * len(pngs)
    entries = b""
    blobs = b""
    for px, data in pngs:
        w = 0 if px >= 256 else px
        entries += struct.pack(
            "<BBBBHHII", w, w, 0, 0, 1, 32, len(data), offset
        )
        blobs += data
        offset += len(data)
    ico = header + entries + blobs
    (ROOT / "assets" / "gamehours.ico").write_bytes(ico)
    print(f"wrote assets/gamehours.ico ({len(ico)} bytes, {len(pngs)} sizes)")


if __name__ == "__main__":
    main()
