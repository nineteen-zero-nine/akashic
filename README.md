<h1 align="center">
  <img src="assets/akashic-logo.gif" alt="akashic: nothing learned is lost" width="720">
</h1>

A coding agent learns something in a session, and it is gone when the session
ends. akashic keeps it, in a knowledge base: a folder of pages that an agent
writes from the sources you give it.

- Every claim cites the source it came from.
- `akashic verify` checks each claim against that source.
- The next agent searches the pages, and knows how far to trust each one.

## Install

You need:

- [Rust](https://rustup.rs), to build it
- `git`: a knowledge base is a git repository
- [Claude Code](https://claude.com/claude-code), as `claude` on your `PATH`:
  `ingest`, `verify` and `ask` each start one Claude run

```
git clone https://github.com/nineteen-zero-nine/akashic
cd akashic
cargo install --path .
```

With [just](https://just.systems), `just install` does the same and also
installs the [agent skill](#let-your-agent-use-it).

## First steps

**1. Create a knowledge base**, and give it a name you can use from any folder:

```
akashic init ~/kb/delivery --name delivery
```

**2. Add what you know.** Give it a file, a URL, or text. Claude reads the
source and writes the pages:

```
akashic ingest postmortem.md --kb delivery
akashic ingest https://example.com/retro --kb delivery
echo "We chose Postgres over SQLite: we need concurrent writers." | akashic ingest - --title "database choice" --kb delivery
```

**3. Check it.** New pages are drafts. `verify` checks each claim against the
source it cites, and marks the pages that hold as validated:

```
akashic verify --kb delivery
```

**4. Read it:**

| You want | Run |
|---|---|
| Pages on a topic | `akashic search review gate --kb delivery` |
| An answer, with the pages it rests on | `akashic ask "why did deploys slow down?" --kb delivery` |
| What affects what | `akashic map --kb delivery` |

Inside the knowledge base's folder, you can leave `--kb` out.

| Command | Cost |
|---|---|
| `search`, `map`, `lint`, `index`, `sync`, `forget` | none, instant |
| `ingest`, `verify`, `ask` | one Claude run each: a few seconds, a few cents |

## Let your agent use it

The knowledge base is made for agents. [`skills/akashic`](skills/akashic/SKILL.md)
teaches Claude Code to pick a knowledge base, look things up, weigh what it
finds, and offer to record what it learns. Copy it into `~/.claude/skills/`,
or into a project's `.claude/skills/`:

```
mkdir -p ~/.claude/skills && cp -R skills/akashic ~/.claude/skills/
```

Then ask as you would ask a colleague: "check the knowledge base for why we
dropped the old review gate", or "record this decision".

Any other agent can run `akashic guide`, which prints the usage guide. Each
knowledge base also carries it as `GUIDE.md`.

## How far to trust a page

| State | Means |
|---|---|
| `draft` | not checked yet: usable, but say so when you rely on it |
| `validated` | every claim was checked against the source it cites |
| `archived` | kept for history; `search` hides it without `--archived` |

In a page:

- `[src:id]` cites a source. Sources are captured once in `raw/` and never
  changed.
- A sentence that starts with "Inference:" is the writer's reasoning, not a
  source's statement.
- A `## Conflicts` section holds claims that contradict each other, side by
  side.

When `verify` flags a claim that its source does not support, the page stays
a draft; `akashic verify --fix` has Claude correct it and checks it again.
Only pages that nobody uses are deleted, as the next section explains.

## Unused pages are forgotten

A knowledge base fills up with pages nobody needs any more, and they crowd
`search`, `ask` and `index.md`. akashic deletes them on its own.

- Each page has a strength between 0 and 1. A new page starts at 1.
- A page is hit when `search` returns it, when `ask` cites it, or when an
  `ingest` changes it. A hit puts its strength back to 1.
- Every `search` and `ask` counts for the pages it covered, whether it found
  them or not: the pages that carry its `--tag`, archived pages included.
  Every `cycle` of them, a page's strength is multiplied by
  `1 − rate / (1 + hits)`, where `hits` counts all its hits so far. A page
  that was often useful fades slowly.
- A page whose strength falls below `threshold` is forgotten: its file is
  deleted, the links to it become plain text, the relations to it are
  dropped, and the change is committed.

With the defaults, a page that is never hit is forgotten after 80 searches and
questions that covered it, and a page hit 9 times after 900 without a hit.
Since only the searches that cover a page count, the pages of a project
nobody works on do not age while another project is searched with `--tag`.

`ingest` forgets after each run, in a commit of its own. You can also run it
yourself:

```
akashic forget --dry-run   every page's strength, and which ones would go
akashic forget             forget them now
```

The pages stay in the git history, and `log.md` names them. A page that linked
to them keeps its state: removing a link does not weaken its claims. Their
sources stay in `raw/`, so ingesting the same file again rebuilds them.

The settings go in `akashic.toml`:

```toml
[decay]
cycle = 20       # searches and questions per cycle
rate = 0.5       # strength that a page never hit loses each cycle
threshold = 0.1  # pages weaker than this are forgotten
```

Usage is recorded for each copy of a knowledge base, in
`.git/akashic/usage.sqlite`, which git does not track. `sync` does not carry
it, so searches made on another copy do not count here; only the deletions
travel, as ordinary commits.

## What affects what

A page can say how its subject affects another page's subject, one line per
relation under a `## Relations` heading. The agent writes these lines during
`ingest`:

```
## Relations

- causes [[review-gate]]: Each incident adds a check [src:postmortem-4e1f7a92].
- delays [[deploy-frequency]]: Inference: reviews queue up.
```

| Type | Means |
|---|---|
| `causes` | this page's subject brings the target about or increases it |
| `depends-on` | this page's subject needs the target to work or to exist |
| `reinforces` | more of this page's subject means more of the target |
| `balances` | this page's subject limits or counteracts the target |
| `delays` | this page's subject slows the target down or postpones it |

A relation is a claim like any other: it cites a source, or starts with
"Inference:".

`akashic map` follows the relations. It finds the feedback loops, says whether
each one reinforces or balances, and ranks the pages by how many others they
affect:

```
4 relation(s) between 4 page(s)

Loops, each arrow reading "affects":
  balancing, with a delay, partly inferred: deploy-frequency → incidents → review-gate → deploy-frequency

Most influence:
  wiki/reviewers.md — Reviewers: affects 3 page(s), 1 directly
  wiki/deploy-frequency.md — Deploy frequency: affects 2 page(s), 1 directly
  wiki/incidents.md — Incidents: affects 2 page(s), 1 directly
  wiki/review-gate.md — Review gate: affects 2 page(s), 1 directly
```

- `akashic map review-gate` shows one page: what it affects, what affects it,
  and the loops it is in.
- `akashic map --mermaid` prints the graph as a diagram, with an inferred
  relation dashed:

```mermaid
graph LR
    n0["Deploy frequency"]
    n1["Incidents"]
    n2["Review gate"]
    n3["Reviewers"]
    n0 -->|causes| n1
    n1 -->|causes| n2
    n2 -.->|delays| n0
    n3 -->|needed by| n2
```

## Tags

A source can carry tags, and a page carries the tags of the sources it rests
on. One knowledge base can then hold the work of several projects and still
answer for one of them:

```sh
akashic ingest notes.md --tag project:water-drop --tag dossier:m3-source --kb shared
akashic search pump --tag project:water-drop --kb shared
akashic ask "why did we drop the pump?" --tag project:water-drop --kb shared
```

- A tag is lowercase letters, digits and hyphens, optionally after one `key:`.
- `--tag` keeps `search`, `ask` and `map` to the pages that carry it. Repeated,
  a page must carry every one. `ask` answers from those pages only.
- `search` prints each page's tags.
- `akashic tag SOURCE_ID... --tag TAG` tags sources captured before, and
  `--remove` takes tags off. Ingesting a source captured before also adds its
  new tags.

## Several knowledge bases, several machines

Keep one knowledge base for each domain. `akashic kb list` shows the ones
named on this machine, and `akashic search <words> --all-kbs` searches them
all.

To share one, give it a git remote and run `akashic sync` before and after you
add to it. It pulls, merges and pushes:

- `index.md` is regenerated; `log.md` and `sources.json` keep the entries of
  both sides, and a source keeps the tags it has on either side.
- A page changed on both sides goes back to `draft`, since nobody checked the
  combined text.
- When git cannot merge a page, `sync` stops and leaves your copy as it was.

`init` can create the remote for you. Add this to
`~/.config/akashic/config.toml`, and each new knowledge base gets a private
GitHub repository, created with the [`gh`](https://cli.github.com) CLI and
pushed:

```toml
[github]
owner = "your-organization"   # or your user name
prefix = "kb-"                # optional: delivery becomes kb-delivery
```

`akashic init --local` skips it.

## Reference

`akashic <command> --help` describes every option.

```
akashic init [FOLDER] --name NAME   create a knowledge base, and name it
akashic kb list | add | remove      the names that --kb accepts
akashic ingest FILE | URL | -       capture a source and fold it into the pages
akashic tag SOURCE_ID... --tag TAG  tag captured sources, or with --remove untag them
akashic verify [PAGES]              check draft pages against their sources
akashic search WORDS                find pages by keyword
akashic ask "QUESTION"              an answer, with the pages it rests on
akashic map [PAGE]                  what affects what, and the feedback loops
akashic forget [--dry-run]          delete the pages that go unused
akashic lint                        check the structure
akashic index                       regenerate index.md
akashic sync                        pull from the git remote, merge and push
akashic guide                       the usage guide for agents
```

**Choosing the knowledge base.** `--kb NAME` or `--kb FOLDER` after the
command, else the `AKASHIC_KB` variable, else the knowledge base the current
folder is in.

**Scripts.** `search`, `ask`, `map`, `lint`, `verify` and `forget` take
`--json`.

| Exit code | Means |
|---|---|
| `0` | success |
| `1` | a negative result: `search` matched nothing, `map` found no relations, `ask` found that the knowledge base does not answer the question, `lint` found errors, or `verify` flagged a page |
| `2` | the command failed; the reason is on stderr |

**What is in a knowledge base.** Use the commands; do not edit these files by
hand.

```
akashic.toml    marks the root; Claude settings and how pages decay
GUIDE.md        how an agent uses the knowledge base
SCHEMA.md       how an agent writes its pages
raw/            the sources, captured once and never changed
sources.json    the captured sources, with their ids, hashes and tags
wiki/           the pages, one concept each
index.md        every page, generated
log.md          what was done, and when
```

How often each page is used is kept outside the tree, in
`.git/akashic/usage.sqlite`, created on first use. It belongs to this copy
only.

`ingest`, `verify`, `tag` and `forget` refuse to run when the folder has
uncommitted changes, and commit their own work.

**Settings.** The names and the `[github]` section live in
`~/.config/akashic/config.toml`; `AKASHIC_CONFIG` names another file.
