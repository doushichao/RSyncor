#!/usr/bin/env python3
"""Generate the macOS app icon (icons/AppIcon.icns) from scratch using Pillow.

Run from the project root: python3 scripts/make-icon.py
Requires Pillow (python3 -m pip install pillow).
"""

import math
import os
import shutil
import subprocess
import tempfile

from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT_ICNS = os.path.join(ROOT, "icons", "AppIcon.icns")
PREVIEW = os.path.join(ROOT, "icons", "AppIcon-1024.png")

# Work at 2x for smooth anti-aliased edges, then downsample to 1024.
S = 2048
TOP = (37, 99, 235)      # #2563EB
BOTTOM = (8, 145, 178)   # #0891B2
INSET = 128
RADIUS = 450


def make_master() -> Image.Image:
    # Diagonal gradient background.
    grad = Image.new("RGB", (S, S))
    px = grad.load()
    for y in range(S):
        for x in range(S):
            t = (x + y) / (2 * (S - 1))
            px[x, y] = tuple(
                round(TOP[i] * (1 - t) + BOTTOM[i] * t) for i in range(3)
            )

    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        [INSET, INSET, S - INSET, S - INSET], radius=RADIUS, fill=255
    )

    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    img.paste(grad, (0, 0), mask)
    draw = ImageDraw.Draw(img)

    cx = cy = S // 2
    box = 640 * (S / 1024)
    off = (S - box) / 2
    scale = box / 24
    stroke = round(2.4 * scale)
    white = (255, 255, 255, 255)

    def pt(u: float, v: float):
        return (off + u * scale, off + v * scale)

    def dot(p):
        r = stroke / 2
        draw.ellipse([p[0] - r, p[1] - r, p[0] + r, p[1] + r], fill=white)

    def line(points):
        draw.line(points, fill=white, width=stroke, joint="curve")

    def arc(radius_units: float, start_deg: float, end_deg: float):
        radius = radius_units * scale
        c = pt(12, 12)
        bbox = [c[0] - radius, c[1] - radius, c[0] + radius, c[1] + radius]
        draw.arc(bbox, start=start_deg, end=end_deg, fill=white, width=stroke)

    # Same refresh-cw geometry as icons/logo.svg, drawn in white.
    # Top arrow.
    arc(9.0, 180, 320)
    top_join = pt(12 + 9 * math.cos(math.radians(320)), 12 + 9 * math.sin(math.radians(320)))
    dot(top_join)
    line([top_join, pt(21, 8)])
    line([pt(21, 3), pt(21, 8), pt(16, 8)])
    # Bottom arrow.
    arc(9.0, 0, 140)
    bottom_join = pt(12 + 9 * math.cos(math.radians(140)), 12 + 9 * math.sin(math.radians(140)))
    dot(bottom_join)
    line([bottom_join, pt(3, 16)])
    line([pt(8, 16), pt(3, 16), pt(3, 21)])

    return img.resize((1024, 1024), Image.LANCZOS)


def main():
    master = make_master()
    master.save(PREVIEW)

    iconset = tempfile.mkdtemp(prefix="rsyncor-icon-", suffix=".iconset")
    try:
        sizes = [
            ("icon_16x16.png", 16),
            ("icon_16x16@2x.png", 32),
            ("icon_32x32.png", 32),
            ("icon_32x32@2x.png", 64),
            ("icon_128x128.png", 128),
            ("icon_128x128@2x.png", 256),
            ("icon_256x256.png", 256),
            ("icon_256x256@2x.png", 512),
            ("icon_512x512.png", 512),
            ("icon_512x512@2x.png", 1024),
        ]
        for name, size in sizes:
            master.resize((size, size), Image.LANCZOS).save(os.path.join(iconset, name))
        subprocess.run(["iconutil", "-c", "icns", iconset, "-o", OUT_ICNS], check=True)
    finally:
        shutil.rmtree(iconset, ignore_errors=True)

    print(f"Wrote {OUT_ICNS} and {PREVIEW}")


if __name__ == "__main__":
    main()
