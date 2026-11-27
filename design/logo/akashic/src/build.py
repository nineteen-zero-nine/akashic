"""Build the akashic logo as SVG and render PNGs with headless Chrome.

akashic keeps a knowledge base that agents write and agents read: every source
is captured and never changed, every claim cites its source, a page that was
checked against its sources is validated, and pages say how they affect each
other. The name is the akashic record, the record of everything, written in
the akasha: the sky. The sentence that captures it is "nothing learned is
lost". So the mark is a constellation: pages are its points, relations the
lines between them, and the thing that was learned and checked is 19h09's
star in dusk, at the top. Together they draw an A, and the triangle under the
star is closed: a loop, as `akashic map` finds one. The name is set in
JetBrains Mono, the face of the terminal the tool lives in. The colours are
19h09's (hoshi, logo/19h09/src/build.py): the tool is a 19h09 tool.

Made the way hoshi's logo/olympe is made (logo/olympe/src/build.py).

    uv run --with fonttools python build.py     # writes ../svg, ../png and ../favicon
"""

import math
import shutil
import subprocess
from pathlib import Path

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parent.parent
SVG = ROOT / "svg"
PNG = ROOT / "png"
FONTS = ROOT / "fonts"
CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"

NAME = "akashic"
TAGLINE = "nothing learned is lost"


def mix(a, b, k):
    """a moved k of the way to b."""
    ch = lambda h: [int(h[i:i + 2], 16) for i in (1, 3, 5)]  # noqa: E731
    return "#" + "".join(f"{round(x + (y - x) * k):02X}" for x, y in zip(ch(a), ch(b)))


PALETTE = {
    "night": "#0D1226",  # 19h09: the ground, the sky
    "dusk": "#FF8A3D",   # 19h09: the thing learned and checked, and nothing else
    "star": "#FFF1DC",   # 19h09: the pages, the relations, the name
}
PALETTE["part"] = mix(PALETTE["star"], PALETTE["night"], 0.30)    # second in line: a source, a draft
PALETTE["quiet"] = mix(PALETTE["star"], PALETTE["night"], 0.56)   # the sentence, captions
PALETTE["tile"] = "#141A33"                                       # a step above night: a surface on the ground

# ---------------------------------------------------------------- mark
# Drawn on a 512 box, y down. The drawing's own box is MARK_BOX, centred on (256, 256).

APEX = (256, 118)                       # the star: the page that was checked
FEET = ((96, 434), (416, 434))          # the two pages the A stands on
BAR_AT = 0.62                           # how far down each leg the bar's pages are
BAR = tuple((round(APEX[0] + (x - APEX[0]) * BAR_AT), round(APEX[1] + (y - APEX[1]) * BAR_AT)) for x, y in FEET)
LINE_W = 26                             # weight of a relation's line
DOT_R = 38                              # radius of a page
STAR_R = 82                             # the star's tip radius
PINCH = 0.16                            # how far the star's sides pull in
BREAK = 98                              # the lines stop this far from the star's centre: the star is not tied down
MARK_BOX = (FEET[0][0] - DOT_R, APEX[1] - STAR_R, FEET[1][0] + DOT_R, FEET[0][1] + DOT_R)   # left, top, right, bottom


def sparkle_points(cx, cy, s, pinch=PINCH):
    """The four-point star of the 19h09 mark: each tip, and the control point of the concave side after it."""
    tips = [(0, -s), (s, 0), (0, s), (-s, 0)]
    out = []
    for i in range(4):
        (x0, y0), (x1, y1) = tips[i], tips[(i + 1) % 4]
        mx, my = (x0 + x1) / 2, (y0 + y1) / 2
        n = math.hypot(mx, my)
        out.append(((cx + x0, cy + y0), (cx + mx / n * s * pinch, cy + my / n * s * pinch)))
    return out


def sparkle(cx, cy, s, pinch=PINCH):
    pts = sparkle_points(cx, cy, s, pinch)
    d = f"M{pts[0][0][0]:.2f},{pts[0][0][1]:.2f}"
    for i, (_, (qx, qy)) in enumerate(pts):
        x, y = pts[(i + 1) % 4][0]
        d += f" Q{qx:.2f},{qy:.2f} {x:.2f},{y:.2f}"
    return d + "Z"


def leg_start(foot, apex=APEX, gap=BREAK):
    """Where a leg starts: gap units from the star's centre, on the way to its foot."""
    dx, dy = foot[0] - apex[0], foot[1] - apex[1]
    n = math.hypot(dx, dy)
    return apex[0] + dx / n * gap, apex[1] + dy / n * gap


