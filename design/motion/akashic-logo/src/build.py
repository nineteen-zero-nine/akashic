"""The akashic logo animation: pages, the relations between them, and the thing that was learned.

Four and a half seconds, silent, played once. Four pages come in at the centre of the frame, one after the other;
the relations write on between them and point to one place; the star comes out there. The mark moves to its place
in the lockup while the name is typed, and the sentence comes in under it word by word. On "learned" the star pulses
once. The last frame is the lockup of logo/akashic, measured by the same code: the pages, the lines, the star, the
type and their places come from logo/akashic/src/build.py.

Clock: none. Times are in seconds (sec). See ../brief.md.

    uv run --with fonttools python build.py
    # writes ../<film>.comp, ../<film>.json, ../<film>-transparent.json, ../cues.json, ../preview.html
"""

import importlib.util
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve()
KIT = ".claude/skills/motion-film/kit"
# the repo that holds the kit; a copy of this film outside it reads the kit in hoshi
REPO = next((p for p in HERE.parents if (p / KIT).exists()), Path.home() / "vvonkledge" / "hoshi")
sys.path.insert(0, str(REPO / KIT))

import film  # noqa: E402
from kit import BOLD, H, NAME, REGULAR, ROOT, W, Group, fade, pop, ramp, sec, seq, write  # noqa: E402

# the logo's own measurements, from its build script
LOGO_SRC = next(p / "logo/akashic/src/build.py" for p in HERE.parents if (p / "logo/akashic/src/build.py").exists())
_spec = importlib.util.spec_from_file_location("akashic_logo", LOGO_SRC)
LOGO = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(LOGO)

P = LOGO.PALETTE

# ---------------------------------------------------------------- clock (s)

T_PAGES = sec(0.2)                    # the first page
PAGE = 3                              # frames between two pages
T_LEFT = (sec(0.6), sec(1.05))        # the left relation writes on, from its page up
T_RIGHT = (sec(0.7), sec(1.15))       # the right one
T_BAR = (sec(0.85), sec(1.15))        # the one between them: the loop closes
T_STAR = sec(1.15) + 2                # the star comes out, two frames after the lines land
T_MOVE = (sec(1.8), sec(2.5))         # the mark moves to its lockup place
T_NAME = T_MOVE[1] - 3                # the first letter, once the mark has cleared its place
KEY = 3                               # frames between two typed letters
T_SENTENCE = sec(3.3)                 # the first word of the sentence
WORD = 5                              # frames between two words
END = sec(4.5) - 1                    # 135 frames: 0 to 134

# ---------------------------------------------------------------- layout: the logo's lockup, centred

L = LOGO.lockup_layout(pad=0, tagline=True)
m = film.LOCKUP_W / L["w"]                            # frame px per lockup px
left, top = round((W - L["w"] * m) / 2), round((H - L["h"] * m) / 2)
s = L["s"] * m                                        # frame px per mark unit
k = L["k"] * m                                        # frame px per font unit


def mk(x, y):
    """A point of the mark's 512 box, in the frame."""
    return left + L["mark_x"] * m + x * s, top + L["mark_y"] * m + y * s


name_x, base = left + L["name_x"] * m, top + L["base"] * m
box = LOGO.MARK_BOX
shift = W / 2 - (mk(box[0], 0)[0] + mk(box[2], 0)[0]) / 2      # the mark is drawn at the centre of the frame first
move = {"XOffset": ramp(*T_MOVE, shift, 0.0, "inout")}
shots = []

# ---------------------------------------------------------------- 1. the relations write on, under the pages

(foot_l, top_l), (top_r, foot_r), (bar_l, bar_r) = LOGO.lines()
rel = Group("Relations")
for (a, b), t in (((foot_l, top_l), T_LEFT), ((foot_r, top_r), T_RIGHT), ((bar_l, bar_r), T_BAR)):
    rel.path([mk(*a), mk(*b)], LOGO.LINE_W * s, P["star"], write=ramp(*t, 0.0, 1.0, "inout"))
shots.append(rel.done(move=move))

# ---------------------------------------------------------------- 2. the pages come in, one after the other

for i, (x, y) in enumerate(LOGO.dots()):
    t = T_PAGES + i * PAGE
    g = Group(f"Page{i + 1}", fade(t, 2))
    g.dot(*mk(x, y), 2 * LOGO.DOT_R * s, P["star"])
    shots.append(g.done(scale=ramp(t, t + 8, 0.0, 1.0, "out"), move=move, pivot=mk(x, y)))

# ---------------------------------------------------------------- 3. the star comes out where the lines point

T_LEARNED = T_SENTENCE + WORD         # the frame "learned" comes in on
apex = LOGO.APEX
pts = LOGO.sparkle_points(*apex, LOGO.STAR_R)
star_pts = []
for i, (tip, _) in enumerate(pts):
    # each side is a quadratic curve: as a cubic, both handles go two thirds of the way to its control point
    q_in, q_out = pts[i - 1][1], pts[i][1]
    x, y = mk(*tip)
    (ix, iy), (ox, oy) = mk(*q_in), mk(*q_out)
    star_pts.append((x, y, ((ix - x) * 2 / 3, (iy - y) * 2 / 3), ((ox - x) * 2 / 3, (oy - y) * 2 / 3)))
star = Group("Star", fade(T_STAR, 3))
star.poly(star_pts, P["dusk"])
grow = seq(pop(T_STAR, start=0.0, over=1.12, dur=9, settle=7),
           [(T_LEARNED, 1.0, "inout"), (T_LEARNED + 5, 1.14, "inout"), (T_LEARNED + 14, 1.0, "linear")])
shots.append(star.done(scale=grow, spin=ramp(T_STAR, T_STAR + 12, -90.0, 0.0, "out"),
                       move=move, pivot=mk(*apex)))

# ---------------------------------------------------------------- 4. the name is typed

size = 1000 * k                       # the kit sets type in px to the em
for i, ch in enumerate(LOGO.NAME):
    g = Group(f"Key{i + 1}", fade(T_NAME + i * KEY, 3))
    g.text(ch, name_x + i * (LOGO.ADVANCE + LOGO.TRACK) * k, base, size, P["star"], BOLD)
    shots.append(g.done())

# ---------------------------------------------------------------- 5. the sentence, word by word

fit, sx, sbase = LOGO.sentence_fit()
words = LOGO.TAGLINE.split(" ")
line = Group("Sentence")
line.words(LOGO.TAGLINE, name_x + sx * k, base + sbase * k, size * fit, P["quiet"], REGULAR,
           times=[T_SENTENCE + n * WORD for n in range(len(words))], dur=8)
shots.append(line.done())

# ---------------------------------------------------------------- comp


def transparent():
    """The same Lottie without its ground: the solid layer the kit lays under the shapes."""
    anim = json.loads((ROOT / f"{NAME}.json").read_text())
    solid = [layer for layer in anim["layers"] if layer.get("ty") == 1]
    assert len(solid) == 1, f"expected one solid ground layer, found {len(solid)}"
    anim["layers"].remove(solid[0])
    (ROOT / f"{NAME}-transparent.json").write_text(json.dumps(anim, separators=(",", ":")))
    print(f"{NAME}-transparent.json")


def main():
    write(shots, END, marks={"pages": T_PAGES, "loop": T_BAR[1], "star": T_STAR, "placed": T_MOVE[1],
                             "learned": T_LEARNED})
    transparent()


if __name__ == "__main__":
    main()
