use anyhow::{anyhow, bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

use super::model::*;

pub fn load_bundle(path: &Path) -> Result<BundleFile> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("bundle spec не читается: {}", path.display()))?;
    let mut value: toml::Value = toml::from_str(&text)
        .with_context(|| format!("bundle spec не парсится: {}", path.display()))?;
    crate::macros::expand_all(&mut value)
        .with_context(|| format!("expanding macros in {}", path.display()))?;
    let mut file: BundleFile = value
        .try_into()
        .with_context(|| format!("bundle spec не парсится: {}", path.display()))?;
    file.normalize()
        .with_context(|| format!("normalizing bundle {}", path.display()))?;

    if file.bundle.name.is_empty() {
        bail!("[bundle].name обязателен");
    }
    file.bundle.base.source.validate("[bundle.base].source")?;

    let mut seen = std::collections::HashSet::new();
    for c in &file.components {
        if c.name.is_empty() {
            bail!("[[components]].name обязателен");
        }
        if !seen.insert(c.name.clone()) {
            bail!("[[components]]: дубликат имени `{}`", c.name);
        }
        c.source.validate(&format!("component `{}`", c.name))?;
        for b in &c.bins {
            if b.name().is_empty() {
                bail!("component `{}`: bins: пустое имя", c.name);
            }
            if !b.binary().starts_with('/') {
                bail!(
                    "component `{}`: bins[{}]: path должен быть абсолютным",
                    c.name,
                    b.name()
                );
            }
            if !b.target().starts_with('/') {
                bail!(
                    "component `{}`: bins[{}]: target должен быть абсолютным",
                    c.name,
                    b.name()
                );
            }
        }
        for f in &c.files {
            f.validate(&format!("component `{}`", c.name))?;
        }
        for m in &c.mounts {
            if let MountSpec::Mapped(mt) = m {
                if mt.from.is_empty() {
                    bail!("component `{}`: mounts.from пустой", c.name);
                }
                if !mt.to.starts_with('/') {
                    bail!(
                        "component `{}`: mounts.to должен быть абсолютным: {}",
                        c.name,
                        mt.to
                    );
                }
            }
        }
        match c.mode() {
            ComponentMode::Chroot => {
                if let Some(b) = &c.bridge {
                    match b.as_str() {
                        // exec — запуск бинаря из rootfs satellite'а без
                        // chroot, в namespace base. Нужен для tofu: его
                        // local-exec должен видеть base-tools (ansible,
                        // qemu-img) и текущий проект.
                        "chroot" | "apptainer" | "exec" => {}
                        other => bail!(
                            "component `{}`: неизвестная стратегия bridge = `{}` \
                             (ожидается chroot, apptainer или exec)",
                            c.name,
                            other
                        ),
                    }
                }
                if c.socket_dir().is_some()
                    || c.state_dir().is_some()
                    || c.daemon().is_some()
                    || c.daemon_socket().is_some()
                {
                    bail!(
                        "component `{}`: socket_dir/state_dir/daemon применимы только \
                           при mode = \"instance\" или \"both\"",
                        c.name
                    );
                }
            }
            ComponentMode::Instance | ComponentMode::Both => {
                if !c.bins.is_empty() && c.mode() == ComponentMode::Instance {
                    bail!(
                        "component `{}`: `bins` требует mode = \"chroot\" или \"both\" \
                         (instance-компонент не имеет sandbox)",
                        c.name
                    );
                }
                if c.bridge.is_some() {
                    bail!(
                        "component `{}`: bridge несовместим с mode = instance/both",
                        c.name
                    );
                }
                if c.daemon().is_none() {
                    bail!(
                        "component `{}`: mode = instance/both требует `daemon`",
                        c.name
                    );
                }
                if c.daemon_socket().is_none() {
                    bail!(
                        "component `{}`: mode = instance/both требует `daemon_socket`",
                        c.name
                    );
                }
                if c.socket_dir().is_none() {
                    bail!(
                        "component `{}`: mode = instance/both требует `socket_dir`",
                        c.name
                    );
                }
            }
        }
        match (&c.daemon, &c.daemon_socket) {
            (Some(d), Some(_)) => {
                if d.trim().is_empty() {
                    bail!("component `{}`: `daemon` не может быть пустым", c.name);
                }
            }
            (Some(_), None) => bail!("component `{}`: `daemon` без `daemon_socket`", c.name),
            (None, Some(_)) => bail!("component `{}`: `daemon_socket` без `daemon`", c.name),
            (None, None) => {}
        }
    }

    let mut seen_ext = std::collections::HashSet::new();
    for e in &file.extensions {
        e.validate(&format!("extension `{}`", e.name))?;
        if !seen_ext.insert(e.name.clone()) {
            bail!("[[extensions]]: дубликат имени `{}`", e.name);
        }
    }
    Ok(file)
}

fn spec_newer_than_sif(spec: &Path, sif: &Path) -> bool {
    let sm = std::fs::metadata(spec).and_then(|m| m.modified()).ok();
    let im = std::fs::metadata(sif).and_then(|m| m.modified()).ok();
    match (sm, im) {
        (Some(s), Some(i)) => s > i,
        _ => false,
    }
}

