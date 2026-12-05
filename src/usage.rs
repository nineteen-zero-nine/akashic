//! Page usage: how often searches, questions and ingests hit each page, and
//! how many searches and questions could have found it. It is kept per copy
//! of a knowledge base, in `.git/akashic/usage.sqlite`, where git never
//! tracks it: reads leave the tree clean, and undoing an operation with
//! `git reset` and `git clean` leaves the counts alone.
//!
//! A page's strength is worked out from its counts whenever it is needed,
//! so nothing has to rewrite every page at each cycle.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};

use crate::git;
use crate::kb::{DecayConfig, Kb};

/// The folder inside the git directory that holds akashic's own files.
const DIR: &str = "akashic";
const FILE: &str = "usage.sqlite";

/// The layout of the database, kept in `PRAGMA user_version`.
const SCHEMA_VERSION: i64 = 1;

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS pages (
  slug     TEXT PRIMARY KEY,
  hits     INTEGER NOT NULL DEFAULT 0, -- lifetime hits
  events   INTEGER NOT NULL DEFAULT 0, -- events whose scope held the page, since it first appeared
  last_hit INTEGER NOT NULL DEFAULT 0  -- the value of `events` at the last hit, or when it first appeared
);";

/// How long to wait for another akashic command that is writing the
/// database, such as a search in a parallel session.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// What the database knows of one page. A page it has no row for counts as
/// all zeros: strength 1.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Record {
    /// Lifetime hits.
    pub hits: i64,
    /// Searches and questions whose scope held the page since it first appeared.
    pub events: i64,
    /// The value of `events` at the last hit, or when the page first appeared.
    pub last_hit: i64,
}

impl Record {
    /// Whole cycles of `decay.cycle` events since the last hit.
    pub fn cycles(&self, decay: &DecayConfig) -> i64 {
        (self.events - self.last_hit).max(0) / decay.cycle
    }

    /// Strength between 0 and 1: `(1 - rate / (1 + hits)) ^ cycles`. The more
    /// hits a page has had, the slower it decays.
    pub fn strength(&self, decay: &DecayConfig) -> f64 {
        let base = 1.0 - decay.rate / (1.0 + self.hits.max(0) as f64);
        let cycles = i32::try_from(self.cycles(decay)).unwrap_or(i32::MAX);
        base.powi(cycles)
    }
}

/// Where the usage database of `kb` lives: `akashic/usage.sqlite` in the git
/// directory that every worktree of the repository shares.
fn path_of(kb: &Kb) -> Result<PathBuf> {
    let dot_git = kb.root.join(".git");
    let git_dir = if dot_git.is_dir() {
        dot_git
    } else if dot_git.exists() {
        // A worktree or a submodule: `.git` is a file pointing elsewhere.
        let out = git::run(&kb.root, &["rev-parse", "--git-common-dir"])?;
        kb.root.join(out.trim())
    } else {
        bail!(
            "{} is not its own git repository; akashic keeps page usage in its .git folder",
            kb.root.display()
        );
    };
    Ok(git_dir.join(DIR).join(FILE))
}

/// Wait for other writers instead of failing at once.
fn configure(conn: &Connection, path: &Path) -> Result<()> {
    conn.busy_timeout(BUSY_TIMEOUT)
        .with_context(|| format!("configuring {}", path.display()))
}

/// The schema version of an open database, refusing one written by a newer
/// akashic whose layout this one does not know.
fn schema_version(conn: &Connection, path: &Path) -> Result<i64> {
    let version: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .with_context(|| format!("reading {}", path.display()))?;
    if version > SCHEMA_VERSION {
        bail!(
            "{} was written by a newer akashic (schema {version}); update akashic",
            path.display()
        );
    }
    Ok(version)
}

/// The usage database of one knowledge base, open for writing.
pub struct Usage {
    conn: Connection,
    path: PathBuf,
}

impl Usage {
    /// Open the database of `kb`, creating it on first use.
    pub fn open(kb: &Kb) -> Result<Usage> {
        let path = path_of(kb)?;
        let dir = path.parent().expect("the database path has a folder");
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        let mut conn =
            Connection::open(&path).with_context(|| format!("opening {}", path.display()))?;
        configure(&conn, &path)?;
        if schema_version(&conn, &path)? < SCHEMA_VERSION {
            // Several commands may create it at once; the transaction makes
            // one of them do it and the others wait.
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .with_context(|| format!("creating {}", path.display()))?;
            tx.execute_batch(SCHEMA)
                .and_then(|()| tx.pragma_update(None, "user_version", SCHEMA_VERSION))
                .and_then(|()| tx.commit())
                .with_context(|| format!("creating {}", path.display()))?;
        }
        Ok(Usage { conn, path })
    }

