"""Build the akashic graphic chart: one page that shows the mark, the lockups, the colours, the type, the signs, the
terminal and the motion, and the tokens the page is made of.

Everything on the page is drawn by the logo's own build script (build.py, beside this one), so the chart cannot
drift from the logo. The film it shows is motion/akashic-logo, two folders up.

Made the way hoshi's logo/olympe/src/chart.py is made.

    uv run --with fonttools --with playwright python chart.py
    # writes ../index.html, ../tokens.css, ../tokens.json and ../chart.png
"""

import importlib.util
import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
_spec = importlib.util.spec_from_file_location("akashic_logo", ROOT / "src" / "build.py")
LOGO = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(LOGO)

P = LOGO.PALETTE
NIGHT, DUSK, STAR, PART, QUIET, TILE = (P[k] for k in ("night", "dusk", "star", "part", "quiet", "tile"))
QUIET_ON_LIGHT = LOGO.mix(NIGHT, STAR, 0.40)
LINE = LOGO.mix(TILE, STAR, 0.10)             # hairlines on the ground

# ---------------------------------------------------------------- tokens

COLOURS = [   # name, hex, role, where it is used
    ("night", NIGHT, "the sky", "Every background. Nothing is drawn in it but the mark on a light page."),
    ("tile", TILE, "a surface", "A card, a code block, an icon's tile: one step above the ground."),
    ("star", STAR, "what is written", "The pages, the relations, the name, text that is read."),
    ("part", PART, "second in line", "A draft's state, a matched line, a secondary value: read after star."),
    ("quiet", QUIET, "what supports", "The sentence, captions, sources, archived pages. 4.0 to 1 on night: never "
                                      "under 14 px."),
    ("dusk", DUSK, "what was checked", "The star, the word validated, a validated page on a map. Nothing else."),
]


