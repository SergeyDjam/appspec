//! Make packages obtained from the IPFS network available via the local
//! kubo/IPFS backend (pin + provider announce) after explicit user consent.
//!
//! **Клиентская сторона**, не публикация в репозиторий: клиент только
//! запинивает/анонсирует полученные из сети блоки, индексы и метаданные
//! (аналог `ipfs pin <cid>` + provider). Никакие файлы/index.json исходного
//! репозитория не изменяются; публикация в репозиторий остаётся правом
//! только администратора репозитория (`repo add/publish/push` с токеном).
//!
//! Sharing never happens silently:
//! - `--share-ipfs` grants permission for the current command;
//! - `--no-share-ipfs` suppresses the prompt;
//! - `APPSPEC_IPFS_SHARE=on|off|true|false|ask` переопределяет config;
//! - `repos.toml` верхнего уровня `share = "on"|"off"|"ask"` (default off);
//! - `ask` на TTY спрашивает `[y/N]` (default N), non-TTY — не шарит.

use anyhow::{bail, Context, Result};
use std::collections::HashSet;
use std::io::{IsTerminal, Write};
use std::path::PathBuf;

use super::ipfs::{self, Backend};
use super::layout::{RepoRoot, ShareMode};
use super::meta::MetaV1;
use super::util;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShareConsent {
    /// Не указано CLI-флагом: берём env → `repos.toml::share` → default `off`.
    Ask,
    Yes,
    #[default]
    No,
}

pub fn consent_from_flags(share: bool, no_share: bool) -> ShareConsent {
    if share {
        ShareConsent::Yes
    } else if no_share {
        ShareConsent::No
    } else {
        ShareConsent::Ask
    }
}

impl ShareConsent {
    /// Разрешить действие с учётом CLI-флага, env и `repos.toml::share`.
    ///
    /// Приоритет: явный CLI-флаг (`Yes`/`No`) → `APPSPEC_IPFS_SHARE` →
    /// `repos.toml::share` → `off`.
    pub fn resolve(self, subject: &str, config_mode: Option<ShareMode>) -> Result<bool> {
        match self {
            ShareConsent::Yes => Ok(true),
            ShareConsent::No => Ok(false),
            ShareConsent::Ask => {
                let env_mode = match std::env::var("APPSPEC_IPFS_SHARE") {
                    Ok(v) if !v.trim().is_empty() => {
                        Some(ShareMode::parse(&v).ok_or_else(|| {
                            anyhow::anyhow!(
                                "invalid APPSPEC_IPFS_SHARE `{}` \
                             (expected on/off/true/false/ask)",
                                v
                            )
                        })?)
                    }
                    _ => None,
                };
                let mode = env_mode.or(config_mode).unwrap_or(ShareMode::Off);
                match mode {
                    ShareMode::On => Ok(true),
                    ShareMode::Off => Ok(false),
                    ShareMode::Ask => ask_tty(subject),
                }
            }
        }
    }
}

fn ask_tty(subject: &str) -> Result<bool> {
    if !std::io::stdin().is_terminal() {
        return Ok(false);
    }
    eprint!(
        "Разрешить сделать {} доступным через локальный IPFS (kubo)? [y/N] ",
        subject
    );
    std::io::stderr().flush().ok();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() {
        return Ok(false);
    }
    let ans = line.trim().to_ascii_lowercase();
    Ok(matches!(ans.as_str(), "y" | "yes" | "д" | "да" | "1"))
}

pub fn is_network_origin(origin: &str) -> bool {
    origin.starts_with("ipfs://") || origin.starts_with("ipns://")
}