/// 0.6.0: `spec = "..."` is universal. Three-tier classification:
/// - explicit path (`./x`, `/x`, `dir/x`, `~x`) — local file only;
/// - `x.appspec` — local first, then `x:latest` from repo;
/// - `x[:ver]` — repository ref.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SpecSource<'a> {
    LocalPath(&'a str),
    Ambiguous(&'a str),
    RepoRef(&'a str),
}

pub(crate) fn classify_spec_source(s: &str) -> SpecSource<'_> {
    if s.contains('/') || s.starts_with('.') || s.starts_with('~') {
        SpecSource::LocalPath(s)
    } else if s.ends_with(".appspec") {
        SpecSource::Ambiguous(s)
    } else {
        SpecSource::RepoRef(s)
    }
}

/// Repo ref if `spec` is a repository reference (`foo`, `foo:1.0`).
/// Ambiguous `foo.appspec` is *not* a repo ref: it may resolve locally.
pub(crate) fn source_repo_ref(src: &SourceSpec) -> Option<&str> {
    let s = src.spec.as_deref()?;
    match classify_spec_source(s) {
        SpecSource::RepoRef(_) => Some(s),
        _ => None,
    }
}

/// True if the TOML file is a `[bundle]` spec (not an app `[package]`).
pub(crate) fn is_bundle_spec_file(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    let Ok(v) = toml::from_str::<toml::Value>(&text) else {
        return false;
    };
    v.get("bundle").is_some() && v.get("package").is_none()
}

/// If a local spec has no SIF yet but the same package exists in the repo,
/// return its canonical repo ref. The local SIF, when present, always wins.
fn local_spec_repo_ref(sp: &Path, root: &crate::repo::layout::RepoRoot) -> Option<String> {
    let spec = crate::load_spec(sp).ok()?;
    let sif = sp
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(spec.sif_file());
    if sif.is_file() {
        return None;
    }
    let name = spec.package.name.to_ascii_lowercase();
    let ver_spec = match &spec.package.release {
        Some(r) => format!("{}-{}", spec.package.version, r),
        None => spec.package.version.clone(),
    };
    let text = std::fs::read_to_string(root.index_path()).ok()?;
    let index: crate::repo::meta::IndexV1 = serde_json::from_str(&text).ok()?;
    let (ver_key, v) =
        crate::repo::run_package::pick_version(&index, &name, Some(&ver_spec)).ok()?;
    if !crate::repo::util::blob_path(&root.path, &v.sif_sha256).is_file() {
        return None;
    }
    Some(format!("{name}:{ver_key}"))
}

/// Build (if needed) and return the SIF for a local spec path.
fn resolve_local_spec(
    sp: &Path,
    orig: &str,
    label: &str,
    allow_build: bool,
) -> Result<ResolvedSource> {
    if is_bundle_spec_file(sp) {
        bail!(
            "{label}: `{}` is a bundle; nested bundles are not supported \
             (use a separate `appspec run` or publish it as a repo package)",
            sp.display()
        );
    }
    let spec = crate::load_spec(sp)?;
    let sif = sp
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(spec.sif_file());
    let stale = sif.is_file() && spec_newer_than_sif(sp, &sif);
    if !sif.is_file() || stale {
        if !allow_build {
            if !sif.is_file() {
                bail!(
                    "{label}: SIF не собран: {}\n  appspec build {}",
                    sif.display(),
                    sp.display()
                );
            }
            crate::log(format!(
                "bundle: warning: {} старше spec {}; использую stale SIF (--no-build)",
                sif.display(),
                sp.display()
            ));
        } else {
            if stale {
                crate::log(format!(
                    "bundle: spec {} новее SIF {} — пересобираю",
                    sp.display(),
                    sif.display()
                ));
            }
            build_spec_via_self(sp, stale)?;
        }
    }
    if !sif.is_file() {
        bail!("{label}: после сборки SIF не найден: {}", sif.display());
    }
    let runtime = spec.runtime;
    let setup = runtime.setup.clone();
    Ok(ResolvedSource {
        sif,
        setup,
        runtime: Some(runtime),
        origin: format!("spec:{}", orig),
    })
}

#[allow(clippy::too_many_arguments)]
pub fn resolve_source(
    src: &SourceSpec,
    cache_dir: &Path,
    base_dir: &Path,
    allow_build: bool,
    label: &str,
    root: Option<&crate::repo::layout::RepoRoot>,
    trusted: &[crate::repo::sign::TrustedKey],
    allow_unsigned: bool,
) -> Result<ResolvedSource> {
    src.validate(label)?;

    if let Some(s) = &src.sif {
        let p = resolve_relative(s, base_dir);
        if !p.is_file() {
            bail!("{label}: SIF не найден: {}", p.display());
        }
        return Ok(ResolvedSource {
            sif: p,
            setup: None,
            runtime: None,
            origin: format!("sif:{s}"),
        });
    }
    if let Some(s) = &src.spec {
        match classify_spec_source(s) {
            SpecSource::LocalPath(_) => {
                let sp = resolve_relative(s, base_dir);
                if !sp.is_file() {
                    bail!("{label}: spec not found: {}", sp.display());
                }
                if let Some(rt) = root {
                    if let Some(r) = local_spec_repo_ref(&sp, rt) {
                        crate::log(format!(
                            "bundle: `{}`: SIF не собран, использую repo-пакет `{}`",
                            s, r
                        ));
                        return resolve_repo_source(&r, label, rt, trusted, allow_unsigned);
                    }
                }
                return resolve_local_spec(&sp, s, label, allow_build);
            }
            SpecSource::Ambiguous(_) => {
                let sp = resolve_relative(s, base_dir);
                if sp.is_file() {
                    if let Some(rt) = root {
                        if let Some(r) = local_spec_repo_ref(&sp, rt) {
                            crate::log(format!(
                                "bundle: `{}`: SIF не собран, использую repo-пакет `{}`",
                                s, r
                            ));
                            return resolve_repo_source(&r, label, rt, trusted, allow_unsigned);
                        }
                    }
                    return resolve_local_spec(&sp, s, label, allow_build);
                }
                let pkg = s.strip_suffix(".appspec").unwrap_or(s);
                if pkg.is_empty() {
                    bail!("{label}: invalid spec name `{}`", s);
                }
                let repo_ref = format!("{}:latest", pkg);
                crate::log(format!(
                    "bundle: `{}` not found locally, resolving as `{}` from repo",
                    s, repo_ref
                ));
                let rt = root.ok_or_else(|| {
                    anyhow!(
                        "{label}: `{}` not found locally and no repo configured \
                         (pass --repo, $APPSPEC_REPO, or server config `[repo].root`)",
                        s
                    )
                })?;
                return resolve_repo_source(&repo_ref, label, rt, trusted, allow_unsigned);
            }
            SpecSource::RepoRef(_) => {
                let rt = root.ok_or_else(|| {
                    anyhow!(
                        "{label}: `spec: {}` requires repo \
                         (pass --repo, $APPSPEC_REPO, or server config `[repo].root`)",
                        s
                    )
                })?;
                return resolve_repo_source(s, label, rt, trusted, allow_unsigned);
            }
        }
    }
    if let Some(c) = &src.cid {
        std::fs::create_dir_all(cache_dir)?;
        let cached = cache_dir.join(format!("{}.sif", sanitize_filename(c)));
        if cached.is_file() {
            return Ok(ResolvedSource {
                sif: cached,
                setup: None,
                runtime: None,
                origin: format!("cid:{c}"),
            });
        }
        if !allow_build {
            bail!("{label}: CID {c} не выкачан");
        }
        crate::log(format!("bundle: ipfs get {c} → {}", cached.display()));
        let status = Command::new("ipfs")
            .args(["get", c, "-o"])
            .arg(&cached)
            .status()
            .map_err(|e| anyhow!("не могу запустить `ipfs`: {e}"))?;
        if !status.success() || !cached.is_file() {
            bail!("{label}: `ipfs get {c}` не удался");
        }
        return Ok(ResolvedSource {
            sif: cached,
            setup: None,
            runtime: None,
            origin: format!("cid:{c}"),
        });
    }
    if let Some(m) = &src.manifest {
        let d = resolve_relative(m, base_dir);
        let mf = d.join("manifest.json");
        if !mf.is_file() {
            bail!("{label}: manifest.json не найден: {}", mf.display());
        }
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&mf)?)?;
        let sif = v
            .get("sif")
            .and_then(|x| x.as_str())
            .ok_or_else(|| anyhow!("{label}: manifest.json без `sif`"))?;
        let sif = PathBuf::from(sif);
        if !sif.is_file() {
            bail!("{label}: SIF из манифеста не найден");
        }
        return Ok(ResolvedSource {
            sif,
            setup: None,
            runtime: None,
            origin: format!("manifest:{m}"),
        });
    }
    if let Some(r) = &src.repo {
        let rt = root.ok_or_else(|| {
            anyhow!(
                "{label}: `repo:` source requires `--repo`, `$APPSPEC_REPO`, \
                 or server config `[repo].root`"
            )
        })?;
        return resolve_repo_source(r, label, rt, trusted, allow_unsigned);
    }
    unreachable!()
}

