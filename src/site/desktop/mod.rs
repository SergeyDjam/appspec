//! Pure-Rust desktop storefront backend.
//!
//! This module is always compiled (so CLI/config/tests stay available), while
//! the actual native window lives in `desktop::ui` behind the opt-in
//! `desktop` Cargo feature. No WebKitGTK/WebView/GTK/Qt/Chromium is used.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::cli::BuildArgs;
use super::config::Config;
use super::model::{CatalogModel, SitePackage};
use super::output;
use super::source::Source;
use super::{feed, load_model, render};

#[cfg(feature = "desktop")]
mod ui;

pub const FEATURE_DISABLED_MSG: &str =
    "desktop support is not enabled in this build; rebuild with `cargo build --release --features desktop`";

/// Entry point for `appspec site desktop`.
pub fn run(args: &BuildArgs) -> Result<i32> {
    #[cfg(feature = "desktop")]
    {
        ui::run_gui(args)
    }
    #[cfg(not(feature = "desktop"))]
    {
        let _ = args;
        anyhow::bail!("{FEATURE_DISABLED_MSG}")
    }
}

/// Default XDG cache root for the desktop storefront.
pub fn default_cache_root() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| ".".into())).join(".cache")
        });
    base.join("appspec/site-desktop")
}

/// Deterministic key for the config/source identity (cache directory name).
pub fn config_key(cfg: &Config) -> String {
    let mut hash: u64 = 14695981039346656037;
    let mut feed = |s: &str| {
        for b in s.as_bytes() {
            hash ^= *b as u64;
            hash = hash.wrapping_mul(1099511628211);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(1099511628211);
    };
    feed(&cfg.source.kind);
    feed(
        &cfg.source
            .root
            .as_deref()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
    );
    feed(&cfg.source.url.clone().unwrap_or_default());
    feed(&cfg.source.ipns.clone().unwrap_or_default());
    feed(&cfg.source.ipfs.clone().unwrap_or_default());
    feed(&cfg.source.ipns_gateway.clone().unwrap_or_default());
    feed(&cfg.title);
    feed(&cfg.languages.join(","));
    feed(
        &cfg.catalog_dir
            .as_deref()
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
    );
    if cfg.icons_thesvg {
        feed(&cfg.thesvg_ref);
        feed(&cfg.thesvg_base);
    }
    format!("{hash:016x}")
}

/// Output/cache directory for a desktop launch. `--out` wins; otherwise use a
/// deterministic XDG cache path so the repository/site.toml are untouched.
pub fn desktop_output_dir(args: &BuildArgs, cfg: &Config) -> PathBuf {
    if args.out.is_some() {
        cfg.out.clone()
    } else {
        default_cache_root().join(config_key(cfg))
    }
}

pub fn last_known_good_path(out: &Path) -> PathBuf {
    out.join("last-known-good.json")
}

pub fn save_last_known_good(out: &Path, model: &CatalogModel) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(model).context("serializing last-known-good model")?;
    output::write_atomic(&last_known_good_path(out), &bytes)
}

