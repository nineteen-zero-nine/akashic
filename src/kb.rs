use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

pub const CONFIG_FILE: &str = "akashic.toml";
pub const SCHEMA_FILE: &str = "SCHEMA.md";
pub const GUIDE_FILE: &str = "GUIDE.md";

/// How to use the CLI, for agents that read or feed the knowledge base.
pub const GUIDE: &str = include_str!("../templates/GUIDE.md");
pub const MANIFEST_FILE: &str = "sources.json";
pub const INDEX_FILE: &str = "index.md";
pub const LOG_FILE: &str = "log.md";
pub const RAW_DIR: &str = "raw";
pub const WIKI_DIR: &str = "wiki";

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    pub claude: ClaudeConfig,
    pub decay: DecayConfig,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClaudeConfig {
    pub bin: Option<String>,
    pub model: Option<String>,
    pub max_budget_usd: Option<f64>,
}

/// How fast unused pages lose strength, from the `[decay]` table. A page's
/// strength is multiplied by `1 - rate / (1 + hits)` every `cycle` searches
/// and questions that could have found it, and the page is forgotten once its
/// strength is below `threshold`.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DecayConfig {
    /// Searches and questions per cycle.
    pub cycle: i64,
    /// How much strength a page that was never hit loses each cycle.
    pub rate: f64,
    /// The strength below which a page is forgotten.
    pub threshold: f64,
}

impl Default for DecayConfig {
    /// The defaults: a page that is never hit is forgotten after 4 cycles of
    /// 20 searches and questions.
    fn default() -> DecayConfig {
        DecayConfig {
            cycle: 20,
            rate: 0.5,
            threshold: 0.1,
        }
    }
}

