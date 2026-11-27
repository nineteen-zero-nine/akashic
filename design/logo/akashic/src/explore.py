"""Six directions for the akashic mark, on one sheet.

Each mark is drawn in a 512 box on a night tile, and shown again at 32px,
the size of a browser tab. The first one is the mark that was built.

    uv run --with fonttools python explore.py   # writes ../explore/*.svg and ../explore/sheet.png
"""

import math
import subprocess
from pathlib import Path

from build import CHROME, PALETTE, mark, sparkle

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "explore"
P = PALETTE
TILE = P["tile"]        # a step above night, so a tile shows on the sheet


def line(pts, col, w, close=False):
    d = "M" + " L".join(f"{x:.1f},{y:.1f}" for x, y in pts) + ("Z" if close else "")
    return (f'<path d="{d}" fill="none" stroke="{col}" stroke-width="{w}" stroke-linecap="round" '
            f'stroke-linejoin="round"/>')


def star(x, y, s):
    return f'<path d="{sparkle(x, y, s)}" fill="{P["dusk"]}"/>'


def constellation():
    """The constellation: pages are its points and relations the lines between them. They draw an A, the
    triangle under the star is a loop, and the star is the thing that was learned and checked."""
    return mark()


def citation():
    """The citation: every claim ends with its source, between brackets. What stands between them is what can
    be trusted."""
    left = line([(176, 104), (104, 104), (104, 408), (176, 408)], P["star"], 40)
    right = line([(336, 104), (408, 104), (408, 408), (336, 408)], P["star"], 40)
    return left + right + star(256, 256, 104)


def page():
    """The page: one concept, written as claims. One of them has been checked against its source: that line ends
    on the star."""
    sheet = line([(132, 76), (316, 76), (392, 152), (392, 436), (132, 436)], P["star"], 34, close=True)
    rows = "".join(line([(196, y), (x, y)], P["star"], 30) for y, x in ((208, 328), (360, 300)))
    return sheet + rows + line([(196, 284), (236, 284)], P["star"], 30) + star(300, 284, 56)


def loop():
    """The loop: one page causes another, which reinforces the first. `akashic map` finds the circles that the
    pages draw without saying so."""
    r, n = 150, 3
    at = lambda a: (256 + r * math.cos(math.radians(a)), 268 + r * math.sin(math.radians(a)))  # noqa: E731
    out = ""
    for i in range(n):
        a0, a1 = -90 + i * 120 + 34, -90 + (i + 1) * 120 - 30
        (x0, y0), (x1, y1) = at(a0), at(a1)
        out += (f'<path d="M{x0:.1f},{y0:.1f} A{r},{r} 0 0 1 {x1:.1f},{y1:.1f}" fill="none" stroke="{P["star"]}" '
                f'stroke-width="30" stroke-linecap="round"/>')
    (ax, ay), (bx, by), (cx, cy) = at(-90), at(30), at(150)
    return (out + f'<circle cx="{bx:.1f}" cy="{by:.1f}" r="46" fill="{P["star"]}"/>'
            f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="46" fill="{P["star"]}"/>' + star(ax, ay, 84))


def strata():
    """The strata: the sources at the bottom, never changed; the pages written from them; and on top what was
    checked. Nothing is taken out, so the record only grows."""
    def layer(y, col, half=176, rise=78):
        pts = [(256, y - rise), (256 + half, y), (256, y + rise), (256 - half, y)]
        d = "M" + " L".join(f"{x},{py}" for x, py in pts) + "Z"
        return f'<path d="{d}" fill="{col}" stroke="{col}" stroke-width="24" stroke-linejoin="round"/>'
    return layer(366, P["quiet"]) + layer(262, P["star"]) + layer(158, P["dusk"])


def sky():
    """The sky: akasha is the sky, and every page is a point in it. One of them is the answer to what you
    asked."""
    out = ""
    for row in range(3):
        for col in range(3):
            x, y = 120 + col * 136, 120 + row * 136
            out += star(x, y, 62) if (row, col) == (0, 2) else f'<circle cx="{x}" cy="{y}" r="34" fill="{P["star"]}"/>'
    return out


MARKS = [
    ("constellation", "The constellation", constellation),
    ("citation", "The citation", citation),
    ("page", "The page", page),
    ("loop", "The loop", loop),
    ("strata", "The strata", strata),
    ("sky", "The sky", sky),
]


def tile(body):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512">'
            f'<rect width="512" height="512" rx="112" fill="{TILE}"/>{body}</svg>')


def main():
    OUT.mkdir(exist_ok=True)
    cells = []
    for n, (name, title, fn) in enumerate(MARKS, 1):
        f = OUT / f"{n}-{name}.svg"
        f.write_text(tile(fn()) + "\n")
        why = " ".join(fn.__doc__.split(":", 1)[1].split())
        why = why[0].upper() + why[1:]
        cells.append(f"""<figure>
  <img class="big" src="{f.name}"><div class="row"><img class="fav" src="{f.name}"><b>{n}. {title}</b></div>
  <figcaption>{why}</figcaption></figure>""")
    (OUT / "sheet.html").write_text(f"""<!doctype html><meta charset="utf-8">
<style>
body {{ margin: 0; padding: 36px; background: {P["night"]}; color: {P["star"]};
  font: 15px/1.4 -apple-system, system-ui, sans-serif; display: grid;
  grid-template-columns: repeat(3, 340px); gap: 36px 40px; }}
figure {{ margin: 0; }}
.big {{ width: 340px; height: 340px; display: block; }}
.row {{ display: flex; align-items: center; gap: 12px; margin: 14px 0 6px; font-size: 17px; }}
.fav {{ width: 32px; height: 32px; }}
figcaption {{ color: {P["quiet"]}; }}
</style>
{"".join(cells)}
""")
    subprocess.run([CHROME, "--headless", "--disable-gpu", "--hide-scrollbars", "--force-device-scale-factor=2",
                    "--window-size=1172,1060", f"--screenshot={OUT / 'sheet.png'}", (OUT / "sheet.html").as_uri()],
                   check=True, capture_output=True)


if __name__ == "__main__":
    main()
