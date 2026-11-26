# Using this knowledge base

This folder is a knowledge base managed by the `akashic` CLI. Read it and add
to it through the CLI; never edit, move or delete files here yourself.

Run the commands inside this folder, or from anywhere with `--kb <folder>` or
`AKASHIC_KB=<folder>`.

## Reading

| You want | Run | Cost |
|---|---|---|
| Pages on a topic | `akashic search <words>` | none, instant |
| An answer | `akashic ask "<question>"` | one Claude run, a few seconds |

- Start with `search` when you know the terms. It prints each page's path,
  title, state and summary, and the matching lines with their line numbers.
  Then read the pages you need at `wiki/<slug>.md`; paths are relative to this
  folder. `index.md` lists every page.
- Use `ask` when the answer is spread over several pages or you do not know
  the terms. It prints the answer and the pages it rests on.
- If `search` finds nothing, try other words or `ask` before concluding the
  knowledge is missing.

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
- When `ask` shows the knowledge base lacks something and you find it
  elsewhere, ingest it.
- `akashic verify` checks draft pages against their sources; `--fix` also
  corrects the claims it flags.
- `akashic lint` checks the structure without calling Claude.

`ingest` and `verify` refuse to run when the folder has uncommitted changes,
and commit their own work.

## Exit codes

- `0`: success.
- `1`: a negative result. `search` matched nothing, `ask` found that the
  knowledge base does not answer the question, `lint` found errors, or
  `verify` flagged a page.
- `2`: the command failed. The reason is on stderr.

`search`, `ask`, `lint` and `verify` take `--json`.