def lines(apex=APEX, feet=FEET, bar=BAR, gap=BREAK):
    """The relations, each ((x0, y0), (x1, y1)) in the order they are drawn: the left leg up to the star, the
    right leg down from it, the bar across. With no bar, the two legs."""
    left = (feet[0], leg_start(feet[0], apex, gap))
    right = (leg_start(feet[1], apex, gap), feet[1])
    return (left, right, bar) if bar else (left, right)


def dots(feet=FEET, bar=BAR):
    """The pages, in the order the lines reach them."""
    return (feet[0], bar[0], bar[1], feet[1]) if bar else tuple(feet)


def constellation(fg, accent, apex=APEX, feet=FEET, bar=BAR, w=LINE_W, r=DOT_R, s=STAR_R, gap=BREAK, pinch=PINCH):
    out = "".join(f'<path d="M{a[0]:.2f},{a[1]:.2f} L{b[0]:.2f},{b[1]:.2f}" fill="none" stroke="{fg}" '
                  f'stroke-width="{w}" stroke-linecap="round"/>' for a, b in lines(apex, feet, bar, gap))
    out += "".join(f'<circle cx="{x}" cy="{y}" r="{r}" fill="{fg}"/>' for x, y in dots(feet, bar))
    return out + f'<path d="{sparkle(*apex, s, pinch)}" fill="{accent}"/>'


def mark(fg=None, accent=None):
    """The constellation on the 512 box: four pages, three relations, and the star at the top."""
    P = PALETTE
    return constellation(fg or P["star"], accent or P["dusk"])


def small_mark(fg=None, accent=None, tiny=False):
    """The mark for a browser tab: heavier lines, larger pages and a larger star. At 16px (tiny) the bar is noise,
    so the constellation is three: the star and the two pages it stands on."""
    P = PALETTE
    fg, accent = fg or P["star"], accent or P["dusk"]
    if tiny:
        return constellation(fg, accent, (256, 150), ((104, 418), (408, 418)), None, 52, 70, 142, 118, 0.2)
    apex, feet = (256, 130), ((100, 426), (412, 426))
    bar = tuple((round(apex[0] + (x - apex[0]) * 0.6), round(apex[1] + (y - apex[1]) * 0.6)) for x, y in feet)
    return constellation(fg, accent, apex, feet, bar, 36, 48, 112, 92, 0.18)


def placed(body, x, y, size):
    """A 512-box body with its top left at (x, y), size px wide."""
    return f'<g transform="translate({x:.2f},{y:.2f}) scale({size / 512:.5f})">{body}</g>'


# ------------------------------------------------------------ wordmark
# JetBrains Mono from its outlines, in font units (1000 to the em), baseline y=0, y down.

ADVANCE = 600
XH, ASC, DESC = 550, 730, 190    # x-height; the k's top; how far the sentence's g goes under its baseline
TRACK = -6                       # the heavy weight is set a little tighter
UNDER = 200                      # the sentence's x-height starts this far under the name's baseline: akashic has
#                                  no letter that goes under the line
MARK_H = 1.72                    # the mark's height in the lockup, in heights of the k
_fonts = {}


def font(weight):
    if weight not in _fonts:
        f = TTFont(FONTS / f"JetBrainsMono-{weight}.ttf")
        _fonts[weight] = (f.getGlyphSet(), f.getBestCmap())
    return _fonts[weight]


def glyph(ch, weight):
    gs, cmap = font(weight)
    pen = SVGPathPen(gs)
    gs[cmap[ord(ch)]].draw(pen)
    return pen.getCommands()


def ink(text, weight, track=0):
    """(left, right) of the text's ink, in font units from the first glyph's origin."""
    gs, cmap = font(weight)
    lo, hi = None, None
    for i, ch in enumerate(text):
        if ch == " ":
            continue
        pen = BoundsPen(gs)
        gs[cmap[ord(ch)]].draw(pen)
        if lo is None:
            lo = i * (ADVANCE + track) + pen.bounds[0]
        hi = i * (ADVANCE + track) + pen.bounds[2]
    return lo, hi


def run(text, weight, col, track=0):
    """(svg body, width) of one run, in font units."""
    out, x = [], 0
    for ch in text:
        if ch != " ":
            out.append(f'<path transform="translate({x},0) scale(1,-1)" d="{glyph(ch, weight)}" fill="{col}"/>')
        x += ADVANCE + track
    return "".join(out), x - track


def wordmark(fg=None):
    """(svg body, width) in font units: akashic, heavy."""
    return run(NAME, "ExtraBold", fg or PALETTE["star"], TRACK)


