use anyhow::{anyhow, bail, Context, Result};
use std::path::{Path, PathBuf};

use super::http::http_request;
use super::layout::RepoRoot;
use super::meta::{IndexV1, IndexVersion, MetaV1};
use super::util::{atomic_write, blob_path, sha256_hex};

pub struct PullOpts {
    /// Упорядоченный список источников (fallback chain).
    /// Каждый элемент: PATH | http://… | ipns://NAME | ipfs://CID | oci://…
    /// Пустой — ошибка (нужен хотя бы один).
    pub sources: Vec<String>,
    pub via: Option<String>, // "ipfs" (legacy)
    pub spec_only: bool,
    pub sif_out: Option<PathBuf>,
    pub trusted_key: Option<PathBuf>,
    pub allow_unsigned: bool,
    /// Разрешение пользователя сделать полученный из сети IPFS/IPNS пакет
    /// доступным через локальный kubo/IPFS (pin + provider announce).
    pub share_consent: super::share::ShareConsent,
}
pub fn pull(local_root: &RepoRoot, name_ver: &str, opts: PullOpts) -> Result<()> {
    let (name, ver) = name_ver
        .split_once(':')
        .ok_or_else(|| anyhow!("expected NAME:VERSION-RELEASE, got `{}`", name_ver))?;
    let name = name.to_ascii_lowercase();

    if !opts.sources.is_empty() && opts.via.is_some() {
        bail!("--from/sources and --via are mutually exclusive");
    }

    if !opts.sources.is_empty() {
        let mut errors: Vec<String> = Vec::new();
        for (i, src) in opts.sources.iter().enumerate() {
            match pull_one(local_root, &name, ver, src, &opts) {
                Ok(extra_cids) => {
                    if super::share::is_network_origin(src)
                        && !opts.spec_only
                        && opts.sif_out.is_none()
                    {
                        let _ = super::share::maybe_share_after_pull(
                            local_root,
                            &name,
                            ver,
                            src,
                            &extra_cids,
                            opts.share_consent,
                        )?;
                    }
                    return Ok(());
                }
                Err(e) => {
                    let msg = format!("source #{} `{}`: {:#}", i + 1, src, e);
                    if opts.sources.len() > 1 {
                        eprintln!("warning: {msg}; trying next source");
                    }
                    errors.push(msg);
                }
            }
        }
        bail!(
            "all {} pull source(s) failed for {}:{}:\n  {}",
            errors.len(),
            name,
            ver,
            errors.join("\n  ")
        );
    }

    if opts.via.as_deref() == Some("ipfs") {
        pull_via_ipfs(local_root, &name, ver, &opts)?;
        if !opts.spec_only && opts.sif_out.is_none() {
            let _ = super::share::maybe_share_after_pull(
                local_root,
                &name,
                ver,
                "ipfs (via local index)",
                &[],
                opts.share_consent,
            )?;
        }
        return Ok(());
    }

    bail!("repo pull requires --from URL|PATH|ipns://, --profile NAME, or --via ipfs")
}

fn pull_one(
    local_root: &RepoRoot,
    name: &str,
    ver: &str,
    from: &str,
    opts: &PullOpts,
) -> Result<Vec<String>> {
    if let Some(url) = from.strip_prefix("oci://") {
        let full = format!("oci://{}", url);
        pull_from_oci(local_root, name, ver, &full, opts)?;
        return Ok(Vec::new());
    }
    if from.starts_with("https://") {
        bail!("https:// not supported in v1 (use http:// or reverse proxy)");
    }
    if let Some(cid) = from.strip_prefix("ipfs://") {
        pull_from_ipfs_index(local_root, name, ver, cid, opts)?;
        return Ok(vec![cid.to_string()]);
    }
    if let Some(ipns) = from.strip_prefix("ipns://") {
        let index_cid = pull_from_ipns(local_root, name, ver, ipns, opts)?;
        return Ok(index_cid.into_iter().collect());
    }
    if super::overlay::is_overlay_url(from) {
        let normalized = super::overlay::normalize_http_url(from)?;
        pull_from_http(local_root, name, ver, &normalized, opts)?;
        return Ok(Vec::new());
    }
    if from.starts_with("http://") {
        pull_from_http(local_root, name, ver, from, opts)?;
        return Ok(Vec::new());
    }
    pull_from_path(local_root, name, ver, Path::new(from), opts)?;
    Ok(Vec::new())
}
// ===========================================================================
// HTTP
// ===========================================================================

