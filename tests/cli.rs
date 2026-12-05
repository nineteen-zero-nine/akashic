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
            .env("FAKE_STATE", self.dir.path().join("fake.state"))
            // Never the developer's own list of knowledge bases.
            .env("AKASHIC_CONFIG", self.dir.path().join("config.toml"))
            // Never GitHub: "repositories" are bare folders in the fixture.
            .env("AKASHIC_GH_BIN", Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake-gh.sh"))
            .env("FAKE_GH_LOG", self.dir.path().join("gh.log"))
            .env("FAKE_GH_ROOT", self.dir.path().join("github"));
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

    /// Nothing changed but the pages a test wrote into `wiki/` itself.
    fn assert_clean_except_pages(&self) {
        let status = self.git(&["status", "--porcelain", "--untracked-files=all"]);
        for line in status.lines() {
            assert!(line.starts_with("?? wiki/"), "unexpected change: {line}");
        }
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
        "GUIDE.md",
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

/// Ingest a one-line note with the fake agent, leaving `wiki/fake-page.md` as a draft.
fn ingest_postgres_note(fx: &Fixture) {
    let note = fx.note("decision.md", "We chose Postgres\nover SQLite for the job queue.\n");
    fx.akashic("ok").arg("ingest").arg(&note).assert().success();
}

fn fake_page(fx: &Fixture) -> String {
    std::fs::read_to_string(fx.kb().join("wiki/fake-page.md")).unwrap()
}

#[test]
fn verify_validates_a_page_whose_quotes_are_found_in_the_source() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);
    let calls_before = fx.fake_log().lines().count();

    // The quote differs from the source in case, wrapping and emphasis only.
    fx.akashic("ok")
        .env("FAKE_QUOTE", "chose **postgres** over   SQLite")
        .arg("verify")
        .assert()
        .success()
        .stdout(predicate::str::contains("validated  wiki/fake-page.md (1 claims)"))
        .stdout(predicate::str::contains("1 validated, 0 flagged"));

    assert!(fake_page(&fx).contains("\nstate: validated\n"));
    let index = std::fs::read_to_string(fx.kb().join("index.md")).unwrap();
    assert!(index.contains("Fake page (validated)"), "{index}");
    let log = std::fs::read_to_string(fx.kb().join("log.md")).unwrap();
    assert!(log.contains("verify | fake-page | validated"), "{log}");
    assert_eq!(fx.commits().last().unwrap(), "verify: fake-page validated");
    fx.assert_clean();
    fx.akashic("ok").arg("lint").assert().success();

    // The checker is a new session that can read and nothing else.
    let log = fx.fake_log();
    let call = log.lines().nth(calls_before).expect("one verify call");
    assert!(call.starts_with("-p Verify the knowledge base page `wiki/fake-page.md`"));
    let flags = log.lines().skip(calls_before).collect::<Vec<_>>().join("\n");
    assert!(flags.contains("--tools Read --permission-mode"), "{flags}");
    assert!(flags.contains("--restricted"));
    assert!(!flags.contains("--resume"));

    // Nothing is left to verify, so Claude is not run again.
    let calls = fx.fake_log().matches("-p Verify").count();
    fx.akashic("ok")
        .arg("verify")
        .assert()
        .success()
        .stdout(predicate::str::contains("no draft pages to verify"));
    assert_eq!(fx.fake_log().matches("-p Verify").count(), calls);
}

#[test]
fn verify_flags_a_claim_the_checker_calls_unsupported() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);

    fx.akashic("ok")
        .env("FAKE_VERIFY", "unsupported")
        .arg("verify")
        .assert()
        .code(1)
        .stdout(predicate::str::contains("flagged    wiki/fake-page.md (1 problem(s) in 1 claims)"))
        .stdout(predicate::str::contains("The source does not say this."));

    assert!(fake_page(&fx).contains("\nstate: draft\n"));
    let log = std::fs::read_to_string(fx.kb().join("log.md")).unwrap();
    assert!(log.contains("verify | fake-page | flagged"), "{log}");
    assert!(log.contains("- A fact — The source does not say this."), "{log}");
    assert_eq!(
        fx.commits().last().unwrap(),
        "verify: fake-page flagged (1 problem(s))"
    );
    fx.assert_clean();
}

#[test]
fn verify_does_not_trust_a_quote_that_is_not_in_the_source() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);

    fx.akashic("ok")
        .env("FAKE_QUOTE", "We chose MySQL over SQLite")
        .args(["verify", "--json"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("supporting quote is not in source"))
        .stdout(predicate::str::contains(r#""validated": false"#));
    assert!(fake_page(&fx).contains("\nstate: draft\n"));

    fx.akashic("ok")
        .env("FAKE_QUOTE", "Postgres")
        .arg("verify")
        .assert()
        .code(1)
        .stdout(predicate::str::contains("too short to prove the claim"));
    assert!(fake_page(&fx).contains("\nstate: draft\n"));
}

#[test]
fn verify_rejects_reports_that_check_nothing_or_cite_another_source() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);

    fx.akashic("ok")
        .env("FAKE_VERIFY", "empty")
        .arg("verify")
        .assert()
        .code(1)
        .stdout(predicate::str::contains("reported no claims for a page that has citations"));

    fx.akashic("ok")
        .env("FAKE_VERIFY", "wrong-source")
        .env("FAKE_QUOTE", "We chose Postgres over SQLite")
        .arg("verify")
        .assert()
        .code(1)
        .stdout(predicate::str::contains("named source `other-source`, which this page does not list"));
    assert!(fake_page(&fx).contains("\nstate: draft\n"));
}

#[test]
fn verify_discards_edits_made_by_the_checker() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);
    let commits = fx.commits().len();

    fx.akashic("ok")
        .env("FAKE_VERIFY", "tamper")
        .env("FAKE_QUOTE", "We chose Postgres over SQLite")
        .arg("verify")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("the checker changed files"));

    assert!(!fake_page(&fx).contains("sneaky edit"));
    assert!(fake_page(&fx).contains("\nstate: draft\n"));
    assert_eq!(fx.commits().len(), commits);
    fx.assert_clean();
}

#[test]
fn verify_accepts_named_pages_and_rejects_unknown_ones() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);

    fx.akashic("ok")
        .args(["verify", "no-such-page"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("no page named `no-such-page`"));

    fx.akashic("ok")
        .env("FAKE_QUOTE", "We chose Postgres over SQLite")
        .args(["verify", "wiki/fake-page.md"])
        .assert()
        .success();
    assert!(fake_page(&fx).contains("\nstate: validated\n"));

    // Naming a validated page checks it again; failing puts it back to draft.
    fx.akashic("ok")
        .env("FAKE_VERIFY", "unsupported")
        .args(["verify", "fake-page"])
        .assert()
        .code(1);
    assert!(fake_page(&fx).contains("\nstate: draft\n"));
    let index = std::fs::read_to_string(fx.kb().join("index.md")).unwrap();
    assert!(index.contains("Fake page (draft)"), "{index}");
    fx.assert_clean();
}

#[test]
fn verify_refuses_to_run_on_a_knowledge_base_with_lint_errors() {
    let fx = Fixture::new();
    std::fs::write(fx.kb().join("wiki/broken.md"), "no front matter").unwrap();
    fx.git(&["add", "-A"]);
    fx.git(&["commit", "-q", "-m", "broken page"]);

    fx.akashic("ok")
        .arg("verify")
        .assert()
        .code(2)
        .stderr(predicate::str::contains("lint error(s); fix them first"));
    assert_eq!(fx.fake_log(), "", "Claude must not run");
}

#[test]
fn ingest_puts_a_validated_page_back_to_draft_when_it_changes_it() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);
    fx.akashic("ok")
        .env("FAKE_QUOTE", "We chose Postgres over SQLite")
        .arg("verify")
        .assert()
        .success();
    assert!(fake_page(&fx).contains("\nstate: validated\n"));

    // The fake agent rewrites the page and even claims it is validated.
    let followup = fx.note("followup.md", "SQLite now handles 12 workers.\n");
    fx.akashic("claims-validated")
        .arg("ingest")
        .arg(&followup)
        .assert()
        .success();

    assert!(fake_page(&fx).contains("\nstate: draft\n"), "{}", fake_page(&fx));
    let index = std::fs::read_to_string(fx.kb().join("index.md")).unwrap();
    assert!(index.contains("Fake page (draft)"), "{index}");
    fx.assert_clean();
}

const QUOTE: &str = "We chose Postgres over SQLite";

fn claude_calls(fx: &Fixture, prompt_start: &str) -> usize {
    fx.fake_log()
        .lines()
        .filter(|line| line.starts_with(&format!("-p {prompt_start}")))
        .count()
}

#[test]
fn verify_without_fix_never_runs_the_fixer() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);
    fx.akashic("ok")
        .env("FAKE_VERIFY", "unsupported")
        .arg("verify")
        .assert()
        .code(1);
    assert_eq!(claude_calls(&fx, "Fix"), 0);
}

#[test]
fn verify_fix_corrects_the_page_and_validates_it_after_a_fresh_check() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);

    fx.akashic("ok")
        .env("FAKE_VERIFY", "unsupported-until-fixed")
        .env("FAKE_QUOTE", QUOTE)
        .args(["verify", "--fix"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "validated  wiki/fake-page.md (1 claims, 1 problem(s) fixed)",
        ))
        .stdout(predicate::str::contains("1 validated, 0 flagged, cost $0.07"));

    let page = fake_page(&fx);
    assert!(page.contains("FIXED."), "{page}");
    assert!(page.contains("\nstate: validated\n"), "{page}");
    let log = std::fs::read_to_string(fx.kb().join("log.md")).unwrap();
    assert!(log.contains("verify | fake-page | validated"), "{log}");
    assert!(log.contains("Fixed: 1 problem(s)"), "{log}");
    assert_eq!(
        fx.commits().last().unwrap(),
        "verify: fake-page validated (1 fixed)"
    );
    fx.assert_clean();
    fx.akashic("ok").arg("lint").assert().success();

    // Check, fix, check again: the fixer is told the problem and may only read and edit.
    assert_eq!(claude_calls(&fx, "Verify"), 2);
    assert_eq!(claude_calls(&fx, "Fix"), 1);
    let log = fx.fake_log();
    assert!(log.contains("Problem: The source does not say this."), "{log}");
    assert!(log.contains("--tools Read,Edit --permission-mode"), "{log}");
}

#[test]
fn verify_fix_keeps_an_edit_that_leaves_fewer_problems() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);

    fx.akashic("ok")
        .env("FAKE_VERIFY", "two-then-one")
        .args(["verify", "--fix"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains(
            "flagged    wiki/fake-page.md (1 problem(s) in 1 claims, 1 problem(s) fixed)",
        ));

    let page = fake_page(&fx);
    assert!(page.contains("FIXED."), "{page}");
    assert!(page.contains("\nstate: draft\n"), "{page}");
    assert_eq!(
        fx.commits().last().unwrap(),
        "verify: fake-page flagged (1 problem(s), 1 fixed)"
    );
    fx.assert_clean();
}

#[test]
fn verify_fix_discards_an_edit_that_does_not_reduce_the_problems() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);

    fx.akashic("ok")
        .env("FAKE_VERIFY", "unsupported")
        .args(["verify", "--fix"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("no fewer than before; discarded"))
        .stdout(predicate::str::contains("flagged    wiki/fake-page.md (1 problem(s) in 1 claims)"));

    assert!(!fake_page(&fx).contains("FIXED"));
    assert!(fake_page(&fx).contains("\nstate: draft\n"));
    fx.assert_clean();
}

#[test]
fn verify_fix_discards_an_edit_that_breaks_lint_without_checking_it() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);

    fx.akashic("ok")
        .env("FAKE_VERIFY", "unsupported-until-fixed")
        .env("FAKE_FIX", "breaks-lint")
        .env("FAKE_QUOTE", QUOTE)
        .args(["verify", "--fix"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("broke lint"))
        .stderr(predicate::str::contains("broken link [[missing-page]]"));

    assert!(!fake_page(&fx).contains("FIXED"));
    assert_eq!(claude_calls(&fx, "Verify"), 1, "a discarded fix is not re-checked");
    fx.assert_clean();
    fx.akashic("ok").arg("lint").assert().success();
}

