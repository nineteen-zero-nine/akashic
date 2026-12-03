//! Exchange commits with the knowledge base's git remote.

use std::collections::BTreeSet;

use anyhow::{Context, Result, bail};

use crate::git;
use crate::kb::{self, Kb};
use crate::lint;
use crate::page::{self, State};
use crate::source::{self, Source};

const REMOTE: &str = "origin";

#[derive(Debug, Default)]
pub struct Summary {
    /// Commits taken from the remote.
    pub pulled: usize,
    /// Commits sent to the remote.
    pub pushed: usize,
    /// Pages put back to draft because both sides had changed them.
    pub demoted: Vec<String>,
    /// Structural errors in the knowledge base after pulling.
    pub lint_errors: usize,
}

/// Pull what the remote has, merge it with what this copy has, and push.
///
/// The files akashic maintains are merged by rule: `index.md` is regenerated,
/// `log.md` and `sources.json` keep the entries of both sides. A page changed
/// on both sides in a way git cannot merge stops the sync and leaves this
/// copy as it was.
pub fn run(kb: &Kb) -> Result<Summary> {
    let root = &kb.root;
    git::ensure_repo(root)?;
    if !git::changed_paths(root)?.is_empty() {
        bail!("the knowledge base has uncommitted changes; commit or discard them first");
    }
    if !git::run(root, &["remote"])?.lines().any(|r| r == REMOTE) {
        bail!(
            "this knowledge base has no git remote named `{REMOTE}`; add one with \
             `git -C {} remote add {REMOTE} <url>`",
            root.display()
        );
    }
    let branch = git::run(root, &["symbolic-ref", "--short", "HEAD"])
        .context("the knowledge base is not on a branch")?
        .trim()
        .to_string();
    git::run(root, &["fetch", "-q", REMOTE])?;

    let upstream = format!("{REMOTE}/{branch}");
    let count = |range: &str| -> Result<usize> {
        let out = git::run(root, &["rev-list", "--count", range])?;
        out.trim().parse().with_context(|| format!("counting commits in {range}"))
    };
    let mut summary = Summary::default();

    // An empty remote: everything here is new to it.
    if !git::succeeds(root, &["rev-parse", "--verify", "-q", &format!("refs/remotes/{upstream}")])? {
        summary.pushed = count("HEAD")?;
        push(kb, &branch)?;
        return Ok(summary);
    }

    summary.pulled = count(&format!("HEAD..{upstream}"))?;
    if summary.pulled > 0 {
        if count(&format!("{upstream}..HEAD"))? == 0 {
            git::run(root, &["merge", "-q", "--ff-only", &upstream])?;
        } else {
            summary.demoted = merge(kb, &upstream, summary.pulled)?;
        }
        // The index is generated, so whatever arrived, make it match the pages.
        lint::write_index(kb)?;
        if !git::changed_paths(root)?.is_empty() {
            git::commit_all(root, "sync: regenerate index")?;
        }
        summary.lint_errors = lint::run(kb, lint::Options { check_index: true })?.errors.len();
    }

    summary.pushed = count(&format!("{upstream}..HEAD"))?;
    if summary.pushed > 0 {
        push(kb, &branch)?;
    }
    Ok(summary)
}

fn push(kb: &Kb, branch: &str) -> Result<()> {
    git::run(&kb.root, &["push", "-q", "-u", REMOTE, branch]).context(
        "the pull worked but the push did not; if the remote changed meanwhile, run `akashic sync` again",
    )?;
    Ok(())
}

