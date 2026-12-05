mod agent;
mod ask;
mod forget;
mod git;
mod github;
mod ingest;
mod init;
mod kb;
mod lint;
mod map;
mod page;
mod registry;
mod relation;
mod search;
mod source;
mod sync;
mod tag;
mod text;
mod usage;
mod verify;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{ArgAction, Parser, Subcommand};

use crate::kb::Kb;

#[derive(Debug, Parser)]
#[command(name = "akashic", version, about, propagate_version = true)]
struct Cli {
    /// Knowledge base, by name (see `akashic kb`) or folder. Default:
    /// $AKASHIC_KB, else the nearest parent folder containing akashic.toml.
    /// `search` accepts it several times
    #[arg(long, global = true, value_name = "NAME|DIR", action = ArgAction::Append)]
    kb: Vec<String>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Create a new knowledge base in an empty folder
    Init {
        /// Folder to create the knowledge base in
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Also give it this name, usable with --kb from any folder
        #[arg(long)]
        name: Option<String>,
        /// Do not create a GitHub repository, even when the akashic
        /// configuration has a [github] section
        #[arg(long)]
        local: bool,
    },
    /// Manage the names that --kb accepts
    Kb {
        #[command(subcommand)]
        action: KbAction,
    },
    /// Capture a source and have Claude fold it into the wiki
    Ingest {
        /// A file path, an http(s) URL, or `-` to read text from stdin
        source: String,
        /// Name for the source, used to build its id
        #[arg(long)]
        title: Option<String>,
        /// Tag the source, such as `project:water-drop`; the pages that use
        /// it carry its tags. Repeat for several
        #[arg(long = "tag", value_name = "TAG", value_parser = tag::parse)]
        tags: Vec<String>,
    },
    /// Add tags to captured sources, or take them off. A page carries the
    /// tags of its sources
    Tag {
        /// Source ids, as listed in sources.json and in page front matter
        #[arg(required = true, value_name = "SOURCE_ID")]
        sources: Vec<String>,
        /// Lowercase letters, digits and hyphens, optionally after one `key:`,
        /// such as `project:water-drop`. Repeat for several
        #[arg(long = "tag", value_name = "TAG", required = true, value_parser = tag::parse)]
        tags: Vec<String>,
        /// Take the tags off instead
        #[arg(long)]
        remove: bool,
    },
    /// Check the knowledge base without calling Claude
    Lint {
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Regenerate index.md from page front matter
    Index,
    /// Have Claude check pages against their sources and mark the ones that hold up as validated
    Verify {
        /// Pages to check, by slug or path. Default: every draft page
        pages: Vec<String>,
        /// Have Claude correct flagged pages, then check them again
        #[arg(long)]
        fix: bool,
        /// Print the results as JSON
        #[arg(long)]
        json: bool,
    },
    /// Delete the pages that searches and questions stopped finding, and the
    /// links to them, without calling Claude. `ingest` runs it too
    Forget {
        /// Change nothing; list every page's strength, weakest first, and
        /// mark the pages that would be forgotten
        #[arg(long)]
        dry_run: bool,
        /// Print the result as JSON
        #[arg(long)]
        json: bool,
    },
    /// Find pages by keyword, without calling Claude
    Search {
        /// Words to look for. Pages matching more of them rank higher
        #[arg(required = true)]
        query: Vec<String>,
        /// The most pages to show
        #[arg(long, default_value_t = 10)]
        limit: usize,
        /// Search archived pages too
        #[arg(long)]
        archived: bool,
        /// Search every named knowledge base
        #[arg(long)]
        all_kbs: bool,
        /// Only pages that carry this tag, from their sources. Repeat to
        /// require several
        #[arg(long = "tag", value_name = "TAG", value_parser = tag::parse)]
        tags: Vec<String>,
        /// Print the results as JSON
        #[arg(long)]
        json: bool,
    },
    /// Show how pages affect each other, from their `## Relations` lines:
    /// feedback loops and reach, without calling Claude
    Map {
        /// Show what this page affects and what affects it, by slug or
        /// path. Default: the whole knowledge base
        page: Option<String>,
        /// Map archived pages too
        #[arg(long)]
        archived: bool,
        /// Only pages that carry this tag, from their sources. Repeat to
        /// require several
        #[arg(long = "tag", value_name = "TAG", value_parser = tag::parse)]
        tags: Vec<String>,
        /// Print the map as JSON
        #[arg(long)]
        json: bool,
        /// Print the map as a Mermaid diagram
        #[arg(long, conflicts_with = "json")]
        mermaid: bool,
    },
    /// Have Claude answer a question from the wiki, with checked quotes
    Ask {
        /// The question
        #[arg(required = true)]
        question: Vec<String>,
        /// Answer only from pages that carry this tag, from their sources.
        /// Repeat to require several
        #[arg(long = "tag", value_name = "TAG", value_parser = tag::parse)]
        tags: Vec<String>,
        /// Print the answer as JSON
        #[arg(long)]
        json: bool,
    },
    /// Pull from the knowledge base's git remote, merge, and push
    Sync,
    /// Print the usage guide for agents; works outside a knowledge base
    Guide {
        /// Write it to GUIDE.md in the knowledge base instead, to bring an
        /// older knowledge base up to date
        #[arg(long)]
        write: bool,
    },
}

#[derive(Debug, Subcommand)]
enum KbAction {
    /// Give a knowledge base a name
    Add {
        /// Lowercase letters, digits and hyphens
        name: String,
        /// Its folder. Default: the knowledge base you are in
        path: Option<PathBuf>,
    },
    /// Forget a name. The folder is not touched
    Remove { name: String },
    /// List the named knowledge bases
    List {
        /// Print the list as JSON
        #[arg(long)]
        json: bool,
    },
}

/// The one knowledge base a command works on.
fn one_kb(given: &[String]) -> Result<Kb> {
    match given {
        [] => Kb::open(None),
        [one] => Kb::open(Some(one)),
        _ => bail!("this command works on one knowledge base; only `search` accepts --kb several times"),
    }
}

/// The knowledge bases a search covers, each once.
fn search_kbs(given: &[String], all: bool) -> Result<Vec<Kb>> {
    if all {
        if !given.is_empty() {
            bail!("--all-kbs already covers every named knowledge base; drop --kb");
        }
        return registry::open_all();
    }
    if given.len() < 2 {
        return Ok(vec![one_kb(given)?]);
    }
    let mut kbs: Vec<Kb> = Vec::new();
    for value in given {
        let kb = Kb::open(Some(value))?;
        if !kbs.iter().any(|seen| seen.root == kb.root) {
            kbs.push(kb);
        }
    }
    Ok(kbs)
}

fn kb_command(action: KbAction, given: &[String]) -> Result<()> {
    match action {
        KbAction::Add { name, path } => {
            let kb = match path {
                Some(path) => Kb::at(&path)?,
                None => one_kb(given)?,
            };
            if registry::add(&name, &kb.root)? {
                println!("`{name}` now names {}", kb.root.display());
            } else {
                println!("`{name}` already names {}", kb.root.display());
            }
        }
        KbAction::Remove { name } => {
            let dir = registry::remove(&name)?;
            println!("forgot `{name}`; the folder {} is untouched", dir.display());
        }
        KbAction::List { json } => {
            let registry = registry::load()?;
            let usable = |dir: &PathBuf| dir.join(kb::CONFIG_FILE).is_file();
            if json {
                let list: Vec<_> = registry
                    .kb
                    .iter()
                    .map(|(name, dir)| {
                        serde_json::json!({ "name": name, "path": dir, "usable": usable(dir) })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else if registry.kb.is_empty() {
                eprintln!("no knowledge bases are named yet; add one with `akashic kb add <name> [folder]`");
            } else {
                let width = registry.kb.keys().map(String::len).max().unwrap_or(0);
                for (name, dir) in &registry.kb {
                    let note = if usable(dir) { "" } else { "  (not a knowledge base)" };
                    println!("{name:width$}  {}{note}", dir.display());
                }
            }
        }
    }
    Ok(())
}

/// Exit codes: 0 success; 1 lint found errors, verify flagged a page, search
/// matched nothing, map found no relations or the wiki does not answer the
/// question; 2 the command failed.
fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::from(2)
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        Command::Init { path, name, local } => {
            // Find out what cannot work before creating anything.
            if let Some(name) = &name {
                registry::check_free(name)?;
            }
            let github = if local { None } else { registry::load()?.github };
            let repo = match &github {
                Some(github) => {
                    let folder = std::path::absolute(&path)?;
                    let folder = folder.file_name().map(|n| n.to_string_lossy().into_owned());
                    let repo = github::repo_for(github, name.as_deref().or(folder.as_deref()).unwrap_or(""))?;
                    github::check_available()?;
                    Some(repo)
                }
                None => None,
            };
            init::run(&path)?;
            let root = Kb::at(&path)?.root;
            if let Some(name) = &name {
                registry::add(name, &root)?;
                println!("named `{name}`; use it from anywhere with --kb {name}");
            }
            if let Some(repo) = repo {
                if let Err(err) = github::create(&root, &repo) {
                    bail!(
                        "the knowledge base was created, but its GitHub repository {repo} was not: {err:#}\n\
                         Once that is fixed, run: {}",
                        github::create_command(&root, &repo)
                    );
                }
                println!("created the private GitHub repository {repo} and pushed; `akashic sync` keeps it up to date");
            }
        }
        Command::Kb { action } => kb_command(action, &cli.kb)?,
        Command::Ingest {
            source,
            title,
            tags,
        } => {
            let kb = one_kb(&cli.kb)?;
            ingest::run(&kb, &source, title.as_deref(), &tags)?;
        }
        Command::Tag {
            sources,
            tags,
            remove,
        } => {
            let kb = one_kb(&cli.kb)?;
            let changed = tag::run(&kb, &sources, &tags, remove)?;
            if changed.is_empty() {
                if remove {
                    println!("none of these sources carries those tags; nothing to do");
                } else {
                    println!("these sources already carry those tags; nothing to do");
                }
            }
            for source in &changed {
                if source.tags.is_empty() {
                    println!("{} now carries no tags", source.id);
                } else {
                    println!("{} now carries {}", source.id, source.tags.join(", "));
                }
            }
        }
        Command::Lint { json } => {
            let kb = one_kb(&cli.kb)?;
            let report = lint::run(&kb, lint::Options { check_index: true })?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print!("{}", report.render());
            }
            if !report.errors.is_empty() {
                return Ok(ExitCode::from(1));
            }
        }
        Command::Index => {
            let kb = one_kb(&cli.kb)?;
            let was_clean = kb.root.join(".git").exists() && git::changed_paths(&kb.root)?.is_empty();
            lint::write_index(&kb)?;
            if was_clean && !git::changed_paths(&kb.root)?.is_empty() {
                git::commit_all(&kb.root, "index: regenerate")?;
            }
            println!("index.md is up to date");
        }
        Command::Verify { pages, fix, json } => {
            let kb = one_kb(&cli.kb)?;
            let summary = verify::run(&kb, &pages, fix)?;
            let flagged = summary.results.iter().filter(|r| !r.validated).count();
            if json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else if summary.results.is_empty() {
                println!("no draft pages to verify");
            } else {
                for result in &summary.results {
                    let fixed = if result.fixed > 0 {
                        format!(", {} problem(s) fixed", result.fixed)
                    } else {
                        String::new()
                    };
                    if result.validated {
                        println!(
                            "validated  {} ({} claims{fixed})",
                            result.page, result.claims
                        );
                    } else {
                        println!(
                            "flagged    {} ({} problem(s) in {} claims{fixed})",
                            result.page,
                            result.findings.len(),
                            result.claims
                        );
                        for finding in &result.findings {
                            println!("  - {}\n    {}", finding.claim, finding.problem);
                        }
                    }
                }
                println!(
                    "{} validated, {flagged} flagged, cost ${:.2}",
                    summary.results.len() - flagged,
                    summary.cost_usd
                );
            }
            if flagged > 0 {
                return Ok(ExitCode::from(1));
            }
        }
        Command::Forget { dry_run, json } => {
            let kb = one_kb(&cli.kb)?;
            let summary = forget::run(&kb, dry_run)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                print!("{}", forget::render(&summary, kb.config.decay.threshold));
            }
        }
        Command::Search {
            query,
            limit,
            archived,
            all_kbs,
            tags,
            json,
        } => {
            let kbs = search_kbs(&cli.kb, all_kbs)?;
            let query = query.join(" ");
            let options = search::Options {
                limit,
                archived,
                tags,
            };
            let hits = search::run(&kbs, &query, &options)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&hits)?);
            } else {
                print!("{}", search::render(&hits, all_kbs || kbs.len() > 1));
            }
            if hits.is_empty() {
                if options.tags.is_empty() {
                    eprintln!("no pages match `{query}`");
                } else {
                    eprintln!(
                        "no pages that carry the {} match `{query}`",
                        tag::describe(&options.tags)
                    );
                }
                return Ok(ExitCode::from(1));
            }
        }
        Command::Map {
            page,
            archived,
            tags,
            json,
            mermaid,
        } => {
            let kb = one_kb(&cli.kb)?;
            let options = map::Options { archived, tags };
            let map = map::run(&kb, page.as_deref(), &options)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&map)?);
            } else if mermaid {
                print!("{}", map.mermaid);
            } else {
                print!("{}", map::render(&map));
            }
            if map.lint_problems > 0 {
                eprintln!(
                    "warning: {} problem(s) with relation lines; run `akashic lint`",
                    map.lint_problems
                );
            }
            if map.is_empty() {
                match &map.report {
                    map::Report::Overview(_) if !options.tags.is_empty() => eprintln!(
                        "no relations join pages that carry the {}",
                        tag::describe(&options.tags)
                    ),
                    map::Report::Overview(_) => eprintln!(
                        "no relations are recorded; pages declare them under `## Relations`"
                    ),
                    map::Report::Focus(focus) => {
                        eprintln!("no relations involve `{}`", focus.page.slug);
                    }
                }
                return Ok(ExitCode::from(1));
            }
        }
        Command::Ask {
            question,
            tags,
            json,
        } => {
            let kb = one_kb(&cli.kb)?;
            let answer = ask::run(&kb, &question.join(" "), &tags)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&answer)?);
            } else {
                print!("{}", ask::render(&answer));
                eprintln!("cost ${:.2}", answer.cost_usd);
            }
            if !answer.answered {
                eprintln!("the knowledge base does not answer this question");
                return Ok(ExitCode::from(1));
            }
        }
        Command::Sync => {
            let kb = one_kb(&cli.kb)?;
            let summary = sync::run(&kb)?;
            if summary.pulled == 0 && summary.pushed == 0 {
                println!("already in sync with origin");
            } else {
                println!("pulled {} commit(s), pushed {} commit(s)", summary.pulled, summary.pushed);
            }
            for page in &summary.demoted {
                println!("back to draft, changed on both sides: {page}");
            }
            if summary.lint_errors > 0 {
                eprintln!(
                    "warning: after the pull, lint finds {} error(s); run `akashic lint`",
                    summary.lint_errors
                );
            }
        }
        Command::Guide { write: false } => print!("{}", kb::GUIDE),
        Command::Guide { write: true } => {
            let kb = one_kb(&cli.kb)?;
            let was_clean = kb.root.join(".git").exists() && git::changed_paths(&kb.root)?.is_empty();
            let path = kb.path(kb::GUIDE_FILE);
            std::fs::write(&path, kb::GUIDE)
                .with_context(|| format!("writing {}", path.display()))?;
            if was_clean && !git::changed_paths(&kb.root)?.is_empty() {
                git::commit_all(&kb.root, "guide: update")?;
            }
            println!("{} is up to date", kb::GUIDE_FILE);
        }
    }
    Ok(ExitCode::SUCCESS)
}