/// Recover a spec from SIF labels when `spec.appspec` is not present in the
/// repo (e.g. pulled from IPFS). Needed for `[runtime].setup` → base entry.
fn spec_from_sif_labels(sif: &Path) -> Option<crate::spec::Spec> {
    let labels = crate::repo::inspect::inspect(sif).ok()?;
    let b64 = labels.get("org.appspec.spec.content.base64")?;
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    let text = std::str::from_utf8(&bytes).ok()?;
    crate::load_spec_from_text(text).ok()
}

fn resolve_repo_source(
    pv: &str,
    label: &str,
    root: &crate::repo::layout::RepoRoot,
    trusted: &[crate::repo::sign::TrustedKey],
    allow_unsigned: bool,
) -> Result<ResolvedSource> {
    // 0.6.0: `foo`, `foo:latest`, `foo:1.0` and `foo:1.0-1` all go through
    // the same resolver as `appspec run`.
    let (name, ver) = pv.split_once(':').unwrap_or((pv, "latest"));
    let name = name.to_ascii_lowercase();
    let index_text = std::fs::read_to_string(root.index_path())
        .with_context(|| format!("reading {}", root.index_path().display()))?;
    crate::repo::sign::verify_remote_index(&index_text, trusted, allow_unsigned)
        .with_context(|| format!("{label}: verifying {}", root.index_path().display()))?;
    let index: crate::repo::meta::IndexV1 =
        serde_json::from_str(&index_text).with_context(|| "parsing repo index.json".to_string())?;
    let (ver_key, v) = crate::repo::run_package::pick_version(&index, &name, Some(ver))
        .map_err(|e| anyhow!("{label}: {:#}", e))?;
    let sif = crate::repo::util::blob_path(&root.path, &v.sif_sha256);
    if !sif.is_file() {
        bail!(
            "{label}: SIF blob missing: {} (run `appspec repo add` or `appspec repo pull`)",
            sif.display()
        );
    }
    // A1 (0.5.4): resolve spec via meta.spec_filename (fallback spec.appspec).
    let pkg_dir = root.packages_dir().join(&name).join(ver_key.as_str());
    let meta_path = pkg_dir.join("meta.json");
    let spec_filename = if meta_path.is_file() {
        std::fs::read_to_string(&meta_path)
            .ok()
            .and_then(|t| serde_json::from_str::<crate::repo::meta::MetaV1>(&t).ok())
            .map(|m| m.spec_filename)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "spec.appspec".into())
    } else {
        "spec.appspec".into()
    };
    let spec_path = pkg_dir.join(&spec_filename);
    let spec_path = if spec_path.is_file() {
        spec_path
    } else {
        // Fallback to canonical name for legacy repos.
        pkg_dir.join("spec.appspec")
    };
    let spec = crate::load_spec(&spec_path)
        .ok()
        .or_else(|| spec_from_sif_labels(&sif));
    let runtime = spec.map(|s| s.runtime);
    let setup = runtime.as_ref().and_then(|r| r.setup.clone());
    Ok(ResolvedSource {
        sif,
        setup,
        runtime,
        origin: format!("repo:{pv}"),
    })
}

pub fn resolve_base(
    base: &BaseSection,
    cache_dir: &Path,
    base_dir: &Path,
    allow_build: bool,
    root: Option<&crate::repo::layout::RepoRoot>,
    trusted: &[crate::repo::sign::TrustedKey],
    allow_unsigned: bool,
) -> Result<ResolvedBase> {
    let r = resolve_source(
        &base.source,
        cache_dir,
        base_dir,
        allow_build,
        "base",
        root,
        trusted,
        allow_unsigned,
    )?;
    let raw_setup = r.setup.as_deref().or(base.setup.as_deref()).unwrap_or("");
    let split = split_setup_at_final_exec(raw_setup);
    let entry = split.entry.or_else(|| base.entry.clone()).ok_or_else(|| {
        anyhow!("не удалось определить entry для base: задайте [bundle.base].entry = \"exec …\"")
    })?;
    Ok(ResolvedBase {
        sif: r.sif,
        pre: split.pre,
        entry,
        runtime: r.runtime,
        origin: r.origin,
    })
}

pub fn split_setup_at_final_exec(setup: &str) -> SplitSetup {
    let lines: Vec<&str> = setup.lines().collect();
    let mut exec_idx: Option<usize> = None;
    for (i, ln) in lines.iter().enumerate() {
        if ln.trim_start().starts_with("exec ") && !ln.starts_with(' ') && !ln.starts_with('\t') {
            exec_idx = Some(i);
        }
    }
    let Some(i) = exec_idx else {
        return SplitSetup {
            pre: setup.trim_end().to_string(),
            entry: None,
        };
    };
    let mut end = i + 1;
    while end < lines.len() {
        let prev = lines[end - 1].trim_end();
        if prev.ends_with('\\') {
            end += 1;
        } else {
            break;
        }
    }
    SplitSetup {
        pre: lines[..i].join("\n").trim_end().to_string(),
        entry: Some(lines[i..end].join("\n")),
    }
}

#[derive(Debug, Clone)]
pub struct SplitSetup {
    pub pre: String,
    pub entry: Option<String>,
}

pub fn resolve_file(
    fr: &FileRef,
    component: &str,
    base_dir: &Path,
    label: &str,
) -> Result<ResolvedFile> {
    fr.validate(label)?;
    let mode = fr.mode.unwrap_or(0o644);
    let (content, source) = if let Some(f) = &fr.from {
        let p = resolve_relative(f, base_dir);
        if !p.is_file() {
            bail!("{label}: файл не найден: {}", p.display());
        }
        // CHANGED: read (байты) вместо read_to_string (UTF-8).
        // Позволяет доставлять через [[components.files]] бинарники:
        // .apk, .jar, .vsix, .p12, .png, произвольные blob.
        (std::fs::read(&p)?, format!("file:{}", f))
    } else {
        // CHANGED: inline-контент в TOML — всегда текст, конвертируем в байты.
        (
            fr.content.clone().unwrap_or_default().into_bytes(),
            "inline".into(),
        )
    };
    Ok(ResolvedFile {
        to: fr.to.clone(),
        content,
        mode,
        source,
        scopes: fr.scopes(),
        component: component.to_string(),
        overwrite: fr.overwrite.unwrap_or(true),
    })
}