/// Merge `upstream` into this copy and commit. Returns the pages put back to
/// draft.
fn merge(kb: &Kb, upstream: &str, pulled: usize) -> Result<Vec<String>> {
    let root = &kb.root;
    let base = git::run(root, &["merge-base", "HEAD", upstream])
        .with_context(|| format!("this copy and {upstream} have no history in common"))?
        .trim()
        .to_string();
    // Pages both sides touched: git may merge them cleanly, but nobody has
    // checked the combined text.
    let changed = |side: &str| -> Result<BTreeSet<String>> {
        let out = git::run(root, &["diff", "--name-only", &base, side, "--", kb::WIKI_DIR])?;
        Ok(out.lines().map(str::to_string).collect())
    };
    let ours = changed("HEAD")?;
    let both: Vec<String> = changed(upstream)?.into_iter().filter(|p| ours.contains(p)).collect();

    // Fails when there are conflicts; they are dealt with below.
    git::succeeds(root, &["merge", "-q", "--no-ff", "--no-commit", upstream])?;
    let abort = |why: String| -> anyhow::Error {
        let _ = git::run(root, &["merge", "--abort"]);
        anyhow::anyhow!(why)
    };

    let conflicts = git::run(root, &["diff", "--name-only", "--diff-filter=U"])?;
    let mut unresolved = Vec::new();
    for path in conflicts.lines() {
        // `:2:` is this copy's version, `:3:` the remote's.
        let side = |n: u8| git::run(root, &["show", &format!(":{n}:{path}")]);
        let resolved = match path {
            // Regenerated once the merge is done.
            kb::INDEX_FILE => Ok(String::new()),
            kb::LOG_FILE => side(2).and_then(|a| Ok(merge_logs(&a, &side(3)?))),
            kb::MANIFEST_FILE => side(2).and_then(|a| merge_manifests(&a, &side(3)?)),
            _ => Err(anyhow::anyhow!("changed on both sides")),
        };
        match resolved {
            Ok(text) => std::fs::write(kb.path(path), text)
                .with_context(|| format!("writing {path}"))
                .map_err(|err| abort(format!("{err:#}")))?,
            Err(err) => unresolved.push(format!("{path}: {err:#}")),
        }
    }
    if !unresolved.is_empty() {
        return Err(abort(format!(
            "this copy and {upstream} cannot be merged automatically, so nothing was changed:\n- {}\n\
             Merge them by hand with `git -C {} pull`, commit, then run `akashic sync` again.",
            unresolved.join("\n- "),
            root.display()
        )));
    }

    let mut demoted = Vec::new();
    for rel in both {
        let path = kb.path(&rel);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue; // deleted by the merge
        };
        if page::state_of(&text) == Some(State::Validated) {
            let text = page::set_state(&text, State::Draft).map_err(|err| abort(format!("{rel}: {err:#}")))?;
            std::fs::write(&path, text).map_err(|err| abort(format!("writing {rel}: {err}")))?;
            demoted.push(rel);
        }
    }

    let finish = || -> Result<()> {
        lint::write_index(kb)?;
        let mut body = format!("Merged {pulled} commit(s) from {upstream}.");
        if !demoted.is_empty() {
            body.push_str(&format!(
                "\nBack to draft, because both sides changed them: {}.",
                demoted.join(", ")
            ));
        }
        kb.append_log("sync | merge", &body)?;
        git::commit_all(root, &format!("sync: merge {upstream}"))
    };
    finish().map_err(|err| {
        let _ = git::discard_changes(root);
        abort(format!("{err:#}"))
    })?;
    Ok(demoted)
}

/// Whether a line of `log.md` starts an entry: `## [2026-11-26T21:40:00Z] …`.
fn starts_entry(line: &str) -> bool {
    line.strip_prefix("## [")
        .and_then(|rest| rest.split_once(']'))
        .is_some_and(|(stamp, _)| stamp.len() == 20 && stamp.ends_with('Z'))
}

/// The text before the first entry, and the entries.
fn split_log(text: &str) -> (String, Vec<String>) {
    let mut head = String::new();
    let mut entries: Vec<String> = Vec::new();
    for line in text.lines() {
        if starts_entry(line) {
            entries.push(String::new());
        }
        let part = entries.last_mut().unwrap_or(&mut head);
        part.push_str(line);
        part.push('\n');
    }
    let trim = |s: String| s.trim_end().to_string();
    (trim(head), entries.into_iter().map(trim).collect())
}

