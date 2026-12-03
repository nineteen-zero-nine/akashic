use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::kb::{self, Kb};

const MAX_FETCH_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    /// Where the source came from: an absolute path, a URL, or `stdin`.
    pub origin: String,
    /// `file`, `url` or `text`.
    pub kind: String,
    /// The captured bytes, relative to the knowledge base root.
    pub file: String,
    pub sha256: String,
    /// A plain-text rendering for sources that are hard to read as captured.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub added: String,
    /// Labels that select part of the knowledge base, sorted, each once. The
    /// pages that list this source carry them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl Source {
    /// The file an agent should read.
    pub fn reading_path(&self) -> &str {
        self.text.as_deref().unwrap_or(&self.file)
    }

    /// Give the source those of `tags` it does not carry yet. Returns them,
    /// sorted, each once.
    pub fn add_tags(&mut self, tags: &[String]) -> Vec<String> {
        let new: BTreeSet<&String> = tags.iter().filter(|tag| !self.tags.contains(tag)).collect();
        let new: Vec<String> = new.into_iter().cloned().collect();
        self.tags.extend(new.iter().cloned());
        self.tags.sort();
        self.tags.dedup();
        new
    }

    /// Take `tags` off the source. Returns whether it carried any of them.
    pub fn remove_tags(&mut self, tags: &[String]) -> bool {
        let before = self.tags.len();
        self.tags.retain(|tag| !tags.contains(tag));
        self.tags.len() != before
    }
}

pub enum Captured {
    New(Source),
    /// Captured earlier. `tagged` lists the tags this capture added to it.
    Existing {
        source: Source,
        tagged: Vec<String>,
    },
}

pub fn load_manifest(kb: &Kb) -> Result<Vec<Source>> {
    let path = kb.path(kb::MANIFEST_FILE);
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))
}

/// The manifest as it is written to `sources.json`.
pub fn render_manifest(sources: &[Source]) -> Result<String> {
    let mut text = serde_json::to_string_pretty(sources)?;
    text.push('\n');
    Ok(text)
}

pub fn save_manifest(kb: &Kb, sources: &[Source]) -> Result<()> {
    let path = kb.path(kb::MANIFEST_FILE);
    let text = render_manifest(sources)?;
    std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Copy a source into `raw/` and record it in the manifest. `input` is a file
/// path, an http(s) URL, or `-` for stdin. Content already captured is returned
/// as `Existing`, and only `tags` it does not carry yet are written.
pub fn capture(kb: &Kb, input: &str, title: Option<&str>, tags: &[String]) -> Result<Captured> {
    let (bytes, kind, origin, name, ext) = read_input(input)?;
    if bytes.is_empty() {
        bail!("source {input} is empty");
    }

    let sha256 = sha256_hex(&bytes);
    let mut sources = load_manifest(kb)?;
    if let Some(existing) = sources.iter_mut().find(|s| s.sha256 == sha256) {
        let tagged = existing.add_tags(tags);
        let source = existing.clone();
        if !tagged.is_empty() {
            save_manifest(kb, &sources)?;
        }
        return Ok(Captured::Existing { source, tagged });
    }

    let id = format!("{}-{}", slugify(title.unwrap_or(&name)), &sha256[..8]);
    let file = format!("{}/{id}.{ext}", kb::RAW_DIR);
    std::fs::write(kb.path(&file), &bytes).with_context(|| format!("writing {file}"))?;

    let text = if matches!(ext.as_str(), "html" | "htm") {
        let rendered = html2text::from_read(bytes.as_slice(), 100)
            .with_context(|| format!("rendering {file} as text"))?;
        let text_file = format!("{}/{id}.txt", kb::RAW_DIR);
        std::fs::write(kb.path(&text_file), rendered)
            .with_context(|| format!("writing {text_file}"))?;
        Some(text_file)
    } else {
        None
    };

    let mut source = Source {
        id,
        origin,
        kind: kind.to_string(),
        file,
        sha256,
        text,
        added: kb::utc_now(),
        tags: Vec::new(),
    };
    source.add_tags(tags);
    sources.push(source.clone());
    save_manifest(kb, &sources)?;
    Ok(Captured::New(source))
}

/// Returns (bytes, kind, origin, name to build the id from, file extension).
fn read_input(input: &str) -> Result<(Vec<u8>, &'static str, String, String, String)> {
    if input == "-" {
        let mut bytes = Vec::new();
        std::io::stdin()
            .read_to_end(&mut bytes)
            .context("reading stdin")?;
        return Ok((bytes, "text", "stdin".into(), "note".into(), "md".into()));
    }

    if input.starts_with("http://") || input.starts_with("https://") {
        let (bytes, content_type) = fetch(input)?;
        let without_query = input.split(['?', '#']).next().unwrap_or(input);
        let name = without_query
            .split_once("://")
            .map_or(without_query, |(_, rest)| rest)
            .to_string();
        let ext = content_type
            .as_deref()
            .and_then(ext_for_content_type)
            .map(str::to_string)
            .or_else(|| extension_of(without_query.rsplit('/').next().unwrap_or("")))
            .unwrap_or_else(|| "bin".into());
        return Ok((bytes, "url", input.to_string(), name, ext));
    }

    let path = Path::new(input);
    if path.is_dir() {
        bail!("{input} is a directory; ingest its files one at a time");
    }
    let bytes = std::fs::read(path).with_context(|| format!("reading {input}"))?;
    let origin = path
        .canonicalize()
        .with_context(|| format!("resolving {input}"))?
        .display()
        .to_string();
    let name = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "source".into());
    let ext = path
        .file_name()
        .and_then(|n| extension_of(&n.to_string_lossy()))
        .unwrap_or_else(|| "bin".into());
    Ok((bytes, "file", origin, name, ext))
}