#[test]
fn verify_fix_leaves_the_page_flagged_when_the_fixer_changes_nothing() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);

    fx.akashic("ok")
        .env("FAKE_VERIFY", "unsupported-until-fixed")
        .env("FAKE_FIX", "noop")
        .args(["verify", "--fix"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("left wiki/fake-page.md unchanged"));
    assert_eq!(claude_calls(&fx, "Verify"), 1);
    fx.assert_clean();
}

#[test]
fn verify_fix_fails_and_cleans_up_when_the_fixer_touches_another_file() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);
    let commits = fx.commits().len();

    fx.akashic("ok")
        .env("FAKE_VERIFY", "unsupported-until-fixed")
        .env("FAKE_FIX", "outside")
        .args(["verify", "--fix"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("changed files other than wiki/fake-page.md"));

    assert!(!fx.kb().join("stray.txt").exists());
    assert!(!fake_page(&fx).contains("FIXED"));
    assert_eq!(fx.commits().len(), commits);
    fx.assert_clean();
}

#[test]
fn verify_fix_discards_everything_if_the_second_checker_edits_the_page() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);
    // First check flags the page; make the checker tamper only once the page is fixed.
    fx.akashic("ok")
        .env("FAKE_VERIFY", "tamper-after-fix")
        .args(["verify", "--fix"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("the checker changed files"));

    assert!(!fake_page(&fx).contains("FIXED"));
    assert!(!fake_page(&fx).contains("sneaky edit"));
    fx.assert_clean();
}

/// Write a page straight into `wiki/`, as an agent would have.
fn write_page(fx: &Fixture, slug: &str, title: &str, summary: &str, state: &str, body: &str) {
    std::fs::write(
        fx.kb().join(format!("wiki/{slug}.md")),
        format!("---\ntitle: {title}\nsummary: {summary}\nstate: {state}\nsources: []\n---\n{body}"),
    )
    .unwrap();
}

fn queue_pages(fx: &Fixture) {
    write_page(
        fx,
        "job-queue",
        "Job queue",
        "The job queue is stored in Postgres.",
        "validated",
        "# Job queue\n\nWorkers poll the queue.\nSee [[storage-decision]].\n",
    );
    write_page(
        fx,
        "storage-decision",
        "Storage decision",
        "Why the team picked a datastore.",
        "draft",
        "# Storage decision\n\nPostgres was chosen for the job queue.\nSQLite timed out at 8 workers.\nUnrelated line.\n",
    );
    write_page(
        fx,
        "old-redis-plan",
        "Old Redis plan",
        "An abandoned plan to put the job queue in Redis.",
        "archived",
        "Redis Streams was considered.\n",
    );
    write_page(
        fx,
        "networking",
        "Networking",
        "How services reach each other.",
        "draft",
        "The network uses a job runner between hosts.\n",
    );
}

#[test]
fn search_ranks_pages_and_shows_matching_lines_without_calling_claude() {
    let fx = Fixture::new();
    queue_pages(&fx);

    let out = fx
        .akashic("ok")
        .args(["search", "job", "queue"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let out = String::from_utf8(out).unwrap();
    let order: Vec<&str> = out
        .lines()
        .filter(|l| l.starts_with("wiki/"))
        .map(|l| l.split(' ').next().unwrap())
        .collect();
    // Both words in the title and slug, then both in the body, then one word only.
    assert_eq!(
        order,
        ["wiki/job-queue.md", "wiki/storage-decision.md", "wiki/networking.md"],
        "{out}"
    );
    assert!(out.contains("wiki/job-queue.md — Job queue (validated)\n  The job queue is stored in Postgres.\n"), "{out}");
    // Line numbers are those of the file, front matter included.
    assert!(out.contains("  9: Postgres was chosen for the job queue.\n"), "{out}");
    assert!(!out.contains("Unrelated line"), "{out}");
    assert!(!out.contains("old-redis-plan"), "archived pages are hidden: {out}");
    assert_eq!(fx.fake_log(), "", "search must not call Claude");
}

#[test]
fn search_matches_word_starts_ignores_stopwords_and_can_include_archived_pages() {
    let fx = Fixture::new();
    queue_pages(&fx);

    // "work" finds "Workers" and "workers", and not "network".
    fx.akashic("ok")
        .args(["search", "work"])
        .assert()
        .success()
        .stdout(predicate::str::contains("wiki/job-queue.md"))
        .stdout(predicate::str::contains("wiki/storage-decision.md"))
        .stdout(predicate::str::contains("networking").not());

    // A question works as a query: only "sqlite" is left to match.
    fx.akashic("ok")
        .args(["search", "Why did we", "reject SQLite?"])
        .assert()
        .success()
        .stdout(predicate::str::contains("wiki/storage-decision.md"))
        .stdout(predicate::str::contains("  10: SQLite timed out at 8 workers."))
        .stdout(predicate::str::contains("job-queue.md").not());

    fx.akashic("ok")
        .args(["search", "redis"])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("no pages match `redis`"));
    fx.akashic("ok")
        .args(["search", "redis", "--archived"])
        .assert()
        .success()
        .stdout(predicate::str::contains("wiki/old-redis-plan.md — Old Redis plan (archived)"));
}

#[test]
fn search_prints_json_and_honours_the_limit() {
    let fx = Fixture::new();
    queue_pages(&fx);

    let out = fx
        .akashic("ok")
        .args(["search", "job queue", "--json", "--limit", "2"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let hits: serde_json::Value = serde_json::from_slice(&out).unwrap();
    let hits = hits.as_array().unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0]["page"], "wiki/job-queue.md");
    assert_eq!(hits[0]["slug"], "job-queue");
    assert_eq!(hits[0]["state"], "validated");
    assert_eq!(hits[0]["terms_matched"], 2);
    assert_eq!(hits[1]["matches"][0]["line"], 9);

    fx.akashic("ok")
        .args(["search", "nothing-like-this", "--json"])
        .assert()
        .code(1)
        .stdout("[]\n");
    fx.akashic("ok").args(["search", "?!"]).assert().code(2);
    fx.akashic("ok").arg("search").assert().code(2);
}

const PAGE_QUOTE: &str = "A page written by the fake agent";

#[test]
fn ask_prints_an_answer_whose_quotes_are_found_in_the_pages() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);
    let commits = fx.commits().len();
    let calls_before = fx.fake_log().lines().count();

    fx.akashic("ok")
        .env("FAKE_QUOTE", PAGE_QUOTE)
        .args(["ask", "What did we", "choose?"])
        .assert()
        .success()
        .stdout("A fact, see [[fake-page]].\n\nPages:\n  wiki/fake-page.md (draft, not verified)\n")
        .stderr(predicate::str::contains("cost $0.02"));

    // Asking writes nothing.
    assert_eq!(fx.commits().len(), commits);
    fx.assert_clean();

    // One fresh session that can look and not touch.
    let log = fx.fake_log();
    let call = log.lines().nth(calls_before).expect("one ask call");
    assert!(call.starts_with("-p Answer this question from the knowledge base"), "{call}");
    let flags = log.lines().skip(calls_before).collect::<Vec<_>>().join("\n");
    assert!(flags.contains("Question: What did we choose?"), "{flags}");
    assert!(flags.contains("--tools Read,Glob,Grep --permission-mode"), "{flags}");
    assert!(!flags.contains("--resume"));
    assert_eq!(claude_calls(&fx, "Answer"), 1);
}

#[test]
fn ask_reports_the_state_of_the_pages_in_json() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);
    fx.akashic("ok")
        .env("FAKE_QUOTE", QUOTE)
        .arg("verify")
        .assert()
        .success();

    let out = fx
        .akashic("ok")
        .env("FAKE_QUOTE", PAGE_QUOTE)
        .args(["ask", "--json", "What did we choose?"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let answer: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(answer["answered"], true);
    assert_eq!(answer["answer"], "A fact, see [[fake-page]].");
    assert_eq!(answer["pages"][0]["page"], "wiki/fake-page.md");
    assert_eq!(answer["pages"][0]["title"], "Fake page");
    assert_eq!(answer["pages"][0]["state"], "validated");
    assert_eq!(answer["cost_usd"], 0.02);
}

#[test]
fn ask_exits_1_when_the_wiki_does_not_answer_the_question() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);

    fx.akashic("ok")
        .env("FAKE_ASK", "unknown")
        .args(["ask", "What is the Redis eviction policy?"])
        .assert()
        .code(1)
        .stdout("The wiki has no page about this.\n")
        .stderr(predicate::str::contains("does not answer this question"));
    assert_eq!(claude_calls(&fx, "akashic could not check"), 0);
}

#[test]
fn ask_has_a_bad_quote_corrected_in_the_same_session() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);

    fx.akashic("ok")
        .env("FAKE_ASK", "repair")
        .env("FAKE_QUOTE", PAGE_QUOTE)
        .args(["ask", "What did we choose?"])
        .assert()
        .success()
        .stdout(predicate::str::contains("A fact, see [[fake-page]]."))
        .stderr(predicate::str::contains("asking for a correction"));

    let log = fx.fake_log();
    let repair = log
        .lines()
        .position(|l| l.starts_with("-p akashic could not check your answer"))
        .expect("a correction was requested");
    let rest = log.lines().skip(repair).collect::<Vec<_>>().join("\n");
    assert!(rest.contains("the quote from `fake-page` is not in wiki/fake-page.md"), "{rest}");
    assert!(rest.contains("--resume fake-ask"), "{rest}");
}

#[test]
fn ask_withholds_an_answer_it_cannot_tie_to_the_wiki() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);

    for (mode, problem) in [
        ("bad-quote", "the quote from `fake-page` is not in wiki/fake-page.md"),
        ("bad-page", "names page `no-such-page`, which does not exist"),
        ("no-evidence", "an answer needs at least one `evidence` entry"),
        ("unquoted-link", "names [[other-page]], which does not exist"),
        ("unknown-bad-link", "names [[no-such-page]], which does not exist"),
    ] {
        fx.akashic("ok")
            .env("FAKE_ASK", mode)
            .env("FAKE_QUOTE", PAGE_QUOTE)
            .args(["ask", "What did we choose?"])
            .assert()
            .code(2)
            .stdout("")
            .stderr(predicate::str::contains("could not be tied to the wiki"))
            .stderr(predicate::str::contains(problem));
    }
    // Each failed answer got exactly one chance to be corrected.
    assert_eq!(claude_calls(&fx, "Answer"), 5);
    assert_eq!(claude_calls(&fx, "akashic could not check"), 5);

    // A real page named in the answer still needs a quote of its own.
    write_page(&fx, "other-page", "Other", "Another page.", "draft", "Other.\n");
    fx.akashic("ok")
        .env("FAKE_ASK", "unquoted-link")
        .env("FAKE_QUOTE", PAGE_QUOTE)
        .args(["ask", "What did we choose?"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("names [[other-page]] and `evidence` has no quote from it"));
}

#[test]
fn ask_works_on_uncommitted_pages_and_never_discards_changes() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);
    write_page(&fx, "wip", "Work in progress", "Not committed yet.", "draft", "Pending.\n");

    // Even if the agent managed to write, a reader warns and leaves the tree alone.
    fx.akashic("ok")
        .env("FAKE_ASK", "tamper")
        .env("FAKE_QUOTE", PAGE_QUOTE)
        .args(["ask", "What did we choose?"])
        .assert()
        .success()
        .stderr(predicate::str::contains("warning: files in the knowledge base changed"));
    assert!(fx.kb().join("wiki/wip.md").exists());
    assert!(fake_page(&fx).contains("sneaky edit"));
}