def sentence_fit():
    """(scale, x, baseline) of the sentence under the name, in the name's font units: its ink starts and ends on
    the name's ink, so the two lines make one block with straight edges."""
    n0, n1 = ink(NAME, "ExtraBold", TRACK)
    s0, s1 = ink(TAGLINE, "Regular")
    k = (n1 - n0) / (s1 - s0)
    return k, n0 - s0 * k, UNDER + XH * k


def name_block(fg=None, quiet=None, tagline=True):
    """(body, width, depth under the baseline) in the name's font units: the name, and under it the sentence."""
    wm, ww = wordmark(fg)
    if not tagline:
        return wm, ww, 0
    k, x, base = sentence_fit()
    sn, _ = run(TAGLINE, "Regular", quiet or PALETTE["quiet"])
    return wm + f'<g transform="translate({x:.2f},{base:.2f}) scale({k:.5f})">{sn}</g>', ww, base + DESC * k


def lockup_layout(k=0.3, gap=70, pad=110, tagline=False):
    """Where the lockup's parts go, in px: the constellation's two lowest pages stand on the name's baseline, and
    the star is above the k."""
    left, top, right, bottom = MARK_BOX
    s = MARK_H * ASC * k / (bottom - top)              # px per mark unit
    _, nw, down = name_block(tagline=tagline)
    base = pad + (bottom - top) * s
    h = int(base + down * k + pad)
    tx = pad + (right - left) * s + gap
    return dict(k=k, s=s, base=base, mark_x=pad - left * s, mark_y=base - bottom * s, name_x=tx,
                w=int(tx + nw * k + pad), h=h)


def lockup(fg=None, quiet=None, accent=None, tagline=False):
    """(body, width, height): the mark, then the name, and the sentence under the name when asked."""
    L = lockup_layout(tagline=tagline)
    nb, _, _ = name_block(fg, quiet, tagline)
    body = (f'<g transform="translate({L["mark_x"]:.2f},{L["mark_y"]:.2f}) scale({L["s"]:.5f})">'
            f'{mark(fg, accent)}</g>'
            f'<g transform="translate({L["name_x"]:.2f},{L["base"]:.2f}) scale({L["k"]})">{nb}</g>')
    return body, L["w"], L["h"]


def stacked(fg=None, quiet=None, accent=None, size=1024, msize=560, k=0.17, air=96):
    """(body, size, size): the mark over the name and the sentence, on a square."""
    nb, nw, down = name_block(fg, quiet, True)
    left, top, right, bottom = MARK_BOX
    s = msize / 512
    y = (size - ((bottom - top) * s + air + (ASC + down) * k)) / 2
    body = (f'<g transform="translate({size / 2 - 256 * s:.2f},{y - top * s:.2f}) scale({s:.5f})">'
            f'{mark(fg, accent)}</g>'
            f'<g transform="translate({(size - nw * k) / 2:.2f},{y + (bottom - top) * s + air + ASC * k:.2f}) '
            f'scale({k})">{nb}</g>')
    return body, size, size


# ------------------------------------------------------------ files

def write_ico(out, pngs):
    """ICO with PNG-compressed entries; pngs is [(size, path)]."""
    import struct
    blobs = [(n, Path(f).read_bytes()) for n, f in pngs]
    head = struct.pack("<HHH", 0, 1, len(blobs))
    offset = 6 + 16 * len(blobs)
    entries, data = b"", b""
    for n, b in blobs:
        entries += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(b), offset + len(data))
        data += b
    Path(out).write_bytes(head + entries + data)


def svg_doc(w, h, body, bg=None):
    rect = f'<rect width="{w}" height="{h}" fill="{bg}"/>' if bg else ""
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" '
            f'viewBox="0 0 {w} {h}">{rect}{body}</svg>\n')


def write(name, w, h, body, bg=None):
    p = SVG / f"{name}.svg"
    p.write_text(svg_doc(w, h, body, bg))
    return p


def render(svg_path, w, h, transparent=False, scale=1, out=None):
    out = out or PNG / (svg_path.stem + ".png")
    args = [CHROME, "--headless", "--disable-gpu", "--hide-scrollbars",
            f"--force-device-scale-factor={scale}",
            f"--window-size={w},{h}", f"--screenshot={out}"]
    if transparent:
        args.append("--default-background-color=00000000")
    subprocess.run(args + [svg_path.as_uri()], check=True, capture_output=True)
    return out