pub fn prepare_extension(
    ext: &Extension,
    cache_dir: &Path,
    base_dir: &Path,
    allow_fetch: bool,
) -> Result<PreparedExtension> {
    ext.validate(&format!("extension `{}`", ext.name))?;
    let ext_dir_root = cache_dir.join("extensions");
    std::fs::create_dir_all(&ext_dir_root)?;
    let kind = ext.kind();
    let (src_path, fp, source_label) =
        resolve_extension_source(ext, &ext_dir_root, base_dir, allow_fetch)?;
    match kind {
        ExtensionKind::File => prepare_as_file(ext, &src_path, &fp, &ext_dir_root, source_label),
        ExtensionKind::Vsix => {
            prepare_as_archive(ext, &src_path, &fp, &ext_dir_root, source_label, true)
        }
        ExtensionKind::Archive => {
            prepare_as_archive(ext, &src_path, &fp, &ext_dir_root, source_label, false)
        }
    }
}

fn resolve_extension_source(
    ext: &Extension,
    ext_dir_root: &Path,
    base_dir: &Path,
    allow_fetch: bool,
) -> Result<(PathBuf, String, String)> {
    if let Some(f) = &ext.file {
        let p = resolve_relative(f, base_dir);
        if !p.is_file() {
            bail!("extension `{}`: файл не найден: {}", ext.name, p.display());
        }
        let meta = std::fs::metadata(&p)?;
        let fp = format!(
            "file:{}|{}|{}",
            p.display(),
            meta.len(),
            meta.modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0)
        );
        return Ok((p, fp, format!("file:{}", f)));
    }
    if let Some(cid) = &ext.cid {
        let cached = ext_dir_root.join(format!("{}.bin", sanitize_filename(cid)));
        if !cached.is_file() {
            if !allow_fetch {
                bail!("extension `{}`: CID не выкачан", ext.name);
            }
            crate::log(format!("bundle: ipfs get {} → {}", cid, cached.display()));
            let st = Command::new("ipfs")
                .args(["get", cid, "-o"])
                .arg(&cached)
                .status()
                .map_err(|e| anyhow!("не могу запустить `ipfs`: {e}"))?;
            if !st.success() || !cached.is_file() {
                bail!("extension `{}`: `ipfs get {}` не удался", ext.name, cid);
            }
        }
        return Ok((cached, format!("cid:{}", cid), format!("cid:{}", cid)));
    }
    if let Some(url) = &ext.url {
        let base = url.rsplit('/').next().unwrap_or("extension.bin");
        let cached = ext_dir_root.join(sanitize_filename(base));
        if !cached.is_file() {
            if !allow_fetch {
                bail!("extension `{}`: url не скачан", ext.name);
            }
            crate::log(format!("bundle: download {} → {}", url, cached.display()));
            download_url(url, &cached)?;
        }
        return Ok((cached, format!("url:{}", url), format!("url:{}", url)));
    }
    let (dl_url, ver) = openvsx_lookup(&ext.name, allow_fetch)?;
    let cached = ext_dir_root.join(format!("{}-{}.vsix", ext.name, ver));
    if !cached.is_file() {
        if !allow_fetch {
            bail!("extension `{}`: v{} не скачан", ext.name, ver);
        }
        crate::log(format!(
            "bundle: download {} v{} → {}",
            ext.name,
            ver,
            cached.display()
        ));
        download_url(&dl_url, &cached)?;
    }
    Ok((
        cached,
        format!("openvsx:{}@{}", ext.name, ver),
        format!("openvsx:{}", ext.name),
    ))
}

/// `type = "file"`: скопировать файл в `<extensions>/`.
/// `<mount_dir>/<basename>` — то, что получит install-команда в `{file}`.
///
/// Если `src` уже лежит в `ext_dir_root` (URL/CID кэшируются туда же),
/// копировать «в самого себя» нельзя — иначе `remove_file(target)`
/// удалит `src`, и `copy(src, target)` упадёт с ENOENT.
fn prepare_as_file(
    ext: &Extension,
    src: &Path,
    fp: &str,
    ext_dir_root: &Path,
    source_label: String,
) -> Result<PreparedExtension> {
    let basename = src
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| sanitize_filename(&ext.name));
    let target = ext_dir_root.join(&basename);
    let fp_file = ext_dir_root.join(format!(".{}.fingerprint", basename));

    if target.is_file()
        && fp_file.is_file()
        && std::fs::read_to_string(&fp_file).ok().as_deref() == Some(fp)
    {
        return Ok(PreparedExtension {
            id: ext.name.clone(),
            version: "1".into(),
            path: target,
            kind: ExtensionKind::File,
            source: source_label,
            dependencies: Vec::new(),
            extension_pack: Vec::new(),
            engines_vscode: None,
            requires: ext.requires.clone(),
        });
    }

    if src != target {
        if target.is_file() {
            let _ = std::fs::remove_file(&target);
        }
        std::fs::copy(src, &target)
            .with_context(|| format!("copy {} → {}", src.display(), target.display()))?;
    }
    std::fs::write(&fp_file, fp)?;

    crate::log(format!(
        "bundle: extension prepared (file): {} → {}",
        ext.name,
        target.display()
    ));

    Ok(PreparedExtension {
        id: ext.name.clone(),
        version: "1".into(),
        path: target,
        kind: ExtensionKind::File,
        source: source_label,
        dependencies: Vec::new(),
        extension_pack: Vec::new(),
        engines_vscode: None,
        requires: ext.requires.clone(),
    })
}

