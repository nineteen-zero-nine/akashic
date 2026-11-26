use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde_json::Value;

use crate::kb::Kb;

/// Tools for an agent that writes pages: file reading, searching and editing.
/// No shell and no network, so a hostile source cannot make the agent run or
/// send anything.
pub const WRITER_TOOLS: &str = "Read,Write,Edit,Glob,Grep";

/// Tools for an agent that corrects one existing page: it cannot create files.
pub const FIXER_TOOLS: &str = "Read,Edit";

/// Tools for an agent that answers from the wiki: it can look and not touch.
pub const READER_TOOLS: &str = "Read,Glob,Grep";

/// Tools for an agent that only checks: it can read and nothing else.
pub const CHECKER_TOOLS: &str = "Read";

pub struct Outcome {
    pub session_id: Option<String>,
    pub cost_usd: f64,
    /// The agent's answer, shaped by the JSON schema passed to `run`.
    pub structured: Value,
}

/// Run Claude Code once, non-interactively, inside the knowledge base.
/// `tools` is the full list of tools the agent may use. `resume` continues an
/// earlier session so the agent keeps its context.
pub fn run(
    kb: &Kb,
    prompt: &str,
    system: &str,
    json_schema: &str,
    tools: &str,
    resume: Option<&str>,
) -> Result<Outcome> {
    let bin = std::env::var("AKASHIC_CLAUDE_BIN")
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| kb.config.claude.bin.clone())
        .unwrap_or_else(|| "claude".into());

    let mut cmd = Command::new(&bin);
    cmd.current_dir(&kb.root)
        .arg("-p")
        .arg(prompt)
        .args(["--output-format", "json"])
        .args(["--json-schema", json_schema])
        .args(["--append-system-prompt", system])
        .arg("--restricted")
        .args(["--tools", tools])
        .args(["--permission-mode", "acceptEdits"])
        .args(["--permission-prompts", "none"]);
    if let Some(model) = &kb.config.claude.model {
        cmd.args(["--model", model]);
    }
    if let Some(budget) = kb.config.claude.max_budget_usd {
        cmd.args(["--max-budget-usd", &budget.to_string()]);
    }
    if let Some(session) = resume {
        cmd.args(["--resume", session]);
    }

    let output = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .with_context(|| format!("could not run `{bin}`; is Claude Code installed?"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let Ok(result) = serde_json::from_str::<Value>(stdout.trim()) else {
        bail!(
            "`{bin}` did not return JSON ({}): {}",
            output.status,
            excerpt(if stderr.trim().is_empty() { &stdout } else { &stderr })
        );
    };

    let text = result["result"].as_str().unwrap_or_default();
    if !output.status.success() || result["is_error"].as_bool().unwrap_or(false) {
        let reason = if text.is_empty() {
            result["subtype"].as_str().unwrap_or("unknown failure")
        } else {
            text
        };
        bail!("Claude run failed: {}", excerpt(reason));
    }
    let structured = result["structured_output"].clone();
    if structured.is_null() {
        bail!(
            "Claude finished without the structured report akashic asked for: {}",
            excerpt(text)
        );
    }

    Ok(Outcome {
        session_id: result["session_id"].as_str().map(str::to_string),
        cost_usd: result["total_cost_usd"].as_f64().unwrap_or(0.0),
        structured,
    })
}

fn excerpt(text: &str) -> String {
    let text = text.trim();
    match text.char_indices().nth(600) {
        Some((cut, _)) => format!("{}…", &text[..cut]),
        None => text.to_string(),
    }
}