    /// Record one search or question. Every page of `scope` gains an event,
    /// and every page of `hits` a hit, at that event.
    pub fn record_event(&mut self, scope: &[String], hits: &[String]) -> Result<()> {
        // IMMEDIATE takes the write lock at once, so two commands counting at
        // the same time queue up instead of one of them failing.
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .with_context(|| format!("writing {}", self.path.display()))?;
        {
            let mut insert = tx.prepare("INSERT OR IGNORE INTO pages (slug) VALUES (?1)")?;
            let mut count = tx.prepare("UPDATE pages SET events = events + 1 WHERE slug = ?1")?;
            for slug in scope {
                insert.execute(params![slug])?;
                count.execute(params![slug])?;
            }
            let mut hit = tx.prepare(
                "INSERT INTO pages (slug, hits) VALUES (?1, 1)
                 ON CONFLICT (slug) DO UPDATE SET hits = hits + 1, last_hit = events",
            )?;
            for slug in hits {
                hit.execute(params![slug])?;
            }
        }
        tx.commit()
            .with_context(|| format!("writing {}", self.path.display()))
    }

    /// Record what an ingest did: each page of `updated` gains a hit, without
    /// an event, and each page of `created` starts afresh, as a new page.
    pub fn record_ingest(&mut self, updated: &[String], created: &[String]) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .with_context(|| format!("writing {}", self.path.display()))?;
        {
            let mut hit = tx.prepare(
                "INSERT INTO pages (slug, hits) VALUES (?1, 1)
                 ON CONFLICT (slug) DO UPDATE SET hits = hits + 1, last_hit = events",
            )?;
            for slug in updated {
                hit.execute(params![slug])?;
            }
            // A row left by an older page of the same name must not age the new one.
            let mut reset = tx.prepare("DELETE FROM pages WHERE slug = ?1")?;
            for slug in created {
                reset.execute(params![slug])?;
            }
        }
        tx.commit()
            .with_context(|| format!("writing {}", self.path.display()))
    }

    /// Delete the rows of every page not in `keep`: the forgotten pages, and
    /// any page whose file is gone.
    pub fn retain(&mut self, keep: &[String]) -> Result<()> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .with_context(|| format!("writing {}", self.path.display()))?;
        let stored: Vec<String> = {
            let mut select = tx.prepare("SELECT slug FROM pages")?;
            select
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?
        };
        {
            let mut delete = tx.prepare("DELETE FROM pages WHERE slug = ?1")?;
            for slug in stored.iter().filter(|slug| !keep.contains(slug)) {
                delete.execute(params![slug])?;
            }
        }
        tx.commit()
            .with_context(|| format!("writing {}", self.path.display()))
    }
}

/// Record a search or question on `kb`, as `Usage::record_event` does. A
/// failure is only a warning: counting must never break a read.
pub fn record_event(kb: &Kb, scope: &[String], hits: &[String]) {
    if scope.is_empty() && hits.is_empty() {
        return;
    }
    if let Err(err) = Usage::open(kb).and_then(|mut usage| usage.record_event(scope, hits)) {
        eprintln!("warning: could not record page usage: {err:#}");
    }
}

/// What the database of `kb` knows, by slug, without creating or changing
/// anything. A database that does not exist yet knows nothing.
pub fn records(kb: &Kb) -> Result<BTreeMap<String, Record>> {
    let path = path_of(kb)?;
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let conn = Connection::open_with_flags(
        &path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .with_context(|| format!("opening {}", path.display()))?;
    configure(&conn, &path)?;
    if schema_version(&conn, &path)? < SCHEMA_VERSION {
        return Ok(BTreeMap::new());
    }
    let read = || -> rusqlite::Result<BTreeMap<String, Record>> {
        let mut select = conn.prepare("SELECT slug, hits, events, last_hit FROM pages")?;
        select
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    Record {
                        hits: row.get(1)?,
                        events: row.get(2)?,
                        last_hit: row.get(3)?,
                    },
                ))
            })?
            .collect()
    };
    read().with_context(|| format!("reading {}", path.display()))
}

#[cfg(test)]
mod tests {
    use rusqlite::OptionalExtension;

    use super::*;

    /// The row of one page, read straight from the database.
    fn record_of(conn: &Connection, slug: &str) -> rusqlite::Result<Option<Record>> {
        conn.query_row(
            "SELECT hits, events, last_hit FROM pages WHERE slug = ?1",
            params![slug],
            |row| {
                Ok(Record {
                    hits: row.get(0)?,
                    events: row.get(1)?,
                    last_hit: row.get(2)?,
                })
            },
        )
        .optional()
    }

