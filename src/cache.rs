//! `appspec cache` — inspect and clean generated caches.
//!
//! Only caches are touched. Bundle persistent state (home/logs) lives in
//! `bundle_state_dir` and is never removed here.

use anyhow::{bail, Context, Result};
use clap::{Subcommand, ValueEnum};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CacheSort {
    /// Largest entries first.
    Size,
    /// Oldest entries first.
    Age,
    /// Alphabetical by entry name.
    Name,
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
        /// Print full paths instead of entry names.
        #[arg(long)]
        paths: bool,
        /// Sort entries.
        #[arg(long, value_enum, default_value = "size")]
        sort: CacheSort,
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
        /// Remove only entries older than this age (30s, 15m, 12h, 7d, 2w).
        #[arg(long, value_parser = parse_duration_arg)]
        older_than: Option<Duration>,
        /// Remove only entries whose name contains this substring.
        #[arg(long)]
        name: Option<String>,
        /// Remove only entries at least this size (100, 10K, 500M, 2G).
        #[arg(long, value_parser = parse_size_arg)]
        min_size: Option<u64>,
    },
}

#[derive(Debug)]
struct Entry {
    kind: &'static str,
    name: String,
    path: PathBuf,
    bytes: u64,
    modified: Option<SystemTime>,
}

