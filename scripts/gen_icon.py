#!/usr/bin/env python3
"""Generate the one real Game Hours logo at every size the app and site use.

The mark is a dark rounded square (#0F110D) with a lime (#C8F04B) clock ring,
hands at 12 and 3 and a centre dot. Every icon comes from this one drawing:
the Windows exe/installer icon (assets/gamehours.ico), the in-app and tray
icon (assets/icon-256.png), the web icons (web/assets/icon-192.png,
web/assets/icon-256.png, web/assets/icon-512.png), the favicon
(web/favicon.ico) and the opaque apple-touch-icon (web/apple-touch-icon.png).

Small sizes use a minimum stroke width so the ring and hands stay sharp at
16, 20, 24 and 32 px instead of fading to grey. Run: python scripts/gen_icon.py
"""
import io
import math
import struct
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
SS = 4  # supersample factor for clean edges
SIZE = 1024  # design units
INK = (15, 17, 13, 255)      # #0F110D
LIME = (200, 240, 75, 255)   # #C8F04B
PAPER = (244, 241, 232)      # #F4F1E8, opaque apple-touch canvas


def render(size: int) -> Image.Image:
    big = size * SS
    img = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    s = big / SIZE
    d.rounded_rectangle(
        [8 * s, 8 * s, big - 8 * s, big - 8 * s], radius=210 * s, fill=INK
    )
    cx = cy = big / 2
    # Minimum final-pixel widths keep small sizes legible.
    small = size <= 32
    ring_px = max(86 * size / SIZE, 1.75 if small else 0.0)
    hand_px = max(78 * size / SIZE, 1.75 if small else 0.0)
    dot_px = max(52 * size / SIZE, 1.1 if small else 0.0)
    ring_w = max(1, round(ring_px * SS))
    hand_w = max(1, round(hand_px * SS))
    r = 330 * s
    d.ellipse([cx - r, cy - r, cx + r, cy + r], outline=LIME, width=ring_w)

    def hand(angle_deg: float, length: float) -> None:
        a = math.radians(angle_deg - 90)
        x2, y2 = cx + length * math.cos(a), cy + length * math.sin(a)
        d.line([cx, cy, x2, y2], fill=LIME, width=hand_w)
        cap = hand_w / 2
        d.ellipse([x2 - cap, y2 - cap, x2 + cap, y2 + cap], fill=LIME)

    hand(0, 235 * s)   # 3 o'clock
    hand(90, 280 * s)  # 12 o'clock
    dot = dot_px * SS
    d.ellipse([cx - dot, cy - dot, cx + dot, cy + dot], fill=LIME)
    return img.resize((size, size), Image.LANCZOS)


def ico_bytes(images):
    """Pack PNG-compressed ICO frames (supported by Windows Vista+)."""
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = len(header) + 16 * len(images)
    entries = b""
    blobs = b""
    for px, data in images:
        w = 0 if px >= 256 else px
        entries += struct.pack("<BBBBHHII", w, w, 0, 0, 1, 32, len(data), offset)
        blobs += data
        offset += len(data)
    return header + entries + blobs


def png_bytes(image: Image.Image) -> bytes:
    buf = io.BytesIO()
    image.save(buf, format="PNG")
    return buf.getvalue()


def main() -> None:
    # App, tray and sidebar icon.
    render(256).save(ROOT / "assets" / "icon-256.png")

    # Windows exe, window and installer icon.
    app_sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    app_frames = [(px, png_bytes(render(px))) for px in app_sizes]
    ico = ico_bytes(app_frames)
    (ROOT / "assets" / "gamehours.ico").write_bytes(ico)
    print(f"wrote assets/gamehours.ico ({len(ico)} bytes, {len(app_frames)} sizes)")

    # Web manifest and shortcut icons.
    web_assets = ROOT / "web" / "assets"
    for px in (192, 256, 512):
        render(px).save(web_assets / f"icon-{px}.png")

    # Browser tab favicon: 16, 32 and 48 px from the same drawing.
    web_frames = [(px, png_bytes(render(px))) for px in (16, 32, 48)]
    favicon = ico_bytes(web_frames)
    (ROOT / "web" / "favicon.ico").write_bytes(favicon)
    print(f"wrote web/favicon.ico ({len(favicon)} bytes, {len(web_frames)} sizes)")

    # Apple touch icon must be opaque RGB, so the same mark sits on paper.
    logo = render(180)
    touch = Image.new("RGB", (180, 180), PAPER)
    touch.paste(logo, (0, 0), logo)
    touch.save(ROOT / "web" / "apple-touch-icon.png")
    print("wrote web/apple-touch-icon.png (180x180 RGB)")


if __name__ == "__main__":
    main()