fn pull_from_http(
    local_root: &RepoRoot,
    name: &str,
    ver: &str,
    base_url: &str,
    opts: &PullOpts,
) -> Result<()> {
    let base = base_url.trim_end_matches('/');

    let url = format!("{}/index.json", base);
    let (status, _h, body) = http_request(&url, "GET", &[], None)?;
    if status != 200 {
        bail!("GET {} returned {}", url, status);
    }

    let index_text = std::str::from_utf8(&body).context("remote index.json is not valid UTF-8")?;
    let trusted = super::sign::load_trusted_keys(opts.trusted_key.as_deref())?;
    super::sign::verify_remote_index(index_text, &trusted, opts.allow_unsigned)?;

    let index: IndexV1 = serde_json::from_str(index_text).context("parsing remote index.json")?;

    let pkg = index
        .packages
        .get(name)
        .ok_or_else(|| anyhow!("package `{}` not in remote index", name))?;
    let v = pkg
        .versions
        .get(ver)
        .ok_or_else(|| anyhow!("{}:{} not in remote index", name, ver))?;
    if v.is_bundle() {
        return pull_bundle_from_http(local_root, name, ver, base, v, opts);
    }

    let spec_url = format!("{}/packages/{}/{}/spec.appspec", base, name, ver);
    let (s, _h, spec_body) = http_request(&spec_url, "GET", &[], None)?;
    if s != 200 {
        bail!("GET {} returned {}", spec_url, s);
    }
    let actual_spec_sha = sha256_hex(&spec_body);
    if actual_spec_sha != v.spec_sha256 {
        bail!(
            "spec sha256 mismatch: expected {}, got {}",
            v.spec_sha256,
            actual_spec_sha
        );
    }

    let meta = build_meta(name, v);

    if opts.spec_only {
        write_version(local_root, name, ver, &spec_body, &meta, None)?;
        let _ = super::index_build::rebuild_all(local_root);
        println!("pulled spec: {}:{}", name, ver);
        return Ok(());
    }

    let ab = &v.sif_sha256[..2];
    let rest = &v.sif_sha256[2..];
    let blob_url = format!("{}/blobs/sha256/{}/{}", base, ab, rest);
    let (bs, _h, blob_body) = http_request(&blob_url, "GET", &[], None)?;
    if bs != 200 {
        bail!("GET {} returned {}", blob_url, bs);
    }
    let actual_sha = sha256_hex(&blob_body);
    if actual_sha != v.sif_sha256 {
        bail!(
            "blob sha256 mismatch: expected {}, got {}",
            v.sif_sha256,
            actual_sha
        );
    }

    if let Some(out) = &opts.sif_out {
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p)?;
        }
        atomic_write(out, &blob_body)?;
        println!("pulled: {}:{} → {}", name, ver, out.display());
        return Ok(());
    }

    write_version(local_root, name, ver, &spec_body, &meta, Some(&blob_body))?;
    // E-icon: скачать иконку, если она объявлена в meta.json.
    if let Some(icon_name) = &meta.icon_filename {
        let icon_url = format!("{}/packages/{}/{}/{}", base, name, ver, icon_name);
        match http_request(&icon_url, "GET", &[], None) {
            Ok((200, _h, body)) => {
                let dir = local_root.packages_dir().join(name).join(ver);
                atomic_write(&dir.join(icon_name), &body)?;
            }
            Ok((s, _, _)) => {
                eprintln!("warning: icon {} returned status {}, skipping", icon_url, s);
            }
            Err(e) => {
                eprintln!("warning: cannot fetch icon {}: {:#}", icon_url, e);
            }
        }
    }
    let _ = super::index_build::rebuild_all(local_root);
    println!("pulled: {}:{}", name, ver);
    Ok(())
}

// ===========================================================================
// Локальный путь
// ===========================================================================

