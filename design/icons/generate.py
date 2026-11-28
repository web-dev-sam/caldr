#!/usr/bin/env python3
"""Generate caldr icon variants (SVG) and their renders.

Run from anywhere: python3 design/icons/generate.py
`python3 design/icons/generate.py app` writes caldr's own icons instead (see export_app).
Needs rsvg-convert and Pillow; `app` also cargo-tauri.
"""
import json
import math
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
S = 1024
C = S / 2
RX = 225  # ~22% corner radius

INK = "#211A44"  # dev builds: dark indigo tile instead of white


def hex2rgb(h):
    h = h.lstrip("#")
    return tuple(int(h[i:i + 2], 16) for i in (0, 2, 4))


def lerp_color(stops, t):
    """stops: list of (t, hex). Returns hex at t (clamped)."""
    t = max(0.0, min(1.0, t))
    for (t0, c0), (t1, c1) in zip(stops, stops[1:]):
        if t <= t1:
            u = 0 if t1 == t0 else (t - t0) / (t1 - t0)
            u = u * u * (3 - 2 * u)  # smoothstep: softer transitions
            a, b = hex2rgb(c0), hex2rgb(c1)
            return "#%02x%02x%02x" % tuple(round(x + (y - x) * u) for x, y in zip(a, b))
    return stops[-1][1]


def pt(cx, cy, r, deg):
    a = math.radians(deg)
    return cx + r * math.cos(a), cy + r * math.sin(a)


def f(x):
    return f"{x:.1f}".rstrip("0").rstrip(".")


def wedge(cx, cy, s, e, fill, R=900):
    """Pie slice from angle s to e (e-s <= 20 deg)."""
    p1, p2 = pt(cx, cy, R, s), pt(cx, cy, R, e)
    return (f'<path d="M{f(cx)} {f(cy)}L{f(p1[0])} {f(p1[1])}L{f(p2[0])} {f(p2[1])}Z" '
            f'fill="{fill}"/>')


def conic(clip_id, cx, cy, a0, a1, stops, n=160):
    """Emulated conic gradient sweeping clockwise from a0 to a1 (degrees,
    screen coords, a1 > a0), clipped by clip_id. Outside the sweep the start
    and end colours are held, split in the middle of the gap, so round caps
    keep their own colour. Wedges overlap to avoid hairline seams."""
    out = [f'<g clip-path="url(#{clip_id})">']
    gap = 360 - (a1 - a0)
    mid = a1 + gap / 2
    k = max(1, math.ceil(gap / 2 / 15))
    for j in range(k):  # end colour held past a1
        s = a1 + j * gap / 2 / k
        out.append(wedge(cx, cy, s - 0.5, s + gap / 2 / k + 0.5, stops[-1][1]))
    for j in range(k):  # start colour held before a0
        s = mid + j * gap / 2 / k
        out.append(wedge(cx, cy, s - 0.5, s + gap / 2 / k + 0.5, stops[0][1]))
    step = (a1 - a0) / n
    for i in range(n):
        s = a0 + i * step
        out.append(wedge(cx, cy, s, s + step * 1.8, lerp_color(stops, (i + 0.5) / n)))
    out.append("</g>")
    return "\n".join(out)


def arc_to(cx, cy, r, a0, a1, sweep=1):
    """Path segments along a circle from a0 to a1, split into <=90 deg pieces:
    arcs near 180 deg are ill-conditioned once endpoints are rounded."""
    n = max(1, math.ceil(abs(a1 - a0) / 90))
    out = ""
    for i in range(1, n + 1):
        x, y = pt(cx, cy, r, a0 + (a1 - a0) * i / n)
        out += f"A{f(r)} {f(r)} 0 0 {sweep} {f(x)} {f(y)}"
    return out


def cap_to(p, q, tip, sweep=1):
    """Round cap from p to q bulging through tip (two quarter arcs)."""
    h = math.dist(p, q) / 2
    return (f"A{f(h)} {f(h)} 0 0 {sweep} {f(tip[0])} {f(tip[1])}"
            f"A{f(h)} {f(h)} 0 0 {sweep} {f(q[0])} {f(q[1])}")