pub fn run(cmd: CacheCommand) -> Result<i32> {
    match cmd {
        CacheCommand::Ls {
            kind,
            json,
            paths,
            sort,
        } => {
            let entries = collect(kind, sort)?;
            if json {
                let now = SystemTime::now();
                let items: Vec<_> = entries
                    .iter()
                    .map(|e| {
                        json!({
                            "kind": e.kind,
                            "name": e.name,
                            "path": e.path.display().to_string(),
                            "bytes": e.bytes,
                            "age_seconds": age_seconds(e, now),
                            "modified_unix": e.modified.and_then(epoch_seconds),
                        })
                    })
                    .collect();
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else if entries.is_empty() {
                println!("cache is empty");
            } else {
                println!("{:<8} {:>10}  {:<14}  ENTRY", "KIND", "SIZE", "AGE");
                for e in &entries {
                    let age = e
                        .modified
                        .map(relative_age)
                        .unwrap_or_else(|| "-".to_string());
                    let shown = if paths {
                        e.path.display().to_string()
                    } else {
                        e.name.clone()
                    };
                    println!(
                        "{:<8} {:>10}  {:<14}  {}",
                        e.kind,
                        human_size(e.bytes),
                        age,
                        shown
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
            older_than,
            name,
            min_size,
        } => clean(kind, dry_run, force, older_than, name, min_size),
    }
}

fn collect(kind: CacheKind, sort: CacheSort) -> Result<Vec<Entry>> {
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
    sort_entries(&mut out, sort);
    Ok(out)
}

fn sort_entries(entries: &mut [Entry], sort: CacheSort) {
    let now = SystemTime::now();
    entries.sort_by(|a, b| {
        let age = |e: &Entry| age_seconds(e, now);
        a.kind.cmp(b.kind).then_with(|| match sort {
            CacheSort::Size => b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)),
            CacheSort::Age => age(b).cmp(&age(a)).then_with(|| a.name.cmp(&b.name)),
            CacheSort::Name => a.name.cmp(&b.name),
        })
    });
}

fn clean(
    kind: CacheKind,
    dry_run: bool,
    force: bool,
    older_than: Option<Duration>,
    name: Option<String>,
    min_size: Option<u64>,
) -> Result<i32> {
    let filtered = older_than.is_some() || name.is_some() || min_size.is_some();
    let now = SystemTime::now();
    let mut targets: Vec<(PathBuf, u64)> = Vec::new();

    if filtered {
        let name = name.map(|n| n.to_ascii_lowercase());
        for (_, root) in roots(kind) {
            if !root.is_dir() {
                continue;
            }
            let Ok(read) = fs::read_dir(&root) else {
                continue;
            };
            for dent in read.flatten() {
                let path = dent.path();
                if let Some(want) = &name {
                    let entry_name = dent.file_name().to_string_lossy().to_ascii_lowercase();
                    if !entry_name.contains(want) {
                        continue;
                    }
                }
                let bytes = path_size(&path);
                if let Some(min) = min_size {
                    if bytes < min {
                        continue;
                    }
                }
                if let Some(limit) = older_than {
                    let Some(mtime) = fs::metadata(&path).and_then(|m| m.modified()).ok() else {
                        continue;
                    };
                    let age = now.duration_since(mtime).unwrap_or_default();
                    if age < limit {
                        continue;
                    }
                }
                targets.push((path, bytes));
            }
        }
    } else {
        for (_, root) in roots(kind) {
            if root.exists() {
                targets.push((root.clone(), path_size(&root)));
            }
        }
    }

    if targets.is_empty() {
        println!("nothing matched");
        return Ok(0);
    }

    if !force
        && targets
            .iter()
            .any(|(p, _)| p.starts_with(crate::bundle::loader::bundle_cache_root()))
        && running_instances()?
    {
        bail!(
            "Apptainer instances are running; their bundle sandboxes live in cache.\n\
             Stop them first (appspec stop <spec>, apptainer instance stop ...), \
             or pass --force"
        );
    }

    let total: u64 = targets.iter().map(|(_, b)| *b).sum();
    for (path, bytes) in &targets {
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

fn age_seconds(entry: &Entry, now: SystemTime) -> u64 {
    entry
        .modified
        .map(|t| now.duration_since(t).unwrap_or_default().as_secs())
        .unwrap_or(0)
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

fn relative_age(t: SystemTime) -> String {
    let Ok(age) = SystemTime::now().duration_since(t) else {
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

fn epoch_seconds(t: SystemTime) -> Option<u64> {
    Some(t.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs())
}

fn split_number_suffix(s: &str) -> Result<(&str, &str), String> {
    let s = s.trim();
    if s.is_empty() {
        return Err("empty value".into());
    }
    let idx = s
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(s.len());
    let (num, suffix) = s.split_at(idx);
    if num.is_empty() {
        return Err(format!("missing number in `{s}`"));
    }
    Ok((num, suffix.trim()))
}

fn parse_duration_arg(s: &str) -> Result<Duration, String> {
    let (num, suffix) = split_number_suffix(s)?;
    let value: f64 = num
        .parse()
        .map_err(|_| format!("invalid duration number in `{s}`"))?;
    let mult = match suffix.to_ascii_lowercase().as_str() {
        "" | "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
        "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
        "h" | "hour" | "hours" => 3600.0,
        "d" | "day" | "days" => 86_400.0,
        "w" | "week" | "weeks" => 7.0 * 86_400.0,
        other => return Err(format!("unknown duration suffix `{other}`")),
    };
    let secs = value * mult;
    if !secs.is_finite() || secs < 0.0 {
        return Err(format!("invalid duration `{s}`"));
    }
    Ok(Duration::from_secs_f64(secs))
}

fn parse_size_arg(s: &str) -> Result<u64, String> {
    let (num, suffix) = split_number_suffix(s)?;
    let value: f64 = num
        .parse()
        .map_err(|_| format!("invalid size number in `{s}`"))?;
    let mult: f64 = match suffix.to_ascii_lowercase().as_str() {
        "" | "b" | "byte" | "bytes" => 1.0,
        "k" | "kb" | "kib" => 1024.0,
        "m" | "mb" | "mib" => 1024.0 * 1024.0,
        "g" | "gb" | "gib" => 1024.0 * 1024.0 * 1024.0,
        "t" | "tb" | "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        other => return Err(format!("unknown size suffix `{other}`")),
    };
    let bytes = value * mult;
    if !bytes.is_finite() || bytes < 0.0 || bytes > u64::MAX as f64 {
        return Err(format!("invalid size `{s}`"));
    }
    Ok(bytes as u64)
}

fn which(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

#[cfg(test)]
mod tests {
    use super::{human_size, parse_duration_arg, parse_size_arg, path_size};

    #[test]
    fn human_sizes() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1024), "1.0 KiB");
        assert_eq!(human_size(1536), "1.5 KiB");
    }

    #[test]
    fn parses_durations_and_sizes() {
        assert_eq!(parse_duration_arg("30s").unwrap().as_secs(), 30);
        assert_eq!(parse_duration_arg("15m").unwrap().as_secs(), 900);
        assert_eq!(parse_duration_arg("2h").unwrap().as_secs(), 7200);
        assert_eq!(parse_duration_arg("1d").unwrap().as_secs(), 86_400);
        assert_eq!(parse_size_arg("10K").unwrap(), 10 * 1024);
        assert_eq!(parse_size_arg("1.5M").unwrap(), 1536 * 1024);
        assert!(parse_duration_arg("nope").is_err());
        assert!(parse_size_arg("10X").is_err());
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
