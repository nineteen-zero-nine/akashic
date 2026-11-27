//! The user's own akashic configuration: names for knowledge bases, so that
//! `--kb work` works from any folder, and where their repositories go.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::kb::Kb;
use crate::page;

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Registry {
    /// Where `akashic init` creates the repository of a new knowledge base.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub github: Option<GitHub>,
    /// Name to folder.
    pub kb: BTreeMap<String, PathBuf>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GitHub {
    /// The organization or user that owns the repositories.
    pub owner: String,
    /// Put before the knowledge base's name to make the repository name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prefix: String,
}

/// `$AKASHIC_CONFIG`, else `$XDG_CONFIG_HOME/akashic/config.toml`, else
/// `~/.config/akashic/config.toml`.
pub fn config_path() -> Result<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    if let Some(path) = var("AKASHIC_CONFIG") {
        return Ok(PathBuf::from(path));
    }
    let base = match var("XDG_CONFIG_HOME") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(var("HOME").context(
            "cannot find the akashic configuration: neither AKASHIC_CONFIG nor HOME is set",
        )?)
        .join(".config"),
    };
    Ok(base.join("akashic").join("config.toml"))
}

pub fn load() -> Result<Registry> {
    let path = config_path()?;
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Registry::default()),
        Err(err) => return Err(err).with_context(|| format!("reading {}", path.display())),
    };
    toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

impl Registry {
    fn save(&self) -> Result<()> {
        let path = config_path()?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let text = toml::to_string(self).context("writing the akashic configuration")?;
        std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))
    }
}

/// Fail unless `name` is well formed and not in use.
pub fn check_free(name: &str) -> Result<()> {
    check_name(name)?;
    if let Some(dir) = load()?.kb.get(name) {
        bail!(
            "`{name}` is already the name of {}; remove it first with `akashic kb remove {name}`",
            dir.display()
        );
    }
    Ok(())
}

/// Give the knowledge base at `root` a name. Returns false if it already had it.
pub fn add(name: &str, root: &Path) -> Result<bool> {
    check_name(name)?;
    let mut registry = load()?;
    match registry.kb.get(name) {
        Some(dir) if dir == root => return Ok(false),
        Some(dir) => bail!(
            "`{name}` is already the name of {}; remove it first with `akashic kb remove {name}`",
            dir.display()
        ),
        None => {}
    }
    registry.kb.insert(name.to_string(), root.to_path_buf());
    registry.save()?;
    Ok(true)
}

/// Forget a name and return the folder it pointed to. The folder is not touched.
pub fn remove(name: &str) -> Result<PathBuf> {
    let mut registry = load()?;
    let dir = registry
        .kb
        .remove(name)
        .with_context(|| format!("no knowledge base named `{name}` (see `akashic kb list`)"))?;
    registry.save()?;
    Ok(dir)
}

/// Open every named knowledge base. One that cannot be opened is reported on
/// stderr and left out, so that a stale name does not block the others.
pub fn open_all() -> Result<Vec<Kb>> {
    let registry = load()?;
    if registry.kb.is_empty() {
        bail!("no knowledge bases are named yet; add one with `akashic kb add <name> [folder]`");
    }
    let mut kbs = Vec::new();
    for (name, dir) in &registry.kb {
        match Kb::at(dir) {
            Ok(mut kb) => {
                kb.label = name.clone();
                kbs.push(kb);
            }
            Err(err) => eprintln!("warning: skipping `{name}`: {err:#}"),
        }
    }
    if kbs.is_empty() {
        bail!("none of the named knowledge bases could be opened (see `akashic kb list`)");
    }
    Ok(kbs)
}

fn check_name(name: &str) -> Result<()> {
    if !page::is_slug(name) {
        bail!("`{name}` is not a usable name: use lowercase letters, digits and hyphens only");
    }
    Ok(())
}
