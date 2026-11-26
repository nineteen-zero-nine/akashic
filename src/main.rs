mod agent;
mod git;
mod ingest;
mod init;
mod kb;
mod lint;
mod page;
mod source;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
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
}

/// Exit codes: 0 success, 1 lint found errors, 2 the command failed.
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
    }
    Ok(ExitCode::SUCCESS)
}
