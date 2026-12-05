//! Forgetting: the pages that searches and questions stopped finding lose
//! strength, and once it is below the threshold of `[decay]` they are
//! deleted, along with the links to them.

use std::collections::BTreeSet;

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::git;
use crate::kb::Kb;
use crate::lint;
use crate::page::{self, Page};
use crate::usage::{self, Usage};

/// One page and how strong it is.
#[derive(Debug, Serialize)]
pub struct PageStrength {
    /// Path relative to the knowledge base root.
    pub page: String,
    pub slug: String,
    pub title: String,
    /// Between 0 and 1; a page that was never counted is at 1.
    pub strength: f64,
    /// Lifetime hits.
    pub hits: i64,
    /// Whole cycles since the last hit.
    pub cycles: i64,
    /// Below the threshold: deleted, or with `--dry-run` would be.
    pub forgotten: bool,
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub dry_run: bool,
    /// Every page, weakest first.
    pub pages: Vec<PageStrength>,
    /// The pages whose links to forgotten pages were removed, or with
    /// `--dry-run` would be.
    pub unlinked: Vec<String>,
}

impl Summary {
    /// The pages below the threshold.
    pub fn forgotten(&self) -> impl Iterator<Item = &PageStrength> {
        self.pages.iter().filter(|page| page.forgotten)
    }
}

/// Work out every page's strength and delete the pages below the threshold,
/// turning the links to them into plain text and dropping the relations to
/// them. The deletion is logged and committed on its own; git keeps the
/// pages in its history. Their sources stay, so ingesting one again rebuilds
/// its pages. With `dry_run`, nothing is changed and the tree may be dirty.
pub fn run(kb: &Kb, dry_run: bool) -> Result<Summary> {
    git::ensure_repo(&kb.root)?;
    if !dry_run && !git::changed_paths(&kb.root)?.is_empty() {
        bail!(
            "the knowledge base has uncommitted changes; commit or discard them first \
             so this forget can be recorded and undone on its own"
        );
    }

    let decay = &kb.config.decay;
    let records = usage::records(kb)?;
    let wiki = page::load_wiki(kb)?;
    let mut pages: Vec<PageStrength> = wiki
        .pages
        .iter()
        .map(|page| {
            let record = records.get(&page.slug).copied().unwrap_or_default();
            let strength = record.strength(decay);
            PageStrength {
                page: page.rel.clone(),
                slug: page.slug.clone(),
                title: page
                    .meta
                    .as_ref()
                    .map_or_else(|_| page.slug.clone(), |meta| meta.title.clone()),
                strength,
                hits: record.hits,
                cycles: record.cycles(decay),
                forgotten: strength < decay.threshold,
            }
        })
        .collect();
    pages.sort_by(|a, b| a.strength.total_cmp(&b.strength).then_with(|| a.slug.cmp(&b.slug)));

    let gone: BTreeSet<String> = pages
        .iter()
        .filter(|page| page.forgotten)
        .map(|page| page.slug.clone())
        .collect();
    let rewrites = unlinked(kb, &wiki.pages, &gone)?;
    let summary = Summary {
        dry_run,
        pages,
        unlinked: rewrites.iter().map(|(rel, _)| rel.clone()).collect(),
    };
    if dry_run || gone.is_empty() {
        return Ok(summary);
    }

    // The tree was clean, so everything uncommitted from here on is this
    // forget's own and safe to discard on failure.
    if let Err(err) = apply(kb, &summary, &rewrites) {
        git::discard_changes(&kb.root)?;
        return Err(err.context("forget was rolled back; no page was deleted"));
    }

    // Only now that the deletion is committed: a page made again under the
    // same name must start afresh, and rows whose page is gone serve nothing.
    let remaining: Vec<String> = wiki
        .pages
        .iter()
        .filter(|page| !gone.contains(&page.slug))
        .map(|page| page.slug.clone())
        .collect();
    if let Err(err) = Usage::open(kb).and_then(|mut usage| usage.retain(&remaining)) {
        eprintln!("warning: could not clear the usage of the forgotten pages: {err:#}");
    }
    Ok(summary)
}

