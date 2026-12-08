//! `appspec cache` — inspect and clean generated caches.
//!
//! Only caches are touched. Bundle persistent state (home/logs) lives in
//! `bundle_state_dir` and is never removed here.

use anyhow::{bail, Context, Result};
use clap::{Subcommand, ValueEnum};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CacheKind {
    /// Launchers, install staging and bundle run dirs.
    Run,
    /// Bundle sandboxes/extensions (`APPSPEC_BUNDLE_CACHE` or XDG cache).
    Bundles,
    /// Downloaded theSVG icons.
    Icons,
    /// Every cache above.
    All,
}

#[derive(Debug, Subcommand)]
pub enum CacheCommand {
    /// List cache entries with sizes.
    Ls {
        /// Restrict output to one cache kind.
        #[arg(long, value_enum, default_value = "all")]
        kind: CacheKind,
        /// Machine-readable JSON.
        #[arg(long)]
        json: bool,
    },
    /// Remove cache entries.
    Clean {
        /// Restrict cleaning to one cache kind.
        #[arg(long, value_enum, default_value = "all")]
        kind: CacheKind,
        /// Show what would be removed, do not delete.
        #[arg(long)]
        dry_run: bool,
        /// Allow cleaning bundle cache while Apptainer instances are running.
        #[arg(long)]
        force: bool,
    },
}

#[derive(Debug)]
struct Entry {
    kind: &'static str,
    name: String,
    path: PathBuf,
    bytes: u64,
    modified: Option<std::time::SystemTime>,
}

pub fn run(cmd: CacheCommand) -> Result<i32> {
    match cmd {
        CacheCommand::Ls { kind, json } => {
            let entries = collect(kind)?;
            if json {
                let items: Vec<_> = entries
                    .iter()
                    .map(|e| {
                        json!({
                            "kind": e.kind,
                            "name": e.name,
                            "path": e.path.display().to_string(),
                            "bytes": e.bytes,
                            "modified_unix": e.modified.and_then(epoch_seconds),
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else if entries.is_empty() {
                println!("cache is empty");
            } else {
                println!("{:<8} {:>10}  {:<20}  ENTRY", "KIND", "SIZE", "MODIFIED");
                for e in &entries {
                    let modified = e
                        .modified
                        .map(relative_age)
                        .unwrap_or_else(|| "-".to_string());
                    println!(
                        "{:<8} {:>10}  {:<20}  {}",
                        e.kind,
                        human_size(e.bytes),
                        modified,
                        e.path.display()
                    );
                }
                let total: u64 = entries.iter().map(|e| e.bytes).sum();
                println!("\ntotal: {} ({} entries)", human_size(total), entries.len());
            }
            Ok(0)
        }
        CacheCommand::Clean {
            kind,
            dry_run,
            force,
        } => clean(kind, dry_run, force),
    }
}

fn collect(kind: CacheKind) -> Result<Vec<Entry>> {
    let mut out = Vec::new();
    for (k, root) in roots(kind) {
        if !root.is_dir() {
            continue;
        }
        let Ok(read) = fs::read_dir(&root) else {
            continue;
        };
        for dent in read.flatten() {
            let path = dent.path();
            let bytes = path_size(&path);
            let modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
            out.push(Entry {
                kind: k,
                name: dent.file_name().to_string_lossy().into_owned(),
                path,
                bytes,
                modified,
            });
        }
    }
    out.sort_by(|a, b| {
        a.kind
            .cmp(b.kind)
            .then_with(|| b.bytes.cmp(&a.bytes))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(out)
}

fn clean(kind: CacheKind, dry_run: bool, force: bool) -> Result<i32> {
    if kind_includes_bundles(kind) && !force && running_instances()? {
        bail!(
            "Apptainer instances are running; their bundle sandboxes live in cache.\n\
             Stop them first (appspec stop <spec>, apptainer instance stop ...), \
             or pass --force"
        );
    }

    let roots = roots(kind);
    let mut entries = Vec::new();
    for (_, root) in &roots {
        if !root.exists() {
            continue;
        }
        let bytes = path_size(root);
        entries.push((root.clone(), bytes));
    }

    if entries.is_empty() {
        println!("cache is empty");
        return Ok(0);
    }

    let total: u64 = entries.iter().map(|(_, b)| *b).sum();
    for (path, bytes) in &entries {
        if dry_run {
            println!("would remove {} ({})", path.display(), human_size(*bytes));
        } else {
            if path.is_dir() {
                fs::remove_dir_all(path).with_context(|| format!("removing {}", path.display()))?;
            } else {
                fs::remove_file(path).with_context(|| format!("removing {}", path.display()))?;
            }
            println!("removed {} ({})", path.display(), human_size(*bytes));
        }
    }
    if dry_run {
        println!("would free {} total", human_size(total));
    } else {
        println!("freed {} total", human_size(total));
    }
    Ok(0)
}

fn kind_includes_bundles(kind: CacheKind) -> bool {
    matches!(kind, CacheKind::Bundles | CacheKind::All)
}

fn running_instances() -> Result<bool> {
    if !which("apptainer") {
        return Ok(false);
    }
    let out = std::process::Command::new("apptainer")
        .args(["instance", "list"])
        .output()
        .context("running `apptainer instance list`")?;
    if !out.status.success() {
        return Ok(false);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text.lines().skip(1).any(|l| !l.trim().is_empty()))
}

fn roots(kind: CacheKind) -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    if matches!(kind, CacheKind::Run | CacheKind::All) {
        for p in crate::run_cache_existing_roots() {
            out.push(("run", p));
        }
    }
    if matches!(kind, CacheKind::Bundles | CacheKind::All) {
        out.push(("bundles", crate::bundle::loader::bundle_cache_root()));
    }
    if matches!(kind, CacheKind::Icons | CacheKind::All) {
        for p in crate::icons::cache_existing_roots() {
            out.push(("icons", p));
        }
    }
    out
}

fn path_size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.file_type().is_symlink() {
        return meta.len();
    }
    if meta.is_file() {
        return meta.len();
    }
    let mut total = 0;
    let Ok(read) = fs::read_dir(path) else {
        return 0;
    };
    for dent in read.flatten() {
        total += path_size(&dent.path());
    }
    total
}

fn human_size(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

fn relative_age(t: std::time::SystemTime) -> String {
    let Ok(age) = std::time::SystemTime::now().duration_since(t) else {
        return "now".to_string();
    };
    let secs = age.as_secs();
    if secs < 60 {
        format!("{secs}s ago")
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86_400 {
        format!("{}h ago", secs / 3600)
    } else {
        format!("{}d ago", secs / 86_400)
    }
}

fn epoch_seconds(t: std::time::SystemTime) -> Option<u64> {
    let secs = t.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(secs)
}

fn which(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

#[cfg(test)]
mod tests {
    use super::{human_size, path_size};

    #[test]
    fn human_sizes() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1024), "1.0 KiB");
        assert_eq!(human_size(1536), "1.5 KiB");
    }

    #[test]
    fn directory_size_is_recursive() {
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("a/b")).unwrap();
        std::fs::write(tmp.path().join("a/x"), b"1234").unwrap();
        std::fs::write(tmp.path().join("a/b/y"), b"12").unwrap();
        assert_eq!(path_size(tmp.path()), 6);
    }
}
