#!/usr/bin/env python3
"""Generate NarrativeStudio app-icon sources and render them to PNG.

Produces two 1024x1024 SVG masters (and PNG renders) in crates/studio-app/assets:

  icon-master.svg/png   full-bleed squircle  -> iOS / Android / Windows sources
  icon-macos.svg/png    HIG-compliant canvas -> macOS icon.icns source
                        (824x824 squircle centered in 1024, ~10% transparent
                         margin, continuous-corner curvature, soft drop
                         shadow -- per Apple HIG "App Icon" spec)

Concept: "the narrative arc" -- a rising arc on a baseline (story curve /
chart curve), three beat nodes: setup and resolution (white) plus the
climax lit in the app accent color.

Requires: rsvg-convert (brew install librsvg), sips + iconutil (macOS),
and @tauri-apps/cli installed under crates/studio-app/node_modules.

Running the script regenerates the masters AND the full bundled icon set:
icon-1024.png, apple-touch-icon.png, src-tauri/icons/** (via `tauri icon`),
then icon.icns is rebuilt from the HIG-compliant canvas with iconutil.
Use --assets-only to regenerate just the SVG/PNG masters.
"""

import argparse
import math
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APP = ROOT / "crates" / "studio-app"
ASSETS = APP / "assets"
ICNS = APP / "src-tauri" / "icons" / "icon.icns"

# ---------------------------------------------------------------- squircle
def squircle_path(cx: float, cy: float, half: float, n: float = 5.0,
                  steps: int = 720) -> str:
    """Closed superellipse (squircle) path. n=5 approximates Apple's
    continuous-curvature corners used for app icons."""
    pts = []
    for i in range(steps):
        t = 2 * math.pi * i / steps
        ct, st = math.cos(t), math.sin(t)
        x = cx + half * math.copysign(abs(ct) ** (2.0 / n), ct)
        y = cy + half * math.copysign(abs(st) ** (2.0 / n), st)
        pts.append((x, y))
    d = "M %.3f %.3f " % pts[0] + "".join("L %.3f %.3f " % p for p in pts[1:])
    return d + "Z"

# ---------------------------------------------------------------- artwork
# Glyph coordinates are authored in a 1024 full-bleed coordinate system.
# Asymmetric story arc: slow build (setup) -> apex right of centre (climax)
# -> steep fall (resolution). Horizontal tangents at the apex.
BASE_Y = 656
ARC_D = ("M 256 624 C 380 596 470 372 560 372"
         " C 650 372 720 470 768 620")
APEX = (560, 372)

def artwork(scale: float = 1.0) -> str:
    """Layered artwork group: baseline, arc, beat nodes, with depth."""
    s = "" if scale == 1.0 else ' transform="translate(512 512) scale(%.6f) translate(-512 -512)"' % scale
    ax, ay = APEX
    return f"""<g{s}>
    <g filter="url(#glyphShadow)">
      <line x1="224" y1="{BASE_Y}" x2="792" y2="{BASE_Y}"
            stroke="#FFFFFF" stroke-opacity="0.28" stroke-width="12"
            stroke-linecap="round"/>
      <path d="{ARC_D}" fill="none" stroke="#FFFFFF" stroke-width="58"
            stroke-linecap="round"/>
      <circle cx="{ax}" cy="{ay}" r="54" fill="#4FC3F7"/>
      <circle cx="{ax}" cy="{ay}" r="26" fill="#BDE9FF"/>
    </g>
  </g>"""

def body(cx: float, cy: float, half: float) -> str:
    """Squircle body: vertical indigo-violet gradient + top-left light
    + 1px edge highlight (subtle macOS-style depth)."""
    p = squircle_path(cx, cy, half)
    return f"""<clipPath id="bodyClip"><path d="{p}"/></clipPath>
  <path d="{p}" fill="url(#bodyGrad)"/>
  <g clip-path="url(#bodyClip)">
    <circle cx="{cx - half * 0.55:.0f}" cy="{cy - half * 0.75:.0f}"
            r="{half * 1.1:.0f}" fill="url(#glowGrad)"/>
  </g>
  <path d="{p}" fill="none" stroke="url(#edgeGrad)" stroke-width="3"/>"""

