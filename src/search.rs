use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::kb::Kb;
use crate::page::{self, State};
use crate::source;
use crate::tag::{self, Tags};
use crate::usage;

/// Words too common to tell pages apart. They are ignored unless the query
/// has nothing else.
const STOPWORDS: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "by", "can", "did", "do", "does", "for", "from",
    "has", "have", "how", "i", "in", "is", "it", "its", "of", "on", "or", "our", "that", "the",
    "their", "they", "this", "to", "was", "we", "were", "what", "when", "where", "which", "who",
    "why", "will", "with",
];

/// At most this many matching lines are shown per page.
const LINES_PER_HIT: usize = 3;
/// A matching line is cut to this many characters.
const LINE_WIDTH: usize = 200;

pub struct Options {
    /// The most pages to return.
    pub limit: usize,
    /// Whether to search archived pages too.
    pub archived: bool,
    /// Only pages that carry every one of these tags.
    pub tags: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct LineMatch {
    /// Line number in the page file, counted from 1.
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct Hit {
    /// The knowledge base the page is in: its name, or its folder.
    pub kb: String,
    /// Full path of the page file.
    pub file: String,
    /// The path as printed: one that opens from the current directory.
    #[serde(skip)]
    pub shown: String,
    /// Path relative to the knowledge base root.
    pub page: String,
    pub slug: String,
    pub title: String,
    /// `None` when the front matter is unusable.
    pub state: Option<State>,
    pub summary: String,
    /// The tags of the sources the page lists.
    pub tags: Vec<String>,
    /// How many of the query's words this page matches.
    pub terms_matched: usize,
    pub score: u32,
    pub matches: Vec<LineMatch>,
}

/// Rank the wiki pages of one or more knowledge bases by keyword match,
/// without calling Claude. Pages matching more of the query's words come
/// first; title, slug and summary matches weigh more than body matches.
///
/// Each knowledge base counts the search as an event for every page it could
/// have returned, and a hit for every page it does return.
pub fn run(kbs: &[Kb], query: &str, options: &Options) -> Result<Vec<Hit>> {
    let terms = terms(query);
    if terms.is_empty() {
        bail!("search needs at least one word");
    }
    let phrase = (terms.len() > 1).then(|| {
        query
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    });

    let mut hits = Vec::new();
    let mut scopes = Vec::new();
    for kb in kbs {
        scopes.push(collect(kb, &terms, phrase.as_deref(), options, &mut hits)?);
    }
    hits.sort_by(|a, b| {
        b.terms_matched
            .cmp(&a.terms_matched)
            .then(b.score.cmp(&a.score))
            .then(a.kb.cmp(&b.kb))
            .then(a.slug.cmp(&b.slug))
    });
    hits.truncate(options.limit);

    // Only the pages shown are hits: a page cut by `--limit` was not found.
    for (kb, scope) in kbs.iter().zip(&scopes) {
        let shown: Vec<String> = hits
            .iter()
            .filter(|hit| hit.kb == kb.label)
            .map(|hit| hit.slug.clone())
            .collect();
        usage::record_event(kb, scope, &shown);
    }
    Ok(hits)
}

/// Add the matching pages of one knowledge base to `hits`. Returns the slugs
/// of the pages the search covered: those that pass the tag filter, archived
/// pages included even when they are not searched, so that they age too.
fn collect(
    kb: &Kb,
    terms: &[String],
    phrase: Option<&str>,
    options: &Options,
    hits: &mut Vec<Hit>,
) -> Result<Vec<String>> {
    let sources = source::load_manifest(kb)?;
    let tags = Tags::new(&sources);
    let mut scope = Vec::new();
    for page in page::load_wiki(kb)?.pages {
        let (title, summary, state) = match &page.meta {
            Ok(meta) => (meta.title.clone(), meta.summary.clone(), Some(meta.state)),
            Err(_) => (page.slug.clone(), String::new(), None),
        };
        let page_tags = tags.of(&page);
        if !tag::matches(&page_tags, &options.tags) {
            continue;
        }
        scope.push(page.slug.clone());
        if state == Some(State::Archived) && !options.archived {
            continue;
        }
        let text = std::fs::read_to_string(kb.path(&page.rel))
            .with_context(|| format!("reading {}", page.rel))?;
        let (body, first_line) = page::body_of(&text);

        let title_lower = title.to_lowercase();
        let summary_lower = summary.to_lowercase();
        let lines: Vec<(usize, &str, String)> = body
            .lines()
            .enumerate()
            .map(|(i, line)| (first_line + i, line, line.to_lowercase()))
            .collect();

        let mut score = 0;
        let mut terms_matched = 0;
        for term in terms {
            let mut term_score = 0;
            if count(&title_lower, term) > 0 {
                term_score += 8;
            }
            if count(&page.slug, term) > 0 {
                term_score += 6;
            }
            if count(&summary_lower, term) > 0 {
                term_score += 4;
            }
            let in_body: usize = lines.iter().map(|(_, _, lower)| count(lower, term)).sum();
            term_score += in_body.min(5) as u32;
            if term_score > 0 {
                terms_matched += 1;
                score += term_score;
            }
        }
        if terms_matched == 0 {
            continue;
        }
        if let Some(phrase) = phrase
            && (title_lower.contains(phrase)
                || summary_lower.contains(phrase)
                || lines.iter().any(|(_, _, lower)| lower.contains(phrase)))
        {
            score += 10;
        }

        // The lines that match the most words, shown in page order.
        let mut matching: Vec<(usize, usize, &str)> = lines
            .iter()
            .filter_map(|(number, line, lower)| {
                let found = terms.iter().filter(|term| count(lower, term) > 0).count();
                (found > 0).then_some((found, *number, *line))
            })
            .collect();
        matching.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        matching.truncate(LINES_PER_HIT);
        matching.sort_by_key(|m| m.1);

        hits.push(Hit {
            kb: kb.label.clone(),
            file: kb.path(&page.rel).display().to_string(),
            shown: kb.shown_path(&page.rel),
            page: page.rel,
            slug: page.slug,
            title,
            state,
            summary,
            tags: page_tags,
            terms_matched,
            score,
            matches: matching
                .into_iter()
                .map(|(_, line, text)| LineMatch {
                    line,
                    text: shorten(text.trim()),
                })
                .collect(),
        });
    }

    Ok(scope)
}

/// `labelled` puts the knowledge base in front of each page, for a search
/// over several of them.
pub fn render(hits: &[Hit], labelled: bool) -> String {
    let mut out = String::new();
    for hit in hits {
        let state = hit.state.map_or("invalid front matter", State::as_str);
        if labelled {
            out.push_str(&format!("[{}] ", hit.kb));
        }
        out.push_str(&format!("{} — {} ({state})\n", hit.shown, hit.title));
        if !hit.summary.is_empty() {
            out.push_str(&format!("  {}\n", hit.summary));
        }
        if !hit.tags.is_empty() {
            out.push_str(&format!("  tags: {}\n", hit.tags.join(", ")));
        }
        for m in &hit.matches {
            out.push_str(&format!("  {}: {}\n", m.line, m.text));
        }
    }
    out
}

/// The query's distinct words, lowercased, without sentence punctuation and
/// without stopwords.
fn terms(query: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for word in query.split_whitespace() {
        let word = word
            .trim_matches(|c: char| "?!.,;:\"'()[]".contains(c))
            .to_lowercase();
        if !word.is_empty() && !all.contains(&word) {
            all.push(word);
        }
    }
    let useful: Vec<String> = all
        .iter()
        .filter(|w| !STOPWORDS.contains(&w.as_str()))
        .cloned()
        .collect();
    if useful.is_empty() { all } else { useful }
}

/// How many times `term` starts a word in `text`. Both must be lowercase.
/// `work` matches `workers` and `re-work`, and not `network`.
fn count(text: &str, term: &str) -> usize {
    text.match_indices(term)
        .filter(|(at, _)| {
            text[..*at]
                .chars()
                .next_back()
                .is_none_or(|before| !before.is_alphanumeric())
        })
        .count()
}

fn shorten(line: &str) -> String {
    match line.char_indices().nth(LINE_WIDTH) {
        Some((cut, _)) => format!("{}…", &line[..cut]),
        None => line.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_matches_at_the_start_of_words_only() {
        assert_eq!(count("workers do re-work on the network", "work"), 2);
        assert_eq!(count("between us, we agreed", "we"), 1);
        assert_eq!(count("uses skip locked and skip-locked", "skip"), 2);
        assert_eq!(count("the job-queue page", "job-queue"), 1);
        assert_eq!(count("", "x"), 0);
    }

    #[test]
    fn terms_drop_punctuation_duplicates_and_stopwords() {
        assert_eq!(
            terms("Why did we choose Postgres, not SQLite? postgres"),
            ["choose", "postgres", "not", "sqlite"]
        );
        // A query made only of stopwords is searched as it is.
        assert_eq!(terms("what is it"), ["what", "is", "it"]);
        assert!(terms("  ?! ").is_empty());
    }
}
