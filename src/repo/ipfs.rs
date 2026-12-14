//! Обёртка над `ipfs` CLI.
//!
//! Бинарь: `$APPSPEC_IPFS` (для тестов) или `ipfs`.
//! Все операции — через CLI, без libp2p/HTTP API в v1.

use anyhow::{anyhow, bail, Context, Result};
use std::io::Write;
use std::path::Path;
use std::process::Command;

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

/// `ipfs name resolve <name>` → index CID.
///
/// stdout: `/ipfs/<cid>`. Если `timeout` есть в PATH — обёртка с
/// таймаутом (`timeout <secs> ipfs name resolve <name>`), иначе
/// запускаем без таймаута, полагаясь на daemon.
pub fn name_resolve(name: &str, timeout_secs: u64) -> Result<String> {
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

fn which_tool(name: &str) -> bool {
    if name.contains('/') {
        return Path::new(name).is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}