/// `type = "vsix"` — распаковать `.vsix` в каталог
/// `<publisher>.<name>-<version>/` в `$BUNDLE_DIR/extensions/`. Этот каталог
/// монтируется в целевой `--extensions-dir` VSCodium — VSCodium подхватывает
/// расширения из подкаталогов без запуска `codium --install-extension`
/// (без X-сервера, без GUI).
///
/// `type = "archive"` — распаковать в каталог `<name>-archive/` в `$BUNDLE_DIR/extensions/`.
fn prepare_as_archive(
    ext: &Extension,
    src: &Path,
    fp: &str,
    ext_dir_root: &Path,
    source_label: String,
    parse_vsix: bool,
) -> Result<PreparedExtension> {
    let src_lower = src.to_string_lossy().to_ascii_lowercase();
    // CID/URL cache files may have no extension (`<cid>.bin`); `parse_vsix`
    // means the caller already knows it is a VSIX zip.
    let is_zip = parse_vsix || src_lower.ends_with(".zip") || src_lower.ends_with(".vsix");

    let tmp_root = ext_dir_root.join(format!(".tmp-extract-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_root);
    std::fs::create_dir_all(&tmp_root)?;

    let unpack_ok = if is_zip {
        if !which("unzip") {
            let _ = std::fs::remove_dir_all(&tmp_root);
            bail!("не найден `unzip` в PATH (нужен для .vsix / .zip)");
        }
        Command::new("unzip")
            .arg("-q")
            .arg(src)
            .arg("-d")
            .arg(&tmp_root)
            .status()
            .with_context(|| format!("spawn unzip {}", src.display()))?
            .success()
    } else {
        if !which("tar") {
            let _ = std::fs::remove_dir_all(&tmp_root);
            bail!("не найден `tar` в PATH (нужен для .tar.gz / .tgz)");
        }
        Command::new("tar")
            .arg("-xf")
            .arg(src)
            .arg("-C")
            .arg(&tmp_root)
            .status()
            .with_context(|| format!("spawn tar -xf {}", src.display()))?
            .success()
    };
    if !unpack_ok {
        let _ = std::fs::remove_dir_all(&tmp_root);
        bail!("распаковка {} завершилась с ошибкой", src.display());
    }

    let (full_id, version, dependencies, extension_pack, engines_vscode) = if parse_vsix {
        let pkg_path = tmp_root.join("extension/package.json");
        if !pkg_path.is_file() {
            let _ = std::fs::remove_dir_all(&tmp_root);
            bail!(
                "{}: нет extension/package.json — не похоже на .vsix \
                 (для другого формата используйте `type = \"file\"` или `type = \"archive\"`)",
                src.display()
            );
        }
        let pkg: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&pkg_path)?)?;
        let publisher = pkg
            .get("publisher")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow!("{}: нет publisher", src.display()))?;
        let name_pkg = pkg
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow!("{}: нет name", src.display()))?;
        let version = pkg
            .get("version")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow!("{}: нет version", src.display()))?;
        let full_id = format!("{}.{}", publisher, name_pkg);
        let deps: Vec<String> = pkg
            .get("extensionDependencies")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let pack: Vec<String> = pkg
            .get("extensionPack")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let engines = pkg
            .pointer("/engines/vscode")
            .and_then(|v| v.as_str())
            .map(str::to_owned);
        (full_id, version.to_string(), deps, pack, engines)
    } else {
        (ext.name.clone(), "1".into(), Vec::new(), Vec::new(), None)
    };

    // Для vsix target — КАТАЛОГ `<id>-<version>/`, чтобы VSCodium подхватил
    // его из `--extensions-dir`. Для archive — `<name>-archive/`.
    let target_name = if parse_vsix {
        format!("{}-{}", full_id, version)
    } else {
        format!("{}-archive", sanitize_filename(&ext.name))
    };
    let target = ext_dir_root.join(&target_name);
    let fp_file = ext_dir_root.join(format!(".{}.fingerprint", target_name));

    if target.is_dir()
        && fp_file.is_file()
        && std::fs::read_to_string(&fp_file).ok().as_deref() == Some(fp)
    {
        let _ = std::fs::remove_dir_all(&tmp_root);
        return Ok(PreparedExtension {
            id: full_id,
            version,
            path: target,
            kind: if parse_vsix {
                ExtensionKind::Vsix
            } else {
                ExtensionKind::Archive
            },
            source: source_label,
            dependencies,
            extension_pack,
            engines_vscode,
            requires: ext.requires.clone(),
        });
    }

    let content_src = if parse_vsix {
        tmp_root.join("extension")
    } else {
        tmp_root.clone()
    };
    if !content_src.is_dir() {
        let _ = std::fs::remove_dir_all(&tmp_root);
        bail!("{}: нет каталога с содержимым", src.display());
    }
    if target.exists() {
        let _ = std::fs::remove_dir_all(&target);
    }
    if std::fs::rename(&content_src, &target).is_err() {
        copy_dir_recursive(&content_src, &target)?;
    }
    std::fs::write(&fp_file, fp)?;
    let _ = std::fs::remove_dir_all(&tmp_root);

    crate::log(format!(
        "bundle: extension prepared ({}): {} v{} → {}",
        if parse_vsix { "vsix" } else { "archive" },
        full_id,
        version,
        target.display()
    ));

    Ok(PreparedExtension {
        id: full_id,
        version,
        path: target,
        kind: if parse_vsix {
            ExtensionKind::Vsix
        } else {
            ExtensionKind::Archive
        },
        source: source_label,
        dependencies,
        extension_pack,
        engines_vscode,
        requires: ext.requires.clone(),
    })
}

/// Remove prepared extension dirs/files that are not part of the current
/// bundle (cache is per-bundle, so stale versions can be dropped safely).
pub fn gc_extensions_cache(cache_dir: &Path, prepared: &[PreparedExtension]) {
    let dir = cache_dir.join("extensions");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut keep: std::collections::HashSet<String> = prepared
        .iter()
        .filter_map(|p| p.path.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    for name in keep.clone() {
        keep.insert(format!(".{name}.fingerprint"));
    }
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if keep.contains(&name) || name == "extensions.json" {
            continue;
        }
        let path = entry.path();
        let ok = if path.is_dir() {
            std::fs::remove_dir_all(&path).is_ok()
        } else {
            std::fs::remove_file(&path).is_ok()
        };
        if ok {
            removed += 1;
        }
    }
    if removed > 0 {
        crate::log(format!(
            "bundle: extension cache gc: removed {} stale entr{}",
            removed,
            if removed == 1 { "y" } else { "ies" }
        ));
    }
}

pub fn reset_extensions_index(cache_dir: &Path) {
    let idx = cache_dir.join("extensions/extensions.json");
    if idx.is_file() {
        let _ = std::fs::remove_file(&idx);
    }
}

fn openvsx_lookup(ext_id: &str, allow_fetch: bool) -> Result<(String, String)> {
    let (ns, name) = ext_id
        .split_once('.')
        .ok_or_else(|| anyhow!("ID должен быть publisher.name, получено `{ext_id}`"))?;
    if !allow_fetch {
        bail!("online extension `{ext_id}`: нужен appspec build без --no-build");
    }
    let api = format!("https://open-vsx.org/api/{}/{}/latest", ns, name);
    let body = http_get(&api).with_context(|| format!("Open VSX API: {api}"))?;
    let v: serde_json::Value = serde_json::from_str(&body)?;
    let dl = v
        .pointer("/files/download")
        .and_then(|x| x.as_str())
        .ok_or_else(|| anyhow!("{}: нет files.download", ext_id))?
        .to_string();
    let ver = v
        .get("version")
        .and_then(|x| x.as_str())
        .ok_or_else(|| anyhow!("{}: нет version", ext_id))?
        .to_string();
    Ok((dl, ver))
}