def luminance(hex_):
    ch = [int(hex_[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    lin = [c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in ch]
    return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2]


def contrast(a, b):
    la, lb = sorted((luminance(a), luminance(b)), reverse=True)
    return round((la + 0.05) / (lb + 0.05), 2)


CONTRAST = {f"{a} on {b}": contrast(x, y) for a, x, b, y in (
    ("star", STAR, "night", NIGHT), ("part", PART, "night", NIGHT), ("quiet", QUIET, "night", NIGHT),
    ("dusk", DUSK, "night", NIGHT), ("star", STAR, "tile", TILE), ("quiet", QUIET, "tile", TILE),
    ("night", NIGHT, "star", STAR), ("night", NIGHT, "dusk", DUSK), ("dusk", DUSK, "star", STAR))}

# The film's timing (motion/akashic-logo/src/build.py), as tokens. The easings are the kit's splines as CSS curves.
MOTION = {
    "ease": {
        "in-out": "cubic-bezier(0.333, 0, 0.667, 1)",       # a move, a line
        "out": "cubic-bezier(0.333, 0.333, 0.667, 1)",      # an arrival
    },
    "duration-ms": {
        "grow": 267,        # a page comes in: from nothing to its size
        "page": 100,        # the gap between two pages
        "line": 450,        # a relation writes on
        "pop": 530,         # the star: 300 to 112 %, 230 to settle
        "move": 700,        # the mark goes to its place
        "key": 100,         # one typed letter, and the gap to the next
        "word": 167,        # the gap between two words of the sentence
        "fade": 267,        # a word comes in
        "pulse": 470,       # the star on "learned": 167 up to 114 %, 300 back
    },
}

# What the drawings mean: the same signs in the mark, in a map and in the films.
SIGNS = {
    "source": {"sign": "square", "colour": "quiet", "means": "captured once, never changed"},
    "page": {"sign": "dot", "colour": "star", "means": "one concept; a draft until it is checked"},
    "validated": {"sign": "four-point star", "colour": "dusk", "means": "a page checked against its sources"},
    "archived": {"sign": "ring", "colour": "quiet", "means": "a page kept, out of the way; never deleted"},
    "relation": {"sign": "line", "colour": "star", "means": "one page affects another, and a source says so"},
    "inferred": {"sign": "dashed line", "colour": "star", "means": "a relation the writer reasoned out"},
}


def rgb(hex_):
    return tuple(int(hex_[i:i + 2], 16) for i in (1, 3, 5))


ANSI = {   # token: (truecolor SGR, 256-colour SGR, what a 16-colour terminal gets)
    "star": ("38;2;%d;%d;%d" % rgb(STAR), "38;5;230", "the default foreground"),
    "part": ("38;2;%d;%d;%d" % rgb(PART), "38;5;250", "the default foreground"),
    "quiet": ("38;2;%d;%d;%d" % rgb(QUIET), "38;5;243", "dim (SGR 2)"),
    "dusk": ("38;2;%d;%d;%d" % rgb(DUSK), "38;5;209", "bright yellow (SGR 93)"),
}

FONT = {
    "family": "JetBrains Mono",
    "stack": "'JetBrains Mono', ui-monospace, 'SF Mono', Menlo, monospace",
    "name": {"weight": 800, "tracking": "-0.01em", "case": "lowercase, always: akashic"},
    "sentence": {"weight": 400, "colour": "quiet", "case": "lowercase, no full stop: " + LOGO.TAGLINE},
    "licence": "SIL Open Font License 1.1 (fonts/OFL.txt)",
}


def write_tokens():
    (ROOT / "tokens.json").write_text(json.dumps({
        "name": LOGO.NAME, "sentence": LOGO.TAGLINE,
        "colour": {n: h for n, h, _, _ in COLOURS}, "role": {n: r for n, _, r, _ in COLOURS},
        "contrast": CONTRAST, "font": FONT, "motion": MOTION, "sign": SIGNS,
        "ansi": {n: {"truecolor": t, "256": c, "16": s} for n, (t, c, s) in ANSI.items()},
        "mark": {"box": 512, "pages": [list(p) for p in LOGO.dots()], "page-radius": LOGO.DOT_R,
                 "relation-weight": LOGO.LINE_W, "relations-stop": LOGO.BREAK,
                 "star": {"x": LOGO.APEX[0], "y": LOGO.APEX[1], "tip-radius": LOGO.STAR_R, "pinch": LOGO.PINCH}},
    }, indent=2, ensure_ascii=False) + "\n")
    rows = [f"  --akashic-{n}: {h};" for n, h, _, _ in COLOURS]
    rows += [f"  --akashic-ease-{n}: {v};" for n, v in MOTION["ease"].items()]
    rows += [f"  --akashic-t-{n}: {v}ms;" for n, v in MOTION["duration-ms"].items()]
    (ROOT / "tokens.css").write_text(f"""/* akashic tokens. Generated by src/chart.py: change it there. */
@font-face {{ font-family: "JetBrains Mono"; font-weight: 400; src: url("fonts/JetBrainsMono-Regular.ttf"); }}
@font-face {{ font-family: "JetBrains Mono"; font-weight: 800; src: url("fonts/JetBrainsMono-ExtraBold.ttf"); }}
:root {{
{chr(10).join(rows)}
  --akashic-font: {FONT["stack"]};
}}
""")


# ---------------------------------------------------------------- drawings

def svg(w, h, body, style=""):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" style="{style}">{body}</svg>'


def text(x, y, s, size=13, col=QUIET, anchor="start", weight=400):
    return (f'<text x="{x}" y="{y}" font-family="JetBrains Mono, monospace" font-size="{size}" font-weight="{weight}" '
            f'fill="{col}" text-anchor="{anchor}">{s}</text>')


def construction():
    """The mark on its 512 box: the grid, the legs' axes up to the star, the pages' centres, the star's circle and
    the circle the lines stop on."""
    g = "".join(f'<path d="M{v},0 V512 M0,{v} H512" stroke="{LINE}" stroke-width="1"/>' for v in range(0, 513, 64))
    ax, ay = LOGO.APEX
    (fl, fr), (bl, br) = LOGO.FEET, LOGO.BAR
    axes = "".join(f'<path d="M{a[0]},{a[1]} L{b[0]},{b[1]}" fill="none" stroke="{DUSK}" stroke-width="1.5" '
                   f'stroke-dasharray="5 5"/>' for a, b in ((fl, LOGO.APEX), (fr, LOGO.APEX), (bl, br)))
    points = "".join(f'<circle cx="{x}" cy="{y}" r="5" fill="{NIGHT}" stroke="{DUSK}" stroke-width="2"/>'
                     for x, y in (*LOGO.dots(), LOGO.APEX))
    labels = (text(fl[0], fl[1] + 60, f"page {fl[0]},{fl[1]}", 12, QUIET, "middle")
              + text(fr[0], fr[1] + 60, f"page {fr[0]},{fr[1]}", 12, QUIET, "middle")
              + text(bl[0] - 50, bl[1] + 4, f"page {bl[0]},{bl[1]}", 12, QUIET, "end")
              + text(br[0] + 50, br[1] + 4, f"page {br[0]},{br[1]}", 12, QUIET))
    tx = ax + LOGO.BREAK + 14
    body = (g + f'<g opacity="0.92">{LOGO.mark()}</g>' + axes
            + f'<circle cx="{ax}" cy="{ay}" r="{LOGO.STAR_R}" fill="none" stroke="{STAR}" stroke-width="1.5" '
              f'stroke-dasharray="5 5" opacity="0.6"/>'
            + f'<circle cx="{ax}" cy="{ay}" r="{LOGO.BREAK}" fill="none" stroke="{DUSK}" stroke-width="1.5" '
              f'stroke-dasharray="2 6"/>'
            + points + labels
            + text(tx, ay - 22, f"star {ax},{ay}", 12)
            + text(tx, ay - 4, f"tip radius {LOGO.STAR_R}", 12)
            + text(tx, ay + 14, f"pinch {LOGO.PINCH}", 12)
            + text(tx, ay + 32, f"lines stop at {LOGO.BREAK}", 12)
            + text(500, 24, "512", 12, QUIET, "end"))
    return svg(512, 512, f'<rect width="512" height="512" fill="{TILE}"/>' + body)


def clear_space():
    """The lockup with the air it keeps: one star wide on every side."""
    L = LOGO.lockup_layout(pad=0)
    body, _, _ = LOGO.lockup()                        # drawn with its own pad of 110
    air = 2 * LOGO.STAR_R * L["s"]                    # one star wide
    pad = round(air + 36)
    x0, y0, x1, y1 = pad - air, pad - air, pad + L["w"] + air, pad + L["h"] + air
    W_, H_ = L["w"] + 2 * pad, L["h"] + 2 * pad
    star = lambda cx, cy: f'<path d="{LOGO.sparkle(cx, cy, air / 2)}" fill="none" stroke="{DUSK}" stroke-width="2"/>'  # noqa: E731
    marks = (star(x0 + air / 2, pad + L["h"] / 2) + star(x1 - air / 2, pad + L["h"] / 2)
             + star(pad + L["w"] / 2, y0 + air / 2) + star(pad + L["w"] / 2, y1 - air / 2))
    box = (f'<rect x="{x0:.1f}" y="{y0:.1f}" width="{x1 - x0:.1f}" height="{y1 - y0:.1f}" fill="none" stroke="{DUSK}" '
           f'stroke-width="2" stroke-dasharray="8 8"/>'
           f'<rect x="{pad}" y="{pad}" width="{L["w"]}" height="{L["h"]}" fill="none" stroke="{LINE}" stroke-width="2"/>')
    return svg(W_, H_, f'<rect width="{W_}" height="{H_}" fill="{TILE}"/>' + box + marks
               + f'<g transform="translate({pad - 110},{pad - 110})">{body}</g>')


def lockup_svg(tagline, fg=None, quiet=None, accent=None, bg=NIGHT):
    body, w, h = LOGO.lockup(fg, quiet, accent, tagline=tagline)
    return svg(w, h, f'<rect width="{w}" height="{h}" fill="{bg}"/>' + body)


def stacked_svg():
    body, w, h = LOGO.stacked()
    return svg(w, h, f'<rect width="{w}" height="{h}" fill="{NIGHT}"/>' + body)


def dont(body, bg=TILE):
    cross = f'<path d="M36,36 L96,96 M96,36 L36,96" stroke="{DUSK}" stroke-width="12" stroke-linecap="round"/>'
    return svg(512, 512, f'<rect width="512" height="512" rx="40" fill="{bg}"/><g opacity="0.9">{body}</g>{cross}')


def donts():
    cases = [
        ("Don't move the star. It is where the lines point.",
         dont(LOGO.constellation(STAR, "none") + f'<path d="{LOGO.sparkle(410, 180, LOGO.STAR_R)}" fill="{DUSK}"/>')),
        ("Don't colour the pages or the lines. Dusk is the star's.",
         dont(LOGO.constellation(DUSK, STAR))),
        ("Don't tie the star down. The lines stop before it.",
         dont(LOGO.constellation(STAR, DUSK, gap=0))),
        ("Don't stretch, tilt or outline it.",
         dont(f'<g transform="translate(256,256) rotate(-12) scale(1.08,0.6) translate(-256,-256)">{LOGO.mark()}</g>')),
    ]
    return "".join(f'<figure>{s}<figcaption>{c}</figcaption></figure>' for c, s in cases)


# ---------------------------------------------------------------- the signs

def arrow(a, b, col=STAR, dashed=False, trim=(40, 54), w=8):
    """A relation from a to b: a line that stops short of both, and a head at b's end."""
    dx, dy = b[0] - a[0], b[1] - a[1]
    n = math.hypot(dx, dy)
    ux, uy = dx / n, dy / n
    x0, y0, x1, y1 = a[0] + ux * trim[0], a[1] + uy * trim[0], b[0] - ux * trim[1], b[1] - uy * trim[1]
    dash = ' stroke-dasharray="2 16"' if dashed else ""
    head = [(x1 + ux * 16, y1 + uy * 16), (x1 - ux * 4 - uy * 11, y1 - uy * 4 + ux * 11),
            (x1 - ux * 4 + uy * 11, y1 - uy * 4 - ux * 11)]
    return (f'<path d="M{x0:.1f},{y0:.1f} L{x1 - ux * 8:.1f},{y1 - uy * 8:.1f}" fill="none" stroke="{col}" '
            f'stroke-width="{w}" stroke-linecap="round"{dash}/>'
            f'<path d="M{" L".join(f"{x:.1f},{y:.1f}" for x, y in head)}Z" fill="{col}" stroke="{col}" '
            f'stroke-width="4" stroke-linejoin="round"/>')


def sign(name):
    """One sign on a small tile."""
    cx, cy = 100, 70
    body = {
        "source": f'<rect x="{cx - 22}" y="{cy - 22}" width="44" height="44" rx="6" fill="{QUIET}"/>',
        "page": f'<circle cx="{cx}" cy="{cy}" r="24" fill="{STAR}"/>',
        "validated": f'<path d="{LOGO.sparkle(cx, cy, 42)}" fill="{DUSK}"/>',
        "archived": f'<circle cx="{cx}" cy="{cy}" r="20" fill="none" stroke="{QUIET}" stroke-width="8"/>',
        "relation": arrow((0, cy), (200, cy)),
        "inferred": arrow((0, cy), (200, cy), dashed=True),
    }[name]
    return svg(200, 140, f'<rect width="200" height="140" rx="14" fill="{TILE}"/>' + body)


def signs():
    words = {"source": "A source", "page": "A page", "validated": "A validated page", "archived": "An archived page",
             "relation": "A relation", "inferred": "An inferred relation"}
    return "".join(f'<figure>{sign(n)}<figcaption><b style="color:{STAR}">{words[n]}.</b> '
                   f'{s["means"][0].upper() + s["means"][1:]}.</figcaption></figure>' for n, s in SIGNS.items())


def map_drawing():
    """The loop `akashic map` prints in the terminal below, drawn with the signs."""
    df, inc, rg, rev, old = (576, 92), (776, 318), (376, 318), (136, 318), (1016, 318)
    dot = lambda p: f'<circle cx="{p[0]}" cy="{p[1]}" r="26" fill="{STAR}"/>'  # noqa: E731
    body = (arrow(df, inc, trim=(58, 54)) + arrow(inc, rg) + arrow(rg, df, dashed=True, trim=(40, 66))
            + arrow(rev, rg) + arrow(old, inc, QUIET)
            + dot(inc) + dot(rg) + dot(rev)
            + f'<circle cx="{old[0]}" cy="{old[1]}" r="22" fill="none" stroke="{QUIET}" stroke-width="8"/>'
            + f'<path d="{LOGO.sparkle(*df, 50)}" fill="{DUSK}"/>'
            + text(df[0] + 66, df[1] - 4, "deploy-frequency", 15, STAR, weight=800)
            + text(df[0] + 66, df[1] + 18, "validated", 13, DUSK)
            + "".join(text(p[0], p[1] + 62, n, 15, c, "middle", 800)
                      for p, n, c in ((inc, "incidents", STAR), (rg, "review-gate", STAR), (rev, "reviewers", STAR),
                                      (old, "old-gate", QUIET)))
            + "".join(text(p[0], p[1] + 82, s, 13, QUIET, "middle")
                      for p, s in ((inc, "draft"), (rg, "draft"), (rev, "draft"), (old, "archived")))
            + text(700, 196, "causes", 13, PART) + text(576, 298, "causes", 13, PART, "middle")
            + text(452, 196, "delays", 13, PART, "end") + text(256, 298, "needed by", 13, PART, "middle")
            + text(896, 298, "balances", 13, QUIET, "middle"))
    return svg(1152, 430, f'<rect width="1152" height="430" fill="{TILE}"/>' + body)


# ---------------------------------------------------------------- page

CSS = """
@font-face { font-family: "JetBrains Mono"; font-weight: 400; src: url("fonts/JetBrainsMono-Regular.ttf"); }
@font-face { font-family: "JetBrains Mono"; font-weight: 800; src: url("fonts/JetBrainsMono-ExtraBold.ttf"); }
* { box-sizing: border-box; }
html { background: var(--night); }
body { margin: 0 auto; padding: 72px 64px 96px; width: 1280px; color: var(--star);
  font: 400 15px/1.6 "JetBrains Mono", ui-monospace, Menlo, monospace; }
svg { display: block; width: 100%; height: auto; }
p { margin: 0 0 12px; max-width: 68ch; color: var(--part); }
p b, li b { color: var(--star); font-weight: 800; }
.quiet, figcaption, .cap { color: var(--quiet); font-size: 13px; line-height: 1.5; }
.dusk { color: var(--dusk); }
header.cover { padding-bottom: 8px; }
header.cover svg { width: 880px; margin-left: -56px; }
header.cover p { font-size: 17px; }
section { margin-top: 88px; padding-top: 28px; border-top: 1px solid var(--line); }
h2 { margin: 0 0 6px; font-size: 13px; font-weight: 400; color: var(--quiet); letter-spacing: 0.08em; }
h2 span { color: var(--dusk); margin-right: 10px; }
h3 { margin: 0 0 22px; font-size: 30px; font-weight: 800; letter-spacing: -0.01em; }
h4 { margin: 0 0 8px; font-size: 15px; font-weight: 800; }
figure { margin: 0; }
figcaption { margin-top: 10px; }
.grid { display: grid; gap: 28px; margin-top: 28px; }
.c2 { grid-template-columns: 1fr 1fr; } .c3 { grid-template-columns: repeat(3, 1fr); }
.c4 { grid-template-columns: repeat(4, 1fr); } .c6 { grid-template-columns: repeat(6, 1fr); }
.split { grid-template-columns: 512px 1fr; gap: 48px; align-items: start; }
.r svg, .r img, .r video { border-radius: 14px; }
.sizes { display: flex; align-items: flex-end; gap: 36px; margin-top: 28px; padding: 28px; background: var(--tile);
  border-radius: 14px; }
.sizes figure { text-align: center; } .sizes img { display: block; margin: 0 auto; }
.swatch { border-radius: 14px; overflow: hidden; background: var(--tile); }
.swatch i { display: block; height: 120px; }
.swatch div { padding: 14px 16px 16px; }
.swatch b { display: block; font-weight: 800; } .swatch code { color: var(--part); }
.swatch p { margin: 6px 0 0; font-size: 12.5px; line-height: 1.5; color: var(--quiet); }
table { border-collapse: collapse; width: 100%; margin-top: 8px; font-size: 13.5px; }
th { text-align: left; font-weight: 400; color: var(--quiet); padding: 8px 12px 8px 0; border-bottom: 1px solid var(--line); }
td { padding: 9px 12px 9px 0; border-bottom: 1px solid var(--line); color: var(--part); vertical-align: top; }
td:first-child { color: var(--star); font-weight: 800; white-space: nowrap; }
td:nth-child(2) { white-space: nowrap; }
.top { align-items: start; }
code { font: inherit; }
.type { background: var(--tile); border-radius: 14px; padding: 34px 38px; }
.type .name { font-size: 124px; font-weight: 800; letter-spacing: -0.01em; line-height: 1; }
.type .sent { font-size: 30px; color: var(--quiet); margin-top: 18px; }
.type .abc { margin-top: 30px; color: var(--part); font-size: 17px; line-height: 1.7; word-break: break-all; }
.type .abc b { font-weight: 800; color: var(--star); }
.term { background: var(--tile); border-radius: 14px; padding: 22px 26px; font-size: 14px; line-height: 1.75;
  white-space: pre; overflow: hidden; }
.term .s { color: var(--star); } .term .p { color: var(--part); } .term .q { color: var(--quiet); }
.term .d { color: var(--dusk); } .term b { font-weight: 800; }
ul { margin: 0; padding-left: 18px; color: var(--part); } li { margin-bottom: 6px; max-width: 64ch; }
.strip { display: grid; grid-template-columns: repeat(4, 1fr); gap: 14px; margin-top: 28px; }
.strip img, video { display: block; width: 100%; border-radius: 10px; border: 1px solid var(--line); }
.demo { background: var(--tile); border-radius: 14px; padding: 26px; cursor: pointer; }
.demo svg { width: 200px; margin: 0 auto; }
.play .page { transform-box: fill-box; transform-origin: center; transform: scale(0);
  animation: grow var(--t-grow) var(--ease-out) forwards; }
.play .rel { stroke-dasharray: var(--len); stroke-dashoffset: var(--len); opacity: 0;
  animation: line var(--t-line) var(--ease-in-out) forwards; }
.play .star { transform-box: fill-box; transform-origin: center; transform: scale(0) rotate(-90deg);
  animation: pop var(--t-pop) var(--ease-out) 1.22s forwards; }
@keyframes grow { to { transform: scale(1); } }
@keyframes line { 0% { opacity: 1; } 100% { opacity: 1; stroke-dashoffset: 0; } }
@keyframes pop { 57% { transform: scale(1.12) rotate(-8deg); } 100% { transform: scale(1) rotate(0deg); } }
footer { margin-top: 88px; padding-top: 24px; border-top: 1px solid var(--line); }
"""


def swatches():
    out = []
    for n, h, role, use in COLOURS:
        edge = f"box-shadow: inset 0 0 0 1px {LINE};" if n in ("night", "tile") else ""
        out.append(f'<div class="swatch"><i style="background:{h};{edge}"></i><div><b>{n}</b><code>{h}</code>'
                   f'<p><span style="color:{STAR}">{role}.</span> {use}</p></div></div>')
    return "".join(out)


def contrast_rows():
    def verdict(v, pair):
        if pair == "dusk on star":
            return "the mark only, never text"
        return "text of any size" if v >= 4.5 else "14 px and up, never long text" if v >= 3 else "marks only"
    return "".join(f"<tr><td>{k}</td><td>{v:.2f} : 1</td><td>{verdict(v, k)}</td></tr>" for k, v in CONTRAST.items())


def terminal():
    """What akashic prints today, in the palette: a page's path star and heavy, the word validated dusk, the rest
    part and quiet. The three outputs are in the form its tests expect (tests/cli.rs)."""
    span = lambda cls: lambda t: f'<span class="{cls}">{t}</span>'  # noqa: E731
    q, s, p, d = span("q"), span("s"), span("p"), span("d")
    path = lambda t: s(f"<b>{t}</b>")  # noqa: E731
    cmd = lambda t: q("$") + " " + s(t)  # noqa: E731
    arrow_ = q(" → ")
    return "\n".join([
        cmd("akashic search job queue"),
        path("wiki/job-queue.md") + p(" — Job queue ") + q("(") + d("validated") + q(")"),
        q("  The job queue is stored in Postgres."),
        q("  9: ") + p("Workers poll the queue."),
        path("wiki/storage-decision.md") + p(" — Storage decision ") + q("(") + p("draft") + q(")"),
        q("  Why the team picked a datastore."),
        q("  9: ") + p("Postgres was chosen for the job queue."),
        "",
        cmd("akashic map"),
        p("4 relation(s) between 4 page(s)"),
        "",
        q('Loops, each arrow reading "affects":'),
        "  " + s("<b>balancing</b>") + q(", with a delay, partly inferred: ")
        + arrow_.join(p(n) for n in ("deploy-frequency", "incidents", "review-gate", "deploy-frequency")),
        "",
        q("Most influence:"),
        "  " + path("wiki/reviewers.md") + p(" — Reviewers") + q(": affects 3 page(s), 1 directly"),
        "  " + path("wiki/deploy-frequency.md") + p(" — Deploy frequency") + q(": affects 2 page(s), 1 directly"),
        "",
        cmd("akashic verify"),
        d("<b>validated</b>") + "  " + path("wiki/storage-decision.md") + q(" (4 claims)"),
        s("<b>flagged</b>") + "    " + path("wiki/incidents.md") + q(" (1 problem(s) in 3 claims)"),
        q("  - ") + p("Each incident adds a check [src:s-1].") + "\n" + q("    The source does not say this."),
        p("1 validated, 1 flagged") + q(", cost $0.07"),
    ])


def ansi_rows():
    return "".join(f"<tr><td>{n}</td><td><code>\\x1b[{t}m</code></td><td><code>\\x1b[{c}m</code></td><td>{s}</td></tr>"
                   for n, (t, c, s) in ANSI.items())


def motion_rows():
    what = {"grow": ("grow", "out", "From nothing to its size, no overshoot. A page, and any point; 100 ms after the "
                                    "one before."),
            "line": ("write-on", "in-out", "A stroke draws from its start to its end. A relation, and any rule or "
                                           "underline. It starts from a page that is already there."),
            "pop": ("pop", "out", "From nothing, past its size by 12 %, and back, with a quarter turn. The star, and "
                                  "nothing else."),
            "move": ("move", "in-out", "From one place to another, no overshoot."),
            "key": ("type", "linear", "One letter every 100 ms, as in a terminal. The name."),
            "fade": ("fade", "linear", "A word comes in, 167 ms after the one before. The sentence, and all text."),
            "pulse": ("pulse", "in-out", "14 % larger and back, once. The star, when a view says what was learned.")}
    d = MOTION["duration-ms"]
    return "".join(f"<tr><td>{name}</td><td>{d[k]} ms</td><td>{ease}</td><td>{use}</td></tr>"
                   for k, (name, ease, use) in what.items())


def demo_svg():
    """The mark as the film brings it in, for the CSS demo: the pages, the relations, the star."""
    rels = ""
    for (a, b), (at, dur) in zip(LOGO.lines(), ((0.6, "var(--t-line)"), (0.7, "var(--t-line)"), (0.85, "300ms"))):
        if a[1] < b[1]:                               # every line is written from its page up, as in the film
            a, b = b, a
        n = math.hypot(b[0] - a[0], b[1] - a[1])
        rels += (f'<path class="rel" style="--len:{n:.1f};animation-delay:{at}s;animation-duration:{dur}" '
                 f'd="M{a[0]:.2f},{a[1]:.2f} L{b[0]:.2f},{b[1]:.2f}" fill="none" stroke="{STAR}" '
                 f'stroke-width="{LOGO.LINE_W}" stroke-linecap="round"/>')
    pages = "".join(f'<circle class="page" style="animation-delay:{0.2 + i * 0.1:.1f}s" cx="{x}" cy="{y}" '
                    f'r="{LOGO.DOT_R}" fill="{STAR}"/>' for i, (x, y) in enumerate(LOGO.dots()))
    return svg(512, 512, rels + pages
               + f'<path class="star" d="{LOGO.sparkle(*LOGO.APEX, LOGO.STAR_R)}" fill="{DUSK}"/>')


def page():
    night_vars = "".join(f"--{n}: {h};" for n, h, _, _ in COLOURS) + f"--line: {LINE};"
    d = MOTION["duration-ms"]
    motion_vars = (f"--ease-in-out: {MOTION['ease']['in-out']}; --ease-out: {MOTION['ease']['out']};"
                   f"--t-grow: {d['grow']}ms; --t-line: {d['line']}ms; --t-pop: {d['pop']}ms;")
    film = "../../motion/akashic-logo"
    sec = lambda n, kicker, title: f'<h2><span>{n:02d}</span>{kicker}</h2><h3>{title}</h3>'  # noqa: E731
    return f"""<!doctype html>
<html lang="en"><meta charset="utf-8">
<title>akashic — graphic chart</title>
<link rel="icon" href="favicon/favicon.svg">
<style>:root {{ {night_vars} {motion_vars} }}{CSS}</style>

<header class="cover">
{lockup_svg(True)}
<p>akashic keeps a knowledge base that agents write and agents read. Every source is captured and never changed,
every claim cites its source, and a page that was checked against its sources is validated. Its name is the akashic
record, written in the akasha: the sky. One sentence captures it: <b>{LOGO.TAGLINE}</b>. So akashic is drawn as a
constellation: pages, the relations between them, and one star.</p>
<p class="quiet">Graphic chart: the mark, the lockups, the colours, the type, the signs, the terminal and the motion.
Everything on this page is generated from <code>logo/akashic/src/build.py</code>.</p>
</header>

<section>
{sec(1, "THE MARK", "Four pages, three relations, one star")}
<div class="grid split">
<figure class="r">{construction()}<figcaption>The mark on its 512 box. A page is a dot of radius {LOGO.DOT_R}; a
relation is a line {LOGO.LINE_W} units heavy, with round ends. The two legs point at the star's centre and stop
{LOGO.BREAK} units from it.</figcaption></figure>
<div>
<p><b>The pages are the points.</b> One concept to a page, so one dot to a page. They are always star, the colour
of what is written.</p>
<p><b>The relations are the lines.</b> Pages say how they affect each other, and <code>akashic map</code> reads
that. The three lines draw an A, and the triangle at its top is closed: a loop, as the map finds one.</p>
<p><b>The star is what was checked.</b> It is 19h09's star, in dusk, and it is the only thing in the mark that has a
colour. The lines point at it and stop before it: nothing ties it down.</p>
<p><b>The pages, the relations, then the star.</b> That order is the whole motion design: see section 07.</p>
<div class="sizes">
<figure><img src="png/mark-transparent.png" width="128" height="128"><figcaption>128</figcaption></figure>
<figure><img src="png/mark-transparent.png" width="64" height="64"><figcaption>64</figcaption></figure>
<figure><img src="favicon/favicon-48.png" width="48" height="48"><figcaption>48</figcaption></figure>
<figure><img src="favicon/favicon-32.png" width="32" height="32"><figcaption>32</figcaption></figure>
<figure><img src="favicon/favicon-16.png" width="16" height="16"><figcaption>16</figcaption></figure>
</div>
<p class="cap" style="margin-top:12px">Under 64 px the mark changes: at 48 and 32 heavier lines, larger pages and a
larger star; at 16 the line across goes, and the constellation is the star and two pages. Those are the files in
<code>favicon/</code>; never scale the full mark down to a tab.</p>
</div>
</div>
</section>

<section>
{sec(2, "THE LOCKUPS", "The pages stand on the name's baseline")}
<p>The two lowest pages sit on the line the name is written on, and the star is above the <b>k</b>. With the
sentence, the two lines of type start and end together: the sentence is set to the name's width.</p>
<div class="grid c2 r">
<figure>{lockup_svg(False)}<figcaption>lockup-horizontal: the one to use. From 120 px wide.</figcaption></figure>
<figure>{lockup_svg(True)}<figcaption>lockup-tagline: where there is room to read the sentence. From 320 px wide.</figcaption></figure>
<figure>{lockup_svg(False, NIGHT, QUIET_ON_LIGHT, None, STAR)}<figcaption>On light: the pages, the lines and the name turn night. The star stays dusk.</figcaption></figure>
<figure>{clear_space()}<figcaption>Air: one star wide on every side, measured from the outer pages, the star's tip
and the name's last letter.</figcaption></figure>
</div>
<div class="grid c4 r">
<figure>{stacked_svg()}<figcaption>lockup-stacked: a square, an avatar, a title card.</figcaption></figure>
<figure><img src="icon-macos.png" style="width:100%;background:{TILE}"><figcaption>icon-macos, and icon.icns.</figcaption></figure>
<figure>{svg(1024, 1024, '<rect width="1024" height="1024" fill="#FFFFFF"/>' + LOGO.placed(LOGO.mark(NIGHT, NIGHT), 112, 112, 800))}<figcaption>One colour, dark: print, engraving.</figcaption></figure>
<figure>{svg(1024, 1024, '<rect width="1024" height="1024" fill="#000000"/>' + LOGO.placed(LOGO.mark("#FFFFFF", "#FFFFFF"), 112, 112, 800))}<figcaption>One colour, light.</figcaption></figure>
</div>
<div class="grid c4 r">{donts()}</div>
</section>

<section>
{sec(3, "COLOUR", "Night, star, and dusk for what was checked")}
<p>The colours are 19h09's: akashic is a 19h09 tool. Night is the sky, star is what is written, and <b
class="dusk">dusk</b> is what was checked. Dusk is earned: a thing is dusk only when <code>akashic verify</code>
has held it against its sources. When everything is dusk, nothing is.</p>
<div class="grid c6">{swatches()}</div>
<div class="grid c2">
<div><h4>Contrast</h4><table><tr><th>Pair</th><th>Ratio</th><th>Good for</th></tr>{contrast_rows()}</table></div>
<div><h4>Rules</h4><ul>
<li><b>Dark first.</b> The ground is night. A light page uses star as its ground and night as its ink.</li>
<li><b>Flat.</b> No gradient, shadow, glow or blur.</li>
<li><b>Dusk means checked.</b> The star of the mark, the word <code>validated</code>, a validated page on a map. It
is not a warning, an error, a link or a button.</li>
<li><b>There is no red.</b> A problem is said in words and in weight: <code>flagged</code> and <code>error</code>
are star and heavy.</li>
<li><b>Quiet is for what supports.</b> The sentence, a caption, a source, an archived page. Never the one thing to
read.</li>
</ul></div>
</div>
</section>

<section>
{sec(4, "TYPE", "One typeface, the terminal's")}
<div class="grid c2 top">
<div class="type"><div class="name">akashic</div><div class="sent">{LOGO.TAGLINE}</div>
<div class="abc"><b>abcdefghijklmnopqrstuvwxyz 0123456789</b><br>abcdefghijklmnopqrstuvwxyz 0123456789<br>
wiki/ raw/ [src:id] [[slug]] --kb -&gt; → !=</div></div>
<div>
<p><b>JetBrains Mono</b>, in two weights: ExtraBold (800) for the name and for titles, Regular (400) for
everything else. It is the face of the terminal the tool lives in, so the page and the tool read the same.</p>
<table><tr><th>Use</th><th>Weight</th><th>Size</th><th>Colour</th></tr>
<tr><td>The name</td><td>800, tracked -0.01em</td><td>any</td><td>star</td></tr>
<tr><td>The sentence</td><td>400</td><td>the name's width</td><td>quiet</td></tr>
<tr><td>Title</td><td>800</td><td>30 px</td><td>star</td></tr>
<tr><td>Text</td><td>400</td><td>15 px, line 1.6</td><td>part</td></tr>
<tr><td>Kicker, caption</td><td>400</td><td>13 px</td><td>quiet</td></tr></table>
<ul style="margin-top:18px">
<li><b>akashic</b> is lowercase, always, as it is typed. At the start of a sentence too.</li>
<li>The sentence is lowercase with no full stop: <b>{LOGO.TAGLINE}</b>.</li>
<li>Emphasis is weight, not italics and not colour.</li>
</ul></div>
</div>
</section>

<section>
{sec(5, "THE SIGNS", "What a drawing of knowledge is made of")}
<p>The mark is made of signs, and each has one meaning. A diagram, a slide or a film about akashic uses the same
six and adds none: a reader who knows the mark can read the map.</p>
<div class="grid c6 r">{signs()}</div>
<figure class="r" style="margin-top:28px">{map_drawing()}<figcaption>The loop <code>akashic map</code> prints in the
next section, drawn with the signs. A relation's head is on the page it affects; its kind is written beside it (<code>depends-on</code> reads "needed by", as in <code>akashic map --mermaid</code>), in
part. An archived page and its relations are quiet.</figcaption></figure>
</section>

<section>
{sec(6, "THE TERMINAL", "The palette, where akashic lives")}
<p>akashic is a command, so its first screen is a terminal. The three outputs are in the form akashic prints today,
which has no colour yet; this is how the palette applies to it.</p>
<div class="term" style="margin-top:28px">{terminal()}</div>
<div class="grid c2 top">
<div>
<ul>
<li><b>A page's path is star and heavy</b>: what you open next.</li>
<li><b>Dusk is the word <code>validated</code></b>, and nothing else: a reader finds what can be trusted at a
glance.</li>
<li><b>A title, a matched line and <code>draft</code> are part</b>; a summary, a line number and a count are
quiet.</li>
<li><b>Never set the background.</b> Night is the brand's ground, but a terminal's ground is its owner's.</li>
<li>No colour when the output is not a terminal, with <code>--json</code>, or when <code>NO_COLOR</code> is set.</li>
</ul>
</div>
<div>
<table style="margin-top:0"><tr><th>Token</th><th>Truecolor</th><th>256 colours</th><th>16 colours</th></tr>{ansi_rows()}</table>
</div>
</div>
</section>

<section>
{sec(7, "MOTION", "The pages, the relations, then the star")}
<p>One order, everywhere: <b>what is written first, what is checked after</b>. Pages come in, relations write on
between them, and only when the lines have landed does the star come out. Only the star pops; everything else
arrives without a bounce.</p>
<div class="strip">
<img src="{film}/stills/f_00026.png"><img src="{film}/stills/f_00046.png">
<img src="{film}/stills/f_00084.png"><img src="{film}/stills/f_00134.png">
</div>
<p class="cap" style="margin-top:10px">The logo film, 4.5 s: the pages come in, the relations write on, the star comes
out where they point, the mark goes to its place while the name is typed, and the sentence comes in word by word. On
<b>learned</b> the star pulses once.</p>
<div class="grid" style="grid-template-columns: 1fr 1.25fr; gap: 48px;">
<div>
<video src="{film}/akashic-logo.mp4" poster="{film}/stills/f_00134.png" autoplay muted playsinline style="cursor:pointer" onclick="this.currentTime = 0; this.play()"></video>
<p class="cap" style="margin-top:10px"><code>motion/akashic-logo/akashic-logo.mp4</code>, <code>.gif</code>, and the Lottie
<code>akashic-logo.json</code> (<code>-transparent.json</code> has no ground). Open <code>motion/akashic-logo/preview.html</code>
to play the Lottie. Click either to play it again.</p>
<div class="demo play" style="margin-top:20px" onclick="this.classList.remove('play'); void this.offsetWidth; this.classList.add('play')">{demo_svg()}</div>
<p class="cap" style="margin-top:10px">The same three moves in CSS, with the tokens: click to play it again.</p>
</div>
<div>
<table><tr><th>Move</th><th>Lasts</th><th>Ease</th><th>Used for</th></tr>{motion_rows()}</table>
<ul style="margin-top:18px">
<li><b>in-out</b> is <code>{MOTION["ease"]["in-out"]}</code>; <b>out</b> is <code>{MOTION["ease"]["out"]}</code>.</li>
<li>Repeats are staggered, never together: pages and letters 100 ms apart, words 167 ms.</li>
<li>A line never writes on before the page it starts from is there.</li>
<li>Nothing loops. A motion plays once and stops on the logo.</li>
<li>With <code>prefers-reduced-motion</code>, show the last frame.</li>
</ul></div>
</div>
</section>

<footer class="quiet">Files: <code>logo/akashic/</code> (svg, png, favicon, icons, fonts; <code>logo.png</code> is the
lockup with the sentence; <code>tokens.css</code> and <code>tokens.json</code> are what this page is made of),
<code>motion/akashic-logo/</code> (the film). Rebuild: <code>logo/akashic/src/build.py</code>,
<code>motion/akashic-logo/src/build.py</code>, <code>logo/akashic/src/chart.py</code>.</footer>
</html>
"""


def main():
    write_tokens()
    out = ROOT / "index.html"
    out.write_text(page())
    from playwright.sync_api import sync_playwright
    with sync_playwright() as p:
        browser = p.chromium.launch(channel="chrome")
        pg = browser.new_page(viewport={"width": 1408, "height": 900}, device_scale_factor=1.5)
        pg.goto(out.as_uri())
        pg.wait_for_timeout(2500)                      # the fonts, and the demo's three moves
        pg.evaluate("""() => new Promise(done => { const v = document.querySelector('video'); v.pause();
            v.onseeked = () => done(); v.currentTime = 4.4; setTimeout(done, 2000); })""")   # the film's last frame
        pg.wait_for_timeout(300)
        pg.screenshot(path=ROOT / "chart.png", full_page=True)
        browser.close()
    print("index.html, tokens.css, tokens.json and chart.png")


if __name__ == "__main__":
    main()
