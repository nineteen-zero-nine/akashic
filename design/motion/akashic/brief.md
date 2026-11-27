# Nothing learned is lost — akashic — brief

Not yet approved. Every choice below is a proposal, written on 2026-11-27 for the user to change or accept. No picture is built, and no voice, effect or music is generated, before the brief is approved.

## Purpose

- **Audience:** developers who work with coding agents, Claude Code first. They know what an agent, a session and a command line are. They do not know the tool.
- **Language (proposal):** English, as the tool's own guide.
- **Use:** the explainer at the top of the README and for sharing, with sound (MP4 with English subtitles).
- **Length (proposal):** about 72 s at 25 fps, the end card included.
- **The one thing to remember:** akashic keeps what agents learn, each claim tied to its source and checked against it, so the next agent can find it and knows how far to trust it.

## Source

`templates/GUIDE.md`, `templates/SCHEMA.md`, `akashic --help`, and the outputs the tests expect (`tests/cli.rs`). The words on screen are the tool's: *knowledge base*, *source*, *page*, *claim*, *draft*, *validated*, *archived*, *relation*, *loop*, and the commands `ingest`, `verify`, `map`, `search`, `ask`, `sync`. Everything the tool prints is set as the tool prints it.

## Clock

The voice-over (proposal). Voice: Sarah, as cast for `motion/sibel-engine` in hoshi (`voice.md`): copy that file, same settings (`eleven_v4`, stability 0.50, similarity 0.75, `en`). Delivery: calm, precise, short sentences, no hype; a short fall on « is gone » in line 1, and line 9 slower than the rest. Four takes a line; the user picks each.

Spoken forms that differ from the script (proposal, to check in the auditions): « akashic » is said « a-KA-shic », stress on the second syllable; « git » as the word.

## Thread

The thing that was learned. It is on screen for the whole film and changes shape instead of cutting, through the signs of the graphic chart (`logo/akashic/index.html`, section 05):

- It is a **line of text** in a session, and it fades with the session (scene 1).
- It comes back and folds into a **square**: a source (scene 2).
- A **dot** comes out of the square: a page. The dot opens into the page's claims and closes again (scene 3).
- The dot becomes the **star**: the page is validated (scene 4). This is the only pop in the film.
- Other dots come in around it; one becomes a **ring**, and none leaves (scene 5).
- **Lines** write on between the dots, and three of them close a loop (scene 6).
- Two points of the sky **light** when someone searches (scene 7).
- The sky is one of several, and it is **copied** to a second machine (scene 8).
- Our sky comes down to four pages, three relations and the star: the constellation of the logo (scene 9).

The example knowledge base, the same in every scene. It is made up for the film, in the shape of the tool's output; the pages and the loop are those of the tool's own tests:

| Thing | In the film |
|---|---|
| What was learned | `Each incident added a check to the review gate.` |
| The source | `raw/postmortem-4e1f7a92.md`, id `postmortem-4e1f7a92` |
| The page the film follows | `wiki/review-gate.md` — Review gate |
| Its claims | `Each incident added a check to the review gate [src:postmortem-4e1f7a92].` and `Reviews wait two days [src:postmortem-4e1f7a92].` |
| The other pages | `incidents`, `deploy-frequency`, `reviewers` (drafts), `old-gate` (archived) |
| The conflict | `Reviews wait two days [src:postmortem-4e1f7a92].` against `Reviews wait five days [src:retro-9c0b3d17].`, the second marked newer |
| The loop | `balancing, with a delay, partly inferred: deploy-frequency → incidents → review-gate → deploy-frequency` |
| The question | `akashic ask "why did deploys slow down?"` |
| The knowledge bases | `delivery` (ours), `infra`, `product` |

## Script

