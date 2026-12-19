//! `appspec` library façade.
//!
//! The CLI remains in `src/main.rs`; this module exposes the reusable pieces
//! for tools such as `appspec-mcp` (ADR-001 in the MCP contract):
//! spec parsing/validation, bundle/repo modules and cache helpers.
//!
//! This is intentionally a thin wrapper: the same source modules are compiled
//! into the library, so behavior stays identical to the binary.

extern crate self as appspec;

pub mod bundle;
pub mod cache;
pub mod icons;
pub mod install;
pub mod macros;
pub mod ps;
pub mod repo;
pub mod site;
pub mod spec;
pub mod templates;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::spec::Spec;

/// Same informational logger as the CLI (stderr, no stdout pollution).
pub fn log(msg: impl AsRef<str>) {
    eprintln!("\x1b[1;36m[appspec]\x1b[0m {}", msg.as_ref());
}

/// Parse a spec and expand macros **without** validation.
pub fn parse_spec_text(text: &str) -> Result<Spec> {
    let mut value: toml::Value = toml::from_str(text).context("parsing spec")?;
    macros::expand_all(&mut value).context("expanding macros")?;
    let spec: Spec = value.try_into().context("converting spec")?;
    Ok(spec)
}

/// Parse, expand macros, validate and qualify the base image.
pub fn load_spec_from_text(text: &str) -> Result<Spec> {
    let mut spec = parse_spec_text(text)?;
    spec.validate().context("validating spec")?;
    spec.build.qualify_base_image();
    Ok(spec)
}

/// Read and load a spec from a file.
pub fn load_spec(path: &Path) -> Result<Spec> {
    let text =
        fs::read_to_string(path).with_context(|| format!("reading spec {}", path.display()))?;
    load_spec_from_text(&text).with_context(|| format!("in {}", path.display()))
}

/// Directory containing the spec (`"."` for a bare file name).
pub fn spec_dir(spec_path: &Path) -> PathBuf {
    spec_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Make a file executable (no-op on non-Unix).
pub fn set_exec(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perm = fs::metadata(path)?.permissions();
        perm.set_mode(0o755);
        fs::set_permissions(path, perm)?;
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

fn run_cache_candidates() -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(v) = std::env::var("XDG_CACHE_HOME") {
        if !v.is_empty() {
            candidates.push(PathBuf::from(v).join("appspec/run"));
        }
    }
    if let Ok(h) = std::env::var("HOME") {
        if !h.is_empty() {
            candidates.push(PathBuf::from(h).join(".cache/appspec/run"));
        }
    }
    if let Ok(v) = std::env::var("XDG_RUNTIME_DIR") {
        if !v.is_empty() {
            candidates.push(PathBuf::from(v).join("appspec/run"));
        }
    }
    let uid = unsafe { libc::geteuid() };
    candidates.push(PathBuf::from(format!("/tmp/appspec-run-{uid}")));
    candidates.push(PathBuf::from("/tmp/appspec-run"));
    candidates
}

fn writable_dir(p: &Path) -> bool {
    if fs::create_dir_all(p).is_err() {
        return false;
    }
    let probe = p.join(format!(".write-probe-{}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Existing run-cache roots without creating anything.
pub fn run_cache_existing_roots() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for p in run_cache_candidates() {
        if p.is_dir() && !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// Writable cache directory for launchers/install staging.
pub fn run_cache_dir() -> PathBuf {
    let mut candidates = run_cache_candidates();
    for c in &candidates {
        if writable_dir(c) {
            return c.clone();
        }
    }
    candidates.remove(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_expand_macros() {
        let spec = parse_spec_text(
            "[package]\nname = \"demo\"\nversion = \"1.2\"\n\
             [runtime]\nsetup = \"install %{_bindir}/%{name}\"\n",
        )
        .unwrap();
        assert_eq!(spec.package.name, "demo");
        assert!(spec
            .runtime
            .setup
            .unwrap_or_default()
            .contains("/usr/bin/demo"));
    }

    #[test]
    fn validate_rejects_bad_digest() {
        let err = load_spec_from_text(
            "[package]\nname = \"demo\"\nversion = \"1\"\n\
             [build]\nbase_digest = \"sha256:xyz\"\n",
        )
        .unwrap_err();
        assert!(format!("{err:#}").contains("base_digest"), "{err:#}");
    }

    #[test]
    fn base_image_is_qualified() {
        let spec = load_spec_from_text(
            "[package]\nname = \"demo\"\nversion = \"1\"\n[build]\nbase = \"alpine\"\n",
        )
        .unwrap();
        assert_eq!(spec.build.base, "docker.io/library/alpine");
    }
}