/// Every entry of both logs, once, oldest first.
fn merge_logs(ours: &str, theirs: &str) -> String {
    let (head, mut entries) = split_log(ours);
    for entry in split_log(theirs).1 {
        if !entries.contains(&entry) {
            entries.push(entry);
        }
    }
    // The timestamp leads each entry, and the sort keeps ties in place.
    entries.sort_by(|a, b| a[..25.min(a.len())].cmp(&b[..25.min(b.len())]));
    let mut out = head;
    for entry in entries {
        out.push_str("\n\n");
        out.push_str(&entry);
    }
    out.push('\n');
    out
}

/// Every source of both manifests, once, oldest first, with the tags it has
/// on either side.
fn merge_manifests(ours: &str, theirs: &str) -> Result<String> {
    let parse = |text: &str| -> Result<Vec<Source>> {
        serde_json::from_str(text).context("the manifest of one side is not valid")
    };
    let mut sources = parse(ours)?;
    for theirs in parse(theirs)? {
        match sources.iter_mut().find(|s| s.id == theirs.id) {
            None => sources.push(theirs),
            Some(mine) if mine.sha256 == theirs.sha256 => {
                mine.add_tags(&theirs.tags);
            }
            Some(_) => bail!("source `{}` has different content on each side", theirs.id),
        }
    }
    sources.sort_by(|a, b| a.added.cmp(&b.added));
    source::render_manifest(&sources)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "# Log\n\nDo not edit.\n\n## [2026-01-01T00:00:00Z] init\n";

    #[test]
    fn logs_keep_the_entries_of_both_sides_in_time_order() {
        let a = format!("{HEAD}\n## [2026-01-03T00:00:00Z] ingest | a\n\nBody a.\n## [not an entry\n");
        let b = format!("{HEAD}\n## [2026-01-02T00:00:00Z] ingest | b\n\nBody b.\n");
        assert_eq!(
            merge_logs(&a, &b),
            format!(
                "{HEAD}\n## [2026-01-02T00:00:00Z] ingest | b\n\nBody b.\n\n\
                 ## [2026-01-03T00:00:00Z] ingest | a\n\nBody a.\n## [not an entry\n"
            )
        );
        assert_eq!(merge_logs(&a, &a), a);
    }

    #[test]
    fn manifests_keep_the_sources_of_both_sides_and_refuse_a_changed_source() {
        let entry = |id: &str, sha: &str, added: &str| {
            format!(r#"{{"id":"{id}","origin":"stdin","kind":"text","file":"raw/{id}.md","sha256":"{sha}","added":"{added}"}}"#)
        };
        let ours = format!("[{},{}]", entry("base", "0", "2026-01-01"), entry("a", "1", "2026-01-03"));
        let theirs = format!("[{},{}]", entry("base", "0", "2026-01-01"), entry("b", "2", "2026-01-02"));
        let merged: Vec<Source> = serde_json::from_str(&merge_manifests(&ours, &theirs).unwrap()).unwrap();
        let ids: Vec<&str> = merged.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["base", "b", "a"]);

        let changed = format!("[{}]", entry("base", "9", "2026-01-01"));
        assert!(merge_manifests(&ours, &changed).is_err());
    }

    #[test]
    fn manifests_keep_the_tags_a_source_has_on_either_side() {
        let entry = |tags: &str| {
            format!(
                r#"[{{"id":"a","origin":"stdin","kind":"text","file":"raw/a.md","sha256":"1","added":"2026-01-01","tags":[{tags}]}}]"#
            )
        };
        let merged =
            merge_manifests(&entry(r#""urgent""#), &entry(r#""project:x","urgent""#)).unwrap();
        let merged: Vec<Source> = serde_json::from_str(&merged).unwrap();
        assert_eq!(merged[0].tags, ["project:x", "urgent"]);
    }
}
