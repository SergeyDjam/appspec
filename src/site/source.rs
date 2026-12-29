//! Чтение репозитория: локальный root или HTTP, проверка подписи, выбор latest.
//!
//! Никаких записей в репозиторий. Фактовые поля берутся из `index.json`;
//! `meta.json` добавляет только description/packager/conflicts и fallback
//! для summary (RS-7).

use anyhow::{anyhow, bail, Context, Result};
use std::path::{Path, PathBuf};

use super::config::Config;
use super::http;
use super::model::{
    CatalogModel, IndexV1, IndexVersion, MetaV1, PackageKind, SitePackage, VersionView,
};
use super::signature;

#[derive(Debug, Clone)]
pub enum Source {
    Local(PathBuf),
    Http(Vec<String>),
}

impl Source {
    pub fn open(cfg: &Config) -> Result<Self> {
        if cfg.source.kind == "ipns" || cfg.source.kind == "ipfs" {
            let kind = cfg.source.kind.as_str();
            let id = if kind == "ipns" {
                cfg.source.ipns.as_deref()
            } else {
                cfg.source.ipfs.as_deref()
            }
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| anyhow!("{kind} source requires an id"))?;
            let gateways =
                super::config::parse_gateways(cfg.source.ipns_gateway.as_deref().unwrap_or(""));
            if gateways.is_empty() {
                bail!("no IPFS/IPNS gateways configured");
            }
            let bases = gateways
                .into_iter()
                .map(|b| format!("{b}/{kind}/{id}"))
                .collect();
            return Ok(Source::Http(bases));
        }

        if let Some(url) = &cfg.source.url {
            if url.starts_with("http://") || url.starts_with("https://") {
                return Ok(Source::Http(super::config::http_source_bases(
                    url,
                    cfg.source.ipns_gateway.as_deref().unwrap_or(""),
                )));
            }
            if url.starts_with("ipfs://") || url.starts_with("ipns://") {
                bail!("gateway source requires [source].kind = \"ipfs\"/\"ipns\"");
            }
            bail!("unsupported --from value (expected http:// URL): {url}");
        }

        let root = match &cfg.source.root {
            Some(p) => p.clone(),
            None => match std::env::var("APPSPEC_REPO") {
                Ok(v) if !v.is_empty() && !v.contains("://") => PathBuf::from(v),
                _ => {
                    let data = std::env::var("XDG_DATA_HOME")
                        .map(PathBuf::from)
                        .unwrap_or_else(|_| {
                            PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
                                .join(".local/share")
                        });
                    data.join("appspec/repo")
                }
            },
        };