pub fn load_last_known_good(out: &Path) -> Option<CatalogModel> {
    let bytes = std::fs::read(last_known_good_path(out)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Write the shared data contract and feeds (no HTML) into `out`.
pub fn write_data_artifacts(cfg: &Config, model: &CatalogModel, out: &Path) -> Result<()> {
    let catalog = serde_json::to_vec_pretty(model).context("serializing catalog model")?;
    output::write_atomic(&out.join("data/catalog.json"), &catalog)?;
    if cfg.search {
        let search = render::search_json_bytes(model)?;
        output::write_atomic(&out.join("data/search.json"), &search)?;
    }
    if cfg.feeds {
        feed::write(cfg, model, out)?;
    }
    Ok(())
}

/// Build the model, or fall back to the last-known-good cache on failure.
/// Returns `(source, model, stale_error)`; `source` is `None` for the cache.
pub fn load_with_cache(
    cfg: &Config,
    out: &Path,
) -> Result<(Option<Source>, CatalogModel, Option<String>)> {
    match load_model(cfg) {
        Ok((source, model)) => {
            save_last_known_good(out, &model)?;
            write_data_artifacts(cfg, &model, out)?;
            Ok((Some(source), model, None))
        }
        Err(err) => {
            if let Some(model) = load_last_known_good(out) {
                let _ = write_data_artifacts(cfg, &model, out);
                Ok((None, model, Some(format!("{err:#}"))))
            } else {
                Err(err)
            }
        }
    }
}

/// Timestamp for the "updated N minutes ago" indicator.
pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ===========================================================================
// Navigation / URL policy
// ===========================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlDecision {
    Internal,
    External,
    Appspec,
    Rejected,
}

/// Classify a URL coming from metadata/catalog before navigating/opening it.
pub fn classify_url(raw: &str) -> UrlDecision {
    let url = raw.trim();
    if url.is_empty() {
        return UrlDecision::Rejected;
    }
    if url.starts_with("appspec://") {
        return UrlDecision::Appspec;
    }
    if url.starts_with('#') || url.starts_with('/') {
        return UrlDecision::Internal;
    }
    if let Some((scheme, _)) = url.split_once(':') {
        let scheme = scheme.to_ascii_lowercase();
        if !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        {
            return UrlDecision::Rejected;
        }
        return match scheme.as_str() {
            "http" | "https" | "mailto" => UrlDecision::External,
            "ipfs" | "ipns" => UrlDecision::External,
            _ => UrlDecision::Rejected,
        };
    }
    UrlDecision::Internal
}

pub fn external_url_allowed(raw: &str) -> bool {
    matches!(classify_url(raw), UrlDecision::External)
}

/// Open an allowlisted external URL with the system opener (never a shell).
pub fn open_external(raw: &str) -> Result<()> {
    if !external_url_allowed(raw) {
        anyhow::bail!("URL scheme is not allowed: {}", raw.trim());
    }
    let url = raw.trim();
    #[cfg(target_os = "linux")]
    let status = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    let status: std::io::Result<std::process::Child> = Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "no system opener for this platform",
    ));
    status.with_context(|| format!("opening {url}"))?;
    Ok(())
}

/// Execute `appspec://` via the existing CLI logic in a child process.
///
/// This reuses `appspec run appspec://...` (CID + action only; client settings
/// and legacy query handling stay identical to the browser scheme handler).
pub fn run_appspec_uri(uri: &str) -> Result<String> {
    let uri = uri.trim();
    if !uri.starts_with("appspec://") {
        anyhow::bail!("not an appspec:// URI: {uri}");
    }
    let exe = std::env::current_exe().context("current_exe")?;
    let out = std::process::Command::new(exe)
        .arg("run")
        .arg(uri)
        .output()
        .with_context(|| format!("executing {uri}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if out.status.success() {
        let mut text = String::new();
        if !stdout.is_empty() {
            text.push_str(&stdout);
        }
        if !stderr.is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&stderr);
        }
        Ok(if text.is_empty() {
            format!("{uri}: OK")
        } else {
            text
        })
    } else {
        let mut msg = format!("{uri}: exit status {}", out.status);
        if !stderr.is_empty() {
            msg.push('\n');
            msg.push_str(&stderr);
        }
        if !stdout.is_empty() {
            msg.push('\n');
            msg.push_str(&stdout);
        }
        anyhow::bail!("{msg}")
    }
}