/// The new text of every remaining page that links to a page in `gone`, by
/// path.
fn unlinked(kb: &Kb, pages: &[Page], gone: &BTreeSet<String>) -> Result<Vec<(String, String)>> {
    let mut rewrites = Vec::new();
    for page in pages {
        // Relation targets are links too, so this covers relations.
        if gone.contains(&page.slug) || !page.links.iter().any(|link| gone.contains(link)) {
            continue;
        }
        let text = std::fs::read_to_string(kb.path(&page.rel))
            .with_context(|| format!("reading {}", page.rel))?;
        let unlinked = page::unlink(page, &text, gone);
        if unlinked != text {
            rewrites.push((page.rel.clone(), unlinked));
        }
    }
    Ok(rewrites)
}

/// Delete the forgotten pages, write the pages that linked to them, then
/// regenerate the index, log and commit.
fn apply(kb: &Kb, summary: &Summary, rewrites: &[(String, String)]) -> Result<()> {
    let forgotten: Vec<&PageStrength> = summary.forgotten().collect();
    for page in &forgotten {
        std::fs::remove_file(kb.path(&page.page))
            .with_context(|| format!("deleting {}", page.page))?;
    }
    for (rel, text) in rewrites {
        std::fs::write(kb.path(rel), text).with_context(|| format!("writing {rel}"))?;
    }
    lint::write_index(kb)?;

    let count = forgotten.len();
    let mut body = String::from("Forgotten, with their strength:\n\n");
    for page in &forgotten {
        body.push_str(&format!("- {} ({:.2})\n", page.page, page.strength));
    }
    if rewrites.is_empty() {
        body.push_str("\nNo other page linked to them.\n");
    } else {
        body.push_str("\nLinks to them removed from:\n\n");
        for (rel, _) in rewrites {
            body.push_str(&format!("- {rel}\n"));
        }
    }
    kb.append_log(&format!("forget | {count} page(s)"), &body)?;

    let paths: Vec<&str> = forgotten.iter().map(|page| page.page.as_str()).collect();
    git::commit_all(
        &kb.root,
        &format!("forget: {count} page(s)\n\n{}", paths.join("\n")),
    )
}

/// The summary as printed. `threshold` is the strength below which a page is
/// forgotten.
pub fn render(summary: &Summary, threshold: f64) -> String {
    let mut out = String::new();
    if summary.dry_run {
        if summary.pages.is_empty() {
            return "no pages yet\n".to_string();
        }
        for page in &summary.pages {
            out.push_str(&format!(
                "{}  {:.2}  {} — {} ({} hit(s), {} cycle(s) since the last)\n",
                if page.forgotten { "forget" } else { "keep  " },
                page.strength,
                page.page,
                page.title,
                page.hits,
                page.cycles
            ));
        }
        let count = summary.forgotten().count();
        out.push_str(&format!(
            "{count} of {} page(s) below the threshold {threshold:.2} would be forgotten\n",
            summary.pages.len()
        ));
        if !summary.unlinked.is_empty() {
            out.push_str(&format!(
                "links to them would be removed from {}\n",
                summary.unlinked.join(", ")
            ));
        }
        return out;
    }

    let forgotten: Vec<&PageStrength> = summary.forgotten().collect();
    if forgotten.is_empty() {
        return "nothing to forget\n".to_string();
    }
    out.push_str(&format!("forgot {} page(s):\n", forgotten.len()));
    for page in forgotten {
        out.push_str(&format!("  {} (strength {:.2})\n", page.page, page.strength));
    }
    if !summary.unlinked.is_empty() {
        out.push_str(&format!(
            "links to them removed from {}\n",
            summary.unlinked.join(", ")
        ));
    }
    out
}
