use std::collections::BTreeSet;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::kb::{self, Kb};
use crate::relation::{self, Relation};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Draft,
    Validated,
    Archived,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Draft => "draft",
            State::Validated => "validated",
            State::Archived => "archived",
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Meta {
    pub title: String,
    pub summary: String,
    pub state: State,
    pub sources: Vec<String>,
}

#[derive(Debug)]
pub struct Page {
    pub slug: String,
    /// Path relative to the knowledge base root, e.g. `wiki/some-page.md`.
    pub rel: String,
    /// The front matter, or why it could not be used.
    pub meta: Result<Meta, String>,
    /// Slugs this page links to with `[[slug]]`.
    pub links: BTreeSet<String>,
    /// Source ids this page cites with `[src:id]`.
    pub cites: BTreeSet<String>,
    /// The usable lines of the page's `## Relations` section.
    pub relations: Vec<Relation>,
    /// What is wrong with the `## Relations` section, one entry per problem.
    pub relation_problems: Vec<String>,
}

pub struct Wiki {
    pub pages: Vec<Page>,
    /// Entries in `wiki/` that are not pages: (relative path, problem).
    pub stray: Vec<(String, String)>,
}

/// Read every page in `wiki/`, sorted by slug.
pub fn load_wiki(kb: &Kb) -> Result<Wiki> {
    let dir = kb.path(kb::WIKI_DIR);
    let mut names = Vec::new();
    for entry in std::fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))? {
        let entry = entry?;
        names.push((
            entry.file_name().to_string_lossy().into_owned(),
            entry.file_type()?.is_dir(),
        ));
    }
    names.sort();

    let mut wiki = Wiki {
        pages: Vec::new(),
        stray: Vec::new(),
    };
    for (name, is_dir) in names {
        if name.starts_with('.') {
            continue;
        }
        let rel = format!("{}/{name}", kb::WIKI_DIR);
        if is_dir {
            wiki.stray
                .push((rel, "wiki/ must be flat; subfolders are not allowed".into()));
            continue;
        }
        let Some(slug) = name.strip_suffix(".md") else {
            wiki.stray
                .push((rel, "only .md pages are allowed in wiki/".into()));
            continue;
        };
        if !is_slug(slug) {
            wiki.stray.push((
                rel,
                "page name must use only lowercase letters, digits and hyphens".into(),
            ));
            continue;
        }
        let text = match std::fs::read_to_string(kb.path(&rel)) {
            Ok(text) => text,
            Err(err) => {
                wiki.stray.push((rel, format!("cannot be read: {err}")));
                continue;
            }
        };
        wiki.pages.push(parse_page(slug, rel, &text));
    }
    Ok(wiki)
}

pub fn is_slug(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn parse_page(slug: &str, rel: String, text: &str) -> Page {
    let (meta, body) = match split_front_matter(text) {
        Ok((yaml, body)) => (parse_meta(yaml), body),
        Err(problem) => (Err(problem), text),
    };
    let prose = prose_only(body);
    // `body` is a slice of `text`, so this is the file line it starts on.
    let body_start = body.as_ptr() as usize - text.as_ptr() as usize;
    let first_line = 1 + text[..body_start].matches('\n').count();
    let (relations, relation_problems) = relation::parse(slug, &prose, first_line);
    Page {
        slug: slug.to_string(),
        rel,
        meta,
        links: wikilinks(&prose),
        cites: citations(&prose),
        relations,
        relation_problems,
    }
}

/// The `state` in a page's front matter, if the front matter is usable.
pub fn state_of(text: &str) -> Option<State> {
    let (yaml, _) = split_front_matter(text).ok()?;
    parse_meta(yaml).ok().map(|meta| meta.state)
}

/// The page text with its front matter `state` replaced, everything else
/// untouched.
pub fn set_state(text: &str, state: State) -> anyhow::Result<String> {
    let (yaml, _) = split_front_matter(text).map_err(anyhow::Error::msg)?;
    // `yaml` is a slice of `text`, so this is where the front matter starts.
    let mut offset = yaml.as_ptr() as usize - text.as_ptr() as usize;
    for line in yaml.split_inclusive('\n') {
        if line.starts_with("state:") {
            let ending = &line[line.trim_end_matches(['\r', '\n']).len()..];
            let mut out = String::with_capacity(text.len() + 8);
            out.push_str(&text[..offset]);
            out.push_str("state: ");
            out.push_str(state.as_str());
            out.push_str(ending);
            out.push_str(&text[offset + line.len()..]);
            return match state_of(&out) {
                Some(found) if found == state => Ok(out),
                _ => Err(anyhow::anyhow!("could not rewrite the `state` line")),
            };
        }
        offset += line.len();
    }
    Err(anyhow::anyhow!("front matter has no top-level `state:` line"))
}

/// The body of a page and the line number, counted from 1, of its first line
/// in the file. A page without usable front matter is all body.
pub fn body_of(text: &str) -> (&str, usize) {
    match split_front_matter(text) {
        Ok((_, body)) => {
            let start = body.as_ptr() as usize - text.as_ptr() as usize;
            (body, 1 + text[..start].matches('\n').count())
        }
        Err(_) => (text, 1),
    }
}

fn split_front_matter(text: &str) -> Result<(&str, &str), String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rest = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))
        .ok_or("missing front matter: the page must start with a `---` line")?;
    let mut offset = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            return Ok((&rest[..offset], &rest[offset + line.len()..]));
        }
        offset += line.len();
    }
    Err("front matter is not closed with a `---` line".into())
}