        if !root.is_dir() {
            bail!(
                "repository directory not found: {} (pass --root PATH)",
                root.display()
            );
        }
        if !root.join("index.json").is_file() {
            bail!(
                "repository not initialized at {} (missing index.json)",
                root.display()
            );
        }
        Ok(Source::Local(root))
    }

    pub fn describe(&self) -> String {
        match self {
            Source::Local(p) => p.display().to_string(),
            Source::Http(bases) => bases.join(", "),
        }
    }

    /// Корень локального репозитория, если источник локальный.
    pub fn local_root(&self) -> Option<&Path> {
        match self {
            Source::Local(p) => Some(p),
            Source::Http(_) => None,
        }
    }

    /// Чтение файла каталога презентации: Local → `<catalog_base>/<name>/<file>`,
    /// HTTP → `catalog/<name>/<file>`.
    pub fn read_catalog_file(
        &self,
        cfg: &Config,
        name: &str,
        file: &str,
    ) -> Result<Option<Vec<u8>>> {
        let validate = |bytes: &[u8]| -> bool {
            if file.ends_with(".toml") {
                std::str::from_utf8(bytes)
                    .ok()
                    .and_then(|s| toml::from_str::<toml::Value>(s).ok())
                    .is_some()
            } else if file.ends_with(".json") {
                serde_json::from_slice::<serde_json::Value>(bytes).is_ok()
            } else if file.ends_with(".md") || file.ends_with(".txt") {
                !bytes.is_empty() && std::str::from_utf8(bytes).is_ok()
            } else {
                !bytes.is_empty()
            }
        };
        if let Some(base) = self.local_root() {
            let catalog_base = cfg
                .catalog_dir
                .clone()
                .unwrap_or_else(|| base.join("catalog"));
            let rel = format!("{name}/{file}");
            return match self.read_under(&catalog_base, &rel)? {
                Some(bytes) if validate(&bytes) => Ok(Some(bytes)),
                Some(_) => bail!("invalid catalog file {rel}"),
                None => Ok(None),
            };
        }
        let rel = format!("catalog/{name}/{file}");
        self.read_rel_validated(&rel, &validate)
    }

    /// Директория каталога презентации (только локальный источник).
    /// `None` — для HTTP-источника, где список каталогов не поддерживается.
    pub fn list_catalog(&self, cfg: &Config) -> Result<Option<Vec<String>>> {
        let Some(base) = self.local_root() else {
            return Ok(None);
        };
        let catalog_base = cfg
            .catalog_dir
            .clone()
            .unwrap_or_else(|| base.join("catalog"));
        if !catalog_base.is_dir() {
            return Ok(Some(Vec::new()));
        }
        Ok(Some(self.list_dir(&catalog_base, "")?))
    }

    fn read_under(&self, base: &Path, rel: &str) -> Result<Option<Vec<u8>>> {
        match self {
            Source::Local(_) => {
                let path = base.join(rel);
                if path.is_dir() {
                    bail!("expected file, got directory: {}", path.display());
                }
                match std::fs::read(&path) {
                    Ok(b) => Ok(Some(b)),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                    Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
                }
            }
            Source::Http(_) => self.read_rel(rel),
        }
    }

    fn read_rel(&self, rel: &str) -> Result<Option<Vec<u8>>> {
        match self {
            Source::Local(root) => self.read_under(root, rel),
            Source::Http(bases) => get_from_bases(bases, rel),
        }
    }

    fn read_rel_validated(
        &self,
        rel: &str,
        validate: &dyn Fn(&[u8]) -> bool,
    ) -> Result<Option<Vec<u8>>> {
        match self {
            Source::Local(root) => match self.read_under(root, rel)? {
                Some(bytes) if validate(&bytes) => Ok(Some(bytes)),
                Some(_) => bail!("invalid response for {rel}"),
                None => Ok(None),
            },
            Source::Http(bases) => get_from_bases_validated(bases, rel, validate),
        }
    }

    /// Optional per-package file: a 429/5xx/invalid response must not abort
    /// the whole build; try the next gateway.
    fn read_optional(&self, rel: &str, warnings: &mut Vec<String>, kind: &str) -> Option<Vec<u8>> {
        let validate: fn(&[u8]) -> bool = match kind {
            "spec" => {
                |b| !b.is_empty() && std::str::from_utf8(b).is_ok_and(|s| !s.trim().is_empty())
            }
            "manifest" => |b| serde_json::from_slice::<serde_json::Value>(b).is_ok(),
            "icon" => |b| !b.is_empty(),
            _ => |b| !b.is_empty(),
        };
        match self.read_rel_validated(rel, &validate) {
            Ok(v) => v,
            Err(e) => {
                warnings.push(format!("{kind}_unreadable: {rel}: {e:#}"));
                None
            }
        }
    }

    /// Чтение по произвольной базе каталога (например, `--catalog DIR`).
    pub fn read_rel_under(&self, base: &Path, rel: &str) -> Result<Option<Vec<u8>>> {
        self.read_under(base, rel)
    }

    /// Список дочерних имён каталога (только локальный источник).
    pub fn list_dir(&self, base: &Path, rel: &str) -> Result<Vec<String>> {
        match self {
            Source::Local(_) => {
                let dir = base.join(rel);
                let mut names = Vec::new();
                for entry in
                    std::fs::read_dir(&dir).with_context(|| format!("listing {}", dir.display()))?
                {
                    let entry = entry?;
                    names.push(entry.file_name().to_string_lossy().to_string());
                }
                Ok(names)
            }
            Source::Http(_) => Err(anyhow::anyhow!(
                "directory listing is not supported for http source"
            )),
        }
    }

    /// Прочитать ассет пакета (иконку и т.п.) из источника.
    pub fn read_asset(&self, rel: &str) -> Result<Option<Vec<u8>>> {
        self.read_rel(rel)
    }

    pub fn collect(&self, cfg: &Config) -> Result<CatalogModel> {
        let trusted = signature::load_trusted_keys(&cfg.source.trusted_keys)?;
        let validate_index = |bytes: &[u8]| -> Result<()> {
            let text = std::str::from_utf8(bytes).context("index.json is not UTF-8")?;
            signature::verify_remote_index(text, &trusted, cfg.source.allow_unsigned)?;
            let _: IndexV1 = serde_json::from_str(text).context("parsing index.json")?;
            Ok(())
        };
        let (index_bytes, index_root) = match self {
            Source::Local(root) => {
                let path = root.join("index.json");
                let bytes = std::fs::read(&path)
                    .with_context(|| format!("reading {}", path.display()))
                    .context("index.json not found in repository source")?;
                validate_index(&bytes)?;
                (bytes, false)
            }
            Source::Http(bases) => read_index_from_bases(bases, &validate_index)?,
        };
        let index_text = String::from_utf8(index_bytes).context("index.json is not UTF-8")?;
        let index: IndexV1 = serde_json::from_str(&index_text).context("parsing index.json")?;
        let mut warnings: Vec<String> = Vec::new();
        let mut packages: Vec<SitePackage> = Vec::new();
        let mut skipped: usize = 0;

        for (name, pkg) in &index.packages {
            let mut versions: Vec<VersionView> = Vec::new();

            for (key, iv) in &pkg.versions {
                let meta = self.read_meta(cfg, name, key, &mut warnings);

                if let Some(m) = &meta {
                    if !m.name.is_empty() && m.name != *name {
                        warnings.push(format!(
                            "meta_fact_conflict: {name}/{key}: meta.name={} ignored",
                            m.name
                        ));
                    }
                    if !m.version.is_empty() && m.version != iv.version {
                        warnings.push(format!(
                            "meta_fact_conflict: {name}/{key}: meta.version={} ignored",
                            m.version
                        ));
                    }
                }

                let icon_filename = iv
                    .icon_filename
                    .clone()
                    .or_else(|| meta.as_ref().and_then(|m| m.icon_filename.clone()));
                let (icon_bytes, icon_data) = match &icon_filename {
                    Some(f) => {
                        let rel = format!("packages/{name}/{key}/{f}");
                        match self.read_optional(&rel, &mut warnings, "icon") {
                            Some(b) => (Some(b.len()), Some(b)),
                            None => {
                                warnings.push(format!("icon_missing: {name}/{key}/{f}"));
                                (None, None)
                            }
                        }
                    }
                    None => (None, None),
                };
                let spec_present = self
                    .read_optional(
                        &format!("packages/{name}/{key}/spec.appspec"),
                        &mut warnings,
                        "spec",
                    )
                    .is_some();
                let manifest_present = if iv.kind == PackageKind::Bundle {
                    let present = self
                        .read_optional(
                            &format!("packages/{name}/{key}/manifest.json"),
                            &mut warnings,
                            "manifest",
                        )
                        .is_some();
                    if !present {
                        warnings.push(format!("manifest_missing: {name}/{key}"));
                    }
                    Some(present)
                } else {
                    None
                };

                versions.push(build_version(
                    name,
                    key,
                    iv,
                    meta.as_ref(),
                    icon_filename,
                    icon_bytes,
                    icon_data,
                    spec_present,
                    manifest_present,
                    pkg,
                ));
            }

            versions.sort_by_key(|a| a.sort_key());
            let latest_view = versions.last().cloned();
            let latest = match &latest_view {
                Some(v) => v.key.clone(),
                None => {
                    warnings.push(format!("no_versions: {name}"));
                    skipped += 1;
                    continue;
                }
            };

            let (kind, arch, summary, description, license, vendor, url, packager) =
                match &latest_view {
                    Some(v) => (
                        v.kind.clone(),
                        v.arch.clone(),
                        v.summary.clone().or_else(|| pkg.summary.clone()),
                        v.description.clone(),
                        v.license.clone().or_else(|| pkg.license.clone()),
                        v.vendor.clone().or_else(|| pkg.vendor.clone()),
                        v.url.clone().or_else(|| pkg.url.clone()),
                        v.packager.clone(),
                    ),
                    None => (
                        String::new(),
                        String::new(),
                        None,
                        None,
                        None,
                        None,
                        None,
                        None,
                    ),
                };

            packages.push(SitePackage {
                name: name.clone(),
                kind,
                arch,
                latest,
                license,
                vendor,
                url,
                summary,
                description,
                packager,
                versions,
                display_name: None,
                categories: Vec::new(),
                tags: Vec::new(),
                featured: false,
                rank: None,
                accent: None,
                screenshots: Vec::new(),
                source_url: None,
                documentation_url: None,
            });
        }

        warnings.sort();
        warnings.dedup();
        packages.sort_by(|a, b| a.name.cmp(&b.name));

        Ok(CatalogModel {
            schema: 1,
            generator: format!("appspec-site {}", env!("CARGO_PKG_VERSION")),
            repo: index.repo,
            index_updated: index.updated,
            languages: cfg.languages.clone(),
            packages,
            skipped,
            warnings,
            index_root,
        })
    }

    fn read_meta(
        &self,
        cfg: &Config,
        name: &str,
        key: &str,
        warnings: &mut Vec<String>,
    ) -> Option<MetaV1> {
        if cfg.index_only {
            warnings.push(format!("meta_missing: {name}/{key}"));
            return None;
        }
        let rel = format!("packages/{name}/{key}/meta.json");
        match self {
            Source::Local(_) => {
                let bytes = match self.read_rel(&rel) {
                    Ok(Some(b)) => b,
                    Ok(None) => {
                        warnings.push(format!("meta_missing: {name}/{key}"));
                        return None;
                    }
                    Err(e) => {
                        warnings.push(format!("meta_unreadable: {name}/{key}: {e:#}"));
                        return None;
                    }
                };
                match serde_json::from_slice::<MetaV1>(&bytes) {
                    Ok(m) => Some(m),
                    Err(e) => {
                        warnings.push(format!("meta_invalid: {name}/{key}: {e}"));
                        None
                    }
                }
            }
            Source::Http(bases) => {
                let mut invalid = Vec::new();
                let mut unreadable = Vec::new();
                for base in bases {
                    let url = http::join(base, &rel);
                    match http::get(&url) {
                        Ok(Some(bytes)) => match serde_json::from_slice::<MetaV1>(&bytes) {
                            Ok(m) => return Some(m),
                            Err(e) => invalid.push(format!("{base}: {e}")),
                        },
                        Ok(None) => {}
                        Err(e) => unreadable.push(format!("{base}: {e:#}")),
                    }
                }
                if !invalid.is_empty() {
                    warnings.push(format!(
                        "meta_invalid: {name}/{key}: {}",
                        invalid.join("; ")
                    ));
                } else if !unreadable.is_empty() {
                    warnings.push(format!(
                        "meta_unreadable: {name}/{key}: {}",
                        unreadable.join("; ")
                    ));
                } else {
                    warnings.push(format!("meta_missing: {name}/{key}"));
                }
                None
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_version(
    name: &str,
    key: &str,
    iv: &IndexVersion,
    meta: Option<&MetaV1>,
    icon_filename: Option<String>,
    icon_bytes: Option<usize>,
    icon_data: Option<Vec<u8>>,
    spec_present: bool,
    manifest_present: Option<bool>,
    pkg: &super::model::IndexPackage,
) -> VersionView {
    let m = meta;
    VersionView {
        key: key.to_string(),
        kind: iv.kind.as_str().to_string(),
        epoch: iv.epoch,
        version: iv.version.clone(),
        release: iv.release.clone(),
        arch: iv.arch.clone(),
        sif_sha256: iv.sif_sha256.clone(),
        sif_size: iv.sif_size,
        bundle_sha256: iv.bundle_sha256.clone(),
        bundle_size: iv.bundle_size,
        manifest_sha256: iv.manifest_sha256.clone(),
        manifest_size: iv.manifest_size,
        spec_sha256: iv.spec_sha256.clone(),
        spec_size: iv.spec_size,
        spec_filename: m
            .map(|x| x.spec_filename.clone())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{name}.appspec")),
        ipfs_cid: iv.ipfs_cid.clone(),
        built_at: iv.built_at.clone(),
        generator: iv.generator.clone(),
        base_digest: iv.base_digest.clone(),
        tags: iv.tags.clone(),
        summary: m
            .and_then(|x| x.summary.clone())
            .or_else(|| pkg.summary.clone()),
        description: m.and_then(|x| x.description.clone()),
        packager: m.and_then(|x| x.packager.clone()),
        requires: if iv.requires.is_empty() {
            m.map(|x| x.requires.clone()).unwrap_or_default()
        } else {
            iv.requires.clone()
        },
        provides: if iv.provides.is_empty() {
            m.map(|x| x.provides.clone()).unwrap_or_default()
        } else {
            iv.provides.clone()
        },
        conflicts: m.map(|x| x.conflicts.clone()).unwrap_or_default(),
        icon_filename,
        icon_sha256: iv.icon_sha256.clone(),
        icon_mimetype: iv.icon_mimetype.clone(),
        icon_size: iv.icon_size,
        license: m
            .and_then(|x| x.license.clone())
            .or_else(|| pkg.license.clone()),
        vendor: m
            .and_then(|x| x.vendor.clone())
            .or_else(|| pkg.vendor.clone()),
        url: m.and_then(|x| x.url.clone()).or_else(|| pkg.url.clone()),
        meta_missing: m.is_none(),
        icon_bytes,
        icon_data,
        spec_present: Some(spec_present),
        manifest_present,
    }
}

fn read_index_from_bases(
    bases: &[String],
    validate: &dyn Fn(&[u8]) -> Result<()>,
) -> Result<(Vec<u8>, bool)> {
    let mut errors = Vec::new();
    for base in bases {
        let root = base.trim_end_matches('/').to_string();
        for (url, is_root) in [(http::join(base, "index.json"), false), (root, true)] {
            match http::get(&url) {
                Ok(Some(bytes)) => match validate(&bytes) {
                    Ok(()) => return Ok((bytes, is_root)),
                    Err(e) => errors.push(format!("{url}: invalid response: {e:#}")),
                },
                Ok(None) => {}
                Err(e) => errors.push(format!("{url}: {e:#}")),
            }
        }
    }
    if errors.is_empty() {
        bail!("index.json not found in repository source");
    }
    bail!(
        "all gateways failed for repository root:\n  - {}",
        errors.join("\n  - ")
    );
}

fn get_from_bases(bases: &[String], rel: &str) -> Result<Option<Vec<u8>>> {
    get_from_bases_validated(bases, rel, &|b| !b.is_empty())
}

fn get_from_bases_validated(
    bases: &[String],
    rel: &str,
    validate: &dyn Fn(&[u8]) -> bool,
) -> Result<Option<Vec<u8>>> {
    let mut errors = Vec::new();
    let mut saw_missing = false;
    for base in bases {
        let url = http::join(base, rel);
        match http::get(&url) {
            Ok(Some(bytes)) => {
                if validate(&bytes) {
                    return Ok(Some(bytes));
                }
                errors.push(format!("{base}: invalid response for {rel}"));
            }
            Ok(None) => saw_missing = true,
            Err(e) => errors.push(format!("{base}: {e:#}")),
        }
    }
    if saw_missing || errors.is_empty() {
        Ok(None)
    } else {
        bail!(
            "all gateways failed for {rel}:\n  - {}",
            errors.join("\n  - ")
        )
    }
}