#[test]
fn guide_is_written_by_init_and_printed_anywhere() {
    let fx = Fixture::new();
    let written = std::fs::read_to_string(fx.kb().join("GUIDE.md")).unwrap();

    // Outside any knowledge base, the guide is still available.
    let printed = fx
        .akashic("ok")
        .current_dir(fx.dir.path())
        .arg("guide")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    assert_eq!(String::from_utf8(printed).unwrap(), written);

    for needle in [
        "akashic search",
        "akashic ask",
        "akashic ingest",
        "akashic verify",
        "akashic lint",
        "--kb",
        "AKASHIC_KB",
        "--json",
        "--archived",
        "--fix",
        "--title",
        "--all-kbs",
        "akashic kb list",
        "akashic sync",
        "akashic map",
        "--tag",
        "akashic tag",
    ] {
        assert!(written.contains(needle), "the guide should mention {needle}");
    }
    assert!(written.lines().count() <= 75, "the guide should stay short");
    assert_eq!(fx.fake_log(), "");
}

#[test]
fn guide_write_restores_the_guide_and_commits_it() {
    let fx = Fixture::new();
    let original = std::fs::read_to_string(fx.kb().join("GUIDE.md")).unwrap();
    std::fs::remove_file(fx.kb().join("GUIDE.md")).unwrap();
    fx.git(&["commit", "-q", "-am", "an older knowledge base without a guide"]);

    fx.akashic("ok")
        .args(["guide", "--write"])
        .assert()
        .success()
        .stdout(predicate::str::contains("GUIDE.md is up to date"));
    assert_eq!(std::fs::read_to_string(fx.kb().join("GUIDE.md")).unwrap(), original);
    assert_eq!(fx.commits().last().unwrap(), "guide: update");
    fx.assert_clean();

    // Nothing to do the second time, so no new commit.
    let commits = fx.commits().len();
    fx.akashic("ok").args(["guide", "--write"]).assert().success();
    assert_eq!(fx.commits().len(), commits);

    // Outside a knowledge base there is nowhere to write it.
    fx.akashic("ok")
        .current_dir(fx.dir.path())
        .args(["guide", "--write"])
        .assert()
        .code(2);
}

/// The folder as akashic prints it: with symlinks resolved.
fn real(path: &Path) -> String {
    path.canonicalize().unwrap().display().to_string()
}

#[test]
fn kb_names_can_be_added_used_from_anywhere_and_removed() {
    let fx = Fixture::new();
    let root = real(&fx.kb());
    let elsewhere = fx.dir.path();

    fx.akashic("ok")
        .args(["kb", "list"])
        .assert()
        .success()
        .stdout("")
        .stderr(predicate::str::contains("no knowledge bases are named yet"));

    // Inside the knowledge base, the folder can be left out.
    fx.akashic("ok")
        .args(["kb", "add", "work"])
        .assert()
        .success()
        .stdout(format!("`work` now names {root}\n"));
    fx.akashic("ok")
        .args(["kb", "add", "work"])
        .assert()
        .success()
        .stdout(predicate::str::contains("already names"));
    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["kb", "list"])
        .assert()
        .success()
        .stdout(format!("work  {root}\n"));

    // The name works with --kb and with AKASHIC_KB.
    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["--kb", "work", "lint"])
        .assert()
        .success();
    fx.akashic("ok")
        .current_dir(elsewhere)
        .env("AKASHIC_KB", "work")
        .arg("lint")
        .assert()
        .success();
    // A folder path still works, and `./kb` means the folder even if `kb` were a name.
    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["--kb", "kb", "lint"])
        .assert()
        .success();

    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["--kb", "nope", "lint"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("no knowledge base named `nope`"));

    fx.akashic("ok")
        .args(["kb", "remove", "work"])
        .assert()
        .success()
        .stdout(predicate::str::contains("forgot `work`"));
    assert!(fx.kb().join("akashic.toml").exists(), "removing a name deletes nothing");
    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["--kb", "work", "lint"])
        .assert()
        .code(2);
    fx.akashic("ok").args(["kb", "remove", "work"]).assert().code(2);
}