fn parse_meta(yaml: &str) -> Result<Meta, String> {
    let meta: Meta =
        serde_yaml_ng::from_str(yaml).map_err(|err| format!("invalid front matter: {err}"))?;
    for (field, value) in [("title", &meta.title), ("summary", &meta.summary)] {
        if value.trim().is_empty() {
            return Err(format!("front matter `{field}` is empty"));
        }
        if value.trim().contains('\n') {
            return Err(format!("front matter `{field}` must be a single line"));
        }
    }
    Ok(meta)
}

/// The body without fenced code blocks and inline code, so that code such as
/// `[[ -f file ]]` is not mistaken for a link. A line of code becomes an empty
/// line, so line numbers stay those of the body.
fn prose_only(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut fence: Option<&str> = None;
    for line in body.lines() {
        let trimmed = line.trim_start();
        if let Some(marker) = fence {
            if trimmed.starts_with(marker) {
                fence = None;
            }
            out.push('\n');
            continue;
        }
        if let Some(marker) = ["```", "~~~"].into_iter().find(|m| trimmed.starts_with(m)) {
            fence = Some(marker);
            out.push('\n');
            continue;
        }
        let mut in_code = false;
        for c in line.chars() {
            if c == '`' {
                in_code = !in_code;
            } else if !in_code {
                out.push(c);
            }
        }
        out.push('\n');
    }
    out
}

/// Targets of `[[slug]]`, `[[slug|label]]` and `[[slug#heading]]`.
pub fn wikilinks(prose: &str) -> BTreeSet<String> {
    let mut links = BTreeSet::new();
    for line in prose.lines() {
        let mut rest = line;
        while let Some(start) = rest.find("[[") {
            let after = &rest[start + 2..];
            let Some(end) = after.find("]]") else { break };
            let target = after[..end].split(['|', '#']).next().unwrap_or("").trim();
            if !target.is_empty() {
                links.insert(target.to_string());
            }
            rest = &after[end + 2..];
        }
    }
    links
}

/// The text of `page` with its links to the pages `gone` made plain text:
/// `[[slug|label]]` becomes its label, `[[slug]]` and `[[slug#heading]]` the
/// slug. A relation to one of them loses its whole line. Front matter and code
/// are left as they are, since a link in code is not a link. `page` must have
/// been read from `text`.
pub fn unlink(page: &Page, text: &str, gone: &BTreeSet<String>) -> String {
    let dropped: BTreeSet<usize> = page
        .relations
        .iter()
        .filter(|relation| gone.contains(&relation.target))
        .map(|relation| relation.line)
        .collect();
    let (_, first_line) = body_of(text);
    let mut out = String::with_capacity(text.len());
    // Code is told from prose line by line, as `prose_only` does.
    let mut fence: Option<&str> = None;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let number = index + 1;
        if number < first_line {
            out.push_str(line);
            continue;
        }
        if dropped.contains(&number) {
            continue;
        }
        let trimmed = line.trim_start();
        if let Some(marker) = fence {
            if trimmed.starts_with(marker) {
                fence = None;
            }
            out.push_str(line);
            continue;
        }
        if let Some(marker) = ["```", "~~~"].into_iter().find(|m| trimmed.starts_with(m)) {
            fence = Some(marker);
            out.push_str(line);
            continue;
        }
        // Between backticks the line alternates prose and inline code.
        for (part, segment) in line.split('`').enumerate() {
            if part > 0 {
                out.push('`');
            }
            if part % 2 == 0 {
                out.push_str(&unlink_prose(segment, gone));
            } else {
                out.push_str(segment);
            }
        }
    }
    out
}