#[derive(Debug, Clone)]
struct ArtifactSpec {
    kind: &'static str,
    path: Option<PathBuf>,
    expected_cid: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SharedArtifact {
    pub kind: String,
    pub path: Option<PathBuf>,
    pub cid: String,
}

#[derive(Debug, Clone, Default)]
pub struct ShareReport {
    pub package: String,
    pub version: String,
    pub origin: String,
    pub artifacts: Vec<SharedArtifact>,
    pub pinned: Vec<String>,
    pub provided: Vec<String>,
    pub warnings: Vec<String>,
}

/// Вызвать share после успешного pull из сети IPFS/IPNS, если пользователь
/// разрешил (флаг/env/prompt).
pub fn maybe_share_after_pull(
    root: &RepoRoot,
    name: &str,
    ver: &str,
    origin: &str,
    extra_cids: &[String],
    consent: ShareConsent,
) -> Result<Option<ShareReport>> {
    if consent == ShareConsent::No {
        return Ok(None);
    }
    share_package(root, name, ver, origin, extra_cids, consent)
}

/// Клиентский seed уже полученных из сети CID (index/directory/metadata/
/// artifact roots): `ipfs pin add` + `routing provide`, без изменения
/// репозитория. Используется read-командами (`ls/search/show/verify`).
pub fn seed_cids(
    backend: &Backend,
    cids: &[String],
    origin: &str,
    subject: &str,
    consent: ShareConsent,
    config_mode: Option<ShareMode>,
) -> Result<Option<ShareReport>> {
    if cids.is_empty() {
        return Ok(None);
    }
    if !consent.resolve(&format!("{} (из {})", subject, origin), config_mode)? {
        return Ok(None);
    }
    if !backend.is_available() {
        bail!(
            "cannot seed {} via IPFS: backend `{}` is not available \
             (install/start kubo or configure [ipfs] backend)",
            subject,
            backend.label()
        );
    }
    let embedded = backend.embedded_store().is_some();
    let mut report = ShareReport {
        package: subject.to_string(),
        version: String::new(),
        origin: origin.to_string(),
        ..Default::default()
    };
    let mut seen = HashSet::new();
    let mut to_announce = Vec::new();
    for cid in cids {
        ipfs::validate_cid(cid)?;
        if !seen.insert(cid.clone()) {
            continue;
        }
        match backend.pin(cid, 600) {
            Ok(()) => {
                report.pinned.push(cid.clone());
                to_announce.push(cid.clone());
                report.artifacts.push(SharedArtifact {
                    kind: "block".into(),
                    path: None,
                    cid: cid.clone(),
                });
            }
            Err(e) => report
                .warnings
                .push(format!("pin received CID {} failed: {:#}", cid, e)),
        }
    }
    for cid in &to_announce {
        announce_cid(backend, cid, embedded, &mut report);
    }
    print_seed_report(&report);
    Ok(Some(report))
}

fn print_seed_report(r: &ShareReport) {
    if r.artifacts.is_empty() && r.warnings.is_empty() {
        return;
    }
    eprintln!(
        "seeded: {} from {} ({} CID(s), pinned {}, provided {})",
        r.package,
        r.origin,
        r.artifacts.len(),
        r.pinned.len(),
        r.provided.len()
    );
    for a in &r.artifacts {
        eprintln!("  {} {}", a.kind, a.cid);
    }
    for w in &r.warnings {
        eprintln!("warning: {}", w);
    }
}

/// Опубликовать артефакты локального пакета и все полученные из сети
/// корневые CID (index/directory) в локальном kubo/IPFS:
/// добавить/запинить по CID и анонсировать provider-записи.
pub fn share_package(
    root: &RepoRoot,
    name: &str,
    ver: &str,
    origin: &str,
    extra_cids: &[String],
    consent: ShareConsent,
) -> Result<Option<ShareReport>> {
    let subject = format!("{}:{}", name, ver);
    if !consent.resolve(
        &format!("{} (из {})", subject, origin),
        super::config::client_share_mode(),
    )? {
        return Ok(None);
    }

    let mut artifacts = Vec::new();
    let mut visited = HashSet::new();
    collect_artifacts(root, name, ver, &mut visited, &mut artifacts)?;
    if artifacts.is_empty() && extra_cids.is_empty() {
        bail!(
            "share: no artifacts found for {}:{} in {}",
            name,
            ver,
            root.path.display()
        );
    }
    for a in &artifacts {
        let Some(path) = &a.path else {
            continue;
        };
        if !path.is_file() {
            bail!(
                "share: artifact file missing for {}:{} ({}): {}",
                name,
                ver,
                a.kind,
                path.display()
            );
        }
    }

    let backend = ipfs::backend_for_root(root)?;
    if !backend.is_available() {
        bail!(
            "cannot share {} via IPFS: backend `{}` is not available \
             (install/start kubo or configure [ipfs] backend)",
            subject,
            backend.label()
        );
    }
    let embedded = backend.embedded_store().is_some();

    let mut report = ShareReport {
        package: name.to_string(),
        version: ver.to_string(),
        origin: origin.to_string(),
        ..Default::default()
    };

    let mut seen = HashSet::new();
    let mut to_announce: Vec<String> = Vec::new();
    // Сначала root-CID того, что реально получено из сети (index / directory),
    // затем артефакты пакета (SIF/bundle/manifest/зависимости). Анонсируем
    // provider-записи только после успешного пиннинга всех артефактов.
    for cid in extra_cids {
        ipfs::validate_cid(cid)?;
        if !seen.insert(cid.clone()) {
            continue;
        }
        match backend.pin(cid, 600) {
            Ok(()) => {
                report.pinned.push(cid.clone());
                to_announce.push(cid.clone());
                report.artifacts.push(SharedArtifact {
                    kind: "index".into(),
                    path: None,
                    cid: cid.clone(),
                });
            }
            Err(e) => report
                .warnings
                .push(format!("pin received root {} failed: {:#}", cid, e)),
        }
    }

    for art in artifacts {
        let cid = pin_artifact(&backend, &art)?;
        if seen.insert(cid.clone()) {
            report.pinned.push(cid.clone());
            to_announce.push(cid.clone());
        }
        report.artifacts.push(SharedArtifact {
            kind: art.kind.to_string(),
            path: art.path,
            cid,
        });
    }

    for cid in &to_announce {
        announce_cid(&backend, cid, embedded, &mut report);
    }
    print_report(&report);
    Ok(Some(report))
}

fn announce_cid(backend: &Backend, cid: &str, embedded: bool, report: &mut ShareReport) {
    match backend.provide(cid) {
        Ok(()) => {
            if embedded {
                report.warnings.push(format!(
                    "provide {}: embedded backend has no DHT provider; \
                     pinned locally (serving via gateway/HTTP peers depends on config)",
                    cid
                ));
            } else {
                report.provided.push(cid.to_string());
            }
        }
        Err(e) => report
            .warnings
            .push(format!("provide {} failed (best-effort): {:#}", cid, e)),
    }
}

fn print_report(r: &ShareReport) {
    eprintln!(
        "shared: {}:{} via IPFS from {} ({} artifact(s), pinned {}, provided {})",
        r.package,
        r.version,
        r.origin,
        r.artifacts.len(),
        r.pinned.len(),
        r.provided.len()
    );
    for a in &r.artifacts {
        match &a.path {
            Some(p) => eprintln!("  {} {} ({})", a.kind, a.cid, p.display()),
            None => eprintln!("  {} {}", a.kind, a.cid),
        }
    }
    for w in &r.warnings {
        eprintln!("warning: {}", w);
    }
}

fn pin_artifact(backend: &Backend, art: &ArtifactSpec) -> Result<String> {
    let path = art
        .path
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("share: artifact {} has no path", art.kind))?;
    if let Some(exp) = &art.expected_cid {
        if backend.is_local_block(exp).unwrap_or(false) {
            backend
                .pin(exp, 600)
                .with_context(|| format!("pinning already local CID {} ({})", exp, art.kind))?;
            return Ok(exp.clone());
        }
    }
    let actual = backend
        .add_file(path, true, 600)
        .with_context(|| format!("adding {} ({}) to IPFS", path.display(), art.kind))?;
    if let Some(exp) = &art.expected_cid {
        if &actual != exp {
            if backend.is_local_block(exp).unwrap_or(false) {
                backend
                    .pin(exp, 600)
                    .with_context(|| format!("pinning local CID {} ({})", exp, art.kind))?;
                return Ok(exp.clone());
            }
            bail!(
                "IPFS CID mismatch for {} ({}): expected {}, got {}; \
                 refusing to announce a different object",
                path.display(),
                art.kind,
                exp,
                actual
            );
        }
    }
    Ok(actual)
}