fn pull_from_path(
    local_root: &RepoRoot,
    name: &str,
    ver: &str,
    from: &Path,
    opts: &PullOpts,
) -> Result<()> {
    let src_root = RepoRoot::open(from)
        .with_context(|| format!("opening source repo at {}", from.display()))?;
    let meta_path = src_root
        .packages_dir()
        .join(name)
        .join(ver)
        .join("meta.json");
    if !meta_path.is_file() {
        bail!("not found in {}: {}:{}", from.display(), name, ver);
    }
    let meta: MetaV1 = serde_json::from_str(&std::fs::read_to_string(&meta_path)?)?;
    if meta.is_bundle() {
        return pull_bundle_from_path(local_root, name, ver, &src_root, &meta, opts);
    }
    let spec_src = meta_path.parent().unwrap().join("spec.appspec");
    let blob_src = super::util::blob_path(&src_root.path, &meta.sif_sha256);

    if opts.spec_only {
        let spec = std::fs::read(&spec_src)?;
        write_version(local_root, name, ver, &spec, &meta, None)?;
        let _ = super::index_build::rebuild_all(local_root);
        println!("pulled spec: {}:{}", name, ver);
        return Ok(());
    }

    if let Some(out) = &opts.sif_out {
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::copy(&blob_src, out)?;
        println!("pulled: {}:{} → {}", name, ver, out.display());
        return Ok(());
    }

    let spec = std::fs::read(&spec_src)?;
    let blob = std::fs::read(&blob_src)?;
    write_version(local_root, name, ver, &spec, &meta, Some(&blob))?;
    // E-icon: копировать иконку из source-репозитория.
    if let Some(icon_name) = &meta.icon_filename {
        let src_icon = meta_path.parent().unwrap().join(icon_name);
        if src_icon.is_file() {
            let dst_dir = local_root.packages_dir().join(name).join(ver);
            std::fs::create_dir_all(&dst_dir)?;
            std::fs::copy(&src_icon, dst_dir.join(icon_name)).with_context(|| {
                format!("copy icon {} → {}", src_icon.display(), dst_dir.display())
            })?;
        }
    }
    let _ = super::index_build::rebuild_all(local_root);
    println!("pulled: {}:{}", name, ver);
    Ok(())
}

// ===========================================================================
// IPFS: локальный index → ipfs_cid → ipfs cat
// ===========================================================================

fn pull_via_ipfs(local_root: &RepoRoot, name: &str, ver: &str, opts: &PullOpts) -> Result<()> {
    let backend = super::ipfs::backend_for_root(local_root)?;
    if !backend.is_available() {
        bail!(
            "`{}` not found in PATH; required for --via ipfs",
            super::ipfs::ipfs_bin()
        );
    }

    let index_text = std::fs::read_to_string(local_root.index_path())
        .context("local index.json missing; pull --via ipfs needs a local index")?;
    let index: IndexV1 = serde_json::from_str(&index_text)?;

    let pkg = index
        .packages
        .get(name)
        .ok_or_else(|| anyhow!("package `{}` not in local index", name))?;
    let v = pkg
        .versions
        .get(ver)
        .ok_or_else(|| anyhow!("{}:{} not in local index", name, ver))?;
    if v.is_bundle() {
        return pull_bundle_from_ipfs(local_root, name, ver, v, &index, None, opts);
    }

    let cid = v.ipfs_cid.as_deref().ok_or_else(|| {
        anyhow!(
            "no ipfs_cid for {}:{} — first `appspec repo add --pin-ipfs` \
         or `appspec repo publish-index` and re-add",
            name,
            ver
        )
    })?;

    pull_blob_from_ipfs(local_root, name, ver, cid, v, opts)
}

// ===========================================================================
// IPFS: index-cid → index.json → ipfs_cid → ipfs cat
// ===========================================================================

fn pull_from_ipfs_index(
    local_root: &RepoRoot,
    name: &str,
    ver: &str,
    index_cid: &str,
    opts: &PullOpts,
) -> Result<()> {
    let backend = super::ipfs::backend_for_root(local_root)?;
    super::ipfs::validate_cid(index_cid)?;
    let (index_bytes, _is_dir) = super::ipfs::fetch_index_for_cid_with(&backend, index_cid)
        .with_context(|| format!("ipfs cat {} (index.json)", index_cid))?;
    let index_text =
        std::str::from_utf8(&index_bytes).context("parsing IPFS index.json: not valid UTF-8")?;

    let trusted = super::sign::load_trusted_keys(opts.trusted_key.as_deref())?;
    super::sign::verify_remote_index(index_text, &trusted, opts.allow_unsigned)?;

    let index: IndexV1 = serde_json::from_str(index_text).context("parsing IPFS index.json")?;

    let pkg = index
        .packages
        .get(name)
        .ok_or_else(|| anyhow!("package `{}` not in IPFS index", name))?;
    let v = pkg
        .versions
        .get(ver)
        .ok_or_else(|| anyhow!("{}:{} not in IPFS index", name, ver))?;
    if v.is_bundle() {
        return pull_bundle_from_ipfs(local_root, name, ver, v, &index, Some(index_cid), opts);
    }

    let cid = v.ipfs_cid.as_deref().ok_or_else(|| {
        anyhow!(
            "no ipfs_cid for {}:{} in IPFS index — publisher must run \
         `appspec repo add --pin-ipfs`",
            name,
            ver
        )
    })?;

    pull_blob_from_ipfs(local_root, name, ver, cid, v, opts)
}