impl DecayConfig {
    /// Refuse values the decay model cannot work with, saying which key to fix.
    pub fn check(&self) -> Result<()> {
        let defaults = DecayConfig::default();
        if self.cycle < 1 {
            bail!(
                "`cycle` in [decay] must be a whole number of 1 or more, not {}; it counts the \
                 searches and questions in a cycle (default {})",
                self.cycle,
                defaults.cycle
            );
        }
        // Written so that NaN fails too.
        if !(self.rate > 0.0 && self.rate <= 1.0) {
            bail!(
                "`rate` in [decay] must be above 0 and at most 1, not {}; it is how much strength \
                 an unused page loses each cycle (default {})",
                self.rate,
                defaults.rate
            );
        }
        if !(self.threshold > 0.0 && self.threshold < 1.0) {
            bail!(
                "`threshold` in [decay] must be above 0 and below 1, not {}; pages weaker than \
                 it are forgotten (default {})",
                self.threshold,
                defaults.threshold
            );
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct Kb {
    pub root: PathBuf,
    pub config: Config,
    /// What to call this knowledge base in output: its registered name when
    /// it was chosen by name, else its folder.
    pub label: String,
}

impl Kb {
    /// Locate the knowledge base: the explicit name or folder, else
    /// `$AKASHIC_KB`, else the nearest parent of the current directory
    /// holding `akashic.toml`.
    pub fn open(explicit: Option<&str>) -> Result<Kb> {
        if let Some(given) = explicit {
            return Kb::named_or_at(given);
        }
        if let Some(given) = std::env::var_os("AKASHIC_KB").filter(|v| !v.is_empty()) {
            return match given.to_str() {
                Some(given) => Kb::named_or_at(given),
                None => Kb::at(Path::new(&given)),
            };
        }
        let cwd = std::env::current_dir().context("reading the current directory")?;
        let root = cwd
            .ancestors()
            .find(|dir| dir.join(CONFIG_FILE).is_file())
            .with_context(|| {
                format!(
                    "no knowledge base found: no {CONFIG_FILE} in {} or its parents \
                     (run `akashic init`, or pass --kb)",
                    cwd.display()
                )
            })?;
        Kb::at(root)
    }

    /// A registered name wins over a folder of the same name; write `./name`
    /// to mean the folder.
    fn named_or_at(given: &str) -> Result<Kb> {
        if crate::page::is_slug(given) {
            if let Some(dir) = crate::registry::load()?.kb.get(given) {
                let mut kb = Kb::at(dir)
                    .with_context(|| format!("opening the knowledge base named `{given}`"))?;
                kb.label = given.to_string();
                return Ok(kb);
            }
            if !Path::new(given).exists() {
                bail!(
                    "no knowledge base named `{given}` (see `akashic kb list`) and no folder \
                     of that name here"
                );
            }
        }
        Kb::at(Path::new(given))
    }

    pub fn at(root: &Path) -> Result<Kb> {
        let config_path = root.join(CONFIG_FILE);
        if !config_path.is_file() {
            bail!(
                "{} is not a knowledge base (no {CONFIG_FILE})",
                root.display()
            );
        }
        let text = std::fs::read_to_string(&config_path)
            .with_context(|| format!("reading {}", config_path.display()))?;
        let config: Config =
            toml::from_str(&text).with_context(|| format!("parsing {}", config_path.display()))?;
        config
            .decay
            .check()
            .with_context(|| format!("checking {}", config_path.display()))?;
        let root = root
            .canonicalize()
            .with_context(|| format!("resolving {}", root.display()))?;
        let label = root.display().to_string();
        Ok(Kb {
            root,
            config,
            label,
        })
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// A path to `rel` that opens from where the command was run: `rel`
    /// itself inside the knowledge base folder, the full path anywhere else.
    pub fn shown_path(&self, rel: &str) -> String {
        let here = std::env::current_dir()
            .ok()
            .and_then(|dir| dir.canonicalize().ok());
        if here.as_deref() == Some(self.root.as_path()) {
            rel.to_string()
        } else {
            self.path(rel).display().to_string()
        }
    }

    /// Append a timestamped entry to `log.md`.
    pub fn append_log(&self, heading: &str, body: &str) -> Result<()> {
        use std::io::Write;
        let path = self.path(LOG_FILE);
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&path)
            .with_context(|| format!("opening {}", path.display()))?;
        write!(file, "\n## [{}] {heading}\n\n{}\n", utc_now(), body.trim_end())
            .with_context(|| format!("writing {}", path.display()))
    }

    /// The ids of the sources that `log.md` records as ingested, from its
    /// `ingest | <id>` entries. Only a successful ingest writes one.
    pub fn logged_ingests(&self) -> Result<BTreeSet<String>> {
        let path = self.path(LOG_FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            // A knowledge base without a log has recorded nothing yet.
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(err) => {
                return Err(err).with_context(|| format!("reading {}", path.display()));
            }
        };
        Ok(ingests_in_log(&text))
    }
}

/// The source ids of the `## [<timestamp>] ingest | <id>` headings in a log.
fn ingests_in_log(log: &str) -> BTreeSet<String> {
    log.lines()
        .filter_map(|line| line.strip_prefix("## ["))
        .filter_map(|rest| rest.split_once("] "))
        .filter_map(|(_, heading)| heading.strip_prefix("ingest | "))
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect()
}

/// Current time as an ISO 8601 UTC timestamp, e.g. `2026-11-26T21:40:00Z`.
pub fn utc_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    format_utc(secs)
}

fn format_utc(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Days since 1970-01-01 to a (year, month, day) in the Gregorian calendar.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decay_settings_default_and_reject_values_out_of_range() {
        let config: Config = toml::from_str("version = 1\n").unwrap();
        assert_eq!(config.decay.cycle, 20);
        assert_eq!(config.decay.rate, 0.5);
        assert_eq!(config.decay.threshold, 0.1);
        config.decay.check().unwrap();

        let config: Config = toml::from_str("[decay]\ncycle = 1\nrate = 1\n").unwrap();
        assert_eq!((config.decay.cycle, config.decay.rate, config.decay.threshold), (1, 1.0, 0.1));
        config.decay.check().unwrap();

        for (table, key) in [
            ("cycle = 0", "`cycle`"),
            ("cycle = -3", "`cycle`"),
            ("rate = 0", "`rate`"),
            ("rate = 1.5", "`rate`"),
            ("rate = nan", "`rate`"),
            ("threshold = 0", "`threshold`"),
            ("threshold = 1", "`threshold`"),
            ("threshold = -0.1", "`threshold`"),
        ] {
            let config: Config = toml::from_str(&format!("[decay]\n{table}\n")).unwrap();
            let err = config.decay.check().unwrap_err().to_string();
            assert!(err.starts_with(key), "{table}: {err}");
        }
        assert!(toml::from_str::<Config>("[decay]\ncycles = 3\n").is_err());
    }

    #[test]
    fn the_log_tells_which_sources_were_ingested() {
        let log = "# Log\n\n## [2026-01-01T00:00:00Z] init\n\n\
                   ## [2026-01-02T00:00:00Z] ingest | notes-1a2b3c4d\n\nAdded.\n\n\
                   ## [2026-01-03T00:00:00Z] tag | other-5e6f7a8b\n\n\
                   ingest | not-a-heading\n\
                   ## [2026-01-04T00:00:00Z] forget | 1 page(s)\n";
        assert_eq!(
            ingests_in_log(log).into_iter().collect::<Vec<_>>(),
            ["notes-1a2b3c4d"]
        );
    }

    #[test]
    fn formats_known_timestamps() {
        assert_eq!(format_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(format_utc(1_795_815_605), "2026-11-27T21:40:05Z");
    }
}
