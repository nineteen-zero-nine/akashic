use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::kb::{self, Kb};
use crate::page::{self, Page};
use crate::source::{self, Source};
use crate::tag;

#[derive(Debug, Serialize)]
pub struct Issue {
    pub path: String,
    pub message: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub errors: Vec<Issue>,
    pub warnings: Vec<Issue>,
}

impl Report {
    fn error(&mut self, path: &str, message: impl Into<String>) {
        self.errors.push(Issue {
            path: path.to_string(),
            message: message.into(),
        });
    }

    fn warning(&mut self, path: &str, message: impl Into<String>) {
        self.warnings.push(Issue {
            path: path.to_string(),
            message: message.into(),
        });
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        for issue in &self.errors {
            out.push_str(&format!("error  {}: {}\n", issue.path, issue.message));
        }
        for issue in &self.warnings {
            out.push_str(&format!("warn   {}: {}\n", issue.path, issue.message));
        }
        out.push_str(&format!(
            "{} error(s), {} warning(s)\n",
            self.errors.len(),
            self.warnings.len()
        ));
        out
    }
}

pub struct Options {
    /// Check that `index.md` matches the pages. Off while an operation is in
    /// flight, because akashic regenerates the index at the end of it.
    pub check_index: bool,
}

/// Every check that needs no judgement: sources, pages, citations, links, index.
pub fn run(kb: &Kb, options: Options) -> Result<Report> {
    let mut report = Report::default();

    let sources = match source::load_manifest(kb) {
        Ok(sources) => sources,
        Err(err) => {
            report.error(kb::MANIFEST_FILE, format!("{err:#}"));
            Vec::new()
        }
    };
    check_sources(kb, &sources, &mut report)?;

    let wiki = page::load_wiki(kb)?;
    for (path, problem) in &wiki.stray {
        report.error(path, problem.clone());
    }
    check_pages(&wiki.pages, &sources, &kb.logged_ingests()?, &mut report);

    if options.check_index {
        let current = std::fs::read_to_string(kb.path(kb::INDEX_FILE)).unwrap_or_default();
        if current != render_index(&wiki.pages) {
            report.error(kb::INDEX_FILE, "out of date; run `akashic index`");
        }
    }
    Ok(report)
}

fn check_sources(kb: &Kb, sources: &[Source], report: &mut Report) -> Result<()> {
    let mut seen_ids = BTreeSet::new();
    let mut known_files = BTreeSet::new();
    for source in sources {
        if !seen_ids.insert(source.id.as_str()) {
            report.error(
                kb::MANIFEST_FILE,
                format!("source id `{}` is listed twice", source.id),
            );
        }
        for bad in source.tags.iter().filter(|t| !tag::is_tag(t)) {
            report.error(
                kb::MANIFEST_FILE,
                format!(
                    "source `{}` has an invalid tag `{bad}`: a tag uses {}",
                    source.id,
                    tag::RULE
                ),
            );
        }
        known_files.insert(source.file.clone());
        match std::fs::read(kb.path(&source.file)) {
            Ok(bytes) if source::sha256_hex(&bytes) == source.sha256 => {}
            Ok(_) => report.error(
                &source.file,
                "content no longer matches the hash recorded at capture; sources are immutable",
            ),
            Err(_) => report.error(
                &source.file,
                format!("missing, but source `{}` refers to it", source.id),
            ),
        }
        if let Some(text) = &source.text {
            known_files.insert(text.clone());
            if !kb.path(text).is_file() {
                report.error(
                    text,
                    format!("missing, but source `{}` refers to it", source.id),
                );
            }
        }
    }

    let raw = kb.path(kb::RAW_DIR);
    let mut names = Vec::new();
    for entry in std::fs::read_dir(&raw).with_context(|| format!("reading {}", raw.display()))? {
        names.push(entry?.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    for name in names {
        let rel = format!("{}/{name}", kb::RAW_DIR);
        if !name.starts_with('.') && !known_files.contains(&rel) {
            report.error(
                &rel,
                "not in sources.json; add sources with `akashic ingest`",
            );
        }
    }
    Ok(())
}

/// Check links, citations, relations and front matter, and that every source
/// is used. `ingested` holds the sources that `log.md` records as ingested.
fn check_pages(
    pages: &[Page],
    sources: &[Source],
    ingested: &BTreeSet<String>,
    report: &mut Report,
) {
    let source_ids: BTreeSet<&str> = sources.iter().map(|s| s.id.as_str()).collect();
    let slugs: BTreeSet<&str> = pages.iter().map(|p| p.slug.as_str()).collect();
    let mut inbound: BTreeMap<&str, usize> = BTreeMap::new();
    let mut used_sources: BTreeSet<&str> = BTreeSet::new();

    for page in pages {
        for link in &page.links {
            if !slugs.contains(link.as_str()) {
                report.error(&page.rel, format!("broken link [[{link}]]: no such page"));
            } else if *link != page.slug {
                *inbound.entry(link.as_str()).or_default() += 1;
            }
        }

        for id in &page.cites {
            if !source_ids.contains(id.as_str()) {
                report.error(&page.rel, format!("cites unknown source [src:{id}]"));
            }
        }
        // A relation to a page that does not exist is a broken link, above.
        for problem in &page.relation_problems {
            report.error(&page.rel, problem.clone());
        }

        let meta = match &page.meta {
            Ok(meta) => meta,
            Err(problem) => {
                report.error(&page.rel, problem.clone());
                continue;
            }
        };
        for id in &meta.sources {
            if source_ids.contains(id.as_str()) {
                used_sources.insert(id.as_str());
            } else {
                report.error(
                    &page.rel,
                    format!("front matter lists unknown source `{id}`"),
                );
            }
            if !page.cites.contains(id) {
                report.warning(
                    &page.rel,
                    format!("lists source `{id}` but never cites it with [src:{id}]"),
                );
            }
        }
        for id in &page.cites {
            if source_ids.contains(id.as_str()) && !meta.sources.contains(id) {
                report.error(
                    &page.rel,
                    format!("cites [src:{id}] but does not list it in front matter `sources`"),
                );
            }
        }
        if meta.sources.is_empty() {
            report.warning(&page.rel, "has no sources");
        }
    }

    if pages.len() > 1 {
        for page in pages {
            if !inbound.contains_key(page.slug.as_str()) {
                report.warning(&page.rel, "no other page links here");
            }
        }
    }
    for source in sources {
        // An ingested source that no page uses lost its pages to `forget`;
        // the source stays, so that ingesting it again rebuilds them.
        if !used_sources.contains(source.id.as_str()) && !ingested.contains(&source.id) {
            report.warning(
                &source.file,
                format!("source `{}` is not used by any page", source.id),
            );
        }
    }
}

/// The catalogue of pages, generated from front matter so it cannot drift.
pub fn render_index(pages: &[Page]) -> String {
    let mut out = String::from(
        "# Index\n\nGenerated by akashic from page front matter. Do not edit.\n\n",
    );
    let mut any = false;
    for page in pages {
        if let Ok(meta) = &page.meta {
            any = true;
            out.push_str(&format!(
                "- [[{}]] — {} ({}): {}\n",
                page.slug,
                meta.title.trim(),
                meta.state.as_str(),
                meta.summary.trim()
            ));
        }
    }
    if !any {
        out.push_str("No pages yet.\n");
    }
    out
}

pub fn write_index(kb: &Kb) -> Result<()> {
    let wiki = page::load_wiki(kb)?;
    let path = kb.path(kb::INDEX_FILE);
    std::fs::write(&path, render_index(&wiki.pages))
        .with_context(|| format!("writing {}", path.display()))
}
