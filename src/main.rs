mod agent;
mod ask;
mod git;
mod ingest;
mod init;
mod kb;
mod lint;
mod page;
mod search;
mod source;
mod text;
mod verify;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};

use crate::kb::Kb;

#[derive(Debug, Parser)]
#[command(name = "akashic", version, about, propagate_version = true)]
struct Cli {
    /// Knowledge base folder. Default: $AKASHIC_KB, else the nearest parent
    /// folder containing akashic.toml
    #[arg(long, global = true, value_name = "DIR")]
    kb: Option<PathBuf>,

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
    },
    /// Capture a source and have Claude fold it into the wiki
    Ingest {
        /// A file path, an http(s) URL, or `-` to read text from stdin
        source: String,
        /// Name for the source, used to build its id
        #[arg(long)]
        title: Option<String>,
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
        /// Print the results as JSON
        #[arg(long)]
        json: bool,
    },
    /// Have Claude answer a question from the wiki, with checked quotes
    Ask {
        /// The question
        #[arg(required = true)]
        question: Vec<String>,
        /// Print the answer as JSON
        #[arg(long)]
        json: bool,
    },
    /// Print the usage guide for agents; works outside a knowledge base
    Guide {
        /// Write it to GUIDE.md in the knowledge base instead, to bring an
        /// older knowledge base up to date
        #[arg(long)]
        write: bool,
    },
}

/// Exit codes: 0 success; 1 lint found errors, verify flagged a page, search
/// matched nothing or the wiki does not answer the question; 2 the command
/// failed.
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
        Command::Init { path } => init::run(&path)?,
        Command::Ingest { source, title } => {
            let kb = Kb::open(cli.kb.as_deref())?;
            ingest::run(&kb, &source, title.as_deref())?;
        }
        Command::Lint { json } => {
            let kb = Kb::open(cli.kb.as_deref())?;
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
            let kb = Kb::open(cli.kb.as_deref())?;
            let was_clean = kb.root.join(".git").exists() && git::changed_paths(&kb.root)?.is_empty();
            lint::write_index(&kb)?;
            if was_clean && !git::changed_paths(&kb.root)?.is_empty() {
                git::commit_all(&kb.root, "index: regenerate")?;
            }
            println!("index.md is up to date");
        }
        Command::Verify { pages, fix, json } => {
            let kb = Kb::open(cli.kb.as_deref())?;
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
        Command::Search {
            query,
            limit,
            archived,
            json,
        } => {
            let kb = Kb::open(cli.kb.as_deref())?;
            let query = query.join(" ");
            let hits = search::run(&kb, &query, &search::Options { limit, archived })?;
            if json {
                println!("{}", serde_json::to_string_pretty(&hits)?);
            } else {
                print!("{}", search::render(&hits));
            }
            if hits.is_empty() {
                eprintln!("no pages match `{query}`");
                return Ok(ExitCode::from(1));
            }
        }
        Command::Ask { question, json } => {
            let kb = Kb::open(cli.kb.as_deref())?;
            let answer = ask::run(&kb, &question.join(" "))?;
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
        Command::Guide { write: false } => print!("{}", kb::GUIDE),
        Command::Guide { write: true } => {
            let kb = Kb::open(cli.kb.as_deref())?;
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
