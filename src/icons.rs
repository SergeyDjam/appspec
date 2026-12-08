//! Fallback application icons from theSVG (https://thesvg.org).
//!
//! Used only when a spec/bundle has no icon, or the local icon file is
//! missing. Disable with `APPSPEC_NO_ICON_FALLBACK=1` or
//! `[install] icon_fallback = false`.
//!
//! `APPSPEC_ICON_BASE_URL` overrides the icon source. It must point at a
//! directory with the same layout (`<base>/<slug>/default.svg`) and may be
//! a `file://` URL (useful for an offline mirror and tests).

use std::path::{Path, PathBuf};
use std::process::Command;

const DEFAULT_BASES: &[&str] = &[
    "https://thesvg.org/icons",
    "https://cdn.jsdelivr.net/gh/glincker/thesvg@main/public/icons",
];

const SUFFIXES: &[&str] = &["-app", "-desktop", "-container", "-bin", "-git"];

pub fn enabled() -> bool {
    match std::env::var("APPSPEC_NO_ICON_FALLBACK") {
        Ok(v) => {
            let v = v.trim();
            !(v == "1" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("yes"))
        }
        Err(_) => true,
    }
}

fn bases() -> Vec<String> {
    match std::env::var("APPSPEC_ICON_BASE_URL") {
        Ok(v) if !v.trim().is_empty() => vec![v.trim().trim_end_matches('/').to_string()],
        _ => DEFAULT_BASES
            .iter()
            .map(|s| s.trim_end_matches('/').to_string())
            .collect(),
    }
}

fn cache_candidates() -> Vec<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    vec![
        base.join("appspec/icons"),
        std::env::temp_dir().join("appspec/icons"),
    ]
}

pub(crate) fn cache_dir() -> Option<PathBuf> {
    cache_candidates()
        .into_iter()
        .find(|dir| std::fs::create_dir_all(dir).is_ok())
}

/// Existing icon-cache roots without creating anything.
pub(crate) fn cache_existing_roots() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for p in cache_candidates() {
        if p.is_dir() && !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

fn which(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

fn download(url: &str, dst: &Path) -> bool {
    if let Some(path) = url.strip_prefix("file://") {
        return std::fs::copy(path, dst).is_ok() && dst.is_file();
    }
    let tools: &[(&str, &[&str])] = &[
        ("curl", &["-fsSL", "--max-time", "10", "-o"]),
        ("wget", &["-q", "--timeout=10", "--tries=1", "-O"]),
    ];
    for (tool, args) in tools {
        if !which(tool) {
            continue;
        }
        let ok = Command::new(tool).args(*args).arg(dst).arg(url).status();
        if matches!(ok, Ok(s) if s.success()) && dst.is_file() {
            return true;
        }
        let _ = std::fs::remove_file(dst);
    }
    false
}

fn is_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(4096)];
    std::str::from_utf8(head)
        .map(|s| s.contains("<svg"))
        .unwrap_or(false)
}

/// Normalize a package/bin name into theSVG-style slugs.
///
/// `VSCodium` → `vscodium`; `vscodium-desktop` → both
/// `vscodium-desktop` and `vscodium`; `org.gnome.Builder` also yields
/// `org-gnome-builder` and `builder`.
fn slugs(names: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |s: String| {
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    };
    for name in names {
        let mut normalized: String = name
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        while normalized.contains("--") {
            normalized = normalized.replace("--", "-");
        }
        let normalized = normalized.trim_matches('-').to_string();
        if normalized.is_empty() {
            continue;
        }
        push(normalized.clone());

        // Reverse-DNS app ids (`org.gnome.Builder`).
        if let Some(last) = name.rsplit('.').next() {
            let last = last
                .to_ascii_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect::<String>();
            let last = last.trim_matches('-').to_string();
            push(last);
        }

        // Progressively strip common packaging suffixes.
        let mut cur = normalized;
        while let Some((base, _)) = SUFFIXES
            .iter()
            .find_map(|s| cur.strip_suffix(s).map(|b| (b.to_string(), *s)))
        {
            if base.is_empty() {
                break;
            }
            push(base.clone());
            cur = base;
        }
    }
    out
}

/// Try to fetch an SVG icon for any of the package/bin names.
/// Returns `(bytes, filename)`.
pub fn fetch_svg(names: &[&str]) -> Option<(Vec<u8>, String)> {
    if !enabled() {
        return None;
    }
    let cache = cache_dir()?;
    fetch_from_bases(names, &cache, &bases())
}

fn fetch_from_bases(names: &[&str], cache: &Path, bases: &[String]) -> Option<(Vec<u8>, String)> {
    for slug in slugs(names) {
        let dst = cache.join(format!("{slug}.svg"));
        if let Ok(bytes) = std::fs::read(&dst) {
            if is_svg(&bytes) {
                return Some((bytes, format!("{slug}.svg")));
            }
            let _ = std::fs::remove_file(&dst);
        }
        for base in bases {
            let url = format!("{base}/{slug}/default.svg");
            if download(&url, &dst) {
                if let Ok(bytes) = std::fs::read(&dst) {
                    if is_svg(&bytes) {
                        crate::log(format!("icon: fetched {url}"));
                        return Some((bytes, format!("{slug}.svg")));
                    }
                }
                let _ = std::fs::remove_file(&dst);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{fetch_from_bases, is_svg, slugs};

    #[test]
    fn slug_candidates_normalize_and_strip_suffixes() {
        let s = slugs(&["VSCodium", "vscodium-desktop"]);
        assert!(s.contains(&"vscodium".to_string()));
        assert!(s.contains(&"vscodium-desktop".to_string()));
    }

    #[test]
    fn slug_candidates_handle_reverse_dns_and_multi_suffix() {
        let s = slugs(&["org.gnome.Builder", "joplin-desktop-app"]);
        assert!(s.contains(&"org-gnome-builder".to_string()));
        assert!(s.contains(&"builder".to_string()));
        assert!(s.contains(&"joplin-desktop-app".to_string()));
        assert!(s.contains(&"joplin-desktop".to_string()));
        assert!(s.contains(&"joplin".to_string()));
    }

    #[test]
    fn svg_detection() {
        assert!(is_svg(b"<?xml version=\"1.0\"?><svg xmlns=\"...\"></svg>"));
        assert!(!is_svg(b"<html></html>"));
    }

    #[test]
    fn fetches_from_file_base_and_reuses_cache() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        let base = tmp.path().join("base/joplin");
        std::fs::create_dir_all(&base).unwrap();
        let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>";
        std::fs::write(base.join("default.svg"), svg).unwrap();
        let url = format!("file://{}", tmp.path().join("base").display());

        let (bytes, name) =
            fetch_from_bases(&["joplin-desktop"], &cache, std::slice::from_ref(&url))
                .expect("icon fetched from file base");
        assert_eq!(bytes, svg);
        assert_eq!(name, "joplin.svg");
        assert!(cache.join("joplin.svg").is_file());

        // Cached copy is reused even without any reachable base.
        let (cached, _) = fetch_from_bases(&["joplin-desktop"], &cache, &[]).unwrap();
        assert_eq!(cached, svg);
    }
}
