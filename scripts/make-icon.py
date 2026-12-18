#!/usr/bin/env python3
"""Generate the macOS app icon (icons/AppIcon.icns) from the cloud-sync logo.

Run from the project root: python3 scripts/make-icon.py
Requires Pillow and macOS qlmanage/iconutil.
"""

import os
import shutil
import subprocess
import tempfile

from PIL import Image, ImageDraw

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT_ICNS = os.path.join(ROOT, "icons", "AppIcon.icns")
PREVIEW = os.path.join(ROOT, "icons", "AppIcon-1024.png")

CLOUD_SYNC_PATHS = """
  <path d="m17 18-1.535 1.605a5 5 0 0 1-8-1.5"/>
  <path d="M17 22v-4h-4"/>
  <path d="M20.996 15.251A4.5 4.5 0 0 0 17.495 8h-1.79a7 7 0 1 0-12.709 5.607"/>
  <path d="M7 10v4h4"/>
  <path d="m7 14 1.535-1.605a5 5 0 0 1 8 1.5"/>
"""

ICON_SVG = f"""<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0" stop-color="#2563EB"/>
      <stop offset="1" stop-color="#0891B2"/>
    </linearGradient>
  </defs>
  <rect x="64" y="64" width="896" height="896" rx="220" fill="url(#bg)"/>
  <g transform="translate(178 154) scale(28)" fill="none" stroke="#FFFFFF"
     stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
{CLOUD_SYNC_PATHS}
  </g>
</svg>
"""


def render_master() -> Image.Image:
    tmpdir = tempfile.mkdtemp(prefix="rsyncor-icon-src-")
    try:
        svg_path = os.path.join(tmpdir, "app-icon.svg")
        with open(svg_path, "w", encoding="utf-8") as fh:
            fh.write(ICON_SVG)
        subprocess.run(
            ["qlmanage", "-t", "-s", "1024", "-o", tmpdir, svg_path],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        rendered = Image.open(os.path.join(tmpdir, "app-icon.svg.png")).convert("RGBA")
        if rendered.size != (1024, 1024):
            rendered = rendered.resize((1024, 1024), Image.LANCZOS)
    finally:
        shutil.rmtree(tmpdir, ignore_errors=True)

    # qlmanage composites SVGs onto white; restore transparency outside the squircle.
    mask = Image.new("L", (1024, 1024), 0)
    ImageDraw.Draw(mask).rounded_rectangle([64, 64, 960, 960], radius=220, fill=255)
    out = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
    out.paste(rendered, (0, 0), mask)
    return out


def main():
    master = render_master()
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
