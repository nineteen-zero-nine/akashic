use serde::Serialize;

use crate::page;

/// The line format, as shown to agents in prompts and lint messages.
pub const FORMAT: &str = "- <type> [[slug]]: why [src:id]";

/// How a page bears on another one. The names are the words written in pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Causes,
    DependsOn,
    Reinforces,
    Balances,
    Delays,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Causes,
        Kind::DependsOn,
        Kind::Reinforces,
        Kind::Balances,
        Kind::Delays,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Causes => "causes",
            Kind::DependsOn => "depends-on",
            Kind::Reinforces => "reinforces",
            Kind::Balances => "balances",
            Kind::Delays => "delays",
        }
    }

    /// What the relation says, with `this` standing for the page it is on.
    pub fn meaning(self) -> &'static str {
        match self {
            Kind::Causes => "this page's subject brings the target about or increases it",
            Kind::DependsOn => "this page's subject needs the target to work or to exist",
            Kind::Reinforces => "more of this page's subject means more of the target",
            Kind::Balances => "this page's subject limits or counteracts the target",
            Kind::Delays => "this page's subject slows the target down or postpones it",
        }
    }

    /// Every type, comma separated, for messages.
    pub fn list() -> String {
        Kind::ALL.map(Kind::as_str).join(", ")
    }

    fn parse(word: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.as_str() == word)
    }
}

/// One line of a page's `## Relations` section.
#[derive(Debug, Clone, PartialEq)]
pub struct Relation {
    pub kind: Kind,
    /// Slug of the page the relation points to.
    pub target: String,
    /// The explanation after the colon, citations included.
    pub note: String,
    /// Source ids cited on the line.
    pub sources: Vec<String>,
    /// The explanation starts with "Inference:": no source states the relation.
    pub inferred: bool,
    /// Line number in the page file, counted from 1.
    pub line: usize,
}

/// Read the `## Relations` section of the page `slug`. `prose` is the page
/// body without code, `first_line` the file line its first line is on.
/// Returns the relations that can be used, and what is wrong with the section
/// in words an agent can act on.
pub fn parse(slug: &str, prose: &str, first_line: usize) -> (Vec<Relation>, Vec<String>) {
    let mut relations = Vec::new();
    let mut problems = Vec::new();
    let mut inside = false;
    for (offset, line) in prose.lines().enumerate() {
        let line = line.trim();
        if let Some((level, title)) = heading(line) {
            inside = level == 2 && title.eq_ignore_ascii_case("relations");
            continue;
        }
        if !inside {
            continue;
        }
        // Every list item in the section is a relation; other lines are prose.
        let Some(item) = ["- ", "* ", "+ "].iter().find_map(|mark| line.strip_prefix(mark)) else {
            continue;
        };
        let number = first_line + offset;
        match parse_item(item, number) {
            Ok(relation) if relation.target == slug => problems.push(format!(
                "line {number}: a page cannot have a relation to itself"
            )),
            Ok(relation) => {
                if relation.sources.is_empty() && !relation.inferred {
                    problems.push(format!(
                        "line {number}: relation `{} [[{}]]` has no citation; end it with \
                         `[src:id]`, or start its explanation with \"Inference:\" if no source \
                         states it",
                        relation.kind.as_str(),
                        relation.target
                    ));
                }
                relations.push(relation);
            }
            Err(problem) => problems.push(format!("line {number}: {problem}")),
        }
    }
    (relations, problems)
}

/// The level and title of a Markdown heading line.
fn heading(line: &str) -> Option<(usize, &str)> {
    let title = line.trim_start_matches('#');
    let level = line.len() - title.len();
    ((1..=6).contains(&level) && (title.is_empty() || title.starts_with(' ')))
        .then(|| (level, title.trim()))
}