// ===========================================================================
// общая часть IPFS-pull
// ===========================================================================

fn pull_from_ipns(
    local_root: &RepoRoot,
    name: &str,
    ver: &str,
    ipns_name: &str,
    opts: &PullOpts,
) -> Result<Option<String>> {
    let backend = super::ipfs::backend_for_root(local_root)?;
    let (index_bytes, index_cid, _is_dir) =
        super::ipfs::fetch_ipns_index_with(&backend, ipns_name, super::ipfs::default_timeout())
            .with_context(|| format!("resolve ipns://{}", ipns_name))?;
    let index_text =
        std::str::from_utf8(&index_bytes).context("IPNS index.json is not valid UTF-8")?;

    let trusted = super::sign::load_trusted_keys(opts.trusted_key.as_deref())?;
    super::sign::verify_remote_index(index_text, &trusted, opts.allow_unsigned)?;

    let index: IndexV1 = serde_json::from_str(index_text).context("parsing IPNS index.json")?;

    let pkg = index.packages.get(name).ok_or_else(|| {
        anyhow!(
            "package `{}` not in IPNS index (ipns://{})",
            name,
            ipns_name
        )
    })?;
    let v = pkg
        .versions
        .get(ver)
        .ok_or_else(|| anyhow!("{}:{} not in IPNS index (ipns://{})", name, ver, ipns_name))?;
    if v.is_bundle() {
        pull_bundle_from_ipfs(local_root, name, ver, v, &index, index_cid.as_deref(), opts)?;
        return Ok(index_cid);
    }

    let cid = v.ipfs_cid.as_deref().ok_or_else(|| {
        anyhow!(
            "no ipfs_cid for {}:{} in IPNS index — publisher must              re-add with appspec 0.4.4+ or run `repo reindex --backfill-cid`",
            name,
            ver
        )
    })?;

    pull_blob_from_ipfs(local_root, name, ver, cid, v, opts)?;
    Ok(index_cid)
}
fn pull_blob_from_ipfs(
    local_root: &RepoRoot,
    name: &str,
    ver: &str,
    cid: &str,
    v: &IndexVersion,
    opts: &PullOpts,
) -> Result<()> {
    let backend = super::ipfs::backend_for_root(local_root)?;
    super::ipfs::validate_cid(cid)?;

    let blob_bytes = super::ipfs::cat_or_gateway_with(&backend, cid)
        .with_context(|| format!("ipfs cat {}", cid))?;
    let actual_sha = sha256_hex(&blob_bytes);
    if actual_sha != v.sif_sha256 {
        bail!(
            "blob sha256 mismatch from IPFS: expected {}, got {} (cid {})",
            v.sif_sha256,
            actual_sha,
            cid
        );
    }

    if let Some(out) = &opts.sif_out {
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p)?;
        }
        atomic_write(out, &blob_bytes)?;
        println!("pulled: {}:{} → {} (cid {})", name, ver, out.display(), cid);
        return Ok(());
    }

    let meta = build_meta(name, v);
    if opts.spec_only {
        let tmp = std::env::temp_dir().join(format!(
            "appspec-spec-only-{}-{}.sif",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        atomic_write(&tmp, &blob_bytes)?;
        let spec = spec_bytes_from_sif(&tmp);
        let _ = std::fs::remove_file(&tmp);
        let spec = spec?;
        write_version(local_root, name, ver, &spec, &meta, None)?;
        let _ = super::index_build::rebuild_all(local_root);
        println!("pulled spec: {}:{} (cid {})", name, ver, cid);
        return Ok(());
    }

    write_version(local_root, name, ver, b"", &meta, Some(&blob_bytes))?;

    let spec_path = local_root
        .packages_dir()
        .join(name)
        .join(ver)
        .join("spec.appspec");
    if !spec_path.is_file() || std::fs::metadata(&spec_path)?.len() == 0 {
        eprintln!(
            "warning: spec.appspec для {}:{} не восстановлен из IPFS; \
             используйте `pull --from http://... --spec-only`",
            name, ver
        );
        let _ = std::fs::remove_file(&spec_path);
        // Keep meta.json: the SIF blob is enough for `bundle run`, and
        // dropping meta would also drop the package from index.json.
    }

    let _ = super::index_build::rebuild_all(local_root);
    println!("pulled: {}:{} (cid {})", name, ver, cid);
    Ok(())
}

// ===========================================================================
// helpers
// ===========================================================================

fn write_version(
    local_root: &RepoRoot,
    name: &str,
    ver: &str,
    spec: &[u8],
    meta: &MetaV1,
    blob: Option<&[u8]>,
) -> Result<()> {
    let dir = local_root.packages_dir().join(name).join(ver);
    std::fs::create_dir_all(&dir)?;
    if !spec.is_empty() {
        atomic_write(&dir.join("spec.appspec"), spec)?;
    }
    atomic_write(&dir.join("meta.json"), &serde_json::to_vec_pretty(meta)?)?;
    if let Some(b) = blob {
        let blob_path = super::util::blob_path(&local_root.path, &meta.sif_sha256);
        if let Some(p) = blob_path.parent() {
            std::fs::create_dir_all(p)?;
        }
        atomic_write(&blob_path, b)?;
    }
    Ok(())
}

/// Recover the original `.appspec` from SIF labels (needs apptainer).
fn spec_bytes_from_sif(sif: &Path) -> Result<Vec<u8>> {
    let labels = super::inspect::inspect(sif)
        .with_context(|| format!("inspecting {} to recover spec", sif.display()))?;
    let b64 = labels
        .get("org.appspec.spec.content.base64")
        .ok_or_else(|| anyhow!("SIF has no org.appspec.spec.content.base64 label"))?;
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD
        .decode(b64)
        .context("decoding SIF spec label")
}

fn build_meta(name: &str, v: &IndexVersion) -> MetaV1 {
    MetaV1 {
        schema: 1,
        kind: v.kind,
        name: name.to_string(),
        version: v.version.clone(),
        release: v.release.clone(),
        epoch: v.epoch,
        arch: v.arch.clone(),
        summary: None,
        description: None,
        license: None,
        url: None,
        vendor: None,
        packager: None,
        sif_sha256: v.sif_sha256.clone(),
        sif_size: v.sif_size,
        bundle_sha256: v.bundle_sha256.clone(),
        bundle_size: v.bundle_size,
        manifest_sha256: v.manifest_sha256.clone(),
        manifest_size: v.manifest_size,
        manifest_ipfs_cid: v.manifest_ipfs_cid.clone(),
        spec_sha256: v.spec_sha256.clone(),
        spec_size: v.spec_size,
        spec_filename: "spec.appspec".into(),
        generator: v.generator.clone(),
        built_at: v.built_at.clone(),
        base_digest: v.base_digest.clone(),
        requires: v.requires.clone(),
        provides: v.provides.clone(),
        conflicts: Vec::new(),
        icon_sha256: v.icon_sha256.clone(),
        icon_mimetype: v.icon_mimetype.clone(),
        icon_size: v.icon_size,
        icon_filename: v.icon_filename.clone(),
        ipfs_cid: v.ipfs_cid.clone(),
        raw_labels: Default::default(),
    }
}

// ===========================================================================
// Bundle pull (0.6.2)
// ===========================================================================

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

fn manifest_repo_refs(bytes: &[u8]) -> Result<Vec<(String, String)>> {
    let manifest: ManifestRefs = serde_json::from_slice(bytes)?;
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
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn pull_bundle_from_ipfs(
    local_root: &RepoRoot,
    name: &str,
    ver: &str,
    v: &IndexVersion,
    index: &IndexV1,
    index_cid: Option<&str>,
    opts: &PullOpts,
) -> Result<()> {
    if opts.sif_out.is_some() {
        bail!("`--sif` is not applicable to bundles");
    }
    let backend = super::ipfs::backend_for_root(local_root)?;
    let spec_cid = v
        .ipfs_cid
        .as_deref()
        .ok_or_else(|| anyhow!("no ipfs_cid for bundle {}:{}", name, ver))?;
    let manifest_cid = v
        .manifest_ipfs_cid
        .as_deref()
        .ok_or_else(|| anyhow!("no manifest_ipfs_cid for bundle {}:{}", name, ver))?;
    let spec = super::ipfs::cat_or_gateway_with(&backend, spec_cid)?;
    let manifest_bytes = super::ipfs::cat_or_gateway_with(&backend, manifest_cid)?;
    if sha256_hex(&spec) != v.spec_sha256 {
        bail!("bundle spec sha256 mismatch for {}:{}", name, ver);
    }
    let manifest_sha = v
        .manifest_sha256
        .as_deref()
        .ok_or_else(|| anyhow!("bundle index has no manifest_sha256"))?;
    if sha256_hex(&manifest_bytes) != manifest_sha {
        bail!("manifest sha256 mismatch for {}:{}", name, ver);
    }

    let (bundle_blob, manifest_blob) = if opts.spec_only {
        (None, None)
    } else {
        (Some(spec.as_slice()), Some(manifest_bytes.as_slice()))
    };
    let meta = build_meta(name, v);
    write_bundle_version(
        local_root,
        name,
        ver,
        &spec,
        &manifest_bytes,
        &meta,
        bundle_blob,
        manifest_blob,
    )?;

    if !opts.spec_only {
        for (n, vv) in manifest_repo_refs(&manifest_bytes)? {
            let local_meta = local_root
                .packages_dir()
                .join(&n)
                .join(&vv)
                .join("meta.json");
            if local_meta.is_file() {
                continue;
            }
            if let Some(cid) = index_cid {
                pull_from_ipfs_index(local_root, &n, &vv, cid, opts)?;
                continue;
            }
            let Some(pkg) = index.packages.get(&n) else {
                eprintln!("warning: bundle dependency {}:{} not in index", n, vv);
                continue;
            };
            let Some(cv) = pkg.versions.get(&vv) else {
                eprintln!("warning: bundle dependency {}:{} not in index", n, vv);
                continue;
            };
            if cv.is_bundle() {
                pull_bundle_from_ipfs(local_root, &n, &vv, cv, index, None, opts)?;
            } else if let Some(cid) = cv.ipfs_cid.as_deref() {
                pull_blob_from_ipfs(local_root, &n, &vv, cid, cv, opts)?;
            } else {
                eprintln!(
                    "warning: bundle dependency {}:{} has no ipfs_cid; pull it manually",
                    n, vv
                );
            }
        }
    }

    let _ = super::index_build::rebuild_all(local_root);
    println!("pulled: {}:{} (bundle)", name, ver);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_bundle_version(
    local_root: &RepoRoot,
    name: &str,
    ver: &str,
    spec: &[u8],
    manifest: &[u8],
    meta: &MetaV1,
    bundle_blob: Option<&[u8]>,
    manifest_blob: Option<&[u8]>,
) -> Result<()> {
    write_version(local_root, name, ver, spec, meta, None)?;
    let dir = local_root.packages_dir().join(name).join(ver);
    atomic_write(&dir.join("manifest.json"), manifest)?;
    let sha = meta.bundle_sha256.as_deref().unwrap_or("");
    atomic_write(&dir.join("sha256"), sha.as_bytes())?;
    if let Some(bytes) = bundle_blob {
        if !sha.is_empty() {
            atomic_write(&blob_path(&local_root.path, sha), bytes)?;
        }
    }
    if let Some(bytes) = manifest_blob {
        if let Some(msha) = meta.manifest_sha256.as_deref() {
            atomic_write(&blob_path(&local_root.path, msha), bytes)?;
        }
    }
    Ok(())
}

fn pull_bundle_from_path(
    local_root: &RepoRoot,
    name: &str,
    ver: &str,
    src_root: &RepoRoot,
    meta: &MetaV1,
    opts: &PullOpts,
) -> Result<()> {
    if opts.sif_out.is_some() {
        bail!("`--sif` is not applicable to bundles");
    }
    let dir = src_root.packages_dir().join(name).join(ver);
    let spec = std::fs::read(dir.join("spec.appspec"))?;
    let manifest_bytes = std::fs::read(dir.join("manifest.json"))?;
    if sha256_hex(&spec) != meta.spec_sha256 {
        bail!("bundle spec sha256 mismatch in {}", dir.display());
    }
    let manifest_sha = meta
        .manifest_sha256
        .as_deref()
        .ok_or_else(|| anyhow!("bundle meta has no manifest_sha256"))?;
    if sha256_hex(&manifest_bytes) != manifest_sha {
        bail!("manifest sha256 mismatch in {}", dir.display());
    }

    let (bundle_blob, manifest_blob) = if opts.spec_only {
        (None, None)
    } else {
        let bsha = meta
            .bundle_sha256
            .as_deref()
            .ok_or_else(|| anyhow!("bundle meta has no bundle_sha256"))?;
        let b = std::fs::read(blob_path(&src_root.path, bsha))?;
        if sha256_hex(&b) != bsha {
            bail!("bundle blob sha256 mismatch for {}", bsha);
        }
        let mb = std::fs::read(blob_path(&src_root.path, manifest_sha))?;
        if sha256_hex(&mb) != manifest_sha {
            bail!("manifest blob sha256 mismatch for {}", manifest_sha);
        }
        (Some(b), Some(mb))
    };

    write_bundle_version(
        local_root,
        name,
        ver,
        &spec,
        &manifest_bytes,
        meta,
        bundle_blob.as_deref(),
        manifest_blob.as_deref(),
    )?;

    if !opts.spec_only {
        for (n, v) in manifest_repo_refs(&manifest_bytes)? {
            let local_meta = local_root
                .packages_dir()
                .join(&n)
                .join(&v)
                .join("meta.json");
            if !local_meta.is_file() {
                pull_from_path(local_root, &n, &v, &src_root.path, opts)?;
            }
        }
    }

    let _ = super::index_build::rebuild_all(local_root);
    println!("pulled: {}:{} (bundle)", name, ver);
    Ok(())
}

fn fetch_http_bytes(base: &str, path: &str) -> Result<Vec<u8>> {
    let url = format!("{}{}", base.trim_end_matches('/'), path);
    let (status, _h, body) = http_request(&url, "GET", &[], None)?;
    if status != 200 {
        bail!("GET {} returned {}", url, status);
    }
    Ok(body)
}

fn pull_bundle_from_http(
    local_root: &RepoRoot,
    name: &str,
    ver: &str,
    base: &str,
    v: &IndexVersion,
    opts: &PullOpts,
) -> Result<()> {
    if opts.sif_out.is_some() {
        bail!("`--sif` is not applicable to bundles");
    }
    let spec_path = format!("/packages/{}/{}/spec.appspec", name, ver);
    let manifest_path = format!("/packages/{}/{}/manifest.json", name, ver);
    let spec = fetch_http_bytes(base, &spec_path)?;
    let manifest_bytes = fetch_http_bytes(base, &manifest_path)?;
    if sha256_hex(&spec) != v.spec_sha256 {
        bail!("bundle spec sha256 mismatch for {}:{}", name, ver);
    }
    let manifest_sha = v
        .manifest_sha256
        .as_deref()
        .ok_or_else(|| anyhow!("bundle index has no manifest_sha256"))?;
    if sha256_hex(&manifest_bytes) != manifest_sha {
        bail!("manifest sha256 mismatch for {}:{}", name, ver);
    }

    let (bundle_blob, manifest_blob) = if opts.spec_only {
        (None, None)
    } else {
        let bsha = v
            .bundle_sha256
            .as_deref()
            .ok_or_else(|| anyhow!("bundle index has no bundle_sha256"))?;
        let b = fetch_http_bytes(
            base,
            &format!("/blobs/sha256/{}/{}", &bsha[..2], &bsha[2..]),
        )?;
        if sha256_hex(&b) != bsha {
            bail!("bundle blob sha256 mismatch for {}", bsha);
        }
        let mb = fetch_http_bytes(
            base,
            &format!(
                "/blobs/sha256/{}/{}",
                &manifest_sha[..2],
                &manifest_sha[2..]
            ),
        )?;
        if sha256_hex(&mb) != manifest_sha {
            bail!("manifest blob sha256 mismatch for {}", manifest_sha);
        }
        (Some(b), Some(mb))
    };

    let meta = build_meta(name, v);
    write_bundle_version(
        local_root,
        name,
        ver,
        &spec,
        &manifest_bytes,
        &meta,
        bundle_blob.as_deref(),
        manifest_blob.as_deref(),
    )?;

    if !opts.spec_only {
        for (n, vv) in manifest_repo_refs(&manifest_bytes)? {
            let local_meta = local_root
                .packages_dir()
                .join(&n)
                .join(&vv)
                .join("meta.json");
            if !local_meta.is_file() {
                pull_from_http(local_root, &n, &vv, base, opts)?;
            }
        }
    }

    let _ = super::index_build::rebuild_all(local_root);
    println!("pulled: {}:{} (bundle)", name, ver);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn pull_bundle_from_oci(
    local_root: &RepoRoot,
    name: &str,
    ver: &str,
    url: &str,
    registry_base: &str,
    index: &IndexV1,
    v: &IndexVersion,
    opts: &PullOpts,
) -> Result<()> {
    if opts.sif_out.is_some() {
        bail!("`--sif` is not applicable to bundles");
    }
    let manifest_sha = v
        .manifest_sha256
        .as_deref()
        .ok_or_else(|| anyhow!("bundle {}:{} has no manifest_sha256", name, ver))?;
    let (spec, manifest_bytes) =
        super::oci::fetch_bundle_from_oci(registry_base, name, ver, &v.spec_sha256, manifest_sha)?;

    let meta = build_meta(name, v);
    let (bundle_blob, manifest_blob) = if opts.spec_only {
        (None, None)
    } else {
        (Some(spec.as_slice()), Some(manifest_bytes.as_slice()))
    };
    write_bundle_version(
        local_root,
        name,
        ver,
        &spec,
        &manifest_bytes,
        &meta,
        bundle_blob,
        manifest_blob,
    )?;

    if !opts.spec_only {
        for (n, vv) in manifest_repo_refs(&manifest_bytes)? {
            let local_meta = local_root
                .packages_dir()
                .join(&n)
                .join(&vv)
                .join("meta.json");
            if local_meta.is_file() {
                continue;
            }
            if index
                .packages
                .get(&n)
                .and_then(|p| p.versions.get(&vv))
                .is_none()
            {
                eprintln!("warning: bundle dependency {}:{} not in OCI index", n, vv);
                continue;
            }
            pull_from_oci(local_root, &n, &vv, url, opts)?;
        }
    }

    let _ = super::index_build::rebuild_all(local_root);
    println!("pulled: {}:{} (bundle, oci {})", name, ver, url);
    Ok(())
}

// ===========================================================================
// OCI (E9)
// ===========================================================================

fn pull_from_oci(
    local_root: &RepoRoot,
    name: &str,
    ver: &str,
    url: &str, // oci://<registry>/<index-repo>:<tag>
    opts: &PullOpts,
) -> Result<()> {
    if !super::oci::which_oras() {
        bail!(
            "`{}` not found in PATH; required for oci:// pulls",
            super::oci::oras_bin()
        );
    }

    let (registry_base, _index_name) = super::oci::split_oci_index_ref(url)?;

    // 1. index.json
    let (_index_bytes, index) = super::oci::fetch_index_from_oci(super::oci::OciFetchIndexOpts {
        url: url.to_string(),
        trusted_key: opts.trusted_key.clone(),
        allow_unsigned: opts.allow_unsigned,
    })?;

    let pkg = index
        .packages
        .get(name)
        .ok_or_else(|| anyhow!("package `{}` not in OCI index", name))?;
    let v = pkg
        .versions
        .get(ver)
        .ok_or_else(|| anyhow!("{}:{} not in OCI index", name, ver))?;
    if v.is_bundle() {
        return pull_bundle_from_oci(local_root, name, ver, url, &registry_base, &index, v, opts);
    }

    let meta = build_meta(name, v);

    // 2. SIF (нужен и для --spec-only: спек восстанавливается из лейблов)
    let blob_bytes = super::oci::fetch_sif_from_oci(&registry_base, name, ver, &v.sif_sha256)?;

    if opts.spec_only {
        let tmp = std::env::temp_dir().join(format!(
            "appspec-spec-only-oci-{}-{}.sif",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        atomic_write(&tmp, &blob_bytes)?;
        let spec = spec_bytes_from_sif(&tmp);
        let _ = std::fs::remove_file(&tmp);
        let spec = spec?;
        write_version(local_root, name, ver, &spec, &meta, None)?;
        let _ = super::index_build::rebuild_all(local_root);
        println!("pulled spec: {}:{} (oci {})", name, ver, url);
        return Ok(());
    }

    if let Some(out) = &opts.sif_out {
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p)?;
        }
        atomic_write(out, &blob_bytes)?;
        println!("pulled: {}:{} → {} (oci {})", name, ver, out.display(), url);
        return Ok(());
    }

    // spec.appspec недоступен из OCI (только index.json + SIF).
    // Кладём meta.json и SIF, spec.appspec остаётся пустым.
    // Пользователь может восстановить spec из SIF через `apptainer inspect`.
    write_version(local_root, name, ver, b"", &meta, Some(&blob_bytes))?;
    let spec_path = local_root
        .packages_dir()
        .join(name)
        .join(ver)
        .join("spec.appspec");
    let _ = std::fs::remove_file(&spec_path);

    let _ = super::index_build::rebuild_all(local_root);
    println!("pulled: {}:{} (oci {})", name, ver, url);
    eprintln!(
        "warning: spec.appspec для {}:{} не публикуется в OCI; \
         восстановить: apptainer inspect --json --labels <blob> | jq -r \
         '.\"org.appspec.spec.content.base64\"' | base64 -d",
        name, ver
    );
    Ok(())
}
