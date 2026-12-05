# Using this knowledge base

This folder is a knowledge base managed by the `akashic` CLI. Read it and add
to it through the CLI; never edit, move or delete files here yourself.

Run the commands inside this folder, or from anywhere with `--kb <name or
folder>` or `AKASHIC_KB=<name or folder>`. `akashic kb list` shows the named
knowledge bases on this machine. Each one covers its own domain.

## Reading

| You want | Run | Cost |
|---|---|---|
| Pages on a topic | `akashic search <words>` | none, instant |
| An answer | `akashic ask "<question>"` | one Claude run, a few seconds |
| What affects what, and feedback loops | `akashic map` | none, instant |
| One page's causes and effects | `akashic map <page>` | none, instant |

- Start with `search` when you know the terms. It prints each page's path,
  title, state and summary, and the matching lines with their line numbers.
  Read the pages you need at those paths. `index.md` lists every page.
- To search several knowledge bases, repeat `--kb` or pass `--all-kbs`; each
  result then names its knowledge base. Other commands work on one.
- Sources carry tags, such as `project:water-drop`, and a page carries the
  tags of its sources. `--tag <tag>` keeps `search`, `ask` and `map` to the
  pages that carry it; repeat it to require several.
- Use `ask` when the answer is spread over several pages or you do not know
  the terms. It prints the answer and the pages it rests on.
- If `search` finds nothing, try other words or `ask` before concluding the
  knowledge is missing.
- `search` and `ask` record the pages they return. Pages they keep missing
  lose strength and are forgotten: deleted after an `ingest`, or by `akashic
  forget`. `akashic forget --dry-run` shows each page's strength.

## How far to trust a page

- `validated`: every claim was checked against the source it cites.
- `draft`: not checked yet. Usable, but say so when you rely on it.
- `archived`: kept for history. Hidden from `search` without `--archived`.
- `[src:<id>]` cites a source captured in `raw/` and listed in `sources.json`.
- A sentence starting with "Inference:" is the author's reasoning, not a
  statement from a source.
- A `## Conflicts` section holds claims that contradict each other. Report
  both and say which is newer.

## Adding knowledge

- `akashic ingest <file | URL | ->` captures a source and has Claude fold it
  into the wiki. To record something you learned:
  `echo "what you learned" | akashic ingest - --title "short name"`.
- `--tag <tag>` on `ingest` tags the source, even one captured before.
  `akashic tag <source-id>... --tag <tag>` tags captured sources; `--remove`
  takes the tags off. A tag is lowercase letters, digits and hyphens,
  optionally after one `key:`.
- When `ask` shows the knowledge base lacks something and you find it
  elsewhere, ingest it into the knowledge base whose domain it belongs to.
- `akashic verify` checks draft pages against their sources; `--fix` also
  corrects the claims it flags.
- `akashic lint` checks the structure without calling Claude.
- `akashic sync` pulls from the knowledge base's git remote, merges and
  pushes. Run it before adding knowledge on a machine that may be behind, and
  after adding it.

`ingest`, `verify`, `tag` and `forget` refuse to run when the folder has
uncommitted changes, and commit their own work.

## Exit codes

- `0`: success.
- `1`: a negative result. `search` matched nothing, `map` found no relations,
  `ask` found that the knowledge base does not answer the question, `lint`
  found errors, or `verify` flagged a page.
- `2`: the command failed. The reason is on stderr.

`search`, `ask`, `map`, `lint`, `verify` and `forget` take `--json`.
