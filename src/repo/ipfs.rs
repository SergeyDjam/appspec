//! Обёртка над `ipfs` CLI.
//!
//! Бинарь: `$APPSPEC_IPFS` (для тестов) или `ipfs`.
//! Все операции — через CLI, без libp2p/HTTP API в v1.

use anyhow::{anyhow, bail, Context, Result};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn ipfs_bin() -> String {
    std::env::var("APPSPEC_IPFS").unwrap_or_else(|_| "ipfs".to_string())
}

pub fn which_ipfs() -> bool {
    let bin = ipfs_bin();
    if bin.contains('/') {
        return Path::new(&bin).is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(&bin).is_file()))
}

/// `ipfs add --pin=<pin> --quieter <path>` → CID (trim).
pub fn add_file(path: &Path, pin: bool) -> Result<String> {
    add_file_with_timeout(path, pin, 600)
}

pub fn add_file_with_timeout(path: &Path, pin: bool, timeout_secs: u64) -> Result<String> {
    let bin = ipfs_bin();
    if !which_ipfs() {
        bail!(
            "`{}` not found in PATH; required for IPFS ops (set APPSPEC_IPFS to override)",
            bin
        );
    }
    let pin_arg = format!("--pin={}", pin);
    let out = if which_tool("timeout") {
        let mut cmd = Command::new("timeout");
        cmd.arg(timeout_secs.to_string());
        cmd.arg(&bin);
        cmd.args([
            "add",
            &pin_arg,
            "--quieter",
            "--raw-leaves",
            "--cid-version=1",
        ]);
        cmd.arg(path);
        cmd.output()
            .with_context(|| format!("spawning timeout {} add", bin))?
    } else {
        Command::new(&bin)
            .args([
                "add",
                &pin_arg,
                "--quieter",
                "--raw-leaves",
                "--cid-version=1",
            ])
            .arg(path)
            .output()
            .with_context(|| format!("spawning {} add", bin))?
    };
    if !out.status.success() {
        let code = out.status.code();
        if code == Some(124) {
            bail!(
                "ipfs add {} timed out after {}s",
                path.display(),
                timeout_secs
            );
        }
        bail!(
            "{} add failed for {}: {}",
            bin,
            path.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let cid = String::from_utf8(out.stdout)
        .context("ipfs add stdout is not UTF-8")?
        .trim()
        .to_string();
    if cid.is_empty() {
        bail!("{} add returned empty CID for {}", bin, path.display());
    }
    Ok(cid)
}

/// `ipfs cat <cid>` → байты (в памяти).
/// Compute the CID IPFS would assign for `path`, without storing blocks.
/// Uses `ipfs add --offline --only-hash` (works without a running daemon).
/// For files <= 256 KB this equals `cid_v1_from_sha256(sha256(file))`. For
/// larger files it returns the correct dag-pb root CID used by `ipfs cat`.
pub fn add_file_only_hash(path: &Path) -> Result<String> {
    let bin = ipfs_bin();
    if !which_ipfs() {
        bail!(
            "`{}` not found in PATH; required for `ipfs add --only-hash`",
            bin
        );
    }
    let out = Command::new(&bin)
        .args([
            "add",
            "--offline",
            "--only-hash",
            "--cid-version=1",
            "--raw-leaves",
            "--quieter",
        ])
        .arg(path)
        .output()
        .with_context(|| format!("spawning {} add --only-hash", bin))?;
    if !out.status.success() {
        bail!(
            "{} add --only-hash failed for {}: {}",
            bin,
            path.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let cid = String::from_utf8(out.stdout)
        .context("ipfs add --only-hash stdout is not UTF-8")?
        .trim()
        .to_string();
    if cid.is_empty() {
        bail!(
            "{} add --only-hash returned empty CID for {}",
            bin,
            path.display()
        );
    }
    Ok(cid)
}

/// `ipfs pin ls --type=recursive <cid>` → true if pinned.
/// Uses stdout parsing instead of exit code: some IPFS versions return 0
/// even when the CID is not pinned.
fn run_with_timeout(bin: &str, args: &[&str], timeout_secs: u64) -> Result<std::process::Output> {
    if which_tool("timeout") {
        let mut cmd = Command::new("timeout");
        cmd.arg(timeout_secs.to_string());
        cmd.arg(bin);
        cmd.args(args);
        cmd.output()
            .with_context(|| format!("spawning timeout {} {:?}", bin, args))
    } else {
        let mut cmd = Command::new(bin);
        cmd.args(args);
        cmd.output()
            .with_context(|| format!("spawning {} {:?}", bin, args))
    }
}

pub fn is_local_block(cid: &str) -> Result<bool> {
    let bin = ipfs_bin();
    if !which_ipfs() {
        return Ok(false);
    }
    match run_with_timeout(&bin, &["block", "stat", cid], 5) {
        Ok(out) => Ok(out.status.success()),
        Err(_) => Ok(false),
    }
}

/// One batched `ipfs pin ls --type=recursive` → set of pinned CIDs.
/// 30s timeout. Returns empty set if daemon not responding (caller can
/// still try add/pin and fail-fast on the real reason).
pub fn list_pinned() -> Result<std::collections::HashSet<String>> {
    let bin = ipfs_bin();
    if !which_ipfs() {
        bail!("`{}` not found in PATH", bin);
    }
    let out = run_with_timeout(&bin, &["pin", "ls", "--type=recursive"], 30)?;
    if !out.status.success() {
        return Ok(std::collections::HashSet::new());
    }
    let mut set = std::collections::HashSet::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some(cid) = line.split_whitespace().next() {
            if !cid.is_empty() {
                set.insert(cid.to_string());
            }
        }
    }
    Ok(set)
}

pub fn cat_to_file(cid: &str, dst: &Path) -> Result<()> {
    let bin = ipfs_bin();
    if !which_ipfs() {
        bail!("`{}` not found in PATH; required for IPFS ops", bin);
    }
    if let Some(p) = dst.parent() {
        std::fs::create_dir_all(p)?;
    }
    let file = std::fs::File::create(dst)?;
    let out = Command::new(&bin)
        .args(["cat", cid])
        .stdout(file)
        .output()
        .with_context(|| format!("spawning {} cat {}", bin, cid))?;
    if !out.status.success() {
        bail!(
            "{} cat {} failed: {}",
            bin,
            cid,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

pub fn cat(cid: &str) -> Result<Vec<u8>> {
    let bin = ipfs_bin();
    if !which_ipfs() {
        bail!("`{}` not found in PATH; required for IPFS ops", bin);
    }
    let out = Command::new(&bin)
        .args(["cat", cid])
        .output()
        .with_context(|| format!("spawning {} cat", bin))?;
    if !out.status.success() {
        bail!(
            "{} cat {} failed: {}",
            bin,
            cid,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(out.stdout)
}

/// `ipfs cat <cid>` и записать в `out`.
#[allow(dead_code)] // reserved: pull --sif-out via ipfs (v2)
pub fn get_to(cid: &str, out: &Path) -> Result<()> {
    let bytes = cat(cid)?;
    if let Some(p) = out.parent() {
        std::fs::create_dir_all(p)?;
    }
    let mut f =
        std::fs::File::create(out).with_context(|| format!("creating {}", out.display()))?;
    f.write_all(&bytes)?;
    f.sync_all()?;
    Ok(())
}

/// `ipfs pin add <cid>` — явный пин (когда файл уже в IPFS без --pin).
#[allow(dead_code)] // зарезервировано: repo pin <cid> (v2)
pub fn pin(cid: &str) -> Result<()> {
    pin_with_timeout(cid, 600)
}

pub fn pin_with_timeout(cid: &str, timeout_secs: u64) -> Result<()> {
    let bin = ipfs_bin();
    if !which_ipfs() {
        bail!("`{}` not found in PATH", bin);
    }
    let out = run_with_timeout(&bin, &["pin", "add", cid], timeout_secs)?;
    if !out.status.success() {
        let code = out.status.code();
        if code == Some(124) {
            bail!("ipfs pin add {} timed out after {}s", cid, timeout_secs);
        }
        bail!(
            "{} pin add {} failed: {}",
            bin,
            cid,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// Проверить, что CID разумной формы. Не валидируем алгоритм — только
/// базовый sanity: непустой, без пробелов/управляющих символов.
pub fn validate_cid(cid: &str) -> Result<()> {
    if cid.is_empty() {
        return Err(anyhow!("empty CID"));
    }
    if cid.chars().any(|c| c.is_whitespace() || c.is_control()) {
        bail!("invalid CID: contains whitespace/control chars");
    }
    Ok(())
}

// ===========================================================================
// IPNS: publish / resolve
// ===========================================================================
//
// IPNS-ключ живёт в keystore локального `ipfs` daemon. Создаётся через
// `ipfs key gen <name>` или `ipfs key import <name> <key-file>`. Клиент
// передаёт имя ключа (`[ipfs].ipns_key` в server config), а не сам ключ.
//
// `ipfs name publish --key=<name> /ipfs/<cid>` публикует маппинг
//   <ipns-name> -> /ipfs/<cid>
// в DHT. Латентность — секунды на локальном узле, 1–3 минуты на первом
// резолве с другой машины (DHT walk), потом кеш.

/// `ipfs name publish --key=<key> /ipfs/<cid>` → IPNS name (`k51…` или
/// `12D3Koo…` для RSA-ключей).
///
/// Парсит stdout `Published to <name>: /ipfs/<cid>`.
pub fn name_publish(key: &str, cid: &str) -> Result<String> {
    let bin = ipfs_bin();
    if !which_ipfs() {
        bail!(
            "`{}` not found in PATH; required for `repo publish --ipns` \
             (set APPSPEC_IPFS to override)",
            bin
        );
    }
    let path = format!("/ipfs/{}", cid);
    let out = Command::new(&bin)
        .args(["name", "publish", "--key", key, &path])
        .output()
        .with_context(|| format!("spawning {} name publish", bin))?;
    if !out.status.success() {
        bail!(
            "{} name publish failed for key `{}`: {}",
            bin,
            key,
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let stdout = String::from_utf8(out.stdout).context("ipfs name publish stdout is not UTF-8")?;
    let tokens: Vec<&str> = stdout.split_whitespace().collect();
    let name = tokens
        .iter()
        .position(|t| *t == "Published")
        .and_then(|i| tokens.get(i + 2))
        .map(|s| s.trim_end_matches(':').to_string())
        .ok_or_else(|| {
            anyhow!(
                "unexpected `ipfs name publish` output (want `Published to <name>: …`): {}",
                stdout.trim()
            )
        })?;
    if name.is_empty() {
        bail!("`ipfs name publish` returned empty name");
    }
    Ok(name)
}

pub fn default_timeout() -> u64 {
    env_u64("APPSPEC_IPNS_TIMEOUT", 30).max(1)
}

pub fn gateways() -> Vec<String> {
    let raw = std::env::var("APPSPEC_IPNS_GATEWAY")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("APPSPEC_IPFS_GATEWAY").ok())
        .unwrap_or_default();
    raw.split(|c: char| c == ',' || c.is_whitespace())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/').to_string())
        .collect()
}

fn env_u64(key: &str, default: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(default)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn cache_ttl() -> u64 {
    env_u64("APPSPEC_IPNS_CACHE_TTL", 60)
}

fn negative_ttl() -> u64 {
    env_u64("APPSPEC_IPNS_NEGATIVE_TTL", 10)
}

fn cache_dir() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("APPSPEC_IPNS_CACHE_DIR") {
        if !v.is_empty() {
            return Some(PathBuf::from(v));
        }
    }
    if let Some(v) = std::env::var_os("XDG_CACHE_HOME") {
        if !v.is_empty() {
            return Some(PathBuf::from(v).join("appspec/ipns"));
        }
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache/appspec/ipns"))
}

fn cache_path(name: &str) -> Option<PathBuf> {
    cache_dir().map(|d| {
        d.join(format!(
            "{}.cache",
            crate::repo::util::sha256_hex(name.as_bytes())
        ))
    })
}

/// `(timestamp, Some(cid))` или `(timestamp, None)` для negative cache.
fn cache_load(name: &str) -> Option<(u64, Option<String>)> {
    let path = cache_path(name)?;
    let text = std::fs::read_to_string(path).ok()?;
    let mut parts = text.trim().splitn(3, ' ');
    let kind = parts.next()?;
    let ts: u64 = parts.next()?.parse().ok()?;
    let value = parts
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    match kind {
        "ok" => value.map(|v| (ts, Some(v))),
        "err" => Some((ts, None)),
        _ => None,
    }
}

fn cache_store(name: &str, cid: Option<&str>) {
    if cache_ttl() == 0 {
        return;
    }
    let Some(path) = cache_path(name) else {
        return;
    };
    let ttl = if cid.is_some() {
        cache_ttl()
    } else {
        negative_ttl()
    };
    if ttl == 0 {
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let text = match cid {
        Some(cid) => format!("ok {} {}\n", now_secs(), cid),
        None => format!("err {}\n", now_secs()),
    };
    let _ = std::fs::write(path, text);
}

fn percent_encode(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn gateway_name_resolve(gateway: &str, name: &str) -> Result<String> {
    let url = format!(
        "{}/api/v0/name/resolve?arg={}",
        gateway.trim_end_matches('/'),
        percent_encode(name)
    );
    let body = match appspec::site::http::post(&url) {
        Ok(Some(b)) => b,
        Ok(None) => return Err(anyhow!("HTTP 404")),
        Err(post_err) => match appspec::site::http::get(&url) {
            Ok(Some(b)) => b,
            Ok(None) => return Err(anyhow!("HTTP 404")),
            Err(get_err) => {
                return Err(anyhow!(
                    "POST failed ({post_err:#}); GET failed ({get_err:#})"
                ))
            }
        },
    };
    let v: serde_json::Value =
        serde_json::from_slice(&body).context("parsing gateway name/resolve JSON")?;
    let path = v.get("Path").and_then(|x| x.as_str()).ok_or_else(|| {
        anyhow!(
            "gateway response has no Path: {}",
            String::from_utf8_lossy(&body)
        )
    })?;
    let cid = path
        .strip_prefix("/ipfs/")
        .ok_or_else(|| anyhow!("unexpected resolve Path `{path}`"))?;
    validate_cid(cid)?;
    Ok(cid.to_string())
}

fn name_resolve_cli(name: &str, timeout_secs: u64) -> Result<String> {
    let bin = ipfs_bin();
    if !which_ipfs() {
        bail!("`{}` not found in PATH; required for IPNS sources", bin);
    }
    let out = if which_tool("timeout") {
        Command::new("timeout")
            .arg(timeout_secs.to_string())
            .arg(&bin)
            .args(["name", "resolve", name])
            .output()
            .with_context(|| format!("spawning timeout {} name resolve", bin))?
    } else {
        Command::new(&bin)
            .args(["name", "resolve", name])
            .output()
            .with_context(|| format!("spawning {} name resolve", bin))?
    };
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let hint = if out.status.code() == Some(124) {
            format!(" (timeout after {}s)", timeout_secs)
        } else {
            String::new()
        };
        bail!("ipfs name resolve `{}` failed{}: {}", name, hint, err);
    }
    let stdout = String::from_utf8(out.stdout).context("ipfs name resolve stdout is not UTF-8")?;
    let cid = stdout
        .trim()
        .strip_prefix("/ipfs/")
        .ok_or_else(|| {
            anyhow!(
                "unexpected `ipfs name resolve` output (want `/ipfs/<cid>`): {}",
                stdout.trim()
            )
        })?
        .to_string();
    validate_cid(&cid)?;
    Ok(cid)
}

/// `ipfs name resolve <name>` → index CID, с кэшем и fallback на HTTP
/// IPNS-gateway (`/api/v0/name/resolve`).
pub fn name_resolve_trace(name: &str, timeout_secs: u64) -> Result<(String, Vec<String>)> {
    let mut trace = Vec::new();
    if cache_ttl() > 0 {
        if let Some((ts, value)) = cache_load(name) {
            let ttl = if value.is_some() {
                cache_ttl()
            } else {
                negative_ttl()
            };
            let age = now_secs().saturating_sub(ts);
            if ttl > 0 && age < ttl {
                match value {
                    Some(cid) => {
                        trace.push(format!("cache: hit (age {age}s) -> {cid}"));
                        return Ok((cid, trace));
                    }
                    None => {
                        trace.push(format!("cache: negative hit (age {age}s)"));
                        bail!(
                            "ipns resolve `{}` failed (cached negative result, age {}s; \
                             set APPSPEC_IPNS_CACHE_TTL=0 to disable)",
                            name,
                            age
                        );
                    }
                }
            }
        }
    }

    let mut attempts = Vec::new();
    if which_ipfs() {
        match name_resolve_cli(name, timeout_secs) {
            Ok(cid) => {
                cache_store(name, Some(&cid));
                trace.push(format!("local ipfs: ok -> {cid}"));
                return Ok((cid, trace));
            }
            Err(e) => {
                let msg = format!("{e:#}");
                trace.push(format!("local ipfs: failed ({msg})"));
                attempts.push(format!("local ipfs: {msg}"));
            }
        }
    } else {
        let msg = format!("`{}` not found in PATH", ipfs_bin());
        trace.push(format!("local ipfs: failed ({msg})"));
        attempts.push(format!("local ipfs: {msg}"));
    }

    for gateway in gateways() {
        match gateway_name_resolve(&gateway, name) {
            Ok(cid) => {
                cache_store(name, Some(&cid));
                trace.push(format!("gateway {gateway}: ok -> {cid}"));
                return Ok((cid, trace));
            }
            Err(e) => {
                let msg = format!("{e:#}");
                trace.push(format!("gateway {gateway}: failed ({msg})"));
                attempts.push(format!("gateway {gateway}: {msg}"));
            }
        }
    }

    cache_store(name, None);
    trace.push("all resolvers failed".to_string());
    bail!(
        "ipns resolve `{}` failed (timeout {}s):\n  - {}",
        name,
        timeout_secs,
        attempts.join("\n  - ")
    );
}

pub fn name_resolve(name: &str, timeout_secs: u64) -> Result<String> {
    name_resolve_trace(name, timeout_secs).map(|(cid, _)| cid)
}

/// `ipfs cat <cid>` с fallback на HTTP gateways (`/ipfs/<cid>`).
pub fn cat_or_gateway(cid: &str) -> Result<Vec<u8>> {
    validate_cid(cid)?;
    let mut attempts = Vec::new();
    if which_ipfs() {
        match cat(cid) {
            Ok(bytes) => return Ok(bytes),
            Err(e) => attempts.push(format!("local ipfs: {e:#}")),
        }
    } else {
        attempts.push(format!("local ipfs: `{}` not found in PATH", ipfs_bin()));
    }
    for gateway in gateways() {
        let url = format!("{}/ipfs/{}", gateway.trim_end_matches('/'), cid);
        match appspec::site::http::get(&url) {
            Ok(Some(bytes)) => return Ok(bytes),
            Ok(None) => attempts.push(format!("gateway {gateway}: HTTP 404")),
            Err(e) => attempts.push(format!("gateway {gateway}: {e:#}")),
        }
    }
    bail!("fetch {} failed:\n  - {}", cid, attempts.join("\n  - "))
}

/// Получить `index.json` по IPNS: local ipfs/cache → gateway API resolve →
/// прямой HTTP `/ipns/<name>/index.json` (или `/ipns/<name>` для raw-CID).
/// Возвращает `(bytes, Some(index_cid))`, если CID был разрешён.
pub fn fetch_ipns_index(name: &str, timeout_secs: u64) -> Result<(Vec<u8>, Option<String>)> {
    let mut attempts = Vec::new();
    match name_resolve(name, timeout_secs) {
        Ok(cid) => match cat_or_gateway(&cid) {
            Ok(bytes) => return Ok((bytes, Some(cid))),
            Err(e) => attempts.push(format!("cat {cid}: {e:#}")),
        },
        Err(e) => attempts.push(format!("resolve: {e:#}")),
    }
    for gateway in gateways() {
        let base = gateway.trim_end_matches('/');
        for suffix in ["/index.json", ""] {
            let url = format!("{}/ipns/{}{}", base, percent_encode(name), suffix);
            match appspec::site::http::get(&url) {
                Ok(Some(bytes)) => return Ok((bytes, None)),
                Ok(None) => attempts.push(format!("gateway {gateway}: HTTP 404")),
                Err(e) => attempts.push(format!("gateway {gateway}: {e:#}")),
            }
        }
    }
    bail!(
        "IPNS source ipns://{} failed:\n  - {}",
        name,
        attempts.join("\n  - ")
    )
}

fn which_tool(name: &str) -> bool {
    if name.contains('/') {
        return Path::new(name).is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}