fn http_get(url: &str) -> Result<String> {
    if which("curl") {
        let out = Command::new("curl")
            .args(["-fsSL", "--max-time", "60", url])
            .output()?;
        if !out.status.success() {
            bail!("curl {} вернул {}", url, out.status);
        }
        return Ok(String::from_utf8(out.stdout)?);
    }
    if which("wget") {
        let out = Command::new("wget").args(["-q", "-O", "-", url]).output()?;
        if !out.status.success() {
            bail!("wget {} вернул {}", url, out.status);
        }
        return Ok(String::from_utf8(out.stdout)?);
    }
    bail!("ни curl, ни wget не найдены")
}

fn download_url(url: &str, dst: &Path) -> Result<()> {
    if let Some(p) = dst.parent() {
        std::fs::create_dir_all(p)?;
    }
    let tools: &[(&str, &[&str])] = &[
        ("curl", &["-fsSL", "--max-time", "300", "-o"]),
        ("wget", &["-q", "-O"]),
    ];
    for (tool, args) in tools {
        if !which(tool) {
            continue;
        }
        let status = Command::new(tool).args(*args).arg(dst).arg(url).status()?;
        if !status.success() || !dst.is_file() {
            let _ = std::fs::remove_file(dst);
            bail!("{tool} {url} не удался");
        }
        return Ok(());
    }
    bail!("ни curl, ни wget не найдены")
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

fn build_spec_via_self(spec_path: &Path, force: bool) -> Result<()> {
    let self_exe = std::env::current_exe().context("не могу определить путь к бинарю")?;
    crate::log(format!(
        "bundle: building {} ({})",
        spec_path.display(),
        if force {
            "spec новее SIF — пересборка"
        } else {
            "SIF отсутствует"
        }
    ));
    let mut cmd = Command::new(&self_exe);
    cmd.arg("build");
    if force {
        cmd.arg("--force");
    }
    cmd.arg(spec_path);
    let status = cmd.status()?;
    if !status.success() {
        bail!(
            "`appspec build {}` завершился с ошибкой",
            spec_path.display()
        );
    }
    Ok(())
}

pub fn resolve_relative(s: &str, base_dir: &Path) -> PathBuf {
    let expanded = expand_env(&tilde(s));
    let p = PathBuf::from(&expanded);
    if p.is_absolute() {
        return lexical_normalize(&p);
    }
    lexical_normalize(&base_dir.join(&p))
}

fn lexical_normalize(p: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

pub fn expand_env(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        match chars.peek().copied() {
            Some('{') => {
                chars.next();
                let mut name = String::new();
                while let Some(&c) = chars.peek() {
                    if c == '}' {
                        chars.next();
                        break;
                    }
                    name.push(c);
                    chars.next();
                }
                match std::env::var(&name) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => {
                        out.push_str("${");
                        out.push_str(&name);
                        out.push('}');
                    }
                }
            }
            Some(c0) if c0.is_ascii_alphabetic() || c0 == '_' => {
                let mut name = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_ascii_alphanumeric() || c == '_' {
                        name.push(c);
                        chars.next();
                    } else {
                        break;
                    }
                }
                match std::env::var(&name) {
                    Ok(v) => out.push_str(&v),
                    Err(_) => {
                        out.push('$');
                        out.push_str(&name);
                    }
                }
            }
            _ => out.push('$'),
        }
    }
    out
}

fn tilde(s: &str) -> String {
    if let Some(rest) = s.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return format!("{}/{}", home, rest);
        }
    }
    if s == "~" {
        if let Ok(home) = std::env::var("HOME") {
            return home;
        }
    }
    s.to_string()
}