def arc_band(cx, cy, r, w, a0, a1):
    """Closed path of a circular stroke from a0 to a1 (degrees, a1>a0) with round caps."""
    ro, ri = r + w / 2, r - w / 2
    o0 = pt(cx, cy, ro, a0)
    i0, i1 = pt(cx, cy, ri, a0), pt(cx, cy, ri, a1)
    h = w / 2
    e1, e0 = pt(cx, cy, r, a1), pt(cx, cy, r, a0)
    t1 = (e1[0] - h * math.sin(math.radians(a1)), e1[1] + h * math.cos(math.radians(a1)))
    t0 = (e0[0] + h * math.sin(math.radians(a0)), e0[1] - h * math.cos(math.radians(a0)))
    return (
        f"M{f(o0[0])} {f(o0[1])}"
        + arc_to(cx, cy, ro, a0, a1, 1)
        + cap_to(pt(cx, cy, ro, a1), i1, t1)
        + arc_to(cx, cy, ri, a1, a0, 0)
        + cap_to(i0, o0, t0)
        + "Z"
    )


def stroke_outline(center, width, n=240):
    """Filled outline of a variable-width stroke with round caps.
    center(t) -> (x, y); width(t) -> w, for t in [0, 1]."""
    P = [center(i / n) for i in range(n + 1)]
    W = [width(i / n) for i in range(n + 1)]
    left, right, tangents = [], [], []
    for i, (x, y) in enumerate(P):
        xa, ya = P[max(i - 1, 0)]
        xb, yb = P[min(i + 1, n)]
        tx, ty = xb - xa, yb - ya
        L = math.hypot(tx, ty)
        tangents.append((tx / L, ty / L))
        nx, ny = -ty / L, tx / L
        left.append((x + nx * W[i] / 2, y + ny * W[i] / 2))
        right.append((x - nx * W[i] / 2, y - ny * W[i] / 2))
    (ex, ey), (etx, ety) = P[-1], tangents[-1]
    (sx, sy), (stx, sty) = P[0], tangents[0]
    end_tip = (ex + etx * W[-1] / 2, ey + ety * W[-1] / 2)
    start_tip = (sx - stx * W[0] / 2, sy - sty * W[0] / 2)
    d = "M" + "L".join(f"{f(x)} {f(y)}" for x, y in left)
    d += cap_to(left[-1], right[-1], end_tip, 0)
    d += "L" + "L".join(f"{f(x)} {f(y)}" for x, y in reversed(right))
    d += cap_to(right[0], left[0], start_tip, 0) + "Z"
    return d


def smooth(u):
    u = max(0.0, min(1.0, u))
    return u * u * (3 - 2 * u)


MARK = 0.92  # overall mark scale about the centre (keeps it clear of the adaptive mask)


def doc(body, bg="#FFFFFF", defs=""):
    """bg None: no tile, the mark alone on a transparent canvas."""
    k = MARK
    tile = "" if bg is None else f'<rect width="{S}" height="{S}" rx="{RX}" fill="{bg}"/>\n'
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{S}" height="{S}" viewBox="0 0 {S} {S}">\n'
        f"<defs>{defs}</defs>\n"
        f"{tile}"
        f'<g transform="translate({f(C * (1 - k))} {f(C * (1 - k))}) scale({k})">\n'
        f"{body}\n</g>\n</svg>\n"
    )


DEV_SWEEP = [(0, "#ADA6DD"), (1, "#FFFFFF")]
DEV_DOT = "#FF5A8A"


# ---------------------------------------------------------------- variant 1
# "Orbit": one even ribbon, colour flowing along the cycle; today is the dot
# sitting in the gap, the place where the cycle restarts.
def variant1(dev=False):
    cx, cy = C - 26, C
    r, w = 190, 112
    a0, a1 = 48, 312  # gap on the right; sweep runs clockwise from bottom-right
    stops = [(0, "#3D6BFF"), (0.45, "#8B4DFF"), (1, "#FF4F9A")]
    band = arc_band(cx, cy, r, w, a0, a1)
    defs = f'<clipPath id="c1"><path d="{band}"/></clipPath>'
    body = conic("c1", cx, cy, a0, a1, DEV_SWEEP if dev else stops)
    body += f'\n<circle cx="{f(cx + r + 50)}" cy="{f(cy)}" r="58" fill="{DEV_DOT if dev else "#FF8A3D"}"/>'
    return doc(body, bg=INK if dev else "#FFFFFF", defs=defs)


