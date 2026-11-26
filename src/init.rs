use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::git;
use crate::kb::{self, Kb};
use crate::lint;

const SCHEMA_TEMPLATE: &str = include_str!("../templates/SCHEMA.md");
const CONFIG_TEMPLATE: &str = include_str!("../templates/akashic.toml");

/// Create a knowledge base in `dir`, which must be empty or not exist yet.
pub fn run(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    for entry in std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let name = entry?.file_name();
        if name != ".git" {
            bail!(
                "{} is not empty (found {}); choose an empty folder for the knowledge base",
                dir.display(),
                name.to_string_lossy()
            );
        }
    }

    let write = |rel: &str, content: &str| {
        let path = dir.join(rel);
        std::fs::write(&path, content).with_context(|| format!("writing {}", path.display()))
    };
    for sub in [kb::RAW_DIR, kb::WIKI_DIR] {
        std::fs::create_dir(dir.join(sub)).with_context(|| format!("creating {sub}/"))?;
        write(&format!("{sub}/.gitkeep"), "")?;
    }
    write(kb::CONFIG_FILE, CONFIG_TEMPLATE)?;
    write(kb::SCHEMA_FILE, SCHEMA_TEMPLATE)?;
    write(kb::GUIDE_FILE, kb::GUIDE)?;
    write(kb::MANIFEST_FILE, "[]\n")?;
    write(kb::INDEX_FILE, &lint::render_index(&[]))?;
    write(
        kb::LOG_FILE,
        &format!(
            "# Log\n\nAppended by akashic, one entry per operation. Do not edit.\n\n## [{}] init\n",
            kb::utc_now()
        ),
    )?;

    let kb = Kb::at(dir)?;
    if !kb.root.join(".git").exists() {
        git::run(&kb.root, &["init", "-q"])?;
    }
    git::commit_all(&kb.root, "akashic: init knowledge base")?;

    println!("created knowledge base at {}", kb.root.display());
    Ok(())
}