DEFS = """<defs>
    <linearGradient id="bodyGrad" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#6D59F2"/>
      <stop offset="0.55" stop-color="#4F35DF"/>
      <stop offset="1" stop-color="#3A1FB8"/>
    </linearGradient>
    <radialGradient id="glowGrad" cx="0.5" cy="0.5" r="0.5">
      <stop offset="0" stop-color="#FFFFFF" stop-opacity="0.12"/>
      <stop offset="1" stop-color="#FFFFFF" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="edgeGrad" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0" stop-color="#FFFFFF" stop-opacity="0.25"/>
      <stop offset="0.6" stop-color="#FFFFFF" stop-opacity="0"/>
    </linearGradient>
    <filter id="glyphShadow" x="-20%" y="-20%" width="140%" height="150%">
      <feDropShadow dx="0" dy="10" stdDeviation="14"
                    flood-color="#12054A" flood-opacity="0.35"/>
    </filter>
    <filter id="iconShadow" x="-25%" y="-25%" width="150%" height="160%">
      <feGaussianBlur stdDeviation="26"/>
    </filter>
  </defs>"""

def svg(body_src: str, glyph: str, shadow: str = "") -> str:
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024"
     viewBox="0 0 1024 1024">
  {DEFS}
  {shadow}
  {body_src}
  {glyph}
</svg>
"""

def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--assets-only", action="store_true",
                    help="only write the SVG/PNG masters; skip icon-set rebuild")
    args = ap.parse_args()

    ASSETS.mkdir(parents=True, exist_ok=True)

    # Full-bleed master: squircle fills the whole canvas (iOS/Android/Win).
    master = svg(body(512, 512, 512), artwork())
    # macOS: 824 squircle centered, 100px margin, ambient drop shadow.
    half = 412.0
    shadow = '<path d="%s" fill="#0A0630" opacity="0.28" ' \
             'filter="url(#iconShadow)" transform="translate(0 26)"/>' \
             % squircle_path(512, 512, half)
    macos = svg(body(512, 512, half), artwork(half / 512.0), shadow)

    for name, content in (("icon-master.svg", master), ("icon-macos.svg", macos)):
        svg_path = ASSETS / name
        svg_path.write_text(content, encoding="utf-8")
        png_path = svg_path.with_suffix(".png")
        subprocess.run(["rsvg-convert", "-w", "1024", "-h", "1024",
                        "-o", str(png_path), str(svg_path)], check=True)
        print("wrote", png_path)

    if args.assets_only:
        return

    rebuild_icon_set()

# ------------------------------------------------------------ icon-set rebuild
def rebuild_icon_set() -> None:
    """Regenerate every bundled icon from the masters.

    Order matters: `tauri icon` derives all platform icons from the full-bleed
    master but bakes it into icon.icns without the macOS margin, so the
    HIG-compliant icns is rebuilt afterwards from icon-macos.png via iconutil.
    """
    master_png = ASSETS / "icon-master.png"
    macos_png = ASSETS / "icon-macos.png"

    # 1. Refresh asset copies used by the web shell / as the master asset.
    shutil.copyfile(master_png, ASSETS / "icon-1024.png")
    touch = APP / "public" / "apple-touch-icon.png"
    subprocess.run(["sips", "-z", "180", "180", str(master_png),
                    "--out", str(touch)], check=True,
                   stdout=subprocess.DEVNULL)
    print("updated", touch)

    # 2. All platform icons (png set, .ico, iOS, Android) from the master.
    tauri = APP / "node_modules" / ".bin" / "tauri"
    subprocess.run([str(tauri), "icon", str(master_png)],
                   check=True, cwd=APP,
                   stdout=subprocess.DEVNULL, stderr=subprocess.STDOUT)
    print("ran `tauri icon` on", master_png)

    # 3. macOS icon.icns from the HIG-compliant padded canvas (see docstring).
    sizes = {16: ("icon_16x16.png",), 32: ("icon_32x32.png", "icon_16x16@2x.png"),
             64: ("icon_32x32@2x.png",), 128: ("icon_128x128.png",),
             256: ("icon_256x256.png", "icon_128x128@2x.png"),
             512: ("icon_512x512.png", "icon_256x256@2x.png"),
             1024: ("icon_512x512@2x.png",)}
    with tempfile.TemporaryDirectory() as tmp:
        iconset = Path(tmp) / "AppIcon.iconset"
        iconset.mkdir()
        for px, names in sizes.items():
            for name in names:
                src = macos_png if px == 1024 else None
                if src is None:
                    subprocess.run(["sips", "-z", str(px), str(px),
                                    str(macos_png), "--out",
                                    str(iconset / name)], check=True,
                                   stdout=subprocess.DEVNULL)
                else:
                    shutil.copyfile(src, iconset / name)
        subprocess.run(["iconutil", "-c", "icns", str(iconset),
                        "-o", str(ICNS)], check=True)
    print("rebuilt", ICNS, "(macOS HIG-compliant: 824px squircle, 10% margin)")


if __name__ == "__main__":
    main()
