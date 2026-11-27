# akashic logo animation — brief

## Purpose

- **Audience:** people who meet akashic for the first time: the top of the README, a talk, the end card of a video.
- **Length:** 4.5 s at 30 fps (135 frames). It plays one time and stops on the final logo.
- **The one thing to remember:** what is learned is written down, joined to the rest, and kept.

## Clock

None. Times are in seconds (`sec()`). The film has no sound. A Lottie file does not carry sound.

## Thread

The page, drawn as a point. Four pages come in; the relations between them write on, and they all point to one place; the thing that was learned comes out there, as a star. The last frame is exactly `logo/akashic/svg/lockup-tagline.svg`, centred.

## Script (picture only)

| Time (s) | Motion |
|---|---|
| 0.00 – 0.20 | Night. |
| 0.20 – 0.57 | The four pages come in at the centre of the frame, one every 3 frames, from the left: each grows from nothing to its size, with no overshoot. |
| 0.60 – 1.15 | The relations write on. The left one goes up from its page, the right one starts 3 frames later; then the one between them: the loop closes. |
| 1.22 – 1.75 | The star comes out where the two lines point: it grows from nothing, turns a quarter turn, passes its size by 12 % and settles. It is the only pop in the film. |
| 1.80 – 2.50 | The mark moves left from the centre of the frame to its place in the lockup. Ease in-out, no overshoot. |
| 2.40 – 3.10 | The name is typed: `akashic`, one letter every 3 frames, as in a terminal. The first letter comes 3 frames before the mark stops, so the mark never passes over the type. |
| 3.30 – 4.07 | The sentence comes in under the name, one word every 5 frames: "nothing", "learned", "is", "lost". |
| 3.47 | On "learned" the star pulses once, 14 % larger and back: the word and the star are the same thing. |
| 4.07 – 4.50 | Hold on the final lockup. |

Motion vocabulary: a write-on for the lines, a grow for the pages, one pop for the star, a short fade for type. Nothing bounces but the star.

## Palette

| Role | Colour | Used for |
|---|---|---|
| Ground | night `#0D1226` | background |
| What is written, the name | star `#FFF1DC` | the pages, the relations, `akashic` |
| The thing learned | dusk `#FF8A3D` | the star only |
| The sentence | quiet `#777476` | "nothing learned is lost" |

Flat. No gradient, shadow, glow, blur or 3D.

## Type

JetBrains Mono from the kit, set from its outlines: ExtraBold for the name, Regular for the sentence, sized and placed by `logo/akashic/src/build.py`.

## Deliverables

- `akashic-logo.json`: the Lottie, 1920 × 1080, 30 fps.
- `akashic-logo-transparent.json`: the same Lottie without the night ground, for a dark page.
- `akashic-logo.mp4` and `akashic-logo.gif`: the same animation, silent.
- `preview.html`: plays the Lottie in a browser.
- `akashic-logo.comp`: the Fusion composition, editable in Resolve.

Not yet approved: written and built in one pass on 2026-11-27, for review. Picture checked on stills (`stills/`): frames 12, 26, 40, 46, 64, 84, 106 and 134.
