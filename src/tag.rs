//! Tags: labels on sources that select part of a knowledge base. A page
//! carries the tags of the sources its front matter lists. Page tags are
//! worked out whenever they are needed and never written into pages.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, bail};

use crate::git;
use crate::kb::Kb;
use crate::page::{self, Page};
use crate::source::{self, Source};

/// What a tag looks like, for messages.
pub const RULE: &str = "lowercase letters, digits and hyphens, optionally after one `key:` \
                        of the same, such as `project:water-drop` or `urgent`";

/// Whether `tag` is a usable tag.
pub fn is_tag(tag: &str) -> bool {
    match tag.split_once(':') {
        Some((key, value)) => page::is_slug(key) && page::is_slug(value),
        None => page::is_slug(tag),
    }
}

/// Read a `--tag` value.
pub fn parse(given: &str) -> Result<String, String> {
    if is_tag(given) {
        Ok(given.to_string())
    } else {
        Err(format!("a tag uses {RULE}"))
    }
}

/// Tags as they appear in messages: tag `a`, or tags `a`, `b`.
pub fn describe(tags: &[String]) -> String {
    let quoted: Vec<String> = tags.iter().map(|tag| format!("`{tag}`")).collect();
    let noun = if quoted.len() == 1 { "tag" } else { "tags" };
    format!("{noun} {}", quoted.join(", "))
}

/// The tags of each source, to work out those of pages.
pub struct Tags<'a> {
    by_source: BTreeMap<&'a str, &'a [String]>,
}

impl<'a> Tags<'a> {
    pub fn new(sources: &'a [Source]) -> Tags<'a> {
        Tags {
            by_source: sources
                .iter()
                .map(|source| (source.id.as_str(), source.tags.as_slice()))
                .collect(),
        }
    }

    /// A page's tags: those of the sources its front matter lists, sorted,
    /// each once. A page whose front matter is unusable has none.
    pub fn of(&self, page: &Page) -> Vec<String> {
        let Ok(meta) = &page.meta else {
            return Vec::new();
        };
        let tags: BTreeSet<&String> = meta
            .sources
            .iter()
            .filter_map(|id| self.by_source.get(id.as_str()))
            .flat_map(|tags| tags.iter())
            .collect();
        tags.into_iter().cloned().collect()
    }
}

/// Whether a page with `tags` carries every tag in `wanted`. When nothing is
/// wanted, every page matches.
pub fn matches(tags: &[String], wanted: &[String]) -> bool {
    wanted.iter().all(|tag| tags.contains(tag))
}

/// The pages that carry every one of some tags.
pub struct Filter {
    pub tags: Vec<String>,
    /// The slugs of the pages that carry them all.
    pub pages: BTreeSet<String>,
}

impl Filter {
    /// The filter for `wanted`, or `None` when no tag is wanted and every page
    /// is in.
    pub fn new(kb: &Kb, pages: &[Page], wanted: &[String]) -> Result<Option<Filter>> {
        if wanted.is_empty() {
            return Ok(None);
        }
        let sources = source::load_manifest(kb)?;
        let tags = Tags::new(&sources);
        let mut unique: Vec<String> = Vec::new();
        for tag in wanted {
            if !unique.contains(tag) {
                unique.push(tag.clone());
            }
        }
        Ok(Some(Filter {
            tags: unique,
            pages: pages
                .iter()
                .filter(|page| matches(&tags.of(page), wanted))
                .map(|page| page.slug.clone())
                .collect(),
        }))
    }