fn parse_item(item: &str, line: usize) -> Result<Relation, String> {
    let item = item.trim();
    let (word, rest) = item.split_once(char::is_whitespace).unwrap_or((item, ""));
    let kind = Kind::parse(word).ok_or_else(|| {
        format!(
            "unknown relation `{word}`; write `{FORMAT}` with one of these types: {}",
            Kind::list()
        )
    })?;
    let target = rest
        .trim_start()
        .strip_prefix("[[")
        .and_then(|after| after.split_once("]]"))
        .map(|(inner, after)| (inner.split(['|', '#']).next().unwrap_or("").trim(), after))
        .filter(|(target, _)| !target.is_empty());
    let Some((target, after)) = target else {
        return Err(format!(
            "relation `{}` does not name its target; write `{FORMAT}`",
            kind.as_str()
        ));
    };
    let after = after.trim_start();
    let note = after.strip_prefix(':').unwrap_or(after).trim();
    Ok(Relation {
        kind,
        target: target.to_string(),
        note: note.to_string(),
        sources: page::citations(note).into_iter().collect(),
        inferred: note.starts_with("Inference:"),
        line,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(prose: &str) -> (Vec<Relation>, Vec<String>) {
        parse("here", prose, 7)
    }

    #[test]
    fn reads_the_relations_section_and_nothing_else() {
        let (relations, problems) = parsed(
            "# Here\n\
             - causes [[not-a-relation]]\n\
             \n\
             ## Relations\n\
             \n\
             What this page bears on.\n\
             - causes [[load]]: Each job adds work [src:a-1].\n\
             * depends-on [[store|the store]] [src:a-1, b-2]\n\
             - delays [[release#gate]]: Inference: reviews queue up.\n\
             \n\
             ## Notes\n\
             - balances [[also-not-a-relation]]\n",
        );
        assert_eq!(problems, Vec::<String>::new());
        let seen: Vec<_> = relations
            .iter()
            .map(|r| (r.kind, r.target.as_str(), r.line, r.inferred))
            .collect();
        assert_eq!(
            seen,
            [
                (Kind::Causes, "load", 13, false),
                (Kind::DependsOn, "store", 14, false),
                (Kind::Delays, "release", 15, true),
            ]
        );
        assert_eq!(relations[0].note, "Each job adds work [src:a-1].");
        assert_eq!(relations[1].sources, ["a-1", "b-2"]);
        assert!(relations[2].sources.is_empty());
    }

    #[test]
    fn reports_lines_that_cannot_be_used() {
        let (relations, problems) = parsed(
            "## Relations\n\
             - improves [[load]]: Faster [src:a-1].\n\
             - causes load [src:a-1]\n\
             - causes [[here]]: Itself [src:a-1].\n\
             - balances [[load]]: No citation.\n\
             - causes\n",
        );
        // An uncited relation is still a relation; lint asks for the citation.
        assert_eq!(relations.len(), 1);
        assert_eq!(relations[0].kind, Kind::Balances);
        assert_eq!(problems.len(), 5, "{problems:#?}");
        assert!(problems[0].starts_with("line 8: unknown relation `improves`"), "{problems:#?}");
        assert!(problems[0].contains("causes, depends-on, reinforces, balances, delays"));
        assert!(problems[1].starts_with("line 9: relation `causes` does not name its target"));
        assert!(problems[2].starts_with("line 10: a page cannot have a relation to itself"));
        assert!(problems[3].starts_with("line 11: relation `balances [[load]]` has no citation"));
        assert!(problems[4].starts_with("line 12: relation `causes` does not name its target"));
    }

    #[test]
    fn the_schema_template_describes_every_type_as_the_code_does() {
        let schema = include_str!("../templates/SCHEMA.md");
        for kind in Kind::ALL {
            let line = format!("  - `{}`: {}.\n", kind.as_str(), kind.meaning());
            assert!(schema.contains(&line), "SCHEMA.md should have the line {line:?}");
        }
    }

    #[test]
    fn only_a_second_level_relations_heading_opens_the_section() {
        for body in [
            "### Relations\n- nonsense\n",
            "## Related pages\n- nonsense\n",
            "##Relations\n- nonsense\n",
        ] {
            assert_eq!(parsed(body), (Vec::new(), Vec::new()), "{body}");
        }
        let (relations, problems) = parsed("## relations\n- causes [[x]] [src:a]\n");
        assert_eq!((relations.len(), problems.len()), (1, 0));
    }
}