def build():
    for d in (SVG, PNG):
        shutil.rmtree(d, ignore_errors=True)
        d.mkdir()
    P = PALETTE
    night = P["night"]
    quiet_on_light = mix(night, P["star"], 0.40)
    white, black = "#FFFFFF", "#000000"

    # the mark alone
    at = lambda body: placed(body, 112, 112, 800)  # noqa: E731
    write("mark", 1024, 1024, at(mark()), night)
    write("mark-transparent", 1024, 1024, at(mark()))
    write("mark-on-light", 1024, 1024, at(mark(night)), P["star"])
    write("mark-mono-dark", 1024, 1024, at(mark(night, night)), white)
    write("mark-mono-light", 1024, 1024, at(mark(white, white)), black)

    # the name alone
    wm, ww = wordmark()
    k, pad = 0.3, 110
    W_, H_ = int(ww * k + 2 * pad), int(ASC * k + 2 * pad)
    write("wordmark", W_, H_, f'<g transform="translate({pad},{pad + ASC * k:.2f}) scale({k})">{wm}</g>', night)

    # the lockup: the mark, then the name; with the sentence under the name; and stacked on a square
    for name, tag in (("lockup-horizontal", False), ("lockup-tagline", True)):
        body, LW, LH = lockup(tagline=tag)
        write(name, LW, LH, body, night)
        write(f"{name}-transparent", LW, LH, body)
        body, _, _ = lockup(night, quiet_on_light, tagline=tag)
        write(f"{name}-on-light", LW, LH, body, P["star"])
        write(f"{name}-on-light-transparent", LW, LH, body)      # for a page that has a light theme too
        body, _, _ = lockup(night, night, night, tagline=tag)
        write(f"{name}-mono-dark", LW, LH, body, white)
        body, _, _ = lockup(white, white, white, tagline=tag)
        write(f"{name}-mono-light", LW, LH, body, black)
    body, SW, SH = stacked()
    write("lockup-stacked", SW, SH, body, night)
    body, _, _ = stacked(night, quiet_on_light)
    write("lockup-stacked-on-light", SW, SH, body, P["star"])

    # app icons: the mark on night
    write("icon", 1024, 1024, placed(mark(), 82, 82, 860), night)
    tile = 824                     # macOS grid: 824 tile on a 1024 canvas
    off = (1024 - tile) / 2
    write("icon-macos", 1024, 1024,
          f'<rect x="{off}" y="{off}" width="{tile}" height="{tile}" rx="185" fill="{night}"/>'
          + placed(mark(), off + tile * 0.08, off + tile * 0.08, tile * 0.84))

    for f in sorted(SVG.glob("*.svg")):
        txt = f.read_text()
        w = int(txt.split('width="')[1].split('"')[0])
        h = int(txt.split('height="')[1].split('"')[0])
        render(f, w, h, transparent=f.stem == "icon-macos" or f.stem.endswith("transparent"))

    # deliverables at the top of the folder, named like hoshi's logo/19h09
    sips = lambda *a: subprocess.run(["sips", *map(str, a)], check=True, capture_output=True)  # noqa: E731
    _, LW, LH = lockup(tagline=True)
    render(SVG / "lockup-tagline.svg", LW, LH, scale=2, out=ROOT / "logo.png")
    shutil.copy(PNG / "icon.png", ROOT / "icon.png")
    shutil.copy(PNG / "icon-macos.png", ROOT / "icon-macos.png")
    iconset = ROOT / "src" / "icon.iconset"
    iconset.mkdir(exist_ok=True)
    for n in (16, 32, 128, 256, 512):
        for scale, suffix in ((1, ""), (2, "@2x")):
            sips("-z", n * scale, n * scale, PNG / "icon-macos.png",
                 "--out", iconset / f"icon_{n}x{n}{suffix}.png")
    subprocess.run(["iconutil", "-c", "icns", "-o", ROOT / "icon.icns", iconset], check=True)
    shutil.rmtree(iconset)

    # favicon: the heavier mark on its tile, so the constellation holds at 16px
    fav = ROOT / "favicon"
    shutil.rmtree(fav, ignore_errors=True)
    fav.mkdir()
    tab = lambda tiny: (f'<rect width="32" height="32" rx="7" fill="{night}"/>'  # noqa: E731
                        + placed(small_mark(tiny=tiny), 2, 2, 28))
    (fav / "favicon.svg").write_text(svg_doc(32, 32, tab(False)))
    for n in (16, 32, 48):
        f = fav / f"favicon-{n}.svg"
        f.write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="{n}" height="{n}" '
                     f'viewBox="0 0 32 32">{tab(n == 16)}</svg>\n')
        render(f, n, n, transparent=True, out=fav / f"favicon-{n}.png")
        f.unlink()
    write_ico(fav / "favicon.ico", [(n, fav / f"favicon-{n}.png") for n in (16, 32, 48)])
    touch = SVG / "apple-touch-icon.svg"
    touch.write_text(svg_doc(180, 180, placed(mark(), 14, 14, 152), night))
    render(touch, 180, 180, out=fav / "apple-touch-icon.png")


if __name__ == "__main__":
    build()