/// `prose` with its links to the pages `gone` made plain text, finding links
/// as `wikilinks` does.
fn unlink_prose(prose: &str, gone: &BTreeSet<String>) -> String {
    let mut out = String::with_capacity(prose.len());
    let mut rest = prose;
    while let Some(start) = rest.find("[[") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("]]") else { break };
        let inner = &after[..end];
        let target = inner.split(['|', '#']).next().unwrap_or("").trim();
        out.push_str(&rest[..start]);
        if gone.contains(target) {
            let label = inner
                .split_once('|')
                .map(|(_, label)| label.trim())
                .filter(|label| !label.is_empty());
            out.push_str(label.unwrap_or(target));
        } else {
            out.push_str(&rest[start..start + 2 + end + 2]);
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

/// Source ids in `[src:id]` and `[src:id, other-id]`.
pub fn citations(prose: &str) -> BTreeSet<String> {
    let mut cites = BTreeSet::new();
    for line in prose.lines() {
        let mut rest = line;
        while let Some(start) = rest.find("[src:") {
            let after = &rest[start + 5..];
            let Some(end) = after.find(']') else { break };
            for id in after[..end].split(',') {
                let id = id.trim();
                if !id.is_empty() {
                    cites.insert(id.to_string());
                }
            }
            rest = &after[end + 1..];
        }
    }
    cites
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(text: &str) -> Page {
        parse_page("p", "wiki/p.md".into(), text)
    }

    const FRONT: &str = "---\ntitle: T\nsummary: S\nstate: draft\nsources: [a-1]\n---\n";

    #[test]
    fn parses_front_matter_links_and_citations() {
        let p = page(&format!(
            "{FRONT}See [[other]] and [[third|label]] and [[fourth#part]]. Fact [src:a-1]. Two [src:a-1, b-2].\n"
        ));
        let meta = p.meta.unwrap();
        assert_eq!(meta.title, "T");
        assert_eq!(meta.state, State::Draft);
        assert_eq!(meta.sources, ["a-1"]);
        assert_eq!(
            p.links.into_iter().collect::<Vec<_>>(),
            ["fourth", "other", "third"]
        );
        assert_eq!(p.cites.into_iter().collect::<Vec<_>>(), ["a-1", "b-2"]);
    }

    #[test]
    fn ignores_links_inside_code() {
        let p = page(&format!(
            "{FRONT}```sh\nif [[ -f x ]]; then echo [[fenced]]; fi\n```\nInline `[[code]]` and [src:real] but `[src:fake]`.\n"
        ));
        assert!(p.links.is_empty(), "{:?}", p.links);
        assert_eq!(p.cites.into_iter().collect::<Vec<_>>(), ["real"]);
    }

    #[test]
    fn relations_keep_their_file_line_numbers_past_code_blocks() {
        let p = page(&format!(
            "{FRONT}Intro.\n```\n## Relations\n- causes [[fenced]]\n```\n## Relations\n- causes [[other]] [src:a-1]\n- sideways [[other]]\n"
        ));
        assert_eq!(p.relations.len(), 1);
        assert_eq!((p.relations[0].target.as_str(), p.relations[0].line), ("other", 13));
        assert_eq!(p.relation_problems.len(), 1);
        assert!(p.relation_problems[0].starts_with("line 14: unknown relation `sideways`"));
    }

    #[test]
    fn reports_front_matter_problems() {
        assert!(page("no front matter").meta.unwrap_err().contains("missing"));
        assert!(page("---\ntitle: T\n").meta.unwrap_err().contains("not closed"));
        let missing = page("---\ntitle: T\nstate: draft\nsources: []\n---\n");
        assert!(missing.meta.unwrap_err().contains("summary"));
        let bad_state = page("---\ntitle: T\nsummary: S\nstate: done\nsources: []\n---\n");
        assert!(bad_state.meta.unwrap_err().contains("invalid front matter"));
        let empty = page("---\ntitle: ''\nsummary: S\nstate: draft\nsources: []\n---\n");
        assert!(empty.meta.unwrap_err().contains("`title` is empty"));
    }

    #[test]
    fn set_state_rewrites_only_the_state_line() {
        let text = format!("{FRONT}Body mentions state: draft too.\n");
        let out = set_state(&text, State::Validated).unwrap();
        assert_eq!(
            out,
            "---\ntitle: T\nsummary: S\nstate: validated\nsources: [a-1]\n---\nBody mentions state: draft too.\n"
        );
        assert_eq!(state_of(&out), Some(State::Validated));
        assert_eq!(set_state(&out, State::Draft).unwrap(), text);

        let crlf = "---\r\ntitle: T\r\nsummary: S\r\nstate: 'draft'  # note\r\nsources: []\r\n---\r\nBody\r\n";
        let out = set_state(crlf, State::Archived).unwrap();
        assert!(out.contains("\r\nstate: archived\r\nsources"), "{out:?}");

        assert!(set_state("no front matter", State::Draft).is_err());
    }

    #[test]
    fn body_of_reports_where_the_body_starts() {
        let text = format!("{FRONT}First body line\nSecond\n");
        assert_eq!(body_of(&text), ("First body line\nSecond\n", 7));
        assert_eq!(body_of("no front matter\n"), ("no front matter\n", 1));
    }

    #[test]
    fn unlink_makes_links_to_gone_pages_plain_text_and_drops_their_relations() {
        let text = format!(
            "{FRONT}See [[gone]], [[gone|the old plan]], [[gone#part]] and [[kept]].\n\
             Also [[ gone | spaced ]] and [[gone|]] in one line.\n\
             Inline `[[gone]]` stays, and so does this:\n\
             ```\n\
             [[gone]]\n\
             ```\n\
             \n\
             ## Relations\n\
             \n\
             - causes [[gone]]: It did [src:a-1].\n\
             - depends-on [[kept|the kept page]]: Inference: needs it.\n\
             * delays [[gone#later]]: Inference: slows it.\n"
        );
        let p = page(&text);
        assert_eq!(p.relations.len(), 3);
        let gone = BTreeSet::from(["gone".to_string()]);
        let out = unlink(&p, &text, &gone);
        assert_eq!(
            out,
            format!(
                "{FRONT}See gone, the old plan, gone and [[kept]].\n\
                 Also spaced and gone in one line.\n\
                 Inline `[[gone]]` stays, and so does this:\n\
                 ```\n\
                 [[gone]]\n\
                 ```\n\
                 \n\
                 ## Relations\n\
                 \n\
                 - depends-on [[kept|the kept page]]: Inference: needs it.\n"
            )
        );
        let after = page(&out);
        assert_eq!(after.links.into_iter().collect::<Vec<_>>(), ["kept"]);
        assert_eq!(after.relations.len(), 1);
        assert!(after.relation_problems.is_empty(), "{:?}", after.relation_problems);
        assert_eq!(after.meta.unwrap().state, State::Draft);

        // Nothing to remove leaves the text as it was, line endings included.
        let crlf = "---\r\ntitle: T\r\nsummary: S\r\nstate: validated\r\nsources: []\r\n---\r\nSee [[gone]].\r\n";
        assert_eq!(unlink(&page(crlf), crlf, &gone), crlf.replace("[[gone]]", "gone"));
        let other = BTreeSet::from(["elsewhere".to_string()]);
        assert_eq!(unlink(&p, &text, &other), text);
    }

    #[test]
    fn slug_rules() {
        assert!(is_slug("a-b-2"));
        assert!(!is_slug("A-b"));
        assert!(!is_slug("-a"));
        assert!(!is_slug("a_b"));
        assert!(!is_slug(""));
    }
}