fn collect_artifacts(
    root: &RepoRoot,
    name: &str,
    ver: &str,
    visited: &mut HashSet<(String, String)>,
    out: &mut Vec<ArtifactSpec>,
) -> Result<()> {
    if !visited.insert((name.to_string(), ver.to_string())) {
        return Ok(());
    }
    let pkg_dir = root.packages_dir().join(name).join(ver);
    let meta_path = pkg_dir.join("meta.json");
    if !meta_path.is_file() {
        bail!(
            "share: package {}:{} not found in local repository {}",
            name,
            ver,
            root.path.display()
        );
    }
    let text = std::fs::read_to_string(&meta_path)
        .with_context(|| format!("reading {}", meta_path.display()))?;
    let meta: MetaV1 =
        serde_json::from_str(&text).with_context(|| format!("parsing {}", meta_path.display()))?;

    if meta.is_bundle() {
        if let Some(sha) = &meta.bundle_sha256 {
            out.push(ArtifactSpec {
                kind: "bundle",
                path: Some(util::blob_path(&root.path, sha)),
                expected_cid: meta.ipfs_cid.clone(),
            });
        }
        if let Some(sha) = &meta.manifest_sha256 {
            out.push(ArtifactSpec {
                kind: "manifest",
                path: Some(util::blob_path(&root.path, sha)),
                expected_cid: meta.manifest_ipfs_cid.clone(),
            });
        }
        let manifest_path = pkg_dir.join("manifest.json");
        if let Ok(bytes) = std::fs::read(&manifest_path) {
            for (n, v) in manifest_repo_refs(&bytes) {
                if root
                    .packages_dir()
                    .join(&n)
                    .join(&v)
                    .join("meta.json")
                    .is_file()
                {
                    collect_artifacts(root, &n, &v, visited, out)?;
                }
            }
        }
    } else {
        let path = util::blob_path(&root.path, &meta.sif_sha256);
        let expected_cid = meta.ipfs_cid;
        out.push(ArtifactSpec {
            kind: "sif",
            path: Some(path),
            expected_cid,
        });
    }
    Ok(())
}

#[derive(serde::Deserialize)]
struct ManifestRef {
    resolved: String,
}

#[derive(serde::Deserialize)]
struct ManifestComponentRef {
    source: ManifestRef,
}

#[derive(serde::Deserialize)]
struct ManifestRefs {
    base: ManifestRef,
    #[serde(default)]
    components: Vec<ManifestComponentRef>,
}

fn manifest_repo_refs(bytes: &[u8]) -> Vec<(String, String)> {
    let Ok(manifest) = serde_json::from_slice::<ManifestRefs>(bytes) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let sources =
        std::iter::once(&manifest.base).chain(manifest.components.iter().map(|c| &c.source));
    for src in sources {
        if let Some(rest) = src.resolved.strip_prefix("repo:") {
            if let Some((name, ver)) = rest.split_once(':') {
                out.push((name.to_string(), ver.to_string()));
            }
        }
    }
    out
}