pub fn valid_cid(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

pub fn start_uri(cid: Option<&str>) -> Option<String> {
    cid.filter(|c| valid_cid(c))
        .map(|c| format!("appspec://{c}"))
}

pub fn install_uri(cid: Option<&str>) -> Option<String> {
    cid.filter(|c| valid_cid(c))
        .map(|c| format!("appspec://{c}?=install"))
}

// ===========================================================================
// Package presentation helpers (same precedence as the HTML renderer)
// ===========================================================================

pub fn package_strings(
    source: Option<&Source>,
    cfg: &Config,
    pkg_name: &str,
    lang: &str,
    global: &std::collections::BTreeMap<String, String>,
) -> std::collections::BTreeMap<String, String> {
    let mut out = global.clone();
    if let Some(src) = source {
        if let Ok(Some(overlay)) = super::i18n::package_overlay(src, cfg, pkg_name, lang) {
            for (k, v) in overlay {
                out.insert(k, v);
            }
        }
    }
    out
}

pub fn display_name(
    pkg: &SitePackage,
    strings: &std::collections::BTreeMap<String, String>,
) -> String {
    strings
        .get("display_name")
        .cloned()
        .or_else(|| pkg.display_name.clone())
        .unwrap_or_else(|| pkg.name.clone())
}

pub fn package_summary(
    pkg: &SitePackage,
    version: Option<&super::model::VersionView>,
    strings: &std::collections::BTreeMap<String, String>,
) -> String {
    let display = display_name(pkg, strings);
    strings
        .get("summary")
        .cloned()
        .or_else(|| version.and_then(|v| v.summary.clone()))
        .or_else(|| pkg.summary.clone())
        .unwrap_or_else(|| {
            let Some(v) = version else {
                return display;
            };
            format!("{} {}-{} ({})", display, v.version, v.release, v.arch)
        })
}

// ===========================================================================
// Safe Markdown → native blocks (no HTML execution)
// ===========================================================================

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MdSpan {
    pub text: String,
    pub strong: bool,
    pub italic: bool,
    pub code: bool,
    pub link: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MdBlock {
    pub heading: Option<u8>,
    pub quote: bool,
    pub bullet: Option<String>,
    pub code_block: bool,
    pub spans: Vec<MdSpan>,
}

pub fn markdown_blocks(text: &str) -> Vec<MdBlock> {
    use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};

    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS;
    let mut blocks: Vec<MdBlock> = Vec::new();
    let mut cur = MdBlock::default();
    let mut strong = false;
    let mut italic = false;
    let mut code = false;
    let mut link: Option<String> = None;

    let flush = |blocks: &mut Vec<MdBlock>, cur: &mut MdBlock| {
        if cur.spans.iter().any(|s| !s.text.is_empty()) {
            blocks.push(std::mem::take(cur));
        }
    };

    for event in Parser::new_ext(text, options) {
        match event {
            Event::Start(tag) => match tag {
                Tag::Heading { level, .. } => {
                    cur.heading = Some(match level {
                        HeadingLevel::H1 => 1,
                        HeadingLevel::H2 => 2,
                        HeadingLevel::H3 => 3,
                        HeadingLevel::H4 => 4,
                        HeadingLevel::H5 => 5,
                        HeadingLevel::H6 => 6,
                    });
                }
                Tag::BlockQuote(_) => cur.quote = true,
                Tag::CodeBlock(_) => {
                    cur.code_block = true;
                    code = true;
                }
                Tag::Item => cur.bullet = Some("• ".to_string()),
                Tag::Strong => strong = true,
                Tag::Emphasis => italic = true,
                Tag::Link { dest_url, .. } => {
                    let url = dest_url.trim().to_string();
                    link = if super::markdown::url_allowed(&url) {
                        Some(url)
                    } else {
                        None
                    };
                }
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item => {
                    flush(&mut blocks, &mut cur);
                }
                TagEnd::BlockQuote(_) => {
                    flush(&mut blocks, &mut cur);
                }
                TagEnd::CodeBlock => {
                    flush(&mut blocks, &mut cur);
                    code = false;
                    cur.code_block = false;
                }
                TagEnd::Strong => strong = false,
                TagEnd::Emphasis => italic = false,
                TagEnd::Link => link = None,
                _ => {}
            },
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => {
                cur.spans.push(MdSpan {
                    text: t.to_string(),
                    strong,
                    italic,
                    code,
                    link: link.clone(),
                });
            }
            Event::Code(t) => {
                cur.spans.push(MdSpan {
                    text: t.to_string(),
                    strong,
                    italic,
                    code: true,
                    link: link.clone(),
                });
            }
            Event::SoftBreak | Event::HardBreak => {
                cur.spans.push(MdSpan {
                    text: "\n".to_string(),
                    strong,
                    italic,
                    code,
                    link: link.clone(),
                });
            }
            Event::TaskListMarker(done) => {
                cur.spans.push(MdSpan {
                    text: if done { "[x] " } else { "[ ] " }.to_string(),
                    ..Default::default()
                });
            }
            Event::Rule => {
                flush(&mut blocks, &mut cur);
                blocks.push(MdBlock {
                    spans: vec![MdSpan {
                        text: "────────".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                });
            }
            _ => {}
        }
    }
    flush(&mut blocks, &mut cur);
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_policy_allows_only_safe_schemes() {
        assert_eq!(classify_url("https://example.org/x"), UrlDecision::External);
        assert_eq!(classify_url("http://example.org"), UrlDecision::External);
        assert_eq!(classify_url("mailto:a@example.org"), UrlDecision::External);
        assert_eq!(classify_url("appspec://bafyabc"), UrlDecision::Appspec);
        assert_eq!(classify_url("javascript:alert(1)"), UrlDecision::Rejected);
        assert_eq!(classify_url("file:///etc/passwd"), UrlDecision::Rejected);
        assert_eq!(classify_url("/p/foo/"), UrlDecision::Internal);
    }

    #[test]
    fn cid_links_keep_cid_and_action_only() {
        assert_eq!(
            start_uri(Some("bafyabc")).as_deref(),
            Some("appspec://bafyabc")
        );
        assert_eq!(
            install_uri(Some("bafyabc")).as_deref(),
            Some("appspec://bafyabc?=install")
        );
        assert!(start_uri(Some("bad/cid")).is_none());
    }

    #[test]
    fn markdown_blocks_keep_raw_html_as_text_and_drop_javascript() {
        let blocks = markdown_blocks(
            "# Title\n\n<script>alert(1)</script>\n\n[bad](javascript:alert(1)) [ok](https://example.org)",
        );
        assert_eq!(blocks[0].heading, Some(1));
        assert_eq!(blocks[0].spans[0].text, "Title");
        let all: String = blocks
            .iter()
            .flat_map(|b| b.spans.iter().map(|s| s.text.as_str()))
            .collect();
        assert!(all.contains("<script>alert(1)</script>"));
        assert!(blocks
            .iter()
            .flat_map(|b| b.spans.iter())
            .any(|s| s.link.as_deref() == Some("https://example.org")));
        assert!(!blocks
            .iter()
            .flat_map(|b| b.spans.iter())
            .any(|s| s.link.as_deref().is_some_and(|u| u.contains("javascript:"))));
    }

    #[test]
    fn cache_key_is_deterministic_and_source_sensitive() {
        let a = Config::load(&BuildArgs {
            root: Some(PathBuf::from("/tmp/repo-a")),
            ..Default::default()
        })
        .unwrap();
        let b = Config::load(&BuildArgs {
            root: Some(PathBuf::from("/tmp/repo-b")),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(config_key(&a), config_key(&a));
        assert_ne!(config_key(&a), config_key(&b));
    }

    #[test]
    fn desktop_model_matches_site_catalog_json() {
        let repo = Path::new("tests/fixtures/site/repo");
        if !repo.is_dir() {
            return;
        }
        let tmp = tempfile::TempDir::new().unwrap();
        let mut cfg = Config::load(&BuildArgs {
            root: Some(repo.to_path_buf()),
            out: Some(tmp.path().join("out")),
            ..Default::default()
        })
        .unwrap();
        cfg.out = tmp.path().join("out");
        let (source, model) = load_model(&cfg).unwrap();
        let desktop_json = serde_json::to_vec_pretty(&model).unwrap();

        output::write_atomic(&cfg.out.join("data/catalog.json"), &desktop_json).unwrap();
        render::render(&cfg, &model, &source, &cfg.out).unwrap();
        let site_json = std::fs::read(cfg.out.join("data/catalog.json")).unwrap();
        assert_eq!(desktop_json, site_json);
        if cfg.search {
            let site_search = std::fs::read(cfg.out.join("data/search.json")).unwrap();
            assert_eq!(render::search_json_bytes(&model).unwrap(), site_search);
        }
    }
}