#[test]
fn kb_add_rejects_bad_names_taken_names_and_folders_that_are_not_knowledge_bases() {
    let fx = Fixture::new();
    let elsewhere = fx.dir.path();
    fx.akashic("ok").args(["kb", "add", "work"]).assert().success();

    fx.akashic("ok")
        .args(["kb", "add", "My_KB"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("lowercase letters, digits and hyphens"));

    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["kb", "add", "other", "."])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("is not a knowledge base"));

    // A second knowledge base cannot take a name in use; init says so before creating anything.
    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["init", "kb2", "--name", "work"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("`work` is already the name of"));
    assert!(!elsewhere.join("kb2").exists());

    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["init", "kb2", "--name", "home"])
        .assert()
        .success()
        .stdout(predicate::str::contains("named `home`"));
    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["kb", "add", "work", "kb2"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("`work` is already the name of"));

    let out = fx
        .akashic("ok")
        .args(["kb", "list", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let list: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(list[0]["name"], "home");
    assert_eq!(list[0]["path"], real(&elsewhere.join("kb2")));
    assert_eq!(list[0]["usable"], true);
    assert_eq!(list[1]["name"], "work");
}

/// Two named knowledge bases, `alpha` (the fixture's) and `beta`, each with pages.
fn two_knowledge_bases(fx: &Fixture) -> (String, String) {
    let beta = fx.dir.path().join("kb2");
    fx.akashic("ok").args(["kb", "add", "alpha"]).assert().success();
    fx.akashic("ok")
        .current_dir(fx.dir.path())
        .args(["init", "kb2", "--name", "beta"])
        .assert()
        .success();
    queue_pages(fx);
    std::fs::write(
        beta.join("wiki/print-queue.md"),
        "---\ntitle: Print queue\nsummary: How the office printer queue is cleared.\nstate: draft\nsources: []\n---\nRestart the spooler.\n",
    )
    .unwrap();
    (real(&fx.kb()), real(&beta))
}

#[test]
fn search_covers_several_knowledge_bases_and_labels_each_result() {
    let fx = Fixture::new();
    let (alpha, beta) = two_knowledge_bases(&fx);
    let elsewhere = fx.dir.path();

    for args in [
        vec!["search", "queue", "--kb", "alpha", "--kb", "beta", "--kb", "alpha"],
        vec!["search", "queue", "--all-kbs"],
    ] {
        let out = fx
            .akashic("ok")
            .current_dir(elsewhere)
            .args(&args)
            .assert()
            .success()
            .get_output()
            .stdout
            .clone();
        let out = String::from_utf8(out).unwrap();
        let heads: Vec<&str> = out.lines().filter(|l| l.starts_with('[')).collect();
        // One ranking across both: title-and-slug matches first, whichever knowledge base they are in.
        assert_eq!(
            heads,
            [
                format!("[alpha] {alpha}/wiki/job-queue.md — Job queue (validated)"),
                format!("[beta] {beta}/wiki/print-queue.md — Print queue (draft)"),
                format!("[alpha] {alpha}/wiki/storage-decision.md — Storage decision (draft)"),
            ],
            "{out}"
        );
    }

    let out = fx
        .akashic("ok")
        .current_dir(elsewhere)
        .args(["search", "printer", "--all-kbs", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let hits: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(hits.as_array().unwrap().len(), 1);
    assert_eq!(hits[0]["kb"], "beta");
    assert_eq!(hits[0]["page"], "wiki/print-queue.md");
    assert_eq!(hits[0]["file"], format!("{beta}/wiki/print-queue.md"));

    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["search", "kubernetes", "--all-kbs"])
        .assert()
        .code(1);
    assert_eq!(fx.fake_log(), "");
}

#[test]
fn search_in_one_knowledge_base_prints_paths_that_open_from_where_it_runs() {
    let fx = Fixture::new();
    let (alpha, _) = two_knowledge_bases(&fx);

    // From elsewhere the full path is needed; no label for a single knowledge base.
    fx.akashic("ok")
        .current_dir(fx.dir.path())
        .args(["--kb", "alpha", "search", "queue", "--limit", "1"])
        .assert()
        .success()
        .stdout(predicate::str::starts_with(format!(
            "{alpha}/wiki/job-queue.md — Job queue (validated)\n"
        )));
    // Inside the knowledge base the short path is enough, and beta is not searched.
    fx.akashic("ok")
        .args(["search", "queue"])
        .assert()
        .success()
        .stdout(predicate::str::starts_with("wiki/job-queue.md — Job queue (validated)\n"))
        .stdout(predicate::str::contains("print-queue").not());
}

#[test]
fn search_all_kbs_skips_a_missing_knowledge_base_with_a_warning() {
    let fx = Fixture::new();
    let (_, beta) = two_knowledge_bases(&fx);
    std::fs::remove_dir_all(&beta).unwrap();

    fx.akashic("ok")
        .current_dir(fx.dir.path())
        .args(["search", "queue", "--all-kbs"])
        .assert()
        .success()
        .stdout(predicate::str::contains("[alpha] "))
        .stderr(predicate::str::contains("warning: skipping `beta`"));
    fx.akashic("ok")
        .args(["kb", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("(not a knowledge base)"));

    // Asked for by name, a missing knowledge base is an error.
    fx.akashic("ok")
        .current_dir(fx.dir.path())
        .args(["search", "queue", "--kb", "alpha", "--kb", "beta"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("opening the knowledge base named `beta`"));
}

#[test]
fn several_knowledge_bases_are_refused_where_they_make_no_sense() {
    let fx = Fixture::new();
    two_knowledge_bases(&fx);

    fx.akashic("ok")
        .args(["lint", "--kb", "alpha", "--kb", "beta"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("works on one knowledge base"));
    fx.akashic("ok")
        .args(["ask", "anything", "--kb", "alpha", "--kb", "beta"])
        .assert()
        .code(2);
    fx.akashic("ok")
        .args(["search", "queue", "--all-kbs", "--kb", "alpha"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("drop --kb"));
    assert_eq!(fx.fake_log(), "");

    // With no names at all, --all-kbs has nothing to search.
    let empty = Fixture::new();
    empty
        .akashic("ok")
        .args(["search", "queue", "--all-kbs"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("no knowledge bases are named yet"));
}

#[test]
fn ask_from_elsewhere_prints_full_page_paths() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);
    fx.akashic("ok").args(["kb", "add", "work"]).assert().success();

    fx.akashic("ok")
        .current_dir(fx.dir.path())
        .env("FAKE_QUOTE", PAGE_QUOTE)
        .args(["--kb", "work", "ask", "What did we choose?"])
        .assert()
        .success()
        .stdout(predicate::str::contains(format!(
            "  {}/wiki/fake-page.md (draft, not verified)",
            real(&fx.kb())
        )));
}

fn git_in(dir: &Path, args: &[&str]) -> String {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).args(args);
    isolate_git(&mut cmd);
    let out = cmd.output().expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn sync(fx: &Fixture, dir: &Path) -> assert_cmd::assert::Assert {
    fx.akashic("ok").current_dir(dir).arg("sync").assert()
}

/// Give the fixture's knowledge base an empty remote, push to it, and clone a
/// second copy. Returns the second copy's folder.
fn second_copy(fx: &Fixture) -> PathBuf {
    let origin = fx.dir.path().join("origin.git");
    let copy = fx.dir.path().join("copy");
    git_in(fx.dir.path(), &["init", "-q", "--bare", "origin.git"]);
    fx.git(&["remote", "add", "origin", origin.to_str().unwrap()]);
    sync(fx, &fx.kb()).success();
    git_in(fx.dir.path(), &["clone", "-q", "origin.git", "copy"]);
    copy
}

/// Ingest a note into the copy at `dir`; the fake agent writes `wiki/<page>.md`.
fn ingest_in(fx: &Fixture, dir: &Path, note: &str, page: &str) {
    let note = fx.note(&format!("{note}.md"), &format!("A note called {note}.\n"));
    fx.akashic("ok")
        .current_dir(dir)
        .env("FAKE_PAGE", page)
        .arg("ingest")
        .arg(&note)
        .assert()
        .success();
}

#[test]
fn sync_needs_a_remote_and_a_clean_tree() {
    let fx = Fixture::new();
    sync(&fx, &fx.kb())
        .code(2)
        .stderr(predicate::str::contains("no git remote named `origin`"));

    git_in(fx.dir.path(), &["init", "-q", "--bare", "origin.git"]);
    fx.git(&["remote", "add", "origin", fx.dir.path().join("origin.git").to_str().unwrap()]);
    std::fs::write(fx.kb().join("stray.txt"), "x").unwrap();
    sync(&fx, &fx.kb())
        .code(2)
        .stderr(predicate::str::contains("uncommitted changes"));
}

#[test]
fn sync_pushes_to_an_empty_remote_and_another_copy_pulls() {
    let fx = Fixture::new();
    git_in(fx.dir.path(), &["init", "-q", "--bare", "origin.git"]);
    fx.git(&["remote", "add", "origin", fx.dir.path().join("origin.git").to_str().unwrap()]);
    sync(&fx, &fx.kb())
        .success()
        .stdout("pulled 0 commit(s), pushed 1 commit(s)\n");
    sync(&fx, &fx.kb()).success().stdout("already in sync with origin\n");

    git_in(fx.dir.path(), &["clone", "-q", "origin.git", "copy"]);
    let copy = fx.dir.path().join("copy");
    ingest_in(&fx, &fx.kb(), "first", "first-page");
    let made = fx.commits().len() - 1;
    sync(&fx, &fx.kb())
        .success()
        .stdout(format!("pulled 0 commit(s), pushed {made} commit(s)\n"));

    sync(&fx, &copy)
        .success()
        .stdout(format!("pulled {made} commit(s), pushed 0 commit(s)\n"))
        .stderr("");
    assert!(copy.join("wiki/first-page.md").exists());
    fx.akashic("ok").current_dir(&copy).arg("lint").assert().success();
    assert_eq!(git_in(&copy, &["status", "--porcelain"]), "");
}

#[test]
fn sync_merges_knowledge_added_on_both_copies() {
    let fx = Fixture::new();
    let copy = second_copy(&fx);
    ingest_in(&fx, &fx.kb(), "first", "first-page");
    ingest_in(&fx, &copy, "second", "second-page");
    sync(&fx, &fx.kb()).success();

    // index.md, log.md and sources.json changed on both sides; akashic merges them itself.
    sync(&fx, &copy)
        .success()
        .stdout(predicate::str::starts_with("pulled 2 commit(s), pushed "))
        .stderr("");
    assert_eq!(git_in(&copy, &["status", "--porcelain"]), "");
    assert_eq!(git_in(&copy, &["log", "-1", "--format=%s"]).trim(), "sync: merge origin/master");
    fx.akashic("ok").current_dir(&copy).arg("lint").assert().success();

    let read = |name: &str| std::fs::read_to_string(copy.join(name)).unwrap();
    let sources: serde_json::Value = serde_json::from_str(&read("sources.json")).unwrap();
    assert_eq!(sources.as_array().unwrap().len(), 2);
    let index = read("index.md");
    assert!(index.contains("first-page") && index.contains("second-page"), "{index}");
    let log = read("log.md");
    assert_eq!(log.matches("] ingest | ").count(), 2, "{log}");
    assert!(log.contains("] sync | merge\n\nMerged 2 commit(s) from origin/master."), "{log}");
    assert!(!log.contains("<<<<<<<") && !index.contains("<<<<<<<"));

    // The first copy catches up without a merge of its own.
    sync(&fx, &fx.kb()).success().stdout(predicate::str::ends_with("pushed 0 commit(s)\n"));
    assert!(fx.kb().join("wiki/second-page.md").exists());
    fx.akashic("ok").arg("lint").assert().success();
    assert_eq!(
        fx.git(&["rev-parse", "HEAD"]),
        git_in(&copy, &["rev-parse", "HEAD"])
    );
}

#[test]
fn sync_puts_a_page_back_to_draft_when_both_copies_changed_it() {
    let fx = Fixture::new();
    write_page(
        &fx,
        "topic",
        "Topic",
        "A topic.",
        "draft",
        "# Topic\n\nOne.\n\nTwo.\n\nThree.\n\nFour.\n",
    );
    fx.akashic("ok").arg("index").assert().success();
    fx.git(&["add", "-A"]);
    fx.git(&["commit", "-q", "-m", "add topic"]);
    let copy = second_copy(&fx);

    // One copy validates the page; the other, not knowing, changes what it says.
    let page = fx.kb().join("wiki/topic.md");
    let text = std::fs::read_to_string(&page).unwrap();
    std::fs::write(&page, text.replace("state: draft", "state: validated")).unwrap();
    fx.akashic("ok").arg("index").assert().success();
    fx.git(&["commit", "-q", "-am", "validate topic"]);

    let theirs = copy.join("wiki/topic.md");
    std::fs::write(&theirs, format!("{text}\nFive, never checked.\n")).unwrap();
    git_in(&copy, &["commit", "-q", "-am", "extend topic"]);

    sync(&fx, &fx.kb()).success();
    sync(&fx, &copy)
        .success()
        .stdout(predicate::str::contains("back to draft, changed on both sides: wiki/topic.md"));
    let merged = std::fs::read_to_string(&theirs).unwrap();
    assert!(merged.contains("state: draft") && merged.contains("Five, never checked."), "{merged}");
    let index = std::fs::read_to_string(copy.join("index.md")).unwrap();
    assert!(!index.contains("validated"), "{index}");
    assert_eq!(git_in(&copy, &["status", "--porcelain"]), "");
}

#[test]
fn sync_stops_and_changes_nothing_when_a_page_cannot_be_merged() {
    let fx = Fixture::new();
    let copy = second_copy(&fx);
    // Both copies write the same page from different sources.
    ingest_in(&fx, &fx.kb(), "first", "same-page");
    ingest_in(&fx, &copy, "second", "same-page");
    sync(&fx, &fx.kb()).success();
    let before = git_in(&copy, &["rev-parse", "HEAD"]);

    sync(&fx, &copy)
        .code(2)
        .stderr(predicate::str::contains("cannot be merged automatically"))
        .stderr(predicate::str::contains("wiki/same-page.md"))
        .stderr(predicate::str::contains("log.md").not());
    assert_eq!(git_in(&copy, &["rev-parse", "HEAD"]), before);
    assert_eq!(git_in(&copy, &["status", "--porcelain"]), "");
    assert!(!copy.join(".git/MERGE_HEAD").exists());
}

fn configure_github(fx: &Fixture, owner: &str) {
    std::fs::write(
        fx.dir.path().join("config.toml"),
        format!("[github]\nowner = \"{owner}\"\nprefix = \"kb-\"\n"),
    )
    .unwrap();
}

fn gh_log(fx: &Fixture) -> String {
    std::fs::read_to_string(fx.dir.path().join("gh.log")).unwrap_or_default()
}

#[test]
fn init_creates_a_private_github_repository_when_one_is_configured() {
    let fx = Fixture::new();
    assert_eq!(gh_log(&fx), "", "no [github] section, no call to gh");
    configure_github(&fx, "acme");
    let elsewhere = fx.dir.path();

    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["init", "notes-folder", "--name", "notes"])
        .assert()
        .success()
        .stdout(predicate::str::contains("created the private GitHub repository acme/kb-notes and pushed"));
    let root = real(&elsewhere.join("notes-folder"));
    assert!(
        gh_log(&fx).contains(&format!(
            "repo create acme/kb-notes --private --source {root} --remote origin --push"
        )),
        "{}",
        gh_log(&fx)
    );
    // The remote has the first commit, and sync has nothing left to do.
    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["--kb", "notes", "sync"])
        .assert()
        .success()
        .stdout("already in sync with origin\n");
    // Registering the name kept the [github] section.
    let config = std::fs::read_to_string(elsewhere.join("config.toml")).unwrap();
    assert!(config.contains("owner = \"acme\"") && config.contains("prefix = \"kb-\""), "{config}");
    assert!(config.contains("notes = "), "{config}");

    // Without a name, the folder names the repository.
    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["init", "plain"])
        .assert()
        .success()
        .stdout(predicate::str::contains("acme/kb-plain"));

    // --local keeps it off GitHub.
    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["init", "private", "--local"])
        .assert()
        .success()
        .stdout(predicate::str::contains("GitHub").not());
    assert!(!gh_log(&fx).contains("kb-private"));
    assert_eq!(git_in(&elsewhere.join("private"), &["remote"]), "");
}

#[test]
fn init_reports_what_is_left_to_do_when_github_refuses() {
    let fx = Fixture::new();
    configure_github(&fx, "acme");
    let elsewhere = fx.dir.path();

    fx.akashic("ok")
        .current_dir(elsewhere)
        .env("FAKE_GH", "fail")
        .args(["init", "taken"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "the knowledge base was created, but its GitHub repository acme/kb-taken was not: GraphQL: Name already exists",
        ))
        .stderr(predicate::str::contains("run: gh repo create acme/kb-taken --private --source "));
    assert!(elsewhere.join("taken/akashic.toml").exists());

    // What can be known beforehand stops init before it creates anything.
    fx.akashic("ok")
        .current_dir(elsewhere)
        .env("AKASHIC_GH_BIN", elsewhere.join("no-such-gh"))
        .args(["init", "no-cli"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("`gh` could not be run"));
    assert!(!elsewhere.join("no-cli").exists());

    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["init", "bad name"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be a GitHub repository name"));
    assert!(!elsewhere.join("bad name").exists());

    configure_github(&fx, "not an owner");
    fx.akashic("ok")
        .current_dir(elsewhere)
        .args(["init", "bad-owner"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("must be a GitHub organization or user name"));
    assert!(!elsewhere.join("bad-owner").exists());
}

/// A page whose body is a `## Relations` section. The first relation is on
/// line 11 of the file.
fn relations_page(fx: &Fixture, slug: &str, title: &str, state: &str, relations: &[&str]) {
    let mut body = format!("# {title}\n\n## Relations\n\n");
    for relation in relations {
        body.push_str(&format!("- {relation}\n"));
    }
    write_page(fx, slug, title, "About it.", state, &body);
}

/// Deploys cause incidents, incidents add review, review slows deploys down:
/// a loop. Reviewers feed it from outside, and an archived page hangs off it.
fn deploy_pages(fx: &Fixture) {
    relations_page(
        fx,
        "deploy-frequency",
        "Deploy frequency",
        "validated",
        &["causes [[incidents]]: More deploys, more incidents [src:s-1]."],
    );
    relations_page(
        fx,
        "incidents",
        "Incidents",
        "draft",
        &["causes [[review-gate]]: Each incident adds a check [src:s-1]."],
    );
    relations_page(
        fx,
        "review-gate",
        "Review gate",
        "draft",
        &[
            "delays [[deploy-frequency]]: Inference: reviews queue up.",
            "depends-on [[reviewers|the reviewers]]: Needs people [src:s-1].",
        ],
    );
    write_page(fx, "reviewers", "Reviewers", "About them.", "draft", "People.\n");
    write_page(fx, "lonely", "Lonely", "About nothing.", "draft", "See [[reviewers]].\n");
    relations_page(
        fx,
        "old-gate",
        "Old gate",
        "archived",
        &["balances [[incidents]]: The old gate caught them [src:s-1]."],
    );
}

const DEPLOY_LOOP: &str = "  balancing, with a delay, partly inferred: \
                           deploy-frequency → incidents → review-gate → deploy-frequency\n";

#[test]
fn lint_checks_the_lines_of_a_relations_section() {
    let fx = Fixture::new();
    write_page(&fx, "b", "B", "About b.", "draft", "See [[a]].\n");
    relations_page(
        &fx,
        "a",
        "A",
        "draft",
        &[
            "improves [[b]]: Inference: it helps.",
            "causes [[b]]: Nobody said so.",
            "causes [[a]]: Inference: itself.",
            "causes [[ghost]]: Inference: gone.",
            "balances [[b]]: Inference: it holds b back.",
        ],
    );

    let assert = fx.akashic("ok").arg("lint").assert().code(1);
    let out = String::from_utf8_lossy(&assert.get_output().stdout).into_owned();
    for expected in [
        "error  wiki/a.md: line 11: unknown relation `improves`; write `- <type> [[slug]]: why [src:id]` with one of these types: causes, depends-on, reinforces, balances, delays\n",
        "error  wiki/a.md: line 12: relation `causes [[b]]` has no citation",
        "error  wiki/a.md: line 13: a page cannot have a relation to itself",
        "error  wiki/a.md: broken link [[ghost]]: no such page",
    ] {
        assert!(out.contains(expected), "missing {expected:?} in:\n{out}");
    }
    assert!(!out.contains("line 15"), "the valid relation is not reported:\n{out}");
    assert!(out.contains("5 error(s)"), "four relation errors and a stale index:\n{out}");

    relations_page(&fx, "a", "A", "draft", &["balances [[b]]: Inference: it holds b back."]);
    fx.akashic("ok").arg("index").assert().success();
    fx.akashic("ok").arg("lint").assert().success();
}

#[test]
fn ingest_and_verify_tell_the_agent_how_relations_work() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);
    let log = fx.fake_log();
    assert!(log.contains("under a `## Relations` heading"), "{log}");
    assert!(log.contains("written `- <type> [[slug]]: why [src:decision-"), "{log}");
    assert!(log.contains("   - `depends-on`: this page's subject needs the target"), "{log}");
    assert!(log.contains("   - `delays`: "), "{log}");

    fx.akashic("ok")
        .env("FAKE_QUOTE", "chose Postgres over SQLite")
        .arg("verify")
        .assert()
        .success();
    assert!(fx.fake_log().contains("A line under a `## Relations` heading"));

    // A new knowledge base gets the same rules in its schema.
    let schema = std::fs::read_to_string(fx.kb().join("SCHEMA.md")).unwrap();
    assert!(schema.contains("## Relations"));
    assert!(schema.contains("`akashic map`"));
}

#[test]
fn map_shows_loops_and_the_pages_with_the_most_influence_without_calling_claude() {
    let fx = Fixture::new();
    deploy_pages(&fx);

    let expected = format!(
        "4 relation(s) between 4 page(s)\n\
         \n\
         Loops, each arrow reading \"affects\":\n\
         {DEPLOY_LOOP}\
         \n\
         Most influence:\n  \
           wiki/reviewers.md — Reviewers: affects 3 page(s), 1 directly\n  \
           wiki/deploy-frequency.md — Deploy frequency: affects 2 page(s), 1 directly\n  \
           wiki/incidents.md — Incidents: affects 2 page(s), 1 directly\n  \
           wiki/review-gate.md — Review gate: affects 2 page(s), 1 directly\n"
    );
    fx.akashic("ok").arg("map").assert().success().stdout(expected).stderr("");

    // The archived page joins in only when asked.
    fx.akashic("ok")
        .args(["map", "--archived"])
        .assert()
        .success()
        .stdout(predicate::str::contains("5 relation(s) between 5 page(s)"))
        .stdout(predicate::str::contains("wiki/old-gate.md — Old gate: affects 3 page(s), 1 directly"));
    assert_eq!(fx.fake_log(), "", "map must not call Claude");
    fx.assert_clean_except_pages();
}

#[test]
fn map_shows_what_one_page_affects_and_what_affects_it() {
    let fx = Fixture::new();
    deploy_pages(&fx);

    let expected = format!(
        "wiki/review-gate.md — Review gate (draft)\n\
         \n\
         Affects:\n  \
           review-gate delays deploy-frequency — Inference: reviews queue up. (wiki/review-gate.md:11)\n\
         \n\
         Affected by:\n  \
           incidents causes review-gate — Each incident adds a check [src:s-1]. (wiki/incidents.md:11)\n  \
           review-gate depends-on reviewers — Needs people [src:s-1]. (wiki/review-gate.md:12)\n\
         \n\
         Downstream, 2 page(s): deploy-frequency, incidents\n\
         \n\
         Upstream, 3 page(s): deploy-frequency, incidents, reviewers\n\
         \n\
         Loops, each arrow reading \"affects\":\n\
         {DEPLOY_LOOP}"
    );
    fx.akashic("ok").args(["map", "review-gate"]).assert().success().stdout(expected.clone());
    // A path works as well as a slug.
    fx.akashic("ok").args(["map", "wiki/review-gate.md"]).assert().success().stdout(expected);

    // A page outside the loop: it affects, and nothing affects it.
    fx.akashic("ok")
        .args(["map", "reviewers"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Affects:\n  review-gate depends-on reviewers"))
        .stdout(predicate::str::contains("Downstream, 3 page(s): deploy-frequency, incidents, review-gate"))
        .stdout(predicate::str::contains("Affected by").not())
        .stdout(predicate::str::contains("Upstream").not())
        .stdout(predicate::str::contains("Loops").not());

    fx.akashic("ok")
        .args(["map", "lonely"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("no relations involve `lonely`"));
    fx.akashic("ok")
        .args(["map", "nowhere"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("no page named `nowhere`"));
    fx.akashic("ok")
        .args(["map", "old-gate"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("`old-gate` is archived; pass --archived"));
    fx.akashic("ok")
        .args(["map", "old-gate", "--archived"])
        .assert()
        .success()
        .stdout(predicate::str::contains("  old-gate balances incidents — The old gate caught them"));
}

#[test]
fn map_prints_json_and_mermaid() {
    let fx = Fixture::new();
    deploy_pages(&fx);

    let out = fx.akashic("ok").args(["map", "--json"]).assert().success().get_output().stdout.clone();
    let map: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(map["pages"], 4);
    assert_eq!(map["lint_problems"], 0);
    assert_eq!(map["relations"].as_array().unwrap().len(), 4);
    assert_eq!(
        map["relations"][2],
        serde_json::json!({
            "from": "review-gate",
            "kind": "delays",
            "to": "deploy-frequency",
            "note": "Inference: reviews queue up.",
            "sources": [],
            "inferred": true,
            "page": "wiki/review-gate.md",
            "line": 11,
        })
    );
    assert_eq!(map["relations"][3]["kind"], "depends-on");
    assert_eq!(map["relations"][3]["sources"], serde_json::json!(["s-1"]));
    assert_eq!(
        map["loops"],
        serde_json::json!([{
            "kind": "balancing",
            "delayed": true,
            "inferred": true,
            "pages": ["deploy-frequency", "incidents", "review-gate"],
        }])
    );
    assert_eq!(map["loops_cut_short"], false);
    assert_eq!(map["influence"][0]["slug"], "reviewers");
    assert_eq!(map["influence"][0]["page"], "wiki/reviewers.md");
    assert_eq!(map["influence"][0]["reach"], 3);
    assert_eq!(map["influence"][0]["direct"], 1);

    let out = fx
        .akashic("ok")
        .args(["map", "incidents", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let focus: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(focus["page"]["slug"], "incidents");
    assert_eq!(focus["page"]["state"], "draft");
    assert_eq!(focus["affects"][0]["to"], "review-gate");
    assert_eq!(focus["affected_by"][0]["from"], "deploy-frequency");
    assert_eq!(focus["downstream"], serde_json::json!(["deploy-frequency", "review-gate"]));
    assert_eq!(focus["upstream"], serde_json::json!(["deploy-frequency", "review-gate", "reviewers"]));
    assert_eq!(focus["loops"][0]["kind"], "balancing");

    // Arrows point the way the effect travels; the inferred one is dotted.
    fx.akashic("ok").args(["map", "--mermaid"]).assert().success().stdout(
        "graph LR\n    \
           n0[\"Deploy frequency\"]\n    \
           n1[\"Incidents\"]\n    \
           n3[\"Review gate\"]\n    \
           n4[\"Reviewers\"]\n    \
           n0 -->|causes| n1\n    \
           n1 -->|causes| n3\n    \
           n3 -.->|delays| n0\n    \
           n4 -->|needed by| n3\n",
    );
    // Around one page: what leads to it and what follows from it.
    fx.akashic("ok")
        .args(["map", "reviewers", "--mermaid"])
        .assert()
        .success()
        .stdout(predicate::str::contains("n4 -->|needed by| n3"))
        .stdout(predicate::str::contains("n3 -.->|delays| n0"));
    fx.akashic("ok").args(["map", "--json", "--mermaid"]).assert().code(2);
}

#[test]
fn map_exits_1_without_relations_and_warns_about_lines_it_cannot_use() {
    let fx = Fixture::new();
    fx.akashic("ok")
        .arg("map")
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains("no relations are recorded"));
    fx.akashic("ok")
        .args(["map", "--json"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("\"relations\": []"));

    write_page(&fx, "b", "B", "About b.", "draft", "See [[a]].\n");
    relations_page(
        &fx,
        "a",
        "A",
        "draft",
        &[
            "reinforces [[b]]: It feeds b [src:s-1].",
            "improves [[b]]: Not a type [src:s-1].",
            "causes [[ghost]]: No such page [src:s-1].",
        ],
    );
    fx.akashic("ok")
        .arg("map")
        .assert()
        .success()
        .stdout(predicate::str::contains("1 relation(s) between 2 page(s)\n\nLoops: none\n"))
        .stderr(predicate::str::contains(
            "warning: 2 problem(s) with relation lines; run `akashic lint`",
        ));
}

/// The entries of `sources.json`.
fn manifest(fx: &Fixture) -> Vec<serde_json::Value> {
    serde_json::from_str(&std::fs::read_to_string(fx.kb().join("sources.json")).unwrap()).unwrap()
}

/// Ingest a note, with `args` after it, having the fake agent write
/// `wiki/<page>.md`. Returns the id of the note's source.
fn ingest_as(fx: &Fixture, page: &str, content: &str, args: &[&str]) -> String {
    let note = fx.note(&format!("{page}.md"), content);
    fx.akashic("ok")
        .env("FAKE_PAGE", page)
        .arg("ingest")
        .arg(&note)
        .args(args)
        .assert()
        .success();
    manifest(fx).last().unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string()
}

fn stdout_of(assert: assert_cmd::assert::Assert) -> String {
    String::from_utf8(assert.get_output().stdout.clone()).unwrap()
}

#[test]
fn ingest_tags_the_source_and_search_keeps_the_pages_that_carry_every_tag() {
    let fx = Fixture::new();
    let kb = fx.kb();
    let note = fx.note("m3.md", "The M3 source drops water.\n");
    // The form olympe uses, from outside the knowledge base.
    fx.akashic("ok")
        .current_dir(fx.dir.path())
        .env("FAKE_PAGE", "drop-page")
        .arg("ingest")
        .arg(&note)
        .args([
            "--title",
            "M3 notes",
            "--tag",
            "project:water-drop",
            "--tag",
            "dossier:m3-source",
            "--kb",
        ])
        .arg(&kb)
        .assert()
        .success();
    ingest_as(
        &fx,
        "other-page",
        "Another project.\n",
        &["--tag", "project:other"],
    );
    ingest_as(&fx, "plain-page", "No tags here.\n", &[]);

    let sources = manifest(&fx);
    assert!(sources[0]["id"].as_str().unwrap().starts_with("m3-notes-"));
    assert_eq!(
        sources[0]["tags"],
        serde_json::json!(["dossier:m3-source", "project:water-drop"])
    );
    assert_eq!(sources[1]["tags"], serde_json::json!(["project:other"]));
    assert!(
        sources[2].get("tags").is_none(),
        "an untagged source has no tags field"
    );
    // Pages never hold tags themselves.
    let page = std::fs::read_to_string(kb.join("wiki/drop-page.md")).unwrap();
    assert!(!page.contains("water-drop"), "{page}");
    fx.akashic("ok").arg("lint").assert().success();

    // Without --tag, every page, each with the tags of its sources.
    let out = stdout_of(fx.akashic("ok").args(["search", "fact"]).assert().success());
    assert!(
        out.contains("wiki/drop-page.md — Fake page (draft)\n  A page written by the fake agent.\n  tags: dossier:m3-source, project:water-drop\n"),
        "{out}"
    );
    assert!(out.contains("  tags: project:other\n"), "{out}");
    assert!(out.contains("wiki/plain-page.md"), "{out}");
    assert_eq!(out.matches("tags:").count(), 2, "{out}");

    // The form olympe uses: one tag, from elsewhere.
    let out = stdout_of(
        fx.akashic("ok")
            .current_dir(fx.dir.path())
            .args(["search", "fact", "--tag", "project:water-drop", "--kb"])
            .arg(&kb)
            .arg("--json")
            .assert()
            .success(),
    );
    let hits: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(hits.as_array().unwrap().len(), 1, "{out}");
    assert_eq!(hits[0]["slug"], "drop-page");
    assert_eq!(
        hits[0]["tags"],
        serde_json::json!(["dossier:m3-source", "project:water-drop"])
    );

    // Several tags: a page must carry every one.
    fx.akashic("ok")
        .args([
            "search",
            "fact",
            "--tag",
            "project:water-drop",
            "--tag",
            "dossier:m3-source",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("wiki/drop-page.md"))
        .stdout(predicate::str::contains("other-page").not());
    fx.akashic("ok")
        .args([
            "search",
            "fact",
            "--tag",
            "project:water-drop",
            "--tag",
            "project:other",
        ])
        .assert()
        .code(1)
        .stdout("")
        .stderr(predicate::str::contains(
            "no pages that carry the tags `project:water-drop`, `project:other` match `fact`",
        ));

    // An untagged page has an empty list.
    let out = stdout_of(
        fx.akashic("ok")
            .args(["search", "fact", "--json"])
            .assert()
            .success(),
    );
    let hits: serde_json::Value = serde_json::from_str(&out).unwrap();
    let plain = hits
        .as_array()
        .unwrap()
        .iter()
        .find(|hit| hit["slug"] == "plain-page")
        .unwrap();
    assert_eq!(plain["tags"], serde_json::json!([]));

    // A malformed tag is refused before anything runs.
    for bad in ["Project:x", "project:", "a:b:c", "water drop", "snake_case"] {
        fx.akashic("ok")
            .args(["search", "fact", "--tag", bad])
            .assert()
            .code(2)
            .stderr(predicate::str::contains(
                "a tag uses lowercase letters, digits and hyphens",
            ));
    }
    let note = fx.note("late.md", "Late.\n");
    fx.akashic("ok")
        .arg("ingest")
        .arg(&note)
        .args(["--tag", "Project:X"])
        .assert()
        .code(2);
    assert_eq!(manifest(&fx).len(), 3);
    assert_eq!(claude_calls(&fx, "Ingest source"), 3);
}

#[test]
fn ingesting_captured_content_again_adds_its_new_tags() {
    let fx = Fixture::new();
    let id = ingest_as(&fx, "fake-page", "same content", &["--tag", "project:one"]);
    let copy = fx.note("copy.md", "same content");

    fx.akashic("ok")
        .arg("ingest")
        .arg(&copy)
        .args(["--tag", "project:two", "--tag", "project:one"])
        .assert()
        .success()
        .stdout(format!("already ingested as {id}; tagged it project:two\n"));
    assert_eq!(
        manifest(&fx)[0]["tags"],
        serde_json::json!(["project:one", "project:two"])
    );
    assert_eq!(
        fx.commits().last().unwrap(),
        &format!("tag: add project:two to {id}")
    );
    let log = std::fs::read_to_string(fx.kb().join("log.md")).unwrap();
    assert!(
        log.contains(&format!("tag | {id}\n\nAdded: project:two\n")),
        "{log}"
    );
    fx.assert_clean();

    // No new tag: nothing to do.
    let commits = fx.commits().len();
    fx.akashic("ok")
        .arg("ingest")
        .arg(&copy)
        .args(["--tag", "project:one"])
        .assert()
        .success()
        .stdout(predicate::str::contains("nothing to do"));
    assert_eq!(fx.commits().len(), commits);
    assert_eq!(claude_calls(&fx, "Ingest source"), 1);
}

#[test]
fn a_retried_ingest_commits_new_tags_before_claude_runs() {
    let fx = Fixture::new();
    let note = fx.note("note.md", "content");
    fx.akashic("outside")
        .arg("ingest")
        .arg(&note)
        .assert()
        .code(2);

    fx.akashic("ok")
        .arg("ingest")
        .arg(&note)
        .args(["--tag", "urgent"])
        .assert()
        .success()
        .stderr(predicate::str::contains("never ingested; retrying"));
    let id = manifest(&fx)[0]["id"].as_str().unwrap().to_string();
    assert_eq!(manifest(&fx)[0]["tags"], serde_json::json!(["urgent"]));
    assert_eq!(
        fx.commits()[1..],
        [
            format!("source: add {id}"),
            format!("tag: add urgent to {id}"),
            format!("ingest: {id}"),
        ]
    );
    fx.assert_clean();
}

#[test]
fn tag_adds_and_removes_tags_on_captured_sources_and_commits() {
    let fx = Fixture::new();
    let a = ingest_as(&fx, "page-a", "Note a.\n", &[]);
    let b = ingest_as(&fx, "page-b", "Note b.\n", &[]);

    fx.akashic("ok")
        .args(["tag", &a, &b, "--tag", "project:x", "--tag", "urgent"])
        .assert()
        .success()
        .stdout(format!(
            "{a} now carries project:x, urgent\n{b} now carries project:x, urgent\n"
        ));
    assert_eq!(
        manifest(&fx)[1]["tags"],
        serde_json::json!(["project:x", "urgent"])
    );
    assert_eq!(
        fx.commits().last().unwrap(),
        &format!("tag: add project:x, urgent to {a}, {b}")
    );
    let log = std::fs::read_to_string(fx.kb().join("log.md")).unwrap();
    assert!(
        log.contains(&format!("tag | {a}, {b}\n\nAdded: project:x, urgent\n")),
        "{log}"
    );
    fx.assert_clean();
    fx.akashic("ok").arg("lint").assert().success();
    fx.akashic("ok")
        .args(["search", "fact", "--tag", "urgent"])
        .assert()
        .success()
        .stdout(predicate::str::contains("wiki/page-a.md"))
        .stdout(predicate::str::contains("wiki/page-b.md"));

    // Tags a source already carries: nothing to do, nothing committed.
    let commits = fx.commits().len();
    fx.akashic("ok")
        .args(["tag", &a, "--tag", "urgent"])
        .assert()
        .success()
        .stdout("these sources already carry those tags; nothing to do\n");
    assert_eq!(fx.commits().len(), commits);

    // A source left without tags loses the field.
    fx.akashic("ok")
        .args([
            "tag",
            &a,
            "--tag",
            "project:x",
            "--tag",
            "urgent",
            "--remove",
        ])
        .assert()
        .success()
        .stdout(format!("{a} now carries no tags\n"));
    assert!(manifest(&fx)[0].get("tags").is_none());
    assert_eq!(
        manifest(&fx)[1]["tags"],
        serde_json::json!(["project:x", "urgent"])
    );
    assert_eq!(
        fx.commits().last().unwrap(),
        &format!("tag: remove project:x, urgent from {a}")
    );
    fx.akashic("ok")
        .args(["search", "fact", "--tag", "urgent"])
        .assert()
        .success()
        .stdout(predicate::str::contains("wiki/page-b.md"))
        .stdout(predicate::str::contains("page-a").not());
    fx.akashic("ok")
        .args(["tag", &a, "--tag", "urgent", "--remove"])
        .assert()
        .success()
        .stdout("none of these sources carries those tags; nothing to do\n");

    // An unknown id, a malformed tag or a missing argument changes nothing.
    let commits = fx.commits().len();
    fx.akashic("ok")
        .args(["tag", &a, "no-such-source", "--tag", "urgent"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "no source `no-such-source` in sources.json",
        ));
    fx.akashic("ok")
        .args(["tag", &a, "--tag", "Urgent"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("a tag uses lowercase letters"));
    fx.akashic("ok").args(["tag", &a]).assert().code(2);
    fx.akashic("ok")
        .args(["tag", "--tag", "urgent"])
        .assert()
        .code(2);
    assert!(manifest(&fx)[0].get("tags").is_none());
    assert_eq!(fx.commits().len(), commits);
    fx.assert_clean();

    // Like ingest and verify, it commits its own work only.
    std::fs::write(fx.kb().join("wiki/wip.md"), "draft").unwrap();
    fx.akashic("ok")
        .args(["tag", &a, "--tag", "urgent"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("uncommitted changes"));
    assert!(manifest(&fx)[0].get("tags").is_none());
    assert_eq!(claude_calls(&fx, "Ingest source"), 2);
}

#[test]
fn ask_with_a_tag_answers_only_from_pages_that_carry_it() {
    let fx = Fixture::new();
    ingest_as(
        &fx,
        "fake-page",
        "We chose Postgres.\n",
        &["--tag", "project:a"],
    );
    ingest_as(
        &fx,
        "other-page",
        "We chose Redis.\n",
        &["--tag", "project:b"],
    );

    // The form olympe uses, from elsewhere.
    fx.akashic("ok")
        .current_dir(fx.dir.path())
        .env("FAKE_QUOTE", PAGE_QUOTE)
        .args(["ask", "What did we choose?", "--tag", "project:a", "--kb"])
        .arg(fx.kb())
        .assert()
        .success()
        .stdout(predicate::str::contains("A fact, see [[fake-page]]."));
    // The agent is told which pages it may use.
    let log = fx.fake_log();
    assert!(
        log.contains("Use only the pages that carry the tag `project:a`, listed below."),
        "{log}"
    );
    assert!(log.contains("- `wiki/fake-page.md`"), "{log}");
    assert!(!log.contains("- `wiki/other-page.md`"), "{log}");

    // Evidence from a page outside the filter is rejected, even after a correction.
    fx.akashic("ok")
        .env("FAKE_QUOTE", PAGE_QUOTE)
        .args(["ask", "What did we choose?", "--tag", "project:b"])
        .assert()
        .code(2)
        .stdout("")
        .stderr(predicate::str::contains("could not be tied to the wiki"))
        .stderr(predicate::str::contains(
            "`evidence` names page `wiki/fake-page.md`, which does not carry the tag `project:b`",
        ))
        .stderr(predicate::str::contains(
            "the answer names [[fake-page]], which does not carry the tag `project:b`",
        ));
    assert_eq!(claude_calls(&fx, "akashic could not check"), 1);

    // No page carries the tags: the knowledge base does not answer, and
    // Claude is not called.
    let asked = claude_calls(&fx, "Answer");
    fx.akashic("ok")
        .args(["ask", "What did we choose?", "--tag", "project:none"])
        .assert()
        .code(1)
        .stdout("No page carries the tag `project:none`.\n")
        .stderr(predicate::str::contains("does not answer this question"));
    fx.akashic("ok")
        .args([
            "ask",
            "--json",
            "What did we choose?",
            "--tag",
            "project:a",
            "--tag",
            "project:b",
        ])
        .assert()
        .code(1)
        .stdout(predicate::str::contains(
            r#""answer": "No page carries the tags `project:a`, `project:b`.""#,
        ));
    assert_eq!(claude_calls(&fx, "Answer"), asked);

    // Without --tag, every page is in scope, and the prompt is as before.
    let scoped = fx.fake_log().matches("Use only the pages").count();
    fx.akashic("ok")
        .env("FAKE_QUOTE", PAGE_QUOTE)
        .args(["ask", "What did we choose?"])
        .assert()
        .success();
    assert_eq!(fx.fake_log().matches("Use only the pages").count(), scoped);
    fx.assert_clean();
}

/// Have `slug` list the sources `ids` in its front matter.
fn list_sources(fx: &Fixture, slug: &str, ids: &str) {
    let path = fx.kb().join(format!("wiki/{slug}.md"));
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replacen("sources: []", &format!("sources: [{ids}]"), 1),
    )
    .unwrap();
}

#[test]
fn map_with_a_tag_keeps_only_the_pages_that_carry_it() {
    let fx = Fixture::new();
    deploy_pages(&fx);
    std::fs::write(
        fx.kb().join("sources.json"),
        r#"[
  {"id": "s-1", "origin": "stdin", "kind": "text", "file": "raw/s-1.md", "sha256": "0", "added": "2026-01-01T00:00:00Z", "tags": ["team:deploy"]},
  {"id": "s-2", "origin": "stdin", "kind": "text", "file": "raw/s-2.md", "sha256": "0", "added": "2026-01-01T00:00:00Z", "tags": ["team:people"]}
]
"#,
    )
    .unwrap();
    list_sources(&fx, "deploy-frequency", "s-1");
    list_sources(&fx, "incidents", "s-1");
    list_sources(&fx, "review-gate", "s-1, s-2");
    list_sources(&fx, "reviewers", "s-2");

    // The relation to `reviewers` leads out of the filter, and is left out quietly.
    let out = stdout_of(
        fx.akashic("ok")
            .args(["map", "--tag", "team:deploy"])
            .assert()
            .success()
            .stderr(""),
    );
    assert!(
        out.starts_with("3 relation(s) between 3 page(s)\n"),
        "{out}"
    );
    assert!(out.contains(DEPLOY_LOOP), "{out}");
    assert!(!out.contains("reviewers"), "{out}");

    fx.akashic("ok")
        .args(["map", "--tag", "team:people"])
        .assert()
        .success()
        .stdout(predicate::str::starts_with(
            "1 relation(s) between 2 page(s)\n\nLoops: none\n",
        ));
    fx.akashic("ok")
        .args(["map", "review-gate", "--tag", "team:people"])
        .assert()
        .success()
        .stdout(predicate::str::contains("review-gate depends-on reviewers"))
        .stdout(predicate::str::contains("deploy-frequency").not());
    fx.akashic("ok")
        .args(["map", "deploy-frequency", "--tag", "team:people"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "`deploy-frequency` does not carry the tag `team:people`",
        ));
    fx.akashic("ok")
        .args(["map", "--tag", "team:deploy", "--tag", "team:people"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains(
            "no relations join pages that carry the tags `team:deploy`, `team:people`",
        ));
    assert_eq!(fx.fake_log(), "", "map must not call Claude");
}

#[test]
fn lint_reports_an_invalid_tag_in_sources_json() {
    let fx = Fixture::new();
    let id = ingest_as(&fx, "fake-page", "content\n", &["--tag", "urgent"]);
    let path = fx.kb().join("sources.json");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("\"urgent\"", "\"Not A Tag\"")).unwrap();

    fx.akashic("ok")
        .arg("lint")
        .assert()
        .code(1)
        .stdout(predicate::str::contains(format!(
            "error  sources.json: source `{id}` has an invalid tag `Not A Tag`: a tag uses lowercase letters"
        )));
}

/// Make every search or question a whole cycle, so that pages age quickly,
/// and commit the setting.
fn decay_every_event(fx: &Fixture) {
    let path = fx.kb().join("akashic.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    assert!(config.contains("\n[decay]\n"), "{config}");
    std::fs::write(&path, config.replacen("\n[decay]\n", "\n[decay]\ncycle = 1\n", 1)).unwrap();
    fx.git(&["commit", "-q", "-am", "decay every event"]);
}

/// Bring the index up to date with the pages a test wrote, and commit them.
fn commit_pages(fx: &Fixture) {
    fx.akashic("ok").arg("index").assert().success();
    fx.git(&["add", "-A"]);
    fx.git(&["commit", "-q", "-m", "pages"]);
}

/// What `forget --dry-run --json` reports.
fn dry_run(fx: &Fixture) -> serde_json::Value {
    let out = stdout_of(
        fx.akashic("ok")
            .args(["forget", "--dry-run", "--json"])
            .assert()
            .success(),
    );
    serde_json::from_str(&out).unwrap()
}

/// The entry of the page `slug` in `forget --dry-run --json`.
fn strength_of(fx: &Fixture, slug: &str) -> serde_json::Value {
    dry_run(fx)["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|page| page["slug"] == slug)
        .cloned()
        .unwrap_or_else(|| panic!("no page {slug} in the dry run"))
}

/// Strength, hits and whole cycles since the last hit of the page `slug`.
fn decay_of(fx: &Fixture, slug: &str) -> (f64, i64, i64) {
    let page = strength_of(fx, slug);
    (
        page["strength"].as_f64().unwrap(),
        page["hits"].as_i64().unwrap(),
        page["cycles"].as_i64().unwrap(),
    )
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn search_for(fx: &Fixture, words: &str) -> assert_cmd::assert::Assert {
    fx.akashic("ok")
        .arg("search")
        .args(words.split_whitespace())
        .assert()
}

#[test]
fn a_page_that_searches_never_return_loses_strength_and_forget_deletes_it_in_its_own_commit() {
    let fx = Fixture::new();
    decay_every_event(&fx);
    write_page(&fx, "job-queue", "Job queue", "The job queue is stored in Postgres.", "draft", "Workers poll it.\n");
    write_page(&fx, "networking", "Networking", "How services reach each other.", "draft", "Hosts talk.\n");
    commit_pages(&fx);
    assert_eq!(decay_of(&fx, "networking"), (1.0, 0, 0));

    for _ in 0..3 {
        search_for(&fx, "postgres").success();
    }
    // 0.5 ^ 3 is still above the threshold.
    assert_eq!(decay_of(&fx, "networking"), (0.125, 0, 3));
    assert!(!strength_of(&fx, "networking")["forgotten"].as_bool().unwrap());
    search_for(&fx, "postgres").success();
    let summary = dry_run(&fx);
    assert_eq!(summary["dry_run"], true);
    // Weakest first.
    assert_eq!(summary["pages"][0]["slug"], "networking");
    assert_eq!(summary["pages"][0]["page"], "wiki/networking.md");
    assert_eq!(summary["pages"][0]["title"], "Networking");
    assert_eq!(summary["pages"][0]["strength"], 0.0625);
    assert_eq!(summary["pages"][0]["forgotten"], true);
    assert_eq!(summary["pages"][1]["forgotten"], false);
    let text = stdout_of(fx.akashic("ok").args(["forget", "--dry-run"]).assert().success());
    assert!(text.contains("forget  0.06  wiki/networking.md — Networking (0 hit(s), 4 cycle(s)"), "{text}");
    assert!(text.contains("keep    1.00  wiki/job-queue.md"), "{text}");
    assert!(text.contains("1 of 2 page(s) below the threshold 0.10 would be forgotten"), "{text}");

    // Counting and the dry run changed nothing in the tree.
    fx.assert_clean();
    let commits = fx.commits().len();
    assert!(fx.kb().join("wiki/networking.md").exists());

    fx.akashic("ok")
        .arg("forget")
        .assert()
        .success()
        .stdout("forgot 1 page(s):\n  wiki/networking.md (strength 0.06)\n");
    assert!(!fx.kb().join("wiki/networking.md").exists());
    assert_eq!(fx.commits().len(), commits + 1);
    assert_eq!(fx.commits().last().unwrap(), "forget: 1 page(s)");
    let log = std::fs::read_to_string(fx.kb().join("log.md")).unwrap();
    assert!(log.contains("] forget | 1 page(s)"), "{log}");
    assert!(log.contains("- wiki/networking.md (0.06)"), "{log}");
    let index = std::fs::read_to_string(fx.kb().join("index.md")).unwrap();
    assert!(!index.contains("networking"), "{index}");
    fx.assert_clean();
    fx.akashic("ok").arg("lint").assert().success();

    // Nothing left to forget: no commit.
    fx.akashic("ok")
        .arg("forget")
        .assert()
        .success()
        .stdout("nothing to forget\n");
    assert_eq!(fx.commits().len(), commits + 1);

    // A page made again under the same name starts afresh.
    write_page(&fx, "networking", "Networking", "Back again.", "draft", "Hosts talk.\n");
    assert_eq!(decay_of(&fx, "networking"), (1.0, 0, 0));
}

#[test]
fn pages_that_search_returns_stay_at_full_strength_but_a_page_cut_by_the_limit_ages() {
    let fx = Fixture::new();
    decay_every_event(&fx);
    queue_pages(&fx);
    commit_pages(&fx);

    let out = stdout_of(search_for(&fx, "job queue --limit 1 --json").success());
    let hits: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(hits.as_array().unwrap().len(), 1);
    assert_eq!(hits[0]["slug"], "job-queue");
    search_for(&fx, "job queue --limit 1").success();

    assert_eq!(decay_of(&fx, "job-queue"), (1.0, 2, 0));
    // It matches, but the limit kept it out of what the search returned.
    assert_eq!(decay_of(&fx, "storage-decision"), (0.25, 0, 2));
    fx.assert_clean();
}

#[test]
fn a_search_with_a_tag_ages_only_the_pages_that_carry_the_tag_even_when_it_finds_nothing() {
    let fx = Fixture::new();
    decay_every_event(&fx);
    ingest_as(&fx, "fake-page", "We chose Postgres.\n", &["--tag", "project:a"]);
    ingest_as(&fx, "other-page", "We chose Redis.\n", &["--tag", "project:b"]);

    for _ in 0..2 {
        fx.akashic("ok")
            .args(["search", "zebra", "--tag", "project:a"])
            .assert()
            .code(1);
    }
    assert_eq!(decay_of(&fx, "fake-page"), (0.25, 0, 2));
    assert_eq!(decay_of(&fx, "other-page"), (1.0, 0, 0));

    fx.akashic("ok")
        .args(["search", "fact", "--tag", "project:b"])
        .assert()
        .success();
    assert_eq!(decay_of(&fx, "other-page"), (1.0, 1, 0));
    assert_eq!(decay_of(&fx, "fake-page"), (0.25, 0, 2));
}

#[test]
fn archived_pages_age_and_are_forgotten_even_though_search_hides_them() {
    let fx = Fixture::new();
    decay_every_event(&fx);
    queue_pages(&fx);
    commit_pages(&fx);

    for _ in 0..4 {
        let out = stdout_of(search_for(&fx, "postgres").success());
        assert!(!out.contains("old-redis-plan"), "{out}");
    }
    let archived = strength_of(&fx, "old-redis-plan");
    assert_eq!(archived["strength"], 0.0625);
    assert_eq!(archived["forgotten"], true);

    fx.akashic("ok").arg("forget").assert().success();
    assert!(!fx.kb().join("wiki/old-redis-plan.md").exists());
    assert!(!fx.kb().join("wiki/networking.md").exists());
    assert!(fx.kb().join("wiki/job-queue.md").exists());
    assert_eq!(fx.commits().last().unwrap(), "forget: 2 page(s)");
    fx.assert_clean();
}

#[test]
fn a_page_that_ask_cites_counts_as_a_hit_and_every_answer_ages_the_pages_in_scope() {
    let fx = Fixture::new();
    decay_every_event(&fx);
    ingest_postgres_note(&fx);
    write_page(&fx, "networking", "Networking", "How services reach each other.", "draft", "Hosts talk.\n");
    commit_pages(&fx);
    let commits = fx.commits().len();

    for _ in 0..2 {
        fx.akashic("ok")
            .env("FAKE_QUOTE", PAGE_QUOTE)
            .args(["ask", "What did we choose?"])
            .assert()
            .success();
    }
    assert_eq!(decay_of(&fx, "fake-page"), (1.0, 2, 0));
    assert_eq!(decay_of(&fx, "networking"), (0.25, 0, 2));

    // An answer that the wiki does not hold cites nothing, but is an event.
    fx.akashic("ok")
        .env("FAKE_ASK", "unknown")
        .args(["ask", "Who won?"])
        .assert()
        .code(1);
    let (strength, hits, cycles) = decay_of(&fx, "fake-page");
    assert!(close(strength, 1.0 - 0.5 / 3.0), "{strength}");
    assert_eq!((hits, cycles), (2, 1));

    // A tag that no page carries leaves nothing in scope, so nothing ages.
    fx.akashic("ok")
        .args(["ask", "Who won?", "--tag", "project:none"])
        .assert()
        .code(1);
    assert_eq!(decay_of(&fx, "networking"), (0.125, 0, 3));

    // Asking still writes nothing to the tree.
    assert_eq!(fx.commits().len(), commits);
    fx.assert_clean();
}

#[test]
fn forget_turns_links_to_a_forgotten_page_into_text_and_drops_its_relations_without_demoting() {
    let fx = Fixture::new();
    decay_every_event(&fx);
    write_page(
        &fx,
        "deploys",
        "Deploys",
        "How deploys go out.",
        "validated",
        "# Deploys\n\nDeploys go out daily; see [[incidents|the incident log]], \
         [[incidents#causes]] and [[reviews]].\nRun `[[incidents]]` to list them.\n\n\
         ## Relations\n\n\
         - causes [[incidents]]: Inference: more deploys, more incidents.\n\
         - depends-on [[reviews]]: Inference: a deploy waits for its review.\n",
    );
    write_page(&fx, "incidents", "Incidents", "What broke.", "draft", "Each one gets a postmortem.\n");
    write_page(&fx, "reviews", "Reviews", "Who reviews.", "draft", "Deploys wait a day. See [[deploys]].\n");
    commit_pages(&fx);
    fx.akashic("ok").arg("lint").assert().success();

    for _ in 0..4 {
        search_for(&fx, "deploys").success();
    }
    let summary = dry_run(&fx);
    assert_eq!(summary["unlinked"], serde_json::json!(["wiki/deploys.md"]));
    fx.assert_clean();

    let out = stdout_of(fx.akashic("ok").arg("forget").assert().success());
    assert!(out.contains("forgot 1 page(s):\n  wiki/incidents.md (strength 0.06)\n"), "{out}");
    assert!(out.contains("links to them removed from wiki/deploys.md"), "{out}");
    assert!(!fx.kb().join("wiki/incidents.md").exists());

    let deploys = std::fs::read_to_string(fx.kb().join("wiki/deploys.md")).unwrap();
    assert!(
        deploys.contains("see the incident log, incidents and [[reviews]].\n"),
        "{deploys}"
    );
    // Code is not a link, so it stays as it was.
    assert!(deploys.contains("Run `[[incidents]]` to list them."), "{deploys}");
    assert!(!deploys.contains("causes [[incidents]]"), "{deploys}");
    assert!(
        deploys.contains("## Relations\n\n- depends-on [[reviews]]: Inference: a deploy waits for its review.\n"),
        "{deploys}"
    );
    assert!(deploys.contains("state: validated"), "{deploys}");

    let log = std::fs::read_to_string(fx.kb().join("log.md")).unwrap();
    assert!(log.contains("Links to them removed from:\n\n- wiki/deploys.md"), "{log}");
    fx.assert_clean();
    let lint = stdout_of(fx.akashic("ok").arg("lint").assert().success());
    assert!(lint.contains("0 error(s)"), "{lint}");
}

#[test]
fn forget_refuses_a_dirty_tree_but_its_dry_run_does_not() {
    let fx = Fixture::new();
    queue_pages(&fx);

    fx.akashic("ok")
        .arg("forget")
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "error: the knowledge base has uncommitted changes",
        ));
    let out = stdout_of(fx.akashic("ok").args(["forget", "--dry-run"]).assert().success());
    assert!(out.contains("keep    1.00  wiki/networking.md — Networking (0 hit(s), 0 cycle(s)"), "{out}");
    assert!(out.contains("0 of 4 page(s) below the threshold 0.10 would be forgotten"), "{out}");
    assert_eq!(fx.commits().len(), 1);
    fx.assert_clean_except_pages();
}

#[test]
fn ingest_counts_a_hit_on_the_pages_it_updates_and_then_forgets_unused_pages_in_a_second_commit() {
    let fx = Fixture::new();
    decay_every_event(&fx);
    ingest_as(&fx, "fake-page", "We chose Postgres.\n", &[]);
    // A page an ingest creates is new: no hit yet.
    assert_eq!(decay_of(&fx, "fake-page"), (1.0, 0, 0));
    write_page(&fx, "networking", "Networking", "How services reach each other.", "draft", "Hosts talk.\n");
    commit_pages(&fx);

    for _ in 0..4 {
        search_for(&fx, "zebra").code(1);
    }
    assert_eq!(decay_of(&fx, "fake-page"), (0.0625, 0, 4));
    assert_eq!(decay_of(&fx, "networking"), (0.0625, 0, 4));

    // The fake agent rewrites wiki/fake-page.md, which existed before.
    let note = fx.note("second.md", "We moved to Postgres 17.\n");
    let out = stdout_of(fx.akashic("ok").arg("ingest").arg(&note).assert().success());
    assert!(out.contains("forgot 1 page(s): wiki/networking.md\n"), "{out}");
    let id = manifest(&fx).last().unwrap()["id"].as_str().unwrap().to_string();
    let commits = fx.commits();
    assert_eq!(
        commits[commits.len() - 2..],
        [format!("ingest: {id}"), "forget: 1 page(s)".to_string()]
    );
    assert_eq!(decay_of(&fx, "fake-page"), (1.0, 1, 0));
    assert!(!fx.kb().join("wiki/networking.md").exists());
    fx.assert_clean();

    // Nothing to forget: the ingest says nothing more and makes no second commit.
    let note = fx.note("third.md", "Postgres 17 is fine.\n");
    let out = stdout_of(fx.akashic("ok").arg("ingest").arg(&note).assert().success());
    assert!(!out.contains("forgot"), "{out}");
    assert!(fx.commits().last().unwrap().starts_with("ingest: "));
}

#[test]
fn search_and_ask_still_succeed_with_a_warning_when_usage_cannot_be_recorded() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);
    // A file where the database folder should be; the ingest created the folder.
    let dir = fx.kb().join(".git/akashic");
    assert!(dir.join("usage.sqlite").is_file());
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::write(&dir, "not a folder\n").unwrap();

    let assert = fx
        .akashic("ok")
        .args(["search", "fact", "--json"])
        .assert()
        .success()
        .stderr(predicate::str::contains("warning: could not record page usage: "));
    let hits: serde_json::Value = serde_json::from_str(&stdout_of(assert)).unwrap();
    assert_eq!(hits[0]["slug"], "fake-page");
    search_for(&fx, "zebra")
        .code(1)
        .stderr(predicate::str::contains("warning: could not record page usage: "));

    fx.akashic("ok")
        .env("FAKE_QUOTE", PAGE_QUOTE)
        .args(["ask", "What did we choose?"])
        .assert()
        .success()
        .stdout(predicate::str::contains("A fact, see [[fake-page]]."))
        .stderr(predicate::str::contains("warning: could not record page usage: "));
    fx.assert_clean();
}

#[test]
fn a_source_whose_pages_were_forgotten_is_not_called_unused_and_ingesting_it_again_rebuilds_them() {
    let fx = Fixture::new();
    decay_every_event(&fx);
    let note = fx.note("decision.md", "We chose Postgres\nover SQLite for the job queue.\n");
    fx.akashic("ok").arg("ingest").arg(&note).assert().success();
    let id = manifest(&fx)[0]["id"].as_str().unwrap().to_string();
    write_page(&fx, "networking", "Networking", "How services reach each other.", "draft", "Hosts talk.\n");
    commit_pages(&fx);
    for _ in 0..4 {
        search_for(&fx, "hosts").success();
    }
    fx.akashic("ok").arg("forget").assert().success();
    assert!(!fx.kb().join("wiki/fake-page.md").exists());
    // The source stays.
    assert!(fx.kb().join(manifest(&fx)[0]["file"].as_str().unwrap()).exists());

    let lint = stdout_of(fx.akashic("ok").arg("lint").assert().success());
    assert!(!lint.contains("is not used by any page"), "{lint}");

    // A source captured but never ingested is still unused.
    let other = fx.note("unread.md", "Nobody could read this.\n");
    fx.akashic("unreadable").arg("ingest").arg(&other).assert().code(2);
    let lint = stdout_of(fx.akashic("ok").arg("lint").assert().success());
    assert!(lint.contains("is not used by any page"), "{lint}");
    assert!(!lint.contains(&format!("source `{id}`")), "{lint}");

    let calls = claude_calls(&fx, "Ingest source");
    fx.akashic("ok")
        .arg("ingest")
        .arg(&note)
        .assert()
        .success()
        .stderr(predicate::str::contains(format!(
            "{id} was ingested before, but its pages were forgotten; ingesting it again"
        )))
        .stderr(predicate::str::contains("never ingested").not());
    assert_eq!(claude_calls(&fx, "Ingest source"), calls + 1);
    assert!(fake_page(&fx).contains(&format!("[src:{id}]")));
    assert_eq!(decay_of(&fx, "fake-page"), (1.0, 0, 0));
    fx.assert_clean();
}

#[test]
fn a_decay_setting_out_of_range_fails_with_exit_code_2() {
    let fx = Fixture::new();
    let path = fx.kb().join("akashic.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    for (setting, problem) in [
        ("cycle = 0", "`cycle` in [decay] must be a whole number of 1 or more, not 0"),
        ("rate = 1.5", "`rate` in [decay] must be above 0 and at most 1, not 1.5"),
        ("threshold = 1.0", "`threshold` in [decay] must be above 0 and below 1, not 1"),
        ("halflife = 3", "unknown field `halflife`"),
    ] {
        std::fs::write(&path, config.replacen("\n[decay]\n", &format!("\n[decay]\n{setting}\n"), 1))
            .unwrap();
        for command in [&["search", "fact"][..], &["forget", "--dry-run"]] {
            fx.akashic("ok")
                .args(command)
                .assert()
                .code(2)
                .stderr(predicate::str::contains(problem));
        }
    }
}

#[test]
fn each_knowledge_base_a_search_reads_counts_its_own_usage() {
    let fx = Fixture::new();
    two_knowledge_bases(&fx);

    search_for(&fx, "queue --kb alpha --kb beta").success();
    let beta = |slug: &str| {
        let out = stdout_of(
            fx.akashic("ok")
                .args(["forget", "--dry-run", "--json", "--kb", "beta"])
                .assert()
                .success(),
        );
        let summary: serde_json::Value = serde_json::from_str(&out).unwrap();
        summary["pages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|page| page["slug"] == slug)
            .unwrap()["hits"]
            .as_i64()
            .unwrap()
    };
    assert_eq!(beta("print-queue"), 1);
    assert_eq!(decay_of(&fx, "job-queue").1, 1);

    search_for(&fx, "queue --kb alpha").success();
    assert_eq!(beta("print-queue"), 1);
    assert_eq!(decay_of(&fx, "job-queue").1, 2);
}

#[test]
fn a_worktree_of_the_knowledge_base_counts_usage_in_the_database_of_the_repository() {
    let fx = Fixture::new();
    ingest_postgres_note(&fx);
    let tree = fx.dir.path().join("kb-tree");
    fx.git(&["worktree", "add", "-q", tree.to_str().unwrap()]);

    fx.akashic("ok")
        .current_dir(&tree)
        .args(["search", "fact"])
        .assert()
        .success()
        .stderr(predicate::str::contains("warning").not());
    assert_eq!(decay_of(&fx, "fake-page"), (1.0, 1, 0));
    assert!(fx.kb().join(".git/akashic/usage.sqlite").is_file());
    assert_eq!(git_in(&tree, &["status", "--porcelain"]), "");
}