fn fetch(url: &str) -> Result<(Vec<u8>, Option<String>)> {
    let mut response = ureq::get(url)
        .call()
        .with_context(|| format!("fetching {url}"))?;
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(str::to_ascii_lowercase);
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_FETCH_BYTES)
        .read_to_vec()
        .with_context(|| format!("reading the response from {url}"))?;
    Ok((bytes, content_type))
}

fn ext_for_content_type(content_type: &str) -> Option<&'static str> {
    let mime = content_type.split(';').next().unwrap_or("").trim();
    Some(match mime {
        "text/html" | "application/xhtml+xml" => "html",
        "text/markdown" => "md",
        "text/plain" => "txt",
        "text/csv" => "csv",
        "application/json" => "json",
        "application/pdf" => "pdf",
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => return None,
    })
}

/// A short alphanumeric extension from a file name, lowercased.
fn extension_of(file_name: &str) -> Option<String> {
    let (stem, ext) = file_name.rsplit_once('.')?;
    let plausible =
        !stem.is_empty() && (1..=8).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric());
    plausible.then(|| ext.to_ascii_lowercase())
}

/// Lowercase letters, digits and single hyphens, at most 48 characters.
pub fn slugify(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= 48 {
            break;
        }
    }
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "source".into()
    } else {
        slug.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_normalises_names() {
        assert_eq!(slugify("My Notes (v2).final"), "my-notes-v2-final");
        assert_eq!(slugify("example.com/a/b/"), "example-com-a-b");
        assert_eq!(slugify("***"), "source");
        assert!(slugify(&"x".repeat(200)).len() <= 48);
    }

    #[test]
    fn extension_of_accepts_only_plausible_extensions() {
        assert_eq!(extension_of("paper.PDF").as_deref(), Some("pdf"));
        assert_eq!(extension_of("archive.tar.gz").as_deref(), Some("gz"));
        assert_eq!(extension_of("README"), None);
        assert_eq!(extension_of(".gitignore"), None);
        assert_eq!(extension_of("weird.na me"), None);
    }

    #[test]
    fn content_type_ignores_parameters() {
        assert_eq!(ext_for_content_type("text/html; charset=utf-8"), Some("html"));
        assert_eq!(ext_for_content_type("application/octet-stream"), None);
    }
}
