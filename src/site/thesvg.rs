//! Fallback-иконки из theSVG (`https://thesvg.org`, `glincker/thesvg`).
//!
//! Включается `--thesvg` / `[icons].thesvg = true`. Скачивает манифест и
//! `default`-вариант SVG, кэширует их по `ref`, чтобы повторные сборки были
//! детерминированными и могли идти без сети.

use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::config::Config;
use super::http;
use super::output::write_atomic;

pub const DEFAULT_REF: &str = "thesvg@4.1.2";
pub const DEFAULT_BASE: &str = "https://raw.githubusercontent.com/glincker/thesvg";
const MAX_SVG_BYTES: usize = 256 * 1024;

#[derive(Debug, Deserialize)]
pub(crate) struct Entry {
    #[serde(default)]
    slug: String,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    variants: BTreeMap<String, String>,
}

pub struct Resolver {
    entries: Vec<Entry>,
    by_key: BTreeMap<String, usize>,
}

impl Resolver {
    pub fn from_json(bytes: &[u8]) -> Result<Self> {
        let entries: Vec<Entry> =
            serde_json::from_slice(bytes).context("parsing theSVG manifest")?;
        let mut by_key = BTreeMap::new();
        for (index, entry) in entries.iter().enumerate() {
            let slug = normalize(&entry.slug);
            if !slug.is_empty() {
                by_key.entry(slug).or_insert(index);
            }
            for alias in &entry.aliases {
                let key = normalize(alias);
                if !key.is_empty() {
                    by_key.entry(key).or_insert(index);
                }
            }
        }
        Ok(Self { entries, by_key })
    }

    fn resolve(&self, package: &str) -> Option<&Entry> {
        for candidate in candidates(package) {
            if let Some(&index) = self.by_key.get(&candidate) {
                return Some(&self.entries[index]);
            }
        }
        None
    }
}

impl Entry {
    /// Путь вида `/icons/<slug>/default.svg` из манифеста.
    pub fn svg_path(&self) -> Option<&str> {
        self.variants
            .get("default")
            .or_else(|| self.variants.get("color"))
            .or_else(|| self.variants.get("mono"))
            .or_else(|| self.variants.values().next())
            .map(String::as_str)
    }
}

fn normalize(value: &str) -> String {
    value.trim().to_ascii_lowercase().replace('_', "-")
}

const SUFFIXES: &[&str] = &[
    "-desktop", "-cli", "-dev", "-minimal", "-carrier", "-libvirt", "-gui", "-app", "-badge",
    "-server", "-client", "-bin",
];

const ALIASES: &[(&str, &str)] = &[
    ("docker-compose", "docker"),
    ("kubectl", "kubernetes"),
    ("megasync", "mega"),
    ("android-emulator", "android"),
    ("fdroid-carrier", "f-droid"),
    ("fdroid", "f-droid"),
    ("opentofu-libvirt", "opentofu"),
    ("vc", "vscodium"),
    ("vlc", "vlc-media-player"),
    ("vlc-minimal", "vlc-media-player"),
];

fn candidates(package: &str) -> Vec<String> {
    let base = normalize(package);
    let mut out = Vec::new();
    let mut push = |value: String| {
        if !value.is_empty() && !out.contains(&value) {
            out.push(value);
        }
    };
    push(base.clone());
    for (from, to) in ALIASES {
        if base == *from {
            push((*to).to_string());
        }
    }
    // Strip suffixes iteratively: `opencode-desktop` → `opencode`.
    let mut current = base.clone();
    loop {
        let mut stripped = false;
        for suffix in SUFFIXES {
            if let Some(rest) = current.strip_suffix(suffix) {
                if !rest.is_empty() {
                    current = rest.to_string();
                    push(current.clone());
                    stripped = true;
                    break;
                }
            }
        }
        if !stripped {
            break;
        }
    }
    // `docker-compose` → `docker`: first hyphenated segment as a last resort.
    if let Some((head, _)) = current.split_once('-') {
        push(head.to_string());
    }
    out
}

fn cache_root(cfg: &Config) -> PathBuf {
    cfg.icons_cache.clone()
}

