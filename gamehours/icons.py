"""Tray icon artwork, drawn with Pillow (no external image files needed).

A clock face: violet while idle, green and solid while a game is being tracked,
so the state is readable at 16 px.
"""

from __future__ import annotations

from pathlib import Path

from PIL import Image, ImageDraw

IDLE = (167, 139, 250, 255)  # lavender accent
ACTIVE = (74, 222, 128, 255)  # green


def create_image(tracking: bool, size: int = 64) -> Image.Image:
    scale = 8
    dim = size * scale
    image = Image.new("RGBA", (dim, dim), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image, "RGBA")
    accent = ACTIVE if tracking else IDLE
    centre = dim / 2

    # soft halo so the icon does not disappear on dark and light taskbars
    for radius_factor, alpha in ((0.47, 22), (0.43, 34)):
        radius = dim * radius_factor
        draw.ellipse(
            [centre - radius, centre - radius, centre + radius, centre + radius],
            fill=(accent[0], accent[1], accent[2], alpha),
        )

    ring = dim * 0.36
    width = max(2, int(dim * 0.055))
    draw.ellipse(
        [centre - ring, centre - ring, centre + ring, centre + ring],
        outline=accent,
        width=width,
    )

    # clock hands: two strokes, readable at 16 px
    hand = max(2, int(dim * 0.05))
    draw.line([centre, centre, centre, centre - ring * 0.58], fill=accent, width=hand)
    draw.line([centre, centre, centre + ring * 0.44, centre], fill=accent, width=hand)

    dot = dim * (0.085 if tracking else 0.065)
    draw.ellipse(
        [centre - dot, centre - dot, centre + dot, centre + dot], fill=accent
    )
    return image.resize((size, size), Image.LANCZOS)


def write_ico(path: Path) -> None:
    """Multi-resolution .ico for the packaged .exe."""
    path.parent.mkdir(parents=True, exist_ok=True)
    icon = create_image(False, 256)
    icon.save(
        path,
        format="ICO",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)],
    )
