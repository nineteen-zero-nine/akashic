use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Result, bail};
use serde::Serialize;

use crate::kb::Kb;
use crate::page::{self, Page, State};
use crate::relation::Kind;
use crate::tag::{self, Filter};

/// The search for loops stops after finding this many.
const MAX_LOOPS: usize = 50;
/// The search for loops stops after following this many relations.
const SEARCH_BUDGET: usize = 1_000_000;
/// The overview lists this many of the pages that affect the most others.
const TOP_INFLUENCE: usize = 10;

pub struct Options {
    /// Whether archived pages take part.
    pub archived: bool,
    /// Only pages that carry every one of these tags take part.
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Node {
    pub slug: String,
    pub title: String,
    /// `None` when the front matter is unusable.
    pub state: Option<State>,
    /// Path relative to the knowledge base root.
    pub page: String,
    /// Full path of the page file.
    pub file: String,
    /// The path as printed: one that opens from the current directory.
    #[serde(skip)]
    pub shown: String,
}

/// A relation as it is written: page `from` says it `kind` page `to`.
#[derive(Debug, Clone, Serialize)]
pub struct Edge {
    pub from: String,
    pub kind: Kind,
    pub to: String,
    /// The explanation given on the line, citations included.
    pub note: String,
    pub sources: Vec<String>,
    /// No source states the relation; the author reasoned it out.
    pub inferred: bool,
    /// The page the relation is written on, relative to the knowledge base root.
    pub page: String,
    /// Line number in that page, counted from 1.
    pub line: usize,
    #[serde(skip)]
    shown: String,
    /// The nodes it joins, in the direction the effect travels.
    #[serde(skip)]
    acts: (usize, usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LoopKind {
    /// A change comes back around amplified.
    Reinforcing,
    /// A change comes back around opposed.
    Balancing,
    /// Two pages are joined by relations that pull opposite ways.
    Unclear,
}

/// A chain of relations that leads back to where it started.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Loop {
    pub kind: LoopKind,
    /// A `delays` relation is part of it, so its effect arrives late.
    pub delayed: bool,
    /// At least one step rests on inferred relations only.
    pub inferred: bool,
    /// Slugs in the order the effect travels; the last affects the first.
    pub pages: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Influence {
    #[serde(flatten)]
    pub page: Node,
    /// Pages it affects in one step.
    pub direct: usize,
    /// Pages it affects through any number of steps.
    pub reach: usize,
}

/// The whole knowledge base.
#[derive(Debug, Serialize)]
pub struct Overview {
    /// Pages that take part in at least one relation.
    pub pages: usize,
    pub relations: Vec<Edge>,
    pub loops: Vec<Loop>,
    /// The search for loops stopped early, so `loops` may be incomplete.
    pub loops_cut_short: bool,
    /// Pages that affect others, the widest reach first.
    pub influence: Vec<Influence>,
}

/// One page and what surrounds it.
#[derive(Debug, Serialize)]
pub struct Focus {
    pub page: Node,
    /// Relations through which the page affects another page directly.
    pub affects: Vec<Edge>,
    /// Relations through which another page affects it directly.
    pub affected_by: Vec<Edge>,
    /// Every page it affects, through any number of steps.
    pub downstream: Vec<String>,
    /// Every page that affects it, through any number of steps.
    pub upstream: Vec<String>,
    /// The loops the page is part of.
    pub loops: Vec<Loop>,
    /// The search for loops stopped early, so `loops` may be incomplete.
    pub loops_cut_short: bool,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum Report {
    Overview(Overview),
    Focus(Focus),
}

#[derive(Debug, Serialize)]
pub struct Map {
    #[serde(flatten)]
    pub report: Report,
    /// Problems with relation lines, which `akashic lint` lists. A line that
    /// cannot be read, or that points to a missing page, is not in the map.
    pub lint_problems: usize,
    /// The same relations as a Mermaid diagram.
    #[serde(skip)]
    pub mermaid: String,
}

impl Map {
    /// Whether there is nothing to show.
    pub fn is_empty(&self) -> bool {
        match &self.report {
            Report::Overview(overview) => overview.relations.is_empty(),
            Report::Focus(focus) => focus.affects.is_empty() && focus.affected_by.is_empty(),
        }
    }
}

/// Read the relations pages declare under `## Relations` and work out what
/// follows from them: which pages affect which, and where effects come back
/// around. Nothing here is judgement, and Claude is not called.
///
/// `focus` names one page, by slug or path, to look at instead of the whole
/// knowledge base.
pub fn run(kb: &Kb, focus: Option<&str>, options: &Options) -> Result<Map> {
    let wiki = page::load_wiki(kb)?;
    let filter = Filter::new(kb, &wiki.pages, &options.tags)?;
    let (graph, lint_problems) = build(kb, &wiki.pages, options, filter.as_ref());
    let (loops, loops_cut_short) = graph.loops();

    let Some(given) = focus else {
        return Ok(Map {
            mermaid: graph.mermaid(None),
            report: Report::Overview(graph.overview(loops, loops_cut_short)),
            lint_problems,
        });
    };
    let name = Path::new(given)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let slug = name.strip_suffix(".md").unwrap_or(&name);
    let Some(at) = graph.nodes.iter().position(|node| node.slug == slug) else {
        if let Some(filter) = &filter
            && !filter.contains(slug)
            && wiki.pages.iter().any(|page| page.slug == slug)
        {
            bail!(
                "`{slug}` does not carry the {}",
                tag::describe(&filter.tags)
            );
        }
        if wiki.pages.iter().any(|page| page.slug == slug) {
            bail!("`{slug}` is archived; pass --archived to map archived pages too");
        }
        bail!("no page named `{slug}` in wiki/");
    };
    let focus = graph.focus(at, loops, loops_cut_short);
    let mut around: BTreeSet<usize> = graph.reach[at].clone();
    around.extend(graph.upstream(at));
    around.insert(at);
    Ok(Map {
        mermaid: graph.mermaid(Some(&around)),
        report: Report::Focus(focus),
        lint_problems,
    })
}

/// The graph of the pages that are not hidden, and the number of relation
/// lines that lint would report. A page is hidden when it is archived, or
/// outside `filter`.
fn build(kb: &Kb, pages: &[Page], options: &Options, filter: Option<&Filter>) -> (Graph, usize) {
    let state = |page: &Page| page.meta.as_ref().ok().map(|meta| meta.state);
    let shown: Vec<&Page> = pages
        .iter()
        .filter(|page| options.archived || state(page) != Some(State::Archived))
        .filter(|page| filter.is_none_or(|filter| filter.contains(&page.slug)))
        .collect();
    let index: BTreeMap<&str, usize> = shown
        .iter()
        .enumerate()
        .map(|(at, page)| (page.slug.as_str(), at))
        .collect();
    let exists: BTreeSet<&str> = pages.iter().map(|page| page.slug.as_str()).collect();

    let nodes = shown
        .iter()
        .map(|page| Node {
            slug: page.slug.clone(),
            title: page
                .meta
                .as_ref()
                .map_or_else(|_| page.slug.clone(), |meta| meta.title.clone()),
            state: state(page),
            page: page.rel.clone(),
            file: kb.path(&page.rel).display().to_string(),
            shown: kb.shown_path(&page.rel),
        })
        .collect();

    let mut lint_problems = 0;
    let mut edges = Vec::new();
    for (from, page) in shown.iter().enumerate() {
        lint_problems += page.relation_problems.len();
        for relation in &page.relations {
            let Some(&to) = index.get(relation.target.as_str()) else {
                // A hidden page is left out quietly; a page that does not
                // exist is a broken link.
                lint_problems += usize::from(!exists.contains(relation.target.as_str()));
                continue;
            };
            edges.push(Edge {
                from: page.slug.clone(),
                kind: relation.kind,
                to: relation.target.clone(),
                note: relation.note.clone(),
                sources: relation.sources.clone(),
                inferred: relation.inferred,
                page: page.rel.clone(),
                line: relation.line,
                shown: kb.shown_path(&page.rel),
                // What a page depends on is what affects it.
                acts: match relation.kind {
                    Kind::DependsOn => (to, from),
                    _ => (from, to),
                },
            });
        }
    }
    (Graph::new(nodes, edges), lint_problems)
}

struct Graph {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    /// The edges joining each pair of nodes, keyed in the direction the
    /// effect travels.
    links: BTreeMap<(usize, usize), Vec<usize>>,
    /// The nodes each node affects in one step.
    out: Vec<BTreeSet<usize>>,
    /// The nodes each node affects through one or more steps. A node is in
    /// its own set exactly when it is on a loop.
    reach: Vec<BTreeSet<usize>>,
}

impl Graph {
    fn new(nodes: Vec<Node>, edges: Vec<Edge>) -> Graph {
        let mut links: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
        let mut out = vec![BTreeSet::new(); nodes.len()];
        for (at, edge) in edges.iter().enumerate() {
            links.entry(edge.acts).or_default().push(at);
            out[edge.acts.0].insert(edge.acts.1);
        }
        let reach = (0..nodes.len())
            .map(|start| {
                let mut seen = BTreeSet::new();
                let mut todo: Vec<usize> = out[start].iter().copied().collect();
                while let Some(node) = todo.pop() {
                    if seen.insert(node) {
                        todo.extend(out[node].iter().copied());
                    }
                }
                seen
            })
            .collect();
        Graph {
            nodes,
            edges,
            links,
            out,
            reach,
        }
    }

    /// The nodes that affect `at` through one or more steps, without `at`.
    fn upstream(&self, at: usize) -> BTreeSet<usize> {
        (0..self.nodes.len())
            .filter(|&other| other != at && self.reach[other].contains(&at))
            .collect()
    }

    fn slugs(&self, nodes: impl IntoIterator<Item = usize>) -> Vec<String> {
        nodes.into_iter().map(|at| self.nodes[at].slug.clone()).collect()
    }

    /// Every loop, each found once, the shortest first; and whether the
    /// search gave up before it had looked everywhere.
    fn loops(&self) -> (Vec<Loop>, bool) {
        let mut search = Search {
            graph: self,
            start: 0,
            path: Vec::new(),
            on_path: vec![false; self.nodes.len()],
            found: Vec::new(),
            budget: SEARCH_BUDGET,
            cut_short: false,
        };
        for start in 0..self.nodes.len() {
            if self.reach[start].contains(&start) {
                search.start = start;
                search.visit(start);
            }
        }
        let mut loops: Vec<Loop> = search.found.iter().map(|path| self.describe(path)).collect();
        loops.sort_by(|a, b| a.pages.len().cmp(&b.pages.len()).then(a.pages.cmp(&b.pages)));
        (loops, search.cut_short)
    }

    /// What kind of loop the nodes of `path` form. A step opposes a change
    /// when it balances or delays, and passes it on otherwise; an odd number
    /// of opposing steps makes the loop balancing.
    fn describe(&self, path: &[usize]) -> Loop {
        let mut opposing = 0;
        let mut unclear = false;
        let mut delayed = false;
        let mut inferred = false;
        for (at, &from) in path.iter().enumerate() {
            let to = path[(at + 1) % path.len()];
            let edges: Vec<&Edge> = self.links[&(from, to)].iter().map(|&e| &self.edges[e]).collect();
            let opposes = edges.iter().any(|e| matches!(e.kind, Kind::Balances | Kind::Delays));
            let passes_on = edges.iter().any(|e| !matches!(e.kind, Kind::Balances | Kind::Delays));
            opposing += usize::from(opposes);
            unclear |= opposes && passes_on;
            delayed |= edges.iter().any(|e| e.kind == Kind::Delays);
            inferred |= edges.iter().all(|e| e.inferred);
        }
        Loop {
            kind: if unclear {
                LoopKind::Unclear
            } else if opposing % 2 == 1 {
                LoopKind::Balancing
            } else {
                LoopKind::Reinforcing
            },
            delayed,
            inferred,
            pages: self.slugs(path.iter().copied()),
        }
    }

    fn overview(&self, loops: Vec<Loop>, loops_cut_short: bool) -> Overview {
        let mut involved = BTreeSet::new();
        for edge in &self.edges {
            involved.extend([edge.acts.0, edge.acts.1]);
        }
        let mut influence: Vec<Influence> = (0..self.nodes.len())
            .filter(|&at| !self.out[at].is_empty())
            .map(|at| Influence {
                page: self.nodes[at].clone(),
                direct: self.out[at].iter().filter(|&&to| to != at).count(),
                reach: self.reach[at].iter().filter(|&&to| to != at).count(),
            })
            .collect();
        influence.sort_by(|a, b| {
            b.reach
                .cmp(&a.reach)
                .then(b.direct.cmp(&a.direct))
                .then(a.page.slug.cmp(&b.page.slug))
        });
        Overview {
            pages: involved.len(),
            relations: self.edges.clone(),
            loops,
            loops_cut_short,
            influence,
        }
    }

    fn focus(&self, at: usize, loops: Vec<Loop>, loops_cut_short: bool) -> Focus {
        let slug = &self.nodes[at].slug;
        let touching = |end: fn(&Edge) -> usize| -> Vec<Edge> {
            self.edges.iter().filter(|edge| end(edge) == at).cloned().collect()
        };
        Focus {
            page: self.nodes[at].clone(),
            affects: touching(|edge| edge.acts.0),
            affected_by: touching(|edge| edge.acts.1),
            downstream: self.slugs(self.reach[at].iter().copied().filter(|&to| to != at)),
            upstream: self.slugs(self.upstream(at)),
            loops: loops.into_iter().filter(|l| l.pages.contains(slug)).collect(),
            loops_cut_short,
        }
    }

    /// A Mermaid flowchart of the relations whose two ends are both in
    /// `keep`, or of all of them. Arrows point the way the effect travels,
    /// and are dotted for inferred relations.
    fn mermaid(&self, keep: Option<&BTreeSet<usize>>) -> String {
        let kept = |edge: &&Edge| {
            keep.is_none_or(|keep| keep.contains(&edge.acts.0) && keep.contains(&edge.acts.1))
        };
        let edges: Vec<&Edge> = self.edges.iter().filter(kept).collect();
        let mut drawn = BTreeSet::new();
        for edge in &edges {
            drawn.extend([edge.acts.0, edge.acts.1]);
        }
        let mut out = String::from("graph LR\n");
        // Slugs can be words Mermaid reserves, such as `end`, so nodes get
        // ids of their own.
        for at in drawn {
            let title = self.nodes[at].title.replace('"', "#quot;");
            out.push_str(&format!("    n{at}[\"{title}\"]\n"));
        }
        for edge in edges {
            let label = match edge.kind {
                Kind::DependsOn => "needed by",
                kind => kind.as_str(),
            };
            let arrow = if edge.inferred { "-.->" } else { "-->" };
            out.push_str(&format!(
                "    n{} {arrow}|{label}| n{}\n",
                edge.acts.0, edge.acts.1
            ));
        }
        out
    }
}

/// A depth-first search for the loops through `start` that use no node
/// before it, so that each loop is found once, from its first node.
struct Search<'a> {
    graph: &'a Graph,
    start: usize,
    path: Vec<usize>,
    on_path: Vec<bool>,
    found: Vec<Vec<usize>>,
    budget: usize,
    cut_short: bool,
}

impl Search<'_> {
    fn visit(&mut self, node: usize) {
        let graph = self.graph;
        self.path.push(node);
        self.on_path[node] = true;
        for &next in &graph.out[node] {
            if self.found.len() >= MAX_LOOPS || self.budget == 0 {
                self.cut_short = true;
                break;
            }
            self.budget -= 1;
            if next == self.start {
                self.found.push(self.path.clone());
            } else if next > self.start
                && !self.on_path[next]
                // Only a node that leads back to the start can close a loop.
                && graph.reach[next].contains(&self.start)
            {
                self.visit(next);
            }
        }
        self.on_path[node] = false;
        self.path.pop();
    }
}

pub fn render(map: &Map) -> String {
    match &map.report {
        Report::Overview(overview) => render_overview(overview),
        Report::Focus(focus) => render_focus(focus),
    }
}

fn render_overview(overview: &Overview) -> String {
    if overview.relations.is_empty() {
        return String::new();
    }
    let mut out = format!(
        "{} relation(s) between {} page(s)\n\n",
        overview.relations.len(),
        overview.pages
    );
    if overview.loops.is_empty() && !overview.loops_cut_short {
        out.push_str("Loops: none\n");
    } else {
        out.push_str(&render_loops(&overview.loops, overview.loops_cut_short));
    }
    out.push_str("\nMost influence:\n");
    for entry in overview.influence.iter().take(TOP_INFLUENCE) {
        out.push_str(&format!(
            "  {} — {}: affects {} page(s), {} directly\n",
            entry.page.shown, entry.page.title, entry.reach, entry.direct
        ));
    }
    out
}

fn render_focus(focus: &Focus) -> String {
    let state = focus.page.state.map_or("invalid front matter", State::as_str);
    let mut out = format!("{} — {} ({state})\n", focus.page.shown, focus.page.title);
    for (heading, edges) in [("Affects", &focus.affects), ("Affected by", &focus.affected_by)] {
        if edges.is_empty() {
            continue;
        }
        out.push_str(&format!("\n{heading}:\n"));
        for edge in edges {
            out.push_str(&format!("  {} {} {}", edge.from, edge.kind.as_str(), edge.to));
            if !edge.note.is_empty() {
                out.push_str(&format!(" — {}", edge.note));
            }
            out.push_str(&format!(" ({}:{})\n", edge.shown, edge.line));
        }
    }
    for (heading, slugs) in [("Downstream", &focus.downstream), ("Upstream", &focus.upstream)] {
        if !slugs.is_empty() {
            out.push_str(&format!("\n{heading}, {} page(s): {}\n", slugs.len(), slugs.join(", ")));
        }
    }
    if !focus.loops.is_empty() || (focus.loops_cut_short && !focus.affects.is_empty()) {
        out.push('\n');
        out.push_str(&render_loops(&focus.loops, focus.loops_cut_short));
    }
    out
}

fn render_loops(loops: &[Loop], cut_short: bool) -> String {
    let mut out = String::from("Loops, each arrow reading \"affects\":\n");
    for found in loops {
        let kind = match found.kind {
            LoopKind::Reinforcing => "reinforcing",
            LoopKind::Balancing => "balancing",
            LoopKind::Unclear => "unclear",
        };
        out.push_str(&format!("  {kind}"));
        if found.delayed {
            out.push_str(", with a delay");
        }
        if found.inferred {
            out.push_str(", partly inferred");
        }
        out.push_str(&format!(": {} → {}\n", found.pages.join(" → "), found.pages[0]));
    }
    if cut_short {
        out.push_str("  The search for loops stopped early; there may be more.\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A graph over nodes named `a`, `b`, …, from relations written as
    /// `"a causes b"`. A trailing `?` marks the relation as inferred.
    fn graph(count: usize, relations: &[&str]) -> Graph {
        let name = |at: usize| ((b'a' + at as u8) as char).to_string();
        let nodes = (0..count)
            .map(|at| Node {
                slug: name(at),
                title: name(at).to_uppercase(),
                state: Some(State::Draft),
                page: format!("wiki/{}.md", name(at)),
                file: String::new(),
                shown: format!("wiki/{}.md", name(at)),
            })
            .collect();
        let edges = relations
            .iter()
            .map(|written| {
                let inferred = written.ends_with('?');
                let words: Vec<&str> = written.trim_end_matches('?').split(' ').collect();
                let at = |slug: &str| (slug.as_bytes()[0] - b'a') as usize;
                let kind = Kind::ALL.into_iter().find(|k| k.as_str() == words[1]).unwrap();
                let (from, to) = (at(words[0]), at(words[2]));
                Edge {
                    from: words[0].into(),
                    kind,
                    to: words[2].into(),
                    note: String::new(),
                    sources: Vec::new(),
                    inferred,
                    page: String::new(),
                    line: 1,
                    shown: String::new(),
                    acts: if kind == Kind::DependsOn { (to, from) } else { (from, to) },
                }
            })
            .collect();
        Graph::new(nodes, edges)
    }

    fn loops(graph: &Graph) -> Vec<(LoopKind, String)> {
        graph
            .loops()
            .0
            .into_iter()
            .map(|found| (found.kind, found.pages.join(">")))
            .collect()
    }

    #[test]
    fn a_chain_has_reach_and_no_loops() {
        let g = graph(4, &["a causes b", "b reinforces c", "d depends-on c"]);
        assert_eq!(loops(&g), []);
        // d depends on c, so the effect travels from c to d.
        assert_eq!(g.slugs(g.reach[0].iter().copied()), ["b", "c", "d"]);
        assert_eq!(g.slugs(g.upstream(3)), ["a", "b", "c"]);
        assert!(g.reach[3].is_empty());

        let overview = g.overview(Vec::new(), false);
        assert_eq!(overview.pages, 4);
        let ranked: Vec<_> = overview
            .influence
            .iter()
            .map(|i| (i.page.slug.as_str(), i.reach, i.direct))
            .collect();
        assert_eq!(ranked, [("a", 3, 1), ("b", 2, 1), ("c", 1, 1)]);
    }

    #[test]
    fn loops_are_reinforcing_or_balancing_by_the_number_of_opposing_steps() {
        let g = graph(3, &["a causes b", "b reinforces c", "c causes a"]);
        assert_eq!(loops(&g), [(LoopKind::Reinforcing, "a>b>c".to_string())]);

        let g = graph(3, &["a causes b", "b causes c", "c balances a"]);
        assert_eq!(loops(&g), [(LoopKind::Balancing, "a>b>c".to_string())]);

        // Two opposing steps cancel out.
        let g = graph(2, &["a balances b", "b balances a"]);
        assert_eq!(loops(&g), [(LoopKind::Reinforcing, "a>b".to_string())]);

        // b depends on a: a affects b, and b affects a back.
        let g = graph(2, &["b depends-on a", "b causes a"]);
        assert_eq!(loops(&g), [(LoopKind::Reinforcing, "a>b".to_string())]);
    }

    #[test]
    fn a_delay_opposes_and_marks_the_loop() {
        let g = graph(3, &["a causes b", "b causes c", "c delays a?"]);
        let (found, cut_short) = g.loops();
        assert!(!cut_short);
        assert_eq!(
            found,
            [Loop {
                kind: LoopKind::Balancing,
                delayed: true,
                inferred: true,
                pages: vec!["a".into(), "b".into(), "c".into()],
            }]
        );
    }

    #[test]
    fn relations_pulling_opposite_ways_make_a_loop_unclear() {
        let g = graph(2, &["a reinforces b", "a balances b", "b causes a"]);
        assert_eq!(loops(&g), [(LoopKind::Unclear, "a>b".to_string())]);
        // One stated relation is enough for a step not to count as inferred.
        let g = graph(2, &["a causes b?", "a reinforces b", "b causes a"]);
        assert!(!g.loops().0[0].inferred);
    }

    #[test]
    fn every_loop_is_found_once_shortest_first() {
        let g = graph(
            4,
            &["a causes b", "b causes a", "b causes c", "c causes a", "c causes d", "d causes c"],
        );
        assert_eq!(
            loops(&g),
            [
                (LoopKind::Reinforcing, "a>b".to_string()),
                (LoopKind::Reinforcing, "c>d".to_string()),
                (LoopKind::Reinforcing, "a>b>c".to_string()),
            ]
        );
        let focus = g.focus(3, g.loops().0, false);
        assert_eq!(focus.loops.len(), 1);
        assert_eq!(focus.upstream, ["a", "b", "c"]);
        assert_eq!(focus.downstream, ["a", "b", "c"]);
        assert_eq!((focus.affects.len(), focus.affected_by.len()), (1, 1));
    }

    #[test]
    fn the_search_for_loops_gives_up_on_a_graph_with_too_many() {
        // Every pair of 8 nodes joined both ways: thousands of loops.
        let names: Vec<String> = (0..8u8).map(|at| ((b'a' + at) as char).to_string()).collect();
        let mut relations = Vec::new();
        for from in &names {
            for to in &names {
                if from != to {
                    relations.push(format!("{from} causes {to}"));
                }
            }
        }
        let relations: Vec<&str> = relations.iter().map(String::as_str).collect();
        let (found, cut_short) = graph(8, &relations).loops();
        assert_eq!(found.len(), MAX_LOOPS);
        assert!(cut_short);
    }

    #[test]
    fn mermaid_draws_arrows_the_way_the_effect_travels() {
        let g = graph(3, &["a causes b", "b depends-on c?"]);
        assert_eq!(
            g.mermaid(None),
            "graph LR\n    n0[\"A\"]\n    n1[\"B\"]\n    n2[\"C\"]\n    n0 -->|causes| n1\n    n2 -.->|needed by| n1\n"
        );
        let only: BTreeSet<usize> = [0, 1].into();
        assert_eq!(
            g.mermaid(Some(&only)),
            "graph LR\n    n0[\"A\"]\n    n1[\"B\"]\n    n0 -->|causes| n1\n"
        );
    }
}