fn cache_tag(ref_: &str) -> String {
    ref_.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn manifest_cache_path(cfg: &Config) -> PathBuf {
    cache_root(cfg).join(format!("manifest-{}.json", cache_tag(&cfg.thesvg_ref)))
}

fn icon_cache_path(cfg: &Config, slug: &str) -> PathBuf {
    cache_root(cfg)
        .join(cache_tag(&cfg.thesvg_ref))
        .join(format!("{}.svg", cache_tag(slug)))
}

/// Загрузить манифест (кэш → сеть). `None` — недоступен, используем placeholder.
pub fn load_resolver(cfg: &Config) -> Option<Resolver> {
    let path = manifest_cache_path(cfg);
    if let Ok(bytes) = std::fs::read(&path) {
        if let Ok(resolver) = Resolver::from_json(&bytes) {
            return Some(resolver);
        }
    }
    let url = format!(
        "{}/{}/src/data/icons.json",
        cfg.thesvg_base.trim_end_matches('/'),
        cfg.thesvg_ref
    );
    match http::get(&url) {
        Ok(Some(bytes)) => {
            if let Ok(resolver) = Resolver::from_json(&bytes) {
                let _ = write_atomic(&path, &bytes);
                Some(resolver)
            } else {
                eprintln!("warning: thesvg manifest has unexpected shape; icons disabled");
                None
            }
        }
        Ok(None) => {
            eprintln!("warning: thesvg manifest not found at {url}; icons disabled");
            None
        }
        Err(e) => {
            eprintln!("warning: thesvg manifest download failed ({e:#}); icons disabled");
            None
        }
    }
}

/// Получить валидный SVG для пакета: кэш → сеть. `None` — нет иконки.
pub fn icon_for(cfg: &Config, resolver: &Resolver, package: &str) -> Result<Option<Vec<u8>>> {
    let Some(entry) = resolver.resolve(package) else {
        return Ok(None);
    };
    let Some(rel) = entry.svg_path() else {
        return Ok(None);
    };
    let cache_path = icon_cache_path(cfg, &entry.slug);
    if let Ok(bytes) = std::fs::read(&cache_path) {
        if valid_svg(&bytes) {
            return Ok(Some(bytes));
        }
    }
    let url = format!(
        "{}/{}/public{}",
        cfg.thesvg_base.trim_end_matches('/'),
        cfg.thesvg_ref,
        rel
    );
    match http::get(&url)? {
        Some(bytes) if valid_svg(&bytes) => {
            let _ = write_atomic(&cache_path, &bytes);
            Ok(Some(bytes))
        }
        Some(_) => {
            eprintln!("warning: thesvg icon rejected (invalid SVG): {url}");
            Ok(None)
        }
        None => Ok(None),
    }
}

pub fn valid_svg(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > MAX_SVG_BYTES {
        return false;
    }
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let lower = text.to_ascii_lowercase();
    lower.contains("<svg") && lower.contains("</svg>") && !lower.contains("<script")
}

pub fn write_attribution(cfg: &Config, out: &Path) -> Result<()> {
    let text = format!(
        "Some icons are provided by theSVG (https://thesvg.org).\n\
         Source: https://github.com/glincker/thesvg (ref: {}).\n\
         Code is MIT-licensed; brand logos remain the property of their owners.\n",
        cfg.thesvg_ref
    );
    write_atomic(&out.join("assets/icons/ATTRIBUTION.txt"), text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolver() -> Resolver {
        Resolver::from_json(
            br#"[
              {"slug":"vscodium","aliases":[],"variants":{"default":"/icons/vscodium/default.svg"}},
              {"slug":"docker","aliases":["docker-compose"],"variants":{"color":"/icons/docker/color.svg"}},
              {"slug":"kubernetes","aliases":["kubectl"],"variants":{"default":"/icons/kubernetes/default.svg"}}
            ]"#,
        )
        .unwrap()
    }

    #[test]
    fn resolves_slug_alias_and_suffixes() {
        let r = resolver();
        assert_eq!(r.resolve("vscodium").unwrap().slug, "vscodium");
        assert_eq!(r.resolve("vscodium-dev").unwrap().slug, "vscodium");
        assert_eq!(r.resolve("docker-compose").unwrap().slug, "docker");
        assert_eq!(r.resolve("kubectl").unwrap().slug, "kubernetes");
        assert!(r.resolve("opencode-desktop").is_none());
        assert_eq!(
            resolver().resolve("docker-compose").unwrap().svg_path(),
            Some("/icons/docker/color.svg")
        );
    }

    #[test]
    fn rejects_unsafe_svg() {
        assert!(valid_svg(
            br#"<svg xmlns="http://www.w3.org/2000/svg"></svg>"#
        ));
        assert!(!valid_svg(b"not svg"));
        assert!(!valid_svg(br#"<svg><script>alert(1)</script></svg>"#));
    }
}