# ---------------------------------------------------------------- variant 4
# "Orbit, centred": variant 1's ribbon and palette with today in the middle.
# The opening is wider and the smaller warm dot sits a little towards it, so
# the mark never closes into a ring-with-centre (target / ©) at small sizes.
DEV_TILE = "#5B3FF0"  # dev option: solid violet tile, white mark


def variant4(dev=False, layer="icon"):
    """dev: False (prod), "violet" (solid violet tile) or "ink" (dark tile).
    layer: "icon" (the tile with the mark), "foreground" (the mark alone, for
    Android's adaptive icon over a tile-coloured background) or "monochrome"
    (the mark's shape in black, for Android's themed icons)."""
    cx, cy = C + 30, C
    r, w = 190, 112
    a0, a1 = 56, 304
    stops = [(0, "#3D6BFF"), (0.45, "#8B4DFF"), (1, "#FF4F9A")]
    bg, dot = "#FFFFFF", "#FF8A3D"
    if dev == "violet":
        stops, bg, dot = [(0, "#E4DEFF"), (1, "#FFFFFF")], DEV_TILE, "#FFB627"
    elif dev == "ink":
        stops, bg, dot = DEV_SWEEP, INK, DEV_DOT
    band = arc_band(cx, cy, r, w, a0, a1)
    if layer == "monochrome":
        body = f'<path d="{band}" fill="#000000"/>'
        body += f'\n<circle cx="{f(cx + 22)}" cy="{f(cy)}" r="50" fill="#000000"/>'
        return doc(body, bg=None)
    defs = f'<clipPath id="c4"><path d="{band}"/></clipPath>'
    body = conic("c4", cx, cy, a0, a1, stops)
    body += f'\n<circle cx="{f(cx + 22)}" cy="{f(cy)}" r="50" fill="{dot}"/>'
    return doc(body, bg=bg if layer == "icon" else None, defs=defs)


# ---------------------------------------------------------------- variant 2
# "Two inks": two strands, a cool one and a warm one, laid over each other
# like two marker strokes; where they overlap the inks mix to violet.
# Today is the dot at the hub.
def variant2(dev=False):
    cx, cy = C + 4, C
    r, w = 206, 114
    a_from, a_to = 138, 316  # cool strand: lower left -> top terminal
    b_from, b_to = 44, 222  # warm strand: bottom terminal -> upper left
    if dev:
        a_stops = [(0, "#B9B3E6"), (1, "#FFFFFF")]
        b_stops = [(0, "#FFFFFF"), (1, "#B9B3E6")]
        over = [(0, "#8E86C9"), (1, "#8E86C9")]
    else:
        a_stops = [(0, "#5B5BFF"), (1, "#3D86FF")]
        b_stops = [(0, "#FFA83D"), (1, "#FF4F9A")]
        over = [(0, "#A63CD6"), (1, "#843DEB")]
    a = arc_band(cx, cy, r, w, a_from, a_to)
    b = arc_band(cx, cy, r, w, b_from, b_to)
    # the overlap is painted on top, a hair wider, so no strand edge fringes show
    aw = arc_band(cx, cy, r, w + 3, a_from, a_to)
    bw = arc_band(cx, cy, r, w + 3, b_from, b_to)
    defs = (f'<clipPath id="a2"><path d="{a}"/></clipPath>'
            f'<clipPath id="b2"><path d="{b}"/></clipPath>'
            f'<clipPath id="a2w"><path d="{aw}"/></clipPath>'
            f'<clipPath id="b2w"><path d="{bw}"/></clipPath>')
    body = conic("a2", cx, cy, a_from, a_to, a_stops)
    body += "\n" + conic("b2", cx, cy, b_from, b_to, b_stops)
    body += '\n<g clip-path="url(#a2w)">' + conic("b2w", cx, cy, a_from, b_to, over) + "</g>"
    body += f'\n<circle cx="{f(cx)}" cy="{f(cy)}" r="56" fill="{DEV_DOT if dev else "#FF6A4D"}"/>'
    return doc(body, bg=INK if dev else "#FFFFFF", defs=defs)