    fn decay() -> DecayConfig {
        DecayConfig::default()
    }

    fn record(hits: i64, since_hit: i64) -> Record {
        Record {
            hits,
            events: 100 + since_hit,
            last_hit: 100,
        }
    }

    #[test]
    fn a_page_without_a_row_or_a_recent_cycle_is_at_full_strength() {
        assert_eq!(Record::default().strength(&decay()), 1.0);
        // 19 events are not yet a cycle of 20.
        assert_eq!(record(0, 19).cycles(&decay()), 0);
        assert_eq!(record(0, 19).strength(&decay()), 1.0);
    }

    #[test]
    fn a_page_never_hit_is_forgotten_after_four_cycles() {
        let d = decay();
        assert_eq!(record(0, 20).strength(&d), 0.5);
        assert_eq!(record(0, 79).strength(&d), 0.125);
        assert!(record(0, 79).strength(&d) >= d.threshold);
        assert_eq!(record(0, 80).cycles(&d), 4);
        assert_eq!(record(0, 80).strength(&d), 0.0625);
        assert!(record(0, 80).strength(&d) < d.threshold);
    }

    #[test]
    fn hits_slow_the_decay_down() {
        let d = decay();
        // 1 - 0.5 / 10 = 0.95 per cycle.
        let kept = record(9, 44 * 20).strength(&d);
        let gone = record(9, 45 * 20).strength(&d);
        assert!((kept - 0.95f64.powi(44)).abs() < 1e-12, "{kept}");
        assert!(kept >= d.threshold && gone < d.threshold, "{kept} {gone}");
        assert!(record(1, 40).strength(&d) > record(0, 40).strength(&d));
    }

    #[test]
    fn rate_and_cycle_come_from_the_settings() {
        let d = DecayConfig {
            cycle: 1,
            rate: 1.0,
            threshold: 0.1,
        };
        assert_eq!(record(0, 0).strength(&d), 1.0);
        assert_eq!(record(0, 1).strength(&d), 0.0);
        assert_eq!(record(1, 2).strength(&d), 0.25);
    }

    /// A knowledge base folder with a `.git` folder, which is all the
    /// database needs.
    fn scratch_kb() -> (tempfile::TempDir, Kb) {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join("akashic.toml"), "version = 1\n").unwrap();
        let kb = Kb::at(dir.path()).unwrap();
        (dir, kb)
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn events_hits_and_ingests_update_the_rows() {
        let (_dir, kb) = scratch_kb();
        assert!(records(&kb).unwrap().is_empty(), "nothing before first use");
        assert!(!kb.root.join(".git/akashic").exists(), "reading creates nothing");

        let mut usage = Usage::open(&kb).unwrap();
        usage.record_event(&strings(&["a", "b"]), &strings(&["a"])).unwrap();
        usage.record_event(&strings(&["a", "b"]), &[]).unwrap();
        usage.record_event(&strings(&["b", "c"]), &strings(&["c"])).unwrap();
        let rows = records(&kb).unwrap();
        assert_eq!(rows["a"], Record { hits: 1, events: 2, last_hit: 1 });
        assert_eq!(rows["b"], Record { hits: 0, events: 3, last_hit: 0 });
        assert_eq!(rows["c"], Record { hits: 1, events: 1, last_hit: 1 });

        usage.record_ingest(&strings(&["b", "new-elsewhere"]), &strings(&["c"])).unwrap();
        let rows = records(&kb).unwrap();
        assert_eq!(rows["b"], Record { hits: 1, events: 3, last_hit: 3 });
        assert_eq!(rows["new-elsewhere"], Record { hits: 1, events: 0, last_hit: 0 });
        assert!(!rows.contains_key("c"), "a created page starts afresh");

        usage.retain(&strings(&["a"])).unwrap();
        assert_eq!(records(&kb).unwrap().keys().collect::<Vec<_>>(), ["a"]);
        assert_eq!(
            record_of(&usage.conn, "a").unwrap(),
            Some(Record { hits: 1, events: 2, last_hit: 1 })
        );
        assert_eq!(record_of(&usage.conn, "b").unwrap(), None);
    }

    #[test]
    fn a_database_from_a_newer_akashic_is_refused() {
        let (_dir, kb) = scratch_kb();
        drop(Usage::open(&kb).unwrap());
        let path = path_of(&kb).unwrap();
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        let err = format!("{:#}", records(&kb).unwrap_err());
        assert!(err.contains("newer akashic"), "{err}");
        assert!(Usage::open(&kb).is_err());
    }
}
