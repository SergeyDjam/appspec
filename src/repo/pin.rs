//! `appspec repo pin` — pin blobs to IPFS, backfill ipfs_cid, reindex.
//!
//! Resolution order per package:
//! - `ipfs_cid = None` with local blob file: `ipfs add --pin` (fast, local).
//! - `ipfs_cid = Some` already in pinned set: skip.
//! - `ipfs_cid = Some` with local blob file: `ipfs add --pin` (fast, local).
//! - `ipfs_cid = Some` with local block: `pin add` (fast, local).
//! - `ipfs_cid = Some` without local block: skip (`--dht` to fetch).
//!
//! `pinned_set` is built once via `ipfs pin ls --type=recursive`.
//! Progress on stderr, `--quiet` suppresses.

use anyhow::{anyhow, Result};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Instant;

use super::layout::RepoRoot;
use super::meta::MetaV1;
use super::{index_build, ipfs, util};

#[derive(Clone, Debug)]
pub struct PinOpts {
    pub dry_run: bool,
    pub progress: bool,
    pub pin_timeout_secs: u64,
    pub jobs: usize,
    pub dht: bool,
}

impl Default for PinOpts {
    fn default() -> Self {
        Self {
            dry_run: false,
            progress: true,
            pin_timeout_secs: 600,
            jobs: 8,
            dht: false,
        }
    }
}

#[derive(Default, Debug, Clone)]
pub struct PinStats {
    pub total: usize,
    pub added: usize,
    pub pinned_new: usize,
    pub already_pinned: usize,
    pub missing_blob: usize,
    pub skipped_not_local: usize,
    pub failed: usize,
    pub timed_out: usize,
}

fn format_eta(idx: usize, total: usize, elapsed_ms: u128) -> String {
    if idx == 0 || total == 0 || idx >= total {
        return String::new();
    }
    let remaining = total.saturating_sub(idx);
    let avg_ms = elapsed_ms as f64 / idx as f64;
    let eta_s = ((remaining as f64 * avg_ms) / 1000.0) as u64;
    format!(" ETA~{}s", eta_s)
}

macro_rules! pushline {
    ($s:expr, $($arg:tt)*) => {
        $s.lines.push(format!($($arg)*))
    };
}

#[derive(Default)]
struct PerEntry {
    lines: Vec<String>,
    added: usize,
    pinned_new: usize,
    already_pinned: usize,
    missing_blob: usize,
    skipped_not_local: usize,
    failed: usize,
    timed_out: usize,
}

fn short(cid: &str) -> &str {
    if cid.len() >= 12 {
        &cid[..12]
    } else {
        cid
    }
}

#[allow(clippy::too_many_arguments)]
fn add_from_blob(
    blob: &Path,
    meta_path: &Path,
    meta: &MetaV1,
    expected_cid: Option<&str>,
    opts: &PinOpts,
    idx: usize,
    total: usize,
    label: &str,
    eta: &str,
    backend: &ipfs::Backend,
) -> PerEntry {
    let mut s = PerEntry::default();
    let t = Instant::now();
    match backend.add_file(blob, true, 600) {
        Ok(actual) => {
            if let Some(exp) = expected_cid {
                if actual != exp {
                    s.failed = 1;
                    if opts.progress {
                        pushline!(s,
                            "[{}/{}] {} — FAILED: ipfs add returned {} but meta.ipfs_cid is {} \
                             (corrupted blob or stale index; run `appspec repo reindex --backfill-cid`?)",
                            idx, total, label, actual, exp
                        );
                    }
                    return s;
                }
            } else {
                let mut new_meta = meta.clone();
                new_meta.ipfs_cid = Some(actual.clone());
                match serde_json::to_vec_pretty(&new_meta) {
                    Ok(bytes) => {
                        if let Err(e) = util::atomic_write(meta_path, &bytes) {
                            s.failed = 1;
                            if opts.progress {
                                pushline!(
                                    s,
                                    "[{}/{}] {} — write failed: {:#}",
                                    idx,
                                    total,
                                    label,
                                    e
                                );
                            }
                            return s;
                        }
                    }
                    Err(e) => {
                        s.failed = 1;
                        if opts.progress {
                            pushline!(
                                s,
                                "[{}/{}] {} — serialize failed: {:#}",
                                idx,
                                total,
                                label,
                                e
                            );
                        }
                        return s;
                    }
                }
            }
            s.added = 1;
            if opts.progress {
                pushline!(
                    s,
                    "[{}/{}] {} — OK {} ({}ms){}",
                    idx,
                    total,
                    label,
                    actual,
                    t.elapsed().as_millis(),
                    eta
                );
            }
        }
        Err(e) => {
            s.failed = 1;
            if opts.progress {
                pushline!(s, "[{}/{}] {} — FAILED: {:#}", idx, total, label, e);
            }
        }
    }
    s
}