# ---------------------------------------------------------------- variant 3
# "Comet": a brush stroke that swells as it runs clockwise round the cycle and
# flings the dot ahead of it — today, always moving.
def variant3(dev=False):
    cx, cy = C - 14, C + 26
    a0, a1 = 52, 300  # thin tail bottom-right -> thick head top-right
    r0, r1 = 178, 214  # opens outward as it goes: the cycle keeps moving
    w0, w1 = 38, 132

    def center(t):
        return pt(cx, cy, r0 + (r1 - r0) * t, a0 + (a1 - a0) * t)

    def width(t):
        return w0 + (w1 - w0) * math.sin(t * math.pi / 2) ** 1.3

    path = stroke_outline(center, width)
    stops = [(0, "#FFB627"), (0.4, "#FF8A3D"), (1, "#FF4F7B")]
    defs = f'<clipPath id="c3"><path d="{path}"/></clipPath>'
    body = conic("c3", cx, cy, a0, a1, DEV_SWEEP if dev else stops)
    t_dot = (350 - a0) / (a1 - a0)
    dx, dy = pt(cx, cy, r0 + (r1 - r0) * t_dot, 350)
    body += f'\n<circle cx="{f(dx)}" cy="{f(dy)}" r="64" fill="{DEV_DOT if dev else "#6A3DF0"}"/>'
    return doc(body, bg=INK if dev else "#FFFFFF", defs=defs)


# (file name, svg builder); a "-dev" suffix marks dev icons
ICONS = [
    ("variant-1", lambda: variant1()),
    ("variant-1-dev", lambda: variant1(True)),
    ("variant-2", lambda: variant2()),
    ("variant-2-dev", lambda: variant2(True)),
    ("variant-3", lambda: variant3()),
    ("variant-3-dev", lambda: variant3(True)),
    ("variant-4", lambda: variant4()),
    ("variant-4-dev", lambda: variant4("violet")),
    ("variant-4-dev-ink", lambda: variant4("ink")),
]


def render(svg_path, png_path, size):
    subprocess.run(
        ["rsvg-convert", "-w", str(size), "-h", str(size), str(svg_path), "-o", str(png_path)],
        check=True,
    )


