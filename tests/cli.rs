#![cfg(unix)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

/// A scratch folder holding a knowledge base and the state of the fake Claude.
struct Fixture {
    dir: TempDir,
}

impl Fixture {
    /// A fixture with an initialised knowledge base.
    fn new() -> Fixture {
        let fixture = Fixture {
            dir: TempDir::new().expect("temp dir"),
        };
        fixture
            .akashic("ok")
            .current_dir(fixture.dir.path())
            .args(["init", "kb"])
            .assert()
            .success();
        fixture
    }

    fn kb(&self) -> PathBuf {
        self.dir.path().join("kb")
    }

    fn fake_log(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("fake.log")).unwrap_or_default()
    }

    /// akashic running inside the knowledge base, with the fake Claude in `mode`.
    fn akashic(&self, mode: &str) -> Command {
        let mut cmd = Command::cargo_bin("akashic").expect("binary builds");
        let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake-claude.sh");
        cmd.current_dir(self.kb())
            .env_remove("AKASHIC_KB")
            .env("AKASHIC_CLAUDE_BIN", fake)
            .env("FAKE_MODE", mode)
            .env("FAKE_LOG", self.dir.path().join("fake.log"))
            .env("FAKE_STATE", self.dir.path().join("fake.state"));
        isolate_git(&mut cmd);
        cmd
    }

    fn git(&self, args: &[&str]) -> String {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(self.kb()).args(args);
        isolate_git(&mut cmd);
        let out = cmd.output().expect("git runs");
        assert!(out.status.success(), "git {args:?} failed");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn commits(&self) -> Vec<String> {
        self.git(&["log", "--format=%s", "--reverse"])
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn assert_clean(&self) {
        assert_eq!(self.git(&["status", "--porcelain"]), "");
    }

    /// A file outside the knowledge base to ingest.
    fn note(&self, name: &str, content: &str) -> PathBuf {
        let path = self.dir.path().join(name);
        std::fs::write(&path, content).expect("write note");
        path
    }
}

/// Keep the developer's git configuration (identity, signing, hooks) out of tests.
fn isolate_git(cmd: &mut Command) {
    cmd.env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid");
}

#[test]
fn no_subcommand_prints_usage_and_fails() {
    Command::cargo_bin("akashic")
        .unwrap()
        .assert()
        .failure()
        .stderr(predicate::str::contains("Usage:"));
}

#[test]
fn init_creates_a_committed_knowledge_base_that_passes_lint() {
    let fx = Fixture::new();
    for file in [
        "akashic.toml",
        "SCHEMA.md",
        "sources.json",
        "index.md",
        "log.md",
        "raw/.gitkeep",
        "wiki/.gitkeep",
    ] {
        assert!(fx.kb().join(file).is_file(), "{file} should exist");
    }
    assert_eq!(fx.commits(), ["akashic: init knowledge base"]);
    fx.assert_clean();
    fx.akashic("ok")
        .arg("lint")
        .assert()
        .success()
        .stdout(predicate::str::contains("0 error(s), 0 warning(s)"));
}

#[test]
fn init_refuses_a_folder_that_is_not_empty() {
    let dir = TempDir::new().unwrap();
    std::fs::write(dir.path().join("notes.txt"), "mine").unwrap();
    Command::cargo_bin("akashic")
        .unwrap()
        .current_dir(dir.path())
        .arg("init")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("is not empty"));
    assert!(!dir.path().join("akashic.toml").exists());
}

#[test]
fn commands_outside_a_knowledge_base_explain_how_to_get_one() {
    let dir = TempDir::new().unwrap();
    Command::cargo_bin("akashic")
        .unwrap()
        .current_dir(dir.path())
        .env_remove("AKASHIC_KB")
        .arg("lint")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("no knowledge base found"));
}

#[test]
fn kb_flag_and_env_locate_the_knowledge_base_from_elsewhere() {
    let fx = Fixture::new();
    fx.akashic("ok")
        .current_dir(fx.dir.path())
        .arg("--kb")
        .arg(fx.kb())
        .arg("lint")
        .assert()
        .success();
    fx.akashic("ok")
        .current_dir(fx.dir.path())
        .env("AKASHIC_KB", fx.kb())
        .arg("lint")
        .assert()
        .success();
}

