use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

/// Run git in `root` and return its stdout.
pub fn run(root: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .context("could not run git; is it installed?")?;
    if !out.status.success() {
        bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn ensure_repo(root: &Path) -> Result<()> {
    if !root.join(".git").exists() {
        bail!(
            "{} is not its own git repository; akashic needs one to record and undo operations",
            root.display()
        );
    }
    Ok(())
}

/// Paths (relative to `root`) that differ from the last commit, untracked files included.
pub fn changed_paths(root: &Path) -> Result<Vec<String>> {
    let out = run(
        root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    let mut paths = Vec::new();
    let mut entries = out.split('\0').filter(|e| !e.is_empty());
    while let Some(entry) = entries.next() {
        let (status, path) = entry.split_at(entry.len().min(3));
        paths.push(path.to_string());
        // A rename or copy is followed by the path it came from.
        if status.starts_with(['R', 'C'])
            && let Some(origin) = entries.next()
        {
            paths.push(origin.to_string());
        }
    }
    Ok(paths)
}

/// A string that changes whenever the uncommitted state of the tree changes.
pub fn fingerprint(root: &Path) -> Result<String> {
    let status = run(
        root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    let diff = run(root, &["diff", "HEAD"])?;
    Ok(format!("{status}\n{diff}"))
}

pub fn commit_all(root: &Path, message: &str) -> Result<()> {
    run(root, &["add", "-A"])?;
    run(root, &["commit", "-q", "-m", message])?;
    Ok(())
}

/// Throw away everything not committed. Callers must have checked that the
/// tree was clean before the operation they are undoing.
pub fn discard_changes(root: &Path) -> Result<()> {
    run(root, &["reset", "-q", "--hard", "HEAD"])?;
    run(root, &["clean", "-q", "-fd"])?;
    Ok(())
}