#[allow(clippy::too_many_arguments)]
fn pin_bundle_artifact(
    label: &str,
    kind: &str,
    blob: &Path,
    expected: Option<&str>,
    opts: &PinOpts,
    idx: usize,
    total: usize,
    eta: &str,
    pinned_set: &HashSet<String>,
    s: &mut PerEntry,
    backend: &ipfs::Backend,
) -> Option<String> {
    let prefix = format!("[{}/{}] {} [{}]", idx, total, label, kind);
    if let Some(exp) = expected {
        if pinned_set.contains(exp) {
            s.already_pinned += 1;
            if opts.progress {
                pushline!(s, "{} — already pinned ({})", prefix, short(exp));
            }
            return None;
        }
        if blob.is_file() {
            if opts.dry_run {
                if opts.progress {
                    pushline!(s, "{} — would add+pin (local file)", prefix);
                }
                return None;
            }
            match backend.add_file(blob, true, 600) {
                Ok(actual) if actual == exp => {
                    s.added += 1;
                    if opts.progress {
                        pushline!(s, "{} — OK {}", prefix, short(&actual));
                    }
                    None
                }
                Ok(actual) => {
                    s.failed += 1;
                    if opts.progress {
                        pushline!(
                            s,
                            "{} — FAILED: ipfs add returned {} but meta cid is {}",
                            prefix,
                            short(&actual),
                            short(exp)
                        );
                    }
                    None
                }
                Err(e) => {
                    s.failed += 1;
                    if opts.progress {
                        pushline!(s, "{} — FAILED: {:#}", prefix, e);
                    }
                    None
                }
            }
        } else {
            let is_local = backend.is_local_block(exp).unwrap_or(false);
            if !is_local && !opts.dht {
                s.skipped_not_local += 1;
                if opts.progress {
                    pushline!(
                        s,
                        "{} — SKIP not local (no blob file; use --dht), cid {}",
                        prefix,
                        short(exp)
                    );
                }
                return None;
            }
            if opts.dry_run {
                if opts.progress {
                    pushline!(
                        s,
                        "{} — would pin ({}), timeout {}s",
                        prefix,
                        if is_local { "local" } else { "DHT" },
                        opts.pin_timeout_secs
                    );
                }
                return None;
            }
            match backend.pin(exp, opts.pin_timeout_secs) {
                Ok(()) => {
                    s.pinned_new += 1;
                    if opts.progress {
                        pushline!(s, "{} — pinned ({}s)", prefix, eta);
                    }
                }
                Err(e) if format!("{e:#}").contains("timed out") => {
                    s.timed_out += 1;
                    if opts.progress {
                        pushline!(s, "{} — TIMEOUT {}s, skip", prefix, opts.pin_timeout_secs);
                    }
                }
                Err(e) => {
                    s.failed += 1;
                    if opts.progress {
                        pushline!(s, "{} — FAILED: {:#}", prefix, e);
                    }
                }
            }
            None
        }
    } else {
        if !blob.is_file() {
            s.missing_blob += 1;
            if opts.progress {
                pushline!(s, "{} — MISSING blob {}", prefix, blob.display());
            }
            return None;
        }
        if opts.dry_run {
            if opts.progress {
                pushline!(s, "{} — would add+pin (local file)", prefix);
            }
            return None;
        }
        match backend.add_file(blob, true, 600) {
            Ok(actual) => {
                s.added += 1;
                if opts.progress {
                    pushline!(s, "{} — OK {} {}", prefix, short(&actual), eta);
                }
                Some(actual)
            }
            Err(e) => {
                s.failed += 1;
                if opts.progress {
                    pushline!(s, "{} — FAILED: {:#}", prefix, e);
                }
                None
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn pin_bundle_one(
    root_path: &Path,
    meta_path: &Path,
    meta: &MetaV1,
    opts: &PinOpts,
    idx: usize,
    total: usize,
    elapsed_ms: u128,
    pinned_set: &HashSet<String>,
    backend: &ipfs::Backend,
) -> PerEntry {
    let mut s = PerEntry::default();
    let ver_key = format!("{}-{}", meta.version, meta.release);
    let label = format!("{}:{}", meta.name, ver_key);
    let eta = format_eta(idx, total, elapsed_ms);

    let bundle_sha = meta.bundle_sha256.clone().unwrap_or_default();
    let manifest_sha = meta.manifest_sha256.clone().unwrap_or_default();
    let new_bundle = if bundle_sha.is_empty() {
        s.missing_blob += 1;
        if opts.progress {
            pushline!(
                s,
                "[{}/{}] {} [bundle] — missing bundle_sha256",
                idx,
                total,
                label
            );
        }
        None
    } else {
        pin_bundle_artifact(
            &label,
            "bundle",
            &util::blob_path(root_path, &bundle_sha),
            meta.ipfs_cid.as_deref(),
            opts,
            idx,
            total,
            &eta,
            pinned_set,
            &mut s,
            backend,
        )
    };
    let new_manifest = if manifest_sha.is_empty() {
        s.missing_blob += 1;
        if opts.progress {
            pushline!(
                s,
                "[{}/{}] {} [manifest] — missing manifest_sha256",
                idx,
                total,
                label
            );
        }
        None
    } else {
        pin_bundle_artifact(
            &label,
            "manifest",
            &util::blob_path(root_path, &manifest_sha),
            meta.manifest_ipfs_cid.as_deref(),
            opts,
            idx,
            total,
            &eta,
            pinned_set,
            &mut s,
            backend,
        )
    };

    if !opts.dry_run && (new_bundle.is_some() || new_manifest.is_some()) {
        let mut updated = meta.clone();
        if let Some(cid) = new_bundle {
            updated.ipfs_cid = Some(cid);
        }
        if let Some(cid) = new_manifest {
            updated.manifest_ipfs_cid = Some(cid);
        }
        match serde_json::to_vec_pretty(&updated) {
            Ok(bytes) => {
                if let Err(e) = util::atomic_write(meta_path, &bytes) {
                    s.failed += 1;
                    if opts.progress {
                        pushline!(s, "[{}/{}] {} — write failed: {:#}", idx, total, label, e);
                    }
                }
            }
            Err(e) => {
                s.failed += 1;
                if opts.progress {
                    pushline!(
                        s,
                        "[{}/{}] {} — serialize failed: {:#}",
                        idx,
                        total,
                        label,
                        e
                    );
                }
            }
        }
    }
    s
}

#[allow(clippy::too_many_arguments)]
fn pin_one(
    root_path: &Path,
    meta_path: &Path,
    meta: &MetaV1,
    opts: &PinOpts,
    idx: usize,
    total: usize,
    elapsed_ms: u128,
    pinned_set: &HashSet<String>,
    backend: &ipfs::Backend,
) -> PerEntry {
    let mut s = PerEntry::default();
    let ver_key = format!("{}-{}", meta.version, meta.release);
    let label = format!("{}:{}", meta.name, ver_key);
    let eta = format_eta(idx, total, elapsed_ms);
    if meta.is_bundle() {
        return pin_bundle_one(
            root_path, meta_path, meta, opts, idx, total, elapsed_ms, pinned_set, backend,
        );
    }
    let blob = util::blob_path(root_path, &meta.sif_sha256);

    // 1. cid = None → add from local blob file
    if meta.ipfs_cid.is_none() {
        if !blob.is_file() {
            if opts.progress {
                pushline!(
                    s,
                    "[{}/{}] {} — MISSING blob {}",
                    idx,
                    total,
                    label,
                    blob.display()
                );
            }
            s.missing_blob = 1;
            return s;
        }
        if opts.dry_run {
            if opts.progress {
                pushline!(
                    s,
                    "[{}/{}] {} — would add+pin (local file)",
                    idx,
                    total,
                    label
                );
            }
            return s;
        }
        if opts.progress {
            pushline!(
                s,
                "[{}/{}] {} — add+pin (local file){}",
                idx,
                total,
                label,
                eta
            );
        }
        return add_from_blob(
            &blob, meta_path, meta, None, opts, idx, total, &label, &eta, backend,
        );
    }

    // 2. cid = Some
    let cid = meta.ipfs_cid.clone().unwrap();
    let sc = short(&cid).to_string();

    // 2a. batch pinned set
    if pinned_set.contains(&cid) {
        s.already_pinned = 1;
        if opts.progress {
            pushline!(s, "[{}/{}] {} — already pinned ({})", idx, total, label, sc);
        }
        return s;
    }

    // 2b. blob file exists → add --pin from disk (fast local)
    if blob.is_file() {
        if opts.dry_run {
            if opts.progress {
                pushline!(
                    s,
                    "[{}/{}] {} — would add+pin (local file)",
                    idx,
                    total,
                    label
                );
            }
            return s;
        }
        if opts.progress {
            pushline!(
                s,
                "[{}/{}] {} — add+pin (local file){}",
                idx,
                total,
                label,
                eta
            );
        }
        return add_from_blob(
            &blob,
            meta_path,
            meta,
            Some(&cid),
            opts,
            idx,
            total,
            &label,
            &eta,
            backend,
        );
    }

    // 2c. blob file missing, block in blockstore → pin add (fast)
    let is_local = backend.is_local_block(&cid).unwrap_or(false);
    let hint = if is_local { "local" } else { "DHT" };

    if !is_local && !opts.dht {
        s.skipped_not_local = 1;
        if opts.progress {
            pushline!(
                s,
                "[{}/{}] {} — SKIP not local (no blob file, block not in blockstore; \
                 use --dht or `appspec build`), cid {}",
                idx,
                total,
                label,
                sc
            );
        }
        return s;
    }

    if opts.dry_run {
        if opts.progress {
            pushline!(
                s,
                "[{}/{}] {} — would pin ({}), timeout {}s, cid {}",
                idx,
                total,
                label,
                hint,
                opts.pin_timeout_secs,
                sc
            );
        }
        return s;
    }

    if opts.progress {
        pushline!(
            s,
            "[{}/{}] {} — pin add ({}){}",
            idx,
            total,
            label,
            hint,
            eta
        );
    }
    let t = Instant::now();
    match backend.pin(&cid, opts.pin_timeout_secs) {
        Ok(()) => {
            s.pinned_new = 1;
            if opts.progress {
                pushline!(
                    s,
                    "[{}/{}] {} — OK ({}s)",
                    idx,
                    total,
                    label,
                    t.elapsed().as_secs()
                );
            }
        }
        Err(e) => {
            let msg = format!("{:#}", e);
            if msg.contains("timed out") {
                s.timed_out = 1;
                if opts.progress {
                    pushline!(
                        s,
                        "[{}/{}] {} — TIMEOUT {}s, skip",
                        idx,
                        total,
                        label,
                        opts.pin_timeout_secs
                    );
                }
            } else {
                s.failed = 1;
                if opts.progress {
                    pushline!(s, "[{}/{}] {} — FAILED: {}", idx, total, label, msg);
                }
            }
        }
    }
    s
}

pub fn pin_all(root: &RepoRoot, opts: &PinOpts) -> Result<PinStats> {
    let backend = ipfs::backend_for_root(root)?;
    if !backend.is_available() {
        anyhow::bail!(
            "`{}` not found in PATH; required for `repo pin` (set APPSPEC_IPFS to override)",
            ipfs::ipfs_bin()
        );
    }

    // 1. batch pinned list (1 call, 30s timeout)
    let pinned_set = match backend.list_pinned() {
        Ok(s) => s,
        Err(e) => {
            if opts.progress {
                eprintln!("warning: cannot list pinned CIDs: {:#}; assuming empty", e);
            }
            HashSet::new()
        }
    };
    if opts.progress {
        eprintln!("pinned: {} CID(s) already in IPFS", pinned_set.len());
    }

    // 2. collect packages
    let mut entries: Vec<(PathBuf, MetaV1)> = Vec::new();
    let pkg_root = root.packages_dir();
    if pkg_root.exists() {
        for name_entry in std::fs::read_dir(&pkg_root)? {
            let name_entry = name_entry?;
            if !name_entry.file_type()?.is_dir() {
                continue;
            }
            for ver_entry in std::fs::read_dir(name_entry.path())? {
                let ver_entry = ver_entry?;
                if !ver_entry.file_type()?.is_dir() {
                    continue;
                }
                let meta_path = ver_entry.path().join("meta.json");
                if !meta_path.is_file() {
                    continue;
                }
                let text = std::fs::read_to_string(&meta_path)?;
                match serde_json::from_str::<MetaV1>(&text) {
                    Ok(meta) => entries.push((meta_path, meta)),
                    Err(e) => {
                        if opts.progress {
                            eprintln!("warning: skip {}: {:#}", meta_path.display(), e);
                        }
                    }
                }
            }
        }
    }

    let total = entries.len();
    if total == 0 {
        return Ok(PinStats::default());
    }

    let width = opts.jobs.max(1);
    if opts.progress && width > 1 {
        eprintln!("pin: {} package(s), {} workers", total, width);
    }

    let root_path = root.path.clone();
    let pinned_arc = Arc::new(pinned_set);
    let queue = Arc::new(Mutex::new(VecDeque::from(entries)));
    let done = Arc::new(AtomicUsize::new(0));
    let agg = Arc::new(Mutex::new(PinStats {
        total,
        ..Default::default()
    }));
    let opts_arc = Arc::new(opts.clone());
    let backend_arc = Arc::new(backend);
    let start_all = Instant::now();
    let (tx, rx) = mpsc::channel::<(usize, Vec<String>)>();

    let mut handles: Vec<thread::JoinHandle<Result<()>>> = Vec::with_capacity(width);
    for _ in 0..width {
        let q = Arc::clone(&queue);
        let d = Arc::clone(&done);
        let a = Arc::clone(&agg);
        let rp = root_path.clone();
        let o = Arc::clone(&opts_arc);
        let ps = Arc::clone(&pinned_arc);
        let be = Arc::clone(&backend_arc);
        let tx = tx.clone();
        handles.push(thread::spawn(move || -> Result<()> {
            loop {
                let item = {
                    let mut guard = q.lock().map_err(|_| anyhow!("queue lock"))?;
                    guard.pop_front()
                };
                let Some((meta_path, meta)) = item else {
                    break;
                };
                let i = d.fetch_add(1, Ordering::SeqCst) + 1;
                let elapsed_ms = start_all.elapsed().as_millis();
                let mut one = pin_one(&rp, &meta_path, &meta, &o, i, total, elapsed_ms, &ps, &be);
                let lines = std::mem::take(&mut one.lines);
                let _ = tx.send((i, lines));
                let mut guard = a.lock().map_err(|_| anyhow!("stats lock"))?;
                guard.added += one.added;
                guard.pinned_new += one.pinned_new;
                guard.already_pinned += one.already_pinned;
                guard.missing_blob += one.missing_blob;
                guard.skipped_not_local += one.skipped_not_local;
                guard.failed += one.failed;
                guard.timed_out += one.timed_out;
            }
            Ok(())
        }));
    }
    drop(tx);

    // Workers run in parallel, but progress must be ordered by package index:
    // buffer completed lines and flush 1, 2, 3, … as they arrive.
    let mut pending: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut next = 1usize;
    while next <= total {
        let Ok((i, lines)) = rx.recv() else {
            break;
        };
        pending.insert(i, lines);
        while let Some(lines) = pending.remove(&next) {
            for line in lines {
                eprintln!("{line}");
            }
            next += 1;
        }
    }

    for h in handles {
        h.join().map_err(|_| anyhow!("pin worker panicked"))??;
    }
    // Flush anything left if a worker stopped early (defensive).
    for (_, lines) in pending {
        for line in lines {
            eprintln!("{line}");
        }
    }

    let result = Arc::try_unwrap(agg)
        .map_err(|_| anyhow!("stats still shared"))?
        .into_inner()
        .map_err(|_| anyhow!("stats lock"))?;

    if !opts.dry_run && (result.added > 0 || result.pinned_new > 0) {
        let _ = index_build::rebuild_all(root)?;
    }

    if opts.progress && !opts.dht && result.skipped_not_local > 0 {
        eprintln!(
            "info: {} blob(s) not local and skipped. Either:\n  \
             - `appspec repo pin --dht --jobs 8 --timeout 60` (fetch from network), or\n  \
             - `appspec build` (regenerate SIFs locally — they are not in IPFS yet).",
            result.skipped_not_local
        );
    }

    Ok(result)
}