def tile_color(png):
    """Colour of the tile, sampled just inside its left edge."""
    im = Image.open(png).convert("RGB")
    return im.getpixel((im.width // 20, im.height // 2))


def mark_extent(png):
    """Max distance of mark pixels from centre, as a fraction of the canvas."""
    im = Image.open(png).convert("RGB")
    n = im.width
    bgc = tile_color(png)
    px = im.load()
    best = 0
    for y in range(0, n, 2):
        for x in range(0, n, 2):
            p = px[x, y]
            if sum(abs(a - b) for a, b in zip(p, bgc)) > 60:
                dx, dy = x - n / 2, y - n / 2
                # ignore the rounded-square corners / outside
                if math.hypot(dx, dy) < n * 0.47:
                    best = max(best, math.hypot(dx, dy))
    return 2 * best / n


def preview(names, out):
    sizes = [512, 96, 48, 24]
    pad = 32
    col_w = sum(sizes) + pad * (len(sizes) + 1)
    circ = 512
    W = col_w * 2 + circ + pad * 2
    row_h = 512 + pad * 2
    H = row_h * len(names)
    light, dark = "#E9E6F2", "#22202E"
    sheet = Image.new("RGB", (W, H), light)
    d = ImageDraw.Draw(sheet)
    d.rectangle([col_w, 0, col_w * 2, H], fill=dark)
    tmp = HERE / ".tmp.png"
    for row, name in enumerate(names):
        y0 = row * row_h + pad
        for side in range(2):
            x = side * col_w + pad
            for s in sizes:
                render(HERE / f"{name}.svg", tmp, s)
                im = Image.open(tmp).convert("RGBA")
                sheet.paste(im, (x, y0 + (512 - s) // 2), im)
                x += s + pad
        # Android adaptive: 108dp layer, 72dp visible -> circle of 66.7% diameter;
        # the tile colour is the full-bleed background layer.
        big = 1536
        render(HERE / f"{name}.svg", tmp, big)
        im = Image.open(tmp).convert("RGBA")
        full = Image.new("RGBA", (big, big), tile_color(tmp))
        full.alpha_composite(im)
        k = round(big * 72 / 108)
        o = (big - k) // 2
        crop = full.crop((o, o, o + k, o + k)).resize((circ, circ), Image.LANCZOS)
        mask = Image.new("L", (circ * 4, circ * 4), 0)
        ImageDraw.Draw(mask).ellipse([0, 0, circ * 4 - 1, circ * 4 - 1], fill=255)
        mask = mask.resize((circ, circ), Image.LANCZOS)
        sheet.paste(crop, (col_w * 2 + pad, y0), mask)
    tmp.unlink(missing_ok=True)
    sheet.save(HERE / out)


# ---------------------------------------------------------------- app icons
# Variant 4 is caldr's icon. Each look has a full icon (desktop, Android before
# adaptive icons) and a foreground (the mark alone over the tile colour, for
# Android's adaptive icon); the monochrome layer is the mark's shape, shared.
# No dark-mode look: launchers cache an app's icon as drawn in the theme of the
# moment it was installed or updated, so a night-qualified icon would stick
# to whichever theme that was.
APP = HERE / "app"
TAURI = HERE.parent.parent / "src-tauri"
ANDROID = TAURI / "gen/android/app/src"
DENSITIES = ["mdpi", "hdpi", "xhdpi", "xxhdpi", "xxxhdpi"]
LOOKS = {  # name: (variant4 option, tile colour)
    "caldr": (False, "#FFFFFF"),
    "caldr-dev": ("violet", DEV_TILE),  # debug builds
}


def tauri_icon(look, tauri_dir):
    """`cargo tauri icon` with look's manifest, in a dir holding tauri.conf.json."""
    manifest = APP / f"{look}.json"
    manifest.write_text(json.dumps({
        "default": f"{look}.png",
        "bg_color": LOOKS[look][1],
        "android_fg": f"{look}-foreground.png",
        "android_fg_scale": 100,  # the layer is drawn at the 108 dp canvas's scale already
        "android_monochrome": "caldr-monochrome.png",
    }, indent=2) + "\n")
    subprocess.run(["cargo", "tauri", "icon", str(manifest)], cwd=tauri_dir, check=True,
                   stdout=subprocess.DEVNULL)


def export_app():
    """caldr's icons from variant 4:
    - prod: src-tauri/icons (desktop) and the Android main source set;
    - dev: src-tauri/icons/dev (`just dev`) and the Android debug source set,
      overriding the main set's launcher icon, foreground and tile colour."""
    APP.mkdir(exist_ok=True)
    sources = {"caldr-monochrome": variant4(layer="monochrome")}
    for look, (option, _) in LOOKS.items():
        sources[look] = variant4(option)
        sources[f"{look}-foreground"] = variant4(option, layer="foreground")
    for name, svg in sources.items():
        (APP / f"{name}.svg").write_text(svg)
        render(APP / f"{name}.svg", APP / f"{name}.png", S)

    tauri_icon("caldr", TAURI)
    shutil.rmtree(TAURI / "icons/ios", ignore_errors=True)  # caldr has no iOS build

    debug_res = ANDROID / "debug/res"
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        shutil.copy(TAURI / "tauri.conf.json", tmp)
        res = tmp / "gen/android/app/src/main/res"
        res.mkdir(parents=True)
        tauri_icon("caldr-dev", tmp)
        for d in DENSITIES:
            (debug_res / f"mipmap-{d}").mkdir(parents=True, exist_ok=True)
            for icon in ("ic_launcher.png", "ic_launcher_foreground.png"):
                shutil.copy(res / f"mipmap-{d}" / icon, debug_res / f"mipmap-{d}")
        (TAURI / "icons/dev").mkdir(exist_ok=True)  # tauri.dev.conf.json's bundle.icon
        for icon in ("32x32.png", "128x128.png", "128x128@2x.png", "icon.icns", "icon.ico"):
            shutil.copy(tmp / "icons" / icon, TAURI / "icons/dev")

    (debug_res / "values/ic_launcher_background.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        "<!-- Written by `design/icons/generate.py app`, outside what `tauri android init` "
        "generates: restore it after a re-init (rerun the script).\n"
        "     The debug APK's adaptive icon: the dev tile under the dev foreground. -->\n"
        "<resources>\n"
        f'  <color name="ic_launcher_background">{DEV_TILE}</color>\n'
        "</resources>\n")


def main():
    for name, build in ICONS:
        (HERE / f"{name}.svg").write_text(build())
        render(HERE / f"{name}.svg", HERE / f"{name}.png", 512)
        print(f"{name}: mark diameter {mark_extent(HERE / f'{name}.png'):.0%} of canvas")
    preview([n for n, _ in ICONS if n.split("-")[1] in "123"], "preview.png")
    preview(["variant-1", "variant-4", "variant-4-dev", "variant-4-dev-ink"], "preview-4.png")


if __name__ == "__main__":
    export_app() if sys.argv[1:] == ["app"] else main()
