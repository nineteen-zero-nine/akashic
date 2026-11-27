//! Creating the GitHub repository that backs a new knowledge base, through
//! the `gh` CLI and with the user's own GitHub login.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::registry::GitHub;

fn gh() -> Command {
    let bin = std::env::var_os("AKASHIC_GH_BIN").filter(|v| !v.is_empty());
    Command::new(bin.unwrap_or_else(|| "gh".into()))
}

/// The `owner/repository` a knowledge base called `name` gets. Fails on
/// anything GitHub would reject, so that it is found out before the knowledge
/// base is created.
pub fn repo_for(github: &GitHub, name: &str) -> Result<String> {
    let owner = github.owner.trim();
    let ok = |s: &str, extra: &str| {
        !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
    };
    if !ok(owner, "-") {
        bail!("`owner` under [github] in the akashic configuration must be a GitHub organization or user name; found `{owner}`");
    }
    let repo = format!("{}{name}", github.prefix);
    if !ok(&repo, "-_.") {
        bail!("`{repo}` cannot be a GitHub repository name: use letters, digits, hyphens, underscores and dots, or pass --name");
    }
    Ok(format!("{owner}/{repo}"))
}

/// Fail unless the GitHub CLI can be started.
pub fn check_available() -> Result<()> {
    let out = gh().arg("--version").output();
    if !out.is_ok_and(|out| out.status.success()) {
        bail!(
            "the akashic configuration asks for a GitHub repository, but the GitHub CLI `gh` could not be run; \
             install it and run `gh auth login`, or pass --local"
        );
    }
    Ok(())
}

/// The command `create` runs, for messages.
pub fn create_command(root: &Path, repo: &str) -> String {
    format!(
        "gh repo create {repo} --private --source {} --remote origin --push",
        root.display()
    )
}

/// Create the private repository `repo`, make it the `origin` of the git
/// repository at `root`, and push.
pub fn create(root: &Path, repo: &str) -> Result<()> {
    let out = gh()
        .args(["repo", "create", repo, "--private", "--source"])
        .arg(root)
        .args(["--remote", "origin", "--push"])
        .output()
        .context("could not run gh")?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}