#[test]
fn lint_reports_page_and_source_problems() {
    let fx = Fixture::new();
    let wiki = fx.kb().join("wiki");
    std::fs::write(
        wiki.join("good.md"),
        "---\ntitle: Good\nsummary: Fine.\nstate: draft\nsources: []\n---\nSee [[nowhere]]. Claim [src:ghost-1234].\n",
    )
    .unwrap();
    std::fs::write(wiki.join("no-front-matter.md"), "Just text.\n").unwrap();
    std::fs::write(wiki.join("Bad Name.md"), "x").unwrap();
    std::fs::write(fx.kb().join("raw/smuggled.txt"), "x").unwrap();

    let assert = fx.akashic("ok").arg("lint").assert().code(1);
    let out = String::from_utf8_lossy(&assert.get_output().stdout).into_owned();
    for expected in [
        "wiki/good.md: broken link [[nowhere]]",
        "wiki/good.md: cites unknown source [src:ghost-1234]",
        "wiki/no-front-matter.md: missing front matter",
        "wiki/Bad Name.md: page name must use only lowercase",
        "raw/smuggled.txt: not in sources.json",
        "index.md: out of date",
        "warn   wiki/good.md: has no sources",
    ] {
        assert!(out.contains(expected), "missing {expected:?} in:\n{out}");
    }

    let assert = fx.akashic("ok").args(["lint", "--json"]).assert().code(1);
    let report: serde_json::Value =
        serde_json::from_slice(&assert.get_output().stdout).expect("lint --json prints JSON");
    assert_eq!(report["errors"].as_array().unwrap().len(), 6);
    assert_eq!(report["errors"][0]["path"], "raw/smuggled.txt");
}

#[test]
fn index_command_brings_a_stale_index_up_to_date() {
    let fx = Fixture::new();
    std::fs::write(
        fx.kb().join("wiki/hand-written.md"),
        "---\ntitle: Hand written\nsummary: Added by hand.\nstate: draft\nsources: []\n---\nText.\n",
    )
    .unwrap();
    fx.git(&["add", "-A"]);
    fx.git(&["commit", "-q", "-m", "manual page"]);
    fx.akashic("ok")
        .arg("lint")
        .assert()
        .code(1)
        .stdout(predicate::str::contains("index.md: out of date"));

    fx.akashic("ok").arg("index").assert().success();

    let index = std::fs::read_to_string(fx.kb().join("index.md")).unwrap();
    assert!(index.contains("- [[hand-written]] — Hand written (draft): Added by hand."));
    assert_eq!(fx.commits().last().unwrap(), "index: regenerate");
    fx.assert_clean();
    fx.akashic("ok").arg("lint").assert().success();
}

#[test]
fn ingest_captures_the_source_and_commits_page_index_and_log() {
    let fx = Fixture::new();
    let note = fx.note("Meeting Notes.md", "We chose Postgres over SQLite.\n");

    fx.akashic("ok")
        .arg("ingest")
        .arg(&note)
        .assert()
        .success()
        .stdout(predicate::str::contains("ingested meeting-notes-"))
        .stdout(predicate::str::contains("wiki/fake-page.md"));

    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fx.kb().join("sources.json")).unwrap())
            .unwrap();
    let source = &manifest[0];
    let id = source["id"].as_str().unwrap();
    assert_eq!(source["kind"], "file");
    assert_eq!(
        std::fs::read_to_string(fx.kb().join(source["file"].as_str().unwrap())).unwrap(),
        "We chose Postgres over SQLite.\n"
    );

    let index = std::fs::read_to_string(fx.kb().join("index.md")).unwrap();
    assert!(index.contains("[[fake-page]] — Fake page (draft)"), "{index}");
    let log = std::fs::read_to_string(fx.kb().join("log.md")).unwrap();
    assert!(log.contains(&format!("ingest | {id}")), "{log}");
    assert!(log.contains("Pages: wiki/fake-page.md"), "{log}");

    assert_eq!(
        fx.commits(),
        [
            "akashic: init knowledge base".to_string(),
            format!("source: add {id}"),
            format!("ingest: {id}"),
        ]
    );
    fx.assert_clean();
    fx.akashic("ok").arg("lint").assert().success();

    // The agent runs without a shell or network, and cannot be left waiting on a prompt.
    let args = fx.fake_log();
    for flag in [
        "--restricted",
        "--tools Read,Write,Edit,Glob,Grep",
        "--permission-mode acceptEdits",
        "--permission-prompts none",
        "--output-format json",
    ] {
        assert!(args.contains(flag), "missing {flag}");
    }
}

#[test]
fn ingesting_the_same_content_twice_does_nothing_the_second_time() {
    let fx = Fixture::new();
    let note = fx.note("a.md", "same content");
    fx.akashic("ok").arg("ingest").arg(&note).assert().success();
    let copy = fx.note("renamed.md", "same content");

    fx.akashic("ok")
        .arg("ingest")
        .arg(&copy)
        .assert()
        .success()
        .stdout(predicate::str::contains("already ingested as a-"));
    assert_eq!(fx.commits().len(), 3);
}