pub fn sanitize_filename(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn bundle_cache_dir(bundle_name: &str) -> PathBuf {
    if let Ok(v) = std::env::var("APPSPEC_BUNDLE_CACHE") {
        if !v.is_empty() {
            return PathBuf::from(v).join(bundle_name);
        }
    }
    if let Ok(v) = std::env::var("XDG_CACHE_HOME") {
        if !v.is_empty() {
            return PathBuf::from(v).join("appspec/bundles").join(bundle_name);
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join(".cache/appspec/bundles")
            .join(bundle_name);
    }
    PathBuf::from("/tmp/appspec-bundles").join(bundle_name)
}

/// Persistent state bundle: home, логи и прочее, что не должно исчезать
/// при `appspec clean`. Не пересекается с cache (`bundle_cache_dir`).
pub fn bundle_state_dir(bundle_name: &str) -> PathBuf {
    if let Ok(v) = std::env::var("APPSPEC_BUNDLE_HOME") {
        if !v.is_empty() {
            return PathBuf::from(v).join(bundle_name);
        }
    }
    if let Ok(v) = std::env::var("XDG_DATA_HOME") {
        if !v.is_empty() {
            return PathBuf::from(v).join("appspec/bundles").join(bundle_name);
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home)
            .join(".local/share/appspec/bundles")
            .join(bundle_name);
    }
    PathBuf::from("/tmp/appspec-bundles-state").join(bundle_name)
}

fn which(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|p| p.join(name).is_file()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn has(tool: &str) -> bool {
        std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(tool).is_file()))
    }

    fn has_zip_tools() -> bool {
        has("zip") && has("unzip")
    }

    /// Собирает минимальный `.vsix` с `extension/package.json`.
    fn make_vsix(dst: &Path, publisher: &str, name: &str, version: &str) -> Result<()> {
        let build = dst
            .parent()
            .ok_or_else(|| anyhow!("no parent for {}", dst.display()))?
            .join(format!(".vsix-build-{}", std::process::id()));
        let inner = build.join("extension");
        let _ = std::fs::remove_dir_all(&build);
        std::fs::create_dir_all(&inner)?;
        let pkg = format!(r#"{{"publisher":"{publisher}","name":"{name}","version":"{version}"}}"#);
        std::fs::write(inner.join("package.json"), pkg)?;
        let st = Command::new("zip")
            .current_dir(&build)
            .args(["-qr"])
            .arg(dst)
            .arg("extension")
            .status()
            .map_err(|e| anyhow!("spawn zip: {e}"))?;
        let _ = std::fs::remove_dir_all(&build);
        if !st.success() {
            bail!("zip failed");
        }
        Ok(())
    }

    fn dummy_ext(name: &str) -> Extension {
        Extension {
            name: name.into(),
            r#type: None,
            file: None,
            cid: None,
            url: None,
            requires: Vec::new(),
        }
    }

    // -----------------------------------------------------------------------
    // prepare_as_file
    // -----------------------------------------------------------------------
    //
    // `type = "file"`: URL/CID кэшируются прямо в `<ext_dir>/<basename>`,
    // что совпадает с target. Старый код делал `remove_file(target)` —
    // это удаляло src, `copy(src, target)` падал с ENOENT. Сейчас проверяем
    // ветку `if src != target` для обоих сценариев.

    #[test]
    fn prepare_file_skips_copy_when_src_equals_target() {
        let tmp = tempfile::TempDir::new().unwrap();
        let ext_dir = tmp.path().join("extensions");
        std::fs::create_dir_all(&ext_dir).unwrap();
        let src = ext_dir.join("demo.oxt");
        std::fs::write(&src, b"fake-oxt").unwrap();

        let ext = dummy_ext("demo");
        let prep = prepare_as_file(&ext, &src, "fp-1", &ext_dir, "t".into())
            .expect("prepare_as_file must not fail when src == target");
        assert!(prep.path.is_file());
        assert_eq!(prep.path, src);
        assert_eq!(prep.kind, ExtensionKind::File);
        assert_eq!(std::fs::read(&prep.path).unwrap(), b"fake-oxt");

        let fp = ext_dir.join(".demo.oxt.fingerprint");
        assert!(fp.is_file());
        assert_eq!(std::fs::read_to_string(&fp).unwrap(), "fp-1");
    }

    #[test]
    fn prepare_file_copies_when_src_differs_from_target() {
        let tmp = tempfile::TempDir::new().unwrap();
        let ext_dir = tmp.path().join("extensions");
        std::fs::create_dir_all(&ext_dir).unwrap();
        let src = tmp.path().join("custom-name.oxt");
        std::fs::write(&src, b"oxt").unwrap();

        let ext = dummy_ext("grammalecte");
        let prep =
            prepare_as_file(&ext, &src, "fp-2", &ext_dir, "t".into()).expect("prepare_as_file");

        assert_ne!(prep.path, src);
        assert_eq!(prep.path, ext_dir.join("custom-name.oxt"));
        assert!(prep.path.is_file());
        assert!(src.is_file());
    }

    // -----------------------------------------------------------------------
    // prepare_as_archive (vsix) — распаковка в каталог `<id>-<ver>/`
    // -----------------------------------------------------------------------
    //
    // VSCodium сам подхватывает каталоги `<id>-<ver>/` из `--extensions-dir`,
    // `codium --install-extension` не нужен (и без X он зависает в GUI-режиме).
    // Поэтому target — КАТАЛОГ, а не `.vsix`-файл.
    // Исходный `.vsix` остаётся в `<ext_dir>/` как источник для инкрементальной
    // пересборки (fingerprint по size+mtime).

    #[test]
    fn prepare_vsix_extracts_to_dir() {
        if !has_zip_tools() {
            eprintln!("SKIP: zip/unzip не в PATH");
            return;
        }
        let tmp = tempfile::TempDir::new().unwrap();
        let ext_dir = tmp.path().join("extensions");
        std::fs::create_dir_all(&ext_dir).unwrap();

        // Имитация online (OpenVSX): src = <ext_dir>/<id>-<ver>.vsix.
        let src = ext_dir.join("demo.widget-1.0.0.vsix");
        make_vsix(&src, "demo", "widget", "1.0.0").unwrap();

        let ext = dummy_ext("demo.widget");
        let prep = prepare_as_archive(&ext, &src, "fp", &ext_dir, "t".into(), true)
            .expect("prepare_as_archive");

        // target — каталог, а не .vsix.
        assert!(
            prep.path.is_dir(),
            "path must be a directory: {:?}",
            prep.path
        );
        assert_eq!(prep.path, ext_dir.join("demo.widget-1.0.0"));
        // Basename заканчивается на `.0` (часть версии), поэтому проверять
        // `extension() == None` бессмысленно — is_dir() уже гарантирует,
        // что это каталог, а не файл.
        assert!(
            !prep.path.to_string_lossy().ends_with(".vsix"),
            "extracted dir must not carry .vsix suffix: {:?}",
            prep.path
        );
        // Содержимое `extension/` из .vsix теперь корень каталога.
        assert!(prep.path.join("package.json").is_file());
        // Исходный .vsix остаётся на месте (кэш для инкрементальности).
        assert!(src.is_file());
        // Fingerprint — рядом с каталогом, не внутри.
        let fp = ext_dir.join(".demo.widget-1.0.0.fingerprint");
        assert!(fp.is_file());
        assert_eq!(std::fs::read_to_string(&fp).unwrap(), "fp");
        // Метаданные из package.json.
        assert_eq!(prep.id, "demo.widget");
        assert_eq!(prep.version, "1.0.0");
        assert_eq!(prep.kind, ExtensionKind::Vsix);
    }

    #[test]
    fn prepare_vsix_idempotent_with_same_fingerprint() {
        if !has_zip_tools() {
            eprintln!("SKIP: zip/unzip не в PATH");
            return;
        }
        let tmp = tempfile::TempDir::new().unwrap();
        let ext_dir = tmp.path().join("extensions");
        std::fs::create_dir_all(&ext_dir).unwrap();
        let src = ext_dir.join("demo.widget-1.0.0.vsix");
        make_vsix(&src, "demo", "widget", "1.0.0").unwrap();

        let ext = dummy_ext("demo.widget");
        let p1 = prepare_as_archive(&ext, &src, "same", &ext_dir, "t".into(), true).unwrap();
        let p2 = prepare_as_archive(&ext, &src, "same", &ext_dir, "t".into(), true).unwrap();
        assert_eq!(p1.path, p2.path);
        assert!(p2.path.is_dir());
        assert!(p2.path.join("package.json").is_file());
    }

    #[test]
    fn prepare_vsix_refreshes_dir_when_fingerprint_differs() {
        if !has_zip_tools() {
            eprintln!("SKIP: zip/unzip не в PATH");
            return;
        }
        let tmp = tempfile::TempDir::new().unwrap();
        let ext_dir = tmp.path().join("extensions");
        std::fs::create_dir_all(&ext_dir).unwrap();
        let src = ext_dir.join("demo.widget-1.0.0.vsix");
        make_vsix(&src, "demo", "widget", "1.0.0").unwrap();

        let ext = dummy_ext("demo.widget");
        let _ = prepare_as_archive(&ext, &src, "old-fp", &ext_dir, "t".into(), true).unwrap();

        // Ставим «мусор» внутри — при смене fingerprint он должен быть удалён
        // вместе с каталогом и заменён свежим содержимым.
        std::fs::write(ext_dir.join("demo.widget-1.0.0/MARKER"), b"stale").unwrap();

        let p = prepare_as_archive(&ext, &src, "new-fp", &ext_dir, "t".into(), true).unwrap();
        assert!(!p.path.join("MARKER").exists(), "stale dir must be removed");
        assert!(p.path.join("package.json").is_file());
    }
}

// ===========================================================================
// Регресс-тесты для `String → Vec<u8>` в `ResolvedFile.content`.
// ===========================================================================

#[cfg(test)]
mod content_tests {
    use super::*;
    use crate::bundle::model::FileRef;

    /// `.bin` (256 байт, невалидный UTF-8) должен читаться как Vec<u8>
    /// без искажений — регресс на `read_to_string`.
    #[test]
    fn resolve_file_reads_binary_bytes_exactly() {
        let tmp = tempfile::TempDir::new().unwrap();
        let bin = tmp.path().join("blob.bin");
        // 0x00..=0xFF — гарантированно невалидный UTF-8
        let bytes: Vec<u8> = (0u16..=255).map(|b| b as u8).collect();
        std::fs::write(&bin, &bytes).unwrap();

        let fr = FileRef {
            to: "/tmp/blob.bin".into(),
            from: Some("blob.bin".into()),
            content: None,
            mode: None,
            scope: None,
            overwrite: None,
        };
        let r = resolve_file(&fr, "test", tmp.path(), "test").unwrap();
        assert_eq!(r.content, bytes, "binary content must not be altered");
        assert_eq!(r.content.len(), 256);
        assert_eq!(r.source, "file:blob.bin");
    }

    /// Inline-контент (`content = "..."`) в TOML должен конвертироваться
    /// в Vec<u8> через `.into_bytes()` — байт-в-байт.
    #[test]
    fn resolve_file_inline_content_roundtrips_utf8() {
        let tmp = tempfile::TempDir::new().unwrap();
        let fr = FileRef {
            to: "/tmp/inline.txt".into(),
            from: None,
            content: Some("hello, world\n".into()),
            mode: Some(0o600),
            scope: None,
            overwrite: None,
        };
        let r = resolve_file(&fr, "test", tmp.path(), "test").unwrap();
        assert_eq!(r.content, b"hello, world\n");
        assert_eq!(r.mode, 0o600);
        assert_eq!(r.source, "inline");
    }

    /// Пустой inline-контент (`content = ""`) → пустой Vec<u8>, не паника.
    /// NB: `content: None, from: None` — невалидный FileRef (validate
    /// отвергает), поэтому проверяем именно `content: Some("")`.
    #[test]
    fn resolve_file_empty_inline_is_empty_bytes() {
        let tmp = tempfile::TempDir::new().unwrap();
        let fr = FileRef {
            to: "/tmp/empty".into(),
            from: None,
            content: Some(String::new()), // ← было None
            mode: None,
            scope: None,
            overwrite: None,
        };
        let r = resolve_file(&fr, "test", tmp.path(), "test").unwrap();
        assert!(r.content.is_empty());
        assert_eq!(r.source, "inline");
    }

    /// Дополнительно: `content: None, from: None` — это ошибка валидации,
    /// а не пустой файл. Регресс на `validate`.
    #[test]
    fn resolve_file_rejects_no_source() {
        let tmp = tempfile::TempDir::new().unwrap();
        let fr = FileRef {
            to: "/tmp/x".into(),
            from: None,
            content: None,
            mode: None,
            scope: None,
            overwrite: None,
        };
        let err = resolve_file(&fr, "test", tmp.path(), "test").unwrap_err();
        assert!(err.to_string().contains("ровно одно"), "unexpected: {err}");
    }

    /// Многострочный inline-контент (типичный `setup`-скрипт) должен
    /// сохранять \n как байты 0x0A.
    #[test]
    fn resolve_file_multiline_inline_preserves_newlines() {
        let tmp = tempfile::TempDir::new().unwrap();
        let body = "#!/bin/sh\nset -eu\necho hi\n";
        let fr = FileRef {
            to: "/tmp/script.sh".into(),
            from: None,
            content: Some(body.into()),
            mode: Some(0o755),
            scope: None,
            overwrite: None,
        };
        let r = resolve_file(&fr, "test", tmp.path(), "test").unwrap();
        assert_eq!(r.content, body.as_bytes());
        assert_eq!(r.content.iter().filter(|b| **b == b'\n').count(), 3);
        assert_eq!(r.mode, 0o755);
    }

    /// Каталог в `from` — ошибка (не паника), `is_file()` в резолвере.
    #[test]
    fn resolve_file_rejects_directory() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = tmp.path().join("somedir");
        std::fs::create_dir_all(&dir).unwrap();

        let fr = FileRef {
            to: "/tmp/x".into(),
            from: Some("somedir".into()),
            content: None,
            mode: None,
            scope: None,
            overwrite: None,
        };
        let err = resolve_file(&fr, "test", tmp.path(), "test").unwrap_err();
        assert!(err.to_string().contains("файл не найден"));
    }

    /// Файл, содержащий NUL (0x00) — `read_to_string` бы упал,
    /// `read` — нет. Регресс на «один битый байт ломает весь bundle».
    #[test]
    fn resolve_file_tolerates_embedded_nul() {
        let tmp = tempfile::TempDir::new().unwrap();
        let bin = tmp.path().join("nul.bin");
        std::fs::write(&bin, b"abc\x00def\x00ghi").unwrap();

        let fr = FileRef {
            to: "/tmp/nul.bin".into(),
            from: Some("nul.bin".into()),
            content: None,
            mode: None,
            scope: None,
            overwrite: None,
        };
        let r = resolve_file(&fr, "test", tmp.path(), "test").unwrap();
        assert_eq!(r.content, b"abc\x00def\x00ghi");
    }

    #[test]
    fn extension_cache_gc_keeps_current_and_removes_stale() {
        let tmp = tempfile::TempDir::new().unwrap();
        let ext = tmp.path().join("extensions");
        std::fs::create_dir_all(ext.join("keep-1.0")).unwrap();
        std::fs::write(ext.join("keep-1.0/package.json"), b"{}").unwrap();
        std::fs::create_dir_all(ext.join("stale-0.9")).unwrap();
        std::fs::create_dir_all(ext.join(".tmp-extract-123")).unwrap();
        std::fs::write(ext.join("old.bin"), b"x").unwrap();

        let prepared = PreparedExtension {
            id: "keep".into(),
            version: "1.0".into(),
            path: ext.join("keep-1.0"),
            kind: ExtensionKind::Vsix,
            source: "test".into(),
            dependencies: Vec::new(),
            extension_pack: Vec::new(),
            engines_vscode: None,
            requires: Vec::new(),
        };
        gc_extensions_cache(tmp.path(), &[prepared]);
        assert!(ext.join("keep-1.0").is_dir());
        assert!(!ext.join("stale-0.9").exists());
        assert!(!ext.join(".tmp-extract-123").exists());
        assert!(!ext.join("old.bin").exists());
    }
}
