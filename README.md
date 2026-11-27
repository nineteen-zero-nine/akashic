<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <img src="assets/logo-light.svg" alt="akashic: nothing learned is lost" width="560">
  </picture>
</h1>

Keeps what coding agents learn. A knowledge base is a folder of pages that an
agent writes from sources: each claim cites the source it came from, `verify`
checks it against that source, and the next agent can search the pages and
knows how far to trust each one.

```
cargo install --path .
```

`ingest`, `verify` and `ask` run [Claude Code](https://claude.com/claude-code)
(`claude` on the `PATH`), one run each. Everything else is instant and calls
nothing. A knowledge base is a git repository, so `git` is needed too.

## Commands

```
akashic init [FOLDER] --name NAME   create a knowledge base, and name it
akashic kb list | add | remove      the names that --kb accepts
akashic ingest FILE | URL | -       capture a source and fold it into the pages
akashic verify                      check draft pages against their sources
akashic search WORDS                find pages by keyword
akashic ask "QUESTION"              an answer, with the pages it rests on
akashic map [PAGE]                  what affects what, and the feedback loops
akashic lint                        check the structure
akashic index                       regenerate index.md
akashic sync                        pull from the git remote, merge and push
akashic guide                       the usage guide for agents
```

Run a command inside a knowledge base, or from anywhere with `--kb NAME`,
`--kb FOLDER` or `AKASHIC_KB`. `search` takes `--kb` several times, or
`--all-kbs`. `search`, `ask`, `map`, `lint` and `verify` take `--json`.

Exit codes: `0` success; `1` a negative result (`search` matched nothing,
`map` found no relations, `ask` found that the knowledge base does not answer
the question, `lint` found errors, `verify` flagged a page); `2` the command
failed, with the reason on stderr.

## A knowledge base

```
akashic.toml    marks the root; the Claude binary, model and spending cap
GUIDE.md        how an agent uses the knowledge base
SCHEMA.md       how an agent writes its pages
raw/            sources, captured once and never changed
sources.json    the captured sources, with their ids and hashes
wiki/           the pages, one concept each
index.md        every page, generated
log.md          what was done, and when
```

A page is Markdown with a title, a summary, a state and the sources it cites.
`[[slug]]` links to another page. `[src:id]` cites a source. A sentence that
starts with "Inference:" is the writer's reasoning, not a source's statement.
Claims that contradict each other are kept side by side under `## Conflicts`.

| State | Means |
|---|---|
| `draft` | not checked yet |
| `validated` | every claim was checked against the source it cites |
| `archived` | kept for history, hidden from `search` without `--archived` |

Nothing is deleted. `ingest` and `verify` refuse to run when the folder has
uncommitted changes, and commit their own work.

## Relations and the map

A page records how its subject affects another page's subject, one line per
relation under a `## Relations` heading:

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

A relation is a claim: it cites a source, or starts with "Inference:". `lint`
checks the lines and `verify` checks them against the sources.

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

`akashic map PAGE` shows one page: what it affects, what affects it, and the
loops it is in. `akashic map --mermaid` prints the same graph as a diagram,
with an inferred relation dashed:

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

## Several knowledge bases

One knowledge base for each domain. `akashic init FOLDER --name NAME` names
one, so that `--kb NAME` works from any folder; the names are kept in
`~/.config/akashic/config.toml` (`AKASHIC_CONFIG` overrides the path).

With a `[github]` section in that file, `init` also creates a private GitHub
repository through the `gh` CLI and pushes to it; `--local` skips that.

```toml
[github]
owner = "your-organization"
prefix = "kb-"
```

`akashic sync` pulls, merges and pushes. `index.md` is regenerated, and
`log.md` and `sources.json` keep the entries of both sides. A page changed on
both sides goes back to `draft`, since nobody checked the combined text; when
git cannot merge it, `sync` stops and leaves this copy as it was.

## Agent skill

[`skills/akashic`](skills/akashic/SKILL.md) teaches an agent to pick a
knowledge base, look things up, weigh what it finds and record what it learns.
To give it to Claude Code, copy the folder into `~/.claude/skills/`, or into a
project's `.claude/skills/`:

```
mkdir -p ~/.claude/skills && cp -R skills/akashic ~/.claude/skills/
```