#[test]
fn ingest_reads_text_from_stdin() {
    let fx = Fixture::new();
    fx.akashic("ok")
        .args(["ingest", "-", "--title", "Session learning: flaky CI"])
        .write_stdin("The CI flake came from a shared temp dir.")
        .assert()
        .success()
        .stdout(predicate::str::contains("ingested session-learning-flaky-ci-"));

    let manifest = std::fs::read_to_string(fx.kb().join("sources.json")).unwrap();
    assert!(manifest.contains(r#""kind": "text""#), "{manifest}");
    assert!(manifest.contains(r#""origin": "stdin""#), "{manifest}");
}

#[test]
fn ingest_fetches_a_url_and_gives_the_agent_a_text_rendering() {
    let fx = Fixture::new();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/docs/guide", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut buf = [0u8; 1024];
        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = stream.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            request.extend_from_slice(&buf[..n]);
        }
        let body = "<html><body><h1>Guide</h1><p>Use <b>tombstones</b>.</p></body></html>";
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });

    fx.akashic("ok").args(["ingest", &url]).assert().success();
    server.join().unwrap();

    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fx.kb().join("sources.json")).unwrap())
            .unwrap();
    let source = &manifest[0];
    assert_eq!(source["kind"], "url");
    assert_eq!(source["origin"], url.as_str());
    let original = source["file"].as_str().unwrap();
    let text = source["text"].as_str().unwrap();
    assert!(original.ends_with(".html") && text.ends_with(".txt"));
    assert!(
        std::fs::read_to_string(fx.kb().join(original))
            .unwrap()
            .contains("<h1>Guide</h1>")
    );
    let rendered = std::fs::read_to_string(fx.kb().join(text)).unwrap();
    assert!(rendered.contains("Guide") && rendered.contains("tombstones"));
    assert!(!rendered.contains("<h1>"));
    assert!(fx.fake_log().contains(&format!("Read: `{text}`")));
    fx.akashic("ok").arg("lint").assert().success();
}

#[test]
fn ingest_rolls_back_when_the_agent_writes_outside_wiki_and_can_be_retried() {
    let fx = Fixture::new();
    let note = fx.note("note.md", "content");

    fx.akashic("outside")
        .arg("ingest")
        .arg(&note)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("outside wiki/: stray.txt"))
        .stderr(predicate::str::contains("rolled back"));

    assert!(!fx.kb().join("stray.txt").exists());
    assert!(!fx.kb().join("wiki/fake-page.md").exists());
    fx.assert_clean();
    assert_eq!(fx.commits().len(), 2, "the source stays captured");

    fx.akashic("ok")
        .arg("ingest")
        .arg(&note)
        .assert()
        .success()
        .stderr(predicate::str::contains("never ingested; retrying"));
    assert_eq!(fx.commits().len(), 3);
    fx.akashic("ok").arg("lint").assert().success();
}

#[test]
fn ingest_asks_the_agent_to_repair_lint_errors_in_the_same_session() {
    let fx = Fixture::new();
    let note = fx.note("note.md", "content");

    fx.akashic("repair")
        .arg("ingest")
        .arg(&note)
        .assert()
        .success()
        .stderr(predicate::str::contains("1 problem(s) found by lint"));

    let log = fx.fake_log();
    assert!(log.contains("--resume fake-session"), "{log}");
    assert!(log.contains("broken link [[missing-page]]"), "{log}");
    fx.akashic("ok").arg("lint").assert().success();
}

#[test]
fn ingest_rolls_back_when_the_repair_does_not_fix_lint_errors() {
    let fx = Fixture::new();
    let note = fx.note("note.md", "content");

    fx.akashic("broken")
        .arg("ingest")
        .arg(&note)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("did not pass lint"))
        .stderr(predicate::str::contains("broken link [[missing-page]]"));

    assert!(!fx.kb().join("wiki/fake-page.md").exists());
    fx.assert_clean();
}

#[test]
fn ingest_fails_when_the_agent_reports_it_could_not_read_the_source() {
    let fx = Fixture::new();
    let note = fx.note("blob.bin", "\u{1}\u{2}");

    fx.akashic("unreadable")
        .arg("ingest")
        .arg(&note)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("could not ingest the source"));
    fx.assert_clean();
}

#[test]
fn ingest_surfaces_a_crashed_claude_run() {
    let fx = Fixture::new();
    let note = fx.note("note.md", "content");

    fx.akashic("crash")
        .arg("ingest")
        .arg(&note)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("did not return JSON"))
        .stderr(predicate::str::contains("boom"));
    fx.assert_clean();
}

#[test]
fn ingest_refuses_to_start_with_uncommitted_changes() {
    let fx = Fixture::new();
    std::fs::write(fx.kb().join("wiki/in-progress.md"), "draft").unwrap();
    let note = fx.note("note.md", "content");

    fx.akashic("ok")
        .arg("ingest")
        .arg(&note)
        .assert()
        .code(2)
        .stderr(predicate::str::contains("uncommitted changes"));

    assert!(fx.kb().join("wiki/in-progress.md").exists());
    assert_eq!(fx.commits().len(), 1);
    assert_eq!(fx.fake_log(), "", "Claude must not run");
}

#[test]
fn lint_detects_a_source_edited_after_capture() {
    let fx = Fixture::new();
    let note = fx.note("note.md", "original");
    fx.akashic("ok").arg("ingest").arg(&note).assert().success();
    let raw = std::fs::read_dir(fx.kb().join("raw"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "md"))
        .unwrap();
    std::fs::write(&raw, "tampered").unwrap();

    fx.akashic("ok")
        .arg("lint")
        .assert()
        .code(1)
        .stdout(predicate::str::contains("no longer matches the hash"));
}