    pub fn contains(&self, slug: &str) -> bool {
        self.pages.contains(slug)
    }
}

/// Add `tags` to the sources `ids`, or with `remove` take them off, and
/// commit. Returns the sources whose tags changed. Nothing changes when one
/// of the ids is unknown.
pub fn run(kb: &Kb, ids: &[String], tags: &[String], remove: bool) -> Result<Vec<Source>> {
    git::ensure_repo(&kb.root)?;
    if !git::changed_paths(&kb.root)?.is_empty() {
        bail!("the knowledge base has uncommitted changes; commit or discard them first");
    }
    let mut sources = source::load_manifest(kb)?;
    for id in ids {
        if !sources.iter().any(|source| &source.id == id) {
            bail!(
                "no source `{id}` in sources.json; a page lists the ids of its sources in its \
                 front matter `sources`"
            );
        }
    }

    let mut changed = Vec::new();
    for source in sources.iter_mut().filter(|source| ids.contains(&source.id)) {
        let did = if remove {
            source.remove_tags(tags)
        } else {
            !source.add_tags(tags).is_empty()
        };
        if did {
            changed.push(source.clone());
        }
    }
    if !changed.is_empty() {
        source::save_manifest(kb, &sources)?;
        let ids: Vec<&str> = changed.iter().map(|source| source.id.as_str()).collect();
        commit(kb, &ids, tags, remove)?;
    }
    Ok(changed)
}

/// Log a change of tags on the sources `ids` and commit it.
pub fn commit(kb: &Kb, ids: &[&str], tags: &[String], remove: bool) -> Result<()> {
    let ids = ids.join(", ");
    let tags = tags.join(", ");
    let (done, message) = if remove {
        ("Removed", format!("tag: remove {tags} from {ids}"))
    } else {
        ("Added", format!("tag: add {tags} to {ids}"))
    };
    kb.append_log(&format!("tag | {ids}"), &format!("{done}: {tags}"))?;
    git::commit_all(&kb.root, &message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::{Meta, State};

    fn page(slug: &str, sources: &[&str]) -> Page {
        Page {
            slug: slug.into(),
            rel: format!("wiki/{slug}.md"),
            meta: Ok(Meta {
                title: slug.into(),
                summary: "S".into(),
                state: State::Draft,
                sources: strings(sources),
            }),
            links: BTreeSet::new(),
            cites: BTreeSet::new(),
            relations: Vec::new(),
            relation_problems: Vec::new(),
        }
    }

    fn source(id: &str, tags: &[&str]) -> Source {
        Source {
            id: id.into(),
            origin: "stdin".into(),
            kind: "text".into(),
            file: format!("raw/{id}.md"),
            sha256: String::new(),
            text: None,
            added: String::new(),
            tags: strings(tags),
        }
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn tag_rules() {
        for good in [
            "urgent",
            "project:water-drop",
            "dossier:m3-source",
            "v2",
            "a:b",
        ] {
            assert!(is_tag(good), "{good} should be a tag");
        }
        for bad in [
            "",
            "Project:x",
            "project:",
            ":x",
            "a:b:c",
            "-x",
            "x-",
            "project:-x",
            "two words",
            "snake_case",
            "café",
        ] {
            assert!(!is_tag(bad), "{bad:?} should not be a tag");
        }
        assert_eq!(parse("urgent"), Ok("urgent".to_string()));
        assert!(
            parse("Urgent")
                .unwrap_err()
                .contains("`project:water-drop`")
        );
        assert_eq!(describe(&strings(&["a"])), "tag `a`");
        assert_eq!(describe(&strings(&["a", "b:c"])), "tags `a`, `b:c`");
    }

    #[test]
    fn a_page_carries_the_tags_of_the_sources_it_lists() {
        let sources = [
            source("a-1", &["project:x", "urgent"]),
            source("b-2", &["project:y", "urgent"]),
            source("c-3", &[]),
        ];
        let tags = Tags::new(&sources);
        assert_eq!(
            tags.of(&page("p", &["a-1", "b-2"])),
            ["project:x", "project:y", "urgent"]
        );
        assert!(tags.of(&page("p", &["c-3", "unknown"])).is_empty());

        let mut broken = page("p", &["a-1"]);
        broken.meta = Err("invalid front matter".into());
        assert!(tags.of(&broken).is_empty());
    }

    #[test]
    fn a_page_matches_when_it_carries_every_tag_wanted() {
        let carried = strings(&["project:x", "urgent"]);
        assert!(matches(&carried, &[]));
        assert!(matches(&carried, &strings(&["project:x"])));
        assert!(matches(&carried, &strings(&["urgent", "project:x"])));
        assert!(!matches(&carried, &strings(&["project:x", "project:y"])));
        assert!(!matches(&[], &strings(&["urgent"])));
        // A key alone is not a tag of its own.
        assert!(!matches(&carried, &strings(&["project"])));
    }

    #[test]
    fn sources_keep_their_tags_sorted_and_each_once() {
        let mut s = source("a-1", &["urgent"]);
        assert_eq!(
            s.add_tags(&strings(&["project:x", "urgent", "project:x"])),
            ["project:x"]
        );
        assert_eq!(s.tags, ["project:x", "urgent"]);
        assert!(s.add_tags(&strings(&["urgent"])).is_empty());
        assert!(s.remove_tags(&strings(&["urgent", "absent"])));
        assert_eq!(s.tags, ["project:x"]);
        assert!(!s.remove_tags(&strings(&["urgent"])));
    }
}
