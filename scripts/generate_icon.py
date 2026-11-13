#!/usr/bin/env python3
"""Generate NarrativeStudio app-icon sources and render them to PNG.

Produces two 1024x1024 SVG masters (and PNG renders) in crates/studio-app/assets:

  icon-master.svg/png   full-bleed squircle  -> iOS / Android / Windows sources
  icon-macos.svg/png    HIG-compliant canvas -> macOS icon.icns source
                        (824x824 squircle centered in 1024, ~10% transparent
                         margin, continuous-corner curvature, soft drop
                         shadow -- per Apple HIG "App Icon" spec)

Concept: "the narrative arc" -- a calligraphic pen stroke rising out of
water waves: the flow of the story swells into its arc, the climax lit
in the app accent color. The same silhouette reads as the analysis
chart curve; waves echo its rise and fall.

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
# Narrative reading: two typeset text lines (the story) with the arc rising
# out of them as a calligraphic pen stroke -- thin entry at the text,
# swelling to the climax, lifting off at the resolution. Same silhouette
# doubles as the analysis chart curve.
STROKE_SEGS = [((268, 604), (400, 580), (466, 336), (556, 336)),
               ((556, 336), (652, 336), (726, 424), (766, 556))]
APEX = (556, 336)
# Waves under the stroke: x1, x2, y, amplitude, periods, opacity, width.
WAVES = ((240, 784, 662, 24, 2.2, 0.45, 24),
         (240, 624, 716, 20, 1.6, 0.28, 24))

def _cubic(seg, t):
    (x0, y0), (x1, y1), (x2, y2), (x3, y3) = seg
    u = 1 - t
    x = u**3*x0 + 3*u*u*t*x1 + 3*u*t*t*x2 + t**3*x3
    y = u**3*y0 + 3*u*u*t*y1 + 3*u*t*t*y2 + t**3*y3
    dx = 3*(u*u*(x1-x0) + 2*u*t*(x2-x1) + t*t*(x3-x2))
    dy = 3*(u*u*(y1-y0) + 2*u*t*(y2-y1) + t*t*(y3-y2))
    return x, y, dx, dy

def pen_stroke_path(samples: int = 240,
                    w_min: float = 12.0, w_max: float = 62.0) -> str:
    """Filled calligraphic stroke: centreline from STROKE_SEGS, width
    swelling from w_min at entry to w_max at the apex and back."""
    left, right = [], []
    for i in range(samples + 1):
        g = i / samples                       # global parameter 0..1
        seg, t = (STROKE_SEGS[0], g * 2) if g < 0.5 \
            else (STROKE_SEGS[1], (g - 0.5) * 2)
        x, y, dx, dy = _cubic(seg, t)
        n = math.hypot(dx, dy) or 1.0
        nx, ny = -dy / n, dx / n              # unit normal
        w = w_min + (w_max - w_min) * math.sin(math.pi * g) ** 1.15
        left.append((x + nx * w / 2, y + ny * w / 2))
        right.append((x - nx * w / 2, y - ny * w / 2))
    pts = left + right[::-1]
    return ("M %.2f %.2f " % pts[0]
            + "".join("L %.2f %.2f " % p for p in pts[1:]) + "Z")

def wave_path(x1: float, x2: float, y: float, amp: float,
              periods: float, samples: int = 160) -> str:
    """Sinusoidal water-wave line."""
    pts = []
    for i in range(samples + 1):
        g = i / samples
        pts.append((x1 + (x2 - x1) * g,
                    y - amp * math.sin(2 * math.pi * periods * g)))
    return ("M %.2f %.2f " % pts[0]
            + "".join("L %.2f %.2f " % p for p in pts[1:]))

def artwork(scale: float = 1.0) -> str:
    """Layered artwork group: water waves, pen-stroke arc, climax node."""
    s = "" if scale == 1.0 else ' transform="translate(512 512) scale(%.6f) translate(-512 -512)"' % scale
    ax, ay = APEX
    waves = "".join(
        f'<path d="{wave_path(x1, x2, y, amp, per)}" fill="none" '
        f'stroke="#FFFFFF" stroke-opacity="{op}" stroke-width="{w}" '
        f'stroke-linecap="round"/>\n      '
        for x1, x2, y, amp, per, op, w in WAVES)
    return f"""<g{s}>
    <g filter="url(#glyphShadow)">
      {waves}<path d="{pen_stroke_path()}" fill="#FFFFFF"/>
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