English, word for word. About 2.4 words a second (Sarah's pace in `sibel-engine`); the targets move once the takes are picked.

| # | Scene | Target (s) | Line | Picture |
|---|---|---|---|---|
| 1 | Lost | 0 | « An agent learns something in a session. The session ends, and what it learned is gone. » | A session writes on, line by line, in quiet: a prompt, `Read`, `Bash`, their results. On « learns », one line writes on in star: `Each incident added a check to the review gate.` On « ends », the session's lines fade from the top. On « gone », the star line fades last. Night, and nothing on it. |
| 2 | Captured | 8 | « akashic keeps it. Every source is captured once, and never changed. » | On « akashic », `$ akashic ingest postmortem.md` types on. On « keeps », the line comes back where it was. On « captured », it folds into a square, and `raw/postmortem-4e1f7a92.md` writes on under it. On « never changed », its hash writes on beside it, `sha256 4e1f7a92…`, with a tick. |
| 3 | Pages | 14.5 | « From it, an agent writes pages: one concept each, and every claim cites its source. » | On « pages », two dots come out of the square, one after the other, with their names: `review-gate`, `incidents`. The camera pushes on the first. On « one concept », the dot opens into its page: the title `Review gate`, `state: draft`, and two claims that write on. On « cites », the two `[src:postmortem-4e1f7a92]` at the ends of the claims light, and a thin line joins each to the square. |
| 4 | Checked | 22.5 | « Then akashic verify checks each claim against the source it cites. A page that holds is validated. » | On « verify », `$ akashic verify` types on above the page. On « each claim », the first claim and the source's line that says it are bracketed together, and a tick lands; then the second. On « validated », `state: draft` becomes `state: validated`, the page closes to its dot, and the dot becomes the star: the pop. `validated  wiki/review-gate.md (2 claims)` writes on, its first word in dusk. |
| 5 | Kept | 31 | « Nothing is deleted. An old page is archived, and two claims that disagree are kept side by side. » | Pull back: the star, the square under it, and the sky around. On « Nothing », three more dots come in: `incidents`, `deploy-frequency`, `reviewers`, and a fourth, `old-gate`. On « archived », `old-gate` becomes a ring, in quiet, and stays where it is. On « disagree », a card opens beside the star, headed `## Conflicts`, and two claims write on, one under the other: two days, five days, each with its own source; `newer` writes on beside the second. |
| 6 | Relations | 39.5 | « Pages also say how they affect each other. akashic map follows those relations, and finds the loops. » | The card closes. On « affect », lines write on between the pages, each from a page that is there, each with its kind: `causes`, `causes`, `needed by`, and one dashed, `delays`. On « map », `$ akashic map` types on. On « loops », the three lines of the triangle light one after the other, round once, and the loop's line writes on under the picture as the tool prints it. |
| 7 | Read | 48 | « The next agent searches it, or asks a question, and gets the answer with the pages it rests on. » | The relations go quiet. On « searches », `$ akashic search review` types on, two points of the sky light, and their rows write on: `wiki/review-gate.md — Review gate (validated)`, the state in dusk, then `wiki/reviewers.md — Reviewers (draft)`. On « asks », the rows give way to `$ akashic ask "why did deploys slow down?"`. On « the answer », it writes on: `Each incident added a check to the review gate, and reviews queue up.` On « rests on », under it: `Pages:`, `wiki/review-gate.md (validated)`, `wiki/incidents.md (draft, not verified)`. |
| 8 | Shared | 57 | « One knowledge base for each domain, kept in git, and shared between machines. » | Pull back further: our sky is one of three, each with its name under it: `delivery`, `infra`, `product`. On « git », `$ akashic sync` types on, and `pulled 2 commit(s), pushed 1 commit(s)` writes on. On « shared », a second frame writes on to the right, and the `delivery` sky writes on inside it, page by page: the same sky, on another machine. |
| 9 | Name | 63.5 | « akashic. Nothing learned is lost. » | The other skies and the frame fade. Ours comes down to four pages and the star, and its lines to three: the constellation. It moves to its place in the lockup. On « akashic », the name is typed beside it. The sentence comes in under the name word by word, as it is said; on « learned », the star pulses once. The last frame is `logo/akashic/svg/lockup-tagline.svg`. |
| 10 | Signature | 68.5 | (no voice) | The 19h09 end card, as `motion/sibel-engine` (proposal). It holds to the end (72 s). |

Simplifications, each to be accepted by the user:

- Line 2: `ingest` captures the source and writes the pages in one command, which is one Claude run and costs. The film shows the capture in scene 2 and the pages in scene 3.
- Line 3: an ingest can also change pages that exist. A new page is a draft.
- Line 4: `verify` is one more Claude run. A page with a claim the source does not support is `flagged` and stays a draft; `verify --fix` corrects it. The film shows a page that holds.
- Line 5: a page is archived by setting its state, by the agent that writes; akashic has no command for it. The conflict's two figures are made up.
- Line 6: there are five kinds of relation (`causes`, `depends-on`, `reinforces`, `balances`, `delays`); the film shows three. `depends-on` is drawn as « needed by », as `akashic map --mermaid` draws it. `map` and `search` do not call Claude; the film does not say so.
- Line 7: `ask` is one Claude run. When the knowledge base does not answer, it says so and exits with 1. The film shows a question it answers.
- Line 8: `sync` needs a git remote. A page changed on both sides goes back to draft. The film shows neither.
- Scene 9: the film's sky has five pages and a square; the logo has four pages and a star. The pages move to the logo's places, and the fifth and the square fade.

Motion vocabulary: that of the graphic chart (`logo/akashic/index.html`, section 07). A grow for a page, a write-on for a relation and for every stroke, a move with no overshoot, type letter by letter for a command, a fade for all other text, a pulse for a highlight. One pop in the whole film: the star, in scene 4. A line never writes on before the page it starts from is there. Nothing loops.

## Frame

1920 × 1080, 25 fps. Safe margin 96 px. Smallest type 28 px.

## Palette (proposal)

19h09's night, dusk and star, and the tones the logo derives from them (`logo/akashic/src/build.py`, `logo/akashic/tokens.json`).

| Role | Colour | Used for |
|---|---|---|
| Ground | night `#0D1226` | background |
| Card | `#141A33` | the open page, the `## Conflicts` card, the second machine's frame |
| What is written | star `#FFF1DC` | pages, relations, commands, the thing learned, the name |
| What was checked | dusk `#FF8A3D` | the star, the word `validated`, the ticks of scene 4. Nothing else. |
| Second in line | part `#B6AEA5` | a title, a claim's text, `draft`, a relation's kind |
| Quiet | quiet `#777476` | the session of scene 1, sources, the archived page, counts, the sentence |

Flat. No gradient, shadow, glow, blur or 3D. A sign reads by its shape and its name, never by its colour alone.

## Type

JetBrains Mono (the kit's default): 800 for the name, a page's path and a command; 400 for the rest.

## Sound (proposal)

- Effects: generated for this film, soft, dry and low, as one set. A soft tick for each page that comes in and each row that writes on; a short key click for a typed command, one a command and not one a letter; a low fold when the line becomes a square; a light pop for the star, in scene 4 and nowhere else; a short whoosh for each camera move.
- Music map: almost nothing under 1, one held note that stops on « gone »; a slow pulse starts on « keeps » (mark `keeps`); it gains a layer in 3 and rises to the star (mark `validated`), the film's first peak; it holds steady through 5 and 6 and marks the loop closing (mark `loop`); it thins under 7, where there is the most to read; it comes back whole in 8; it peaks as the constellation forms (mark `mark`) and resolves on one clean chord on « lost »; the chord holds under the 19h09 card.
- Mix: music 15 to 18 dB under the voice.

## Deliverables (proposal)

- `akashic.mp4` with the mix, `akashic.en.srt`.
- `akashic.json` (Lottie), `preview.html`, `akashic.comp`, `cues.json`.
- No GIF: 72 s is too heavy for one. The 4.5 s logo film (`motion/akashic-logo`) is the GIF.

## Cost

The voice (9 lines × 4 takes), five effects and the music are generated with ElevenLabs on the user's credits, once each. The picture costs nothing, and is built and reviewed before anything is generated.

## To decide before the build

1. The mark: direction 1 of `logo/akashic/explore/sheet.png`, the constellation, was built. The film's last scene and its signs follow it.
2. The sentence: « nothing learned is lost ». It is the film's last line and its title.
3. The voice: Sarah, as in the other 19h09 explainers, or a new casting.
4. The end card: the 19h09 signature after the akashic logo, or the akashic logo alone (the film then ends at 68.5 s).
5. Where the work lives: it was written in `Akashic/design/`, since this session could not write in hoshi. Its layout is hoshi's (`logo/akashic`, `motion/akashic-logo`, `motion/akashic`), so it moves there as it is.
