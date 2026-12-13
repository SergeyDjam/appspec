//! Каталог презентации: `catalog/<name>/catalog.toml`, `description.md`,
//! `screenshots/`, локализованные overlay (CT-1..CT-7, T3).
//!
//! Репозиторий остаётся источником фактов: каталог MAY задавать только
//! presentation-поля (`display_name`, `summary`, `description`, категории,
//! теги, `featured`, `rank`, `accent`, ссылки, скриншоты). Фактические поля
//! (версия, хеш, размер) в `catalog.toml` отклоняются как неизвестные.

use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use super::config::Config;
use super::model::{Shot, SitePackage, VersionView};
use super::source::Source;

const SCHEMA: u32 = 1;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogFile {
    #[serde(default)]
    pub schema: u32,
    #[serde(default)]
    pub app: CatalogApp,
    #[serde(default)]
    pub links: CatalogLinks,
    #[serde(default, rename = "screenshots")]
    pub screenshots: Vec<CatalogShot>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogApp {
    pub display_name: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub summary: Option<String>,
    pub description: Option<String>,
    pub featured: Option<bool>,
    pub rank: Option<i64>,
    pub accent: Option<String>,
    pub homepage: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogLinks {
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub documentation: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogShot {
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub alt: String,
    #[serde(default)]
    pub caption: String,
}

/// Применяет каталог презентации к модели: presentation-поля пакетов.
/// Все нарушения попадают в `warnings` (strict заставляет их стать ошибками).
pub fn apply(
    packages: &mut [SitePackage],
    source: &Source,
    cfg: &Config,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let catalog_base: Option<PathBuf> = source
        .local_root()
        .map(|r| cfg.catalog_dir.clone().unwrap_or_else(|| r.join("catalog")));

    let index_names: BTreeSet<String> = packages.iter().map(|p| p.name.clone()).collect();
    if let Some(entries) = source.list_catalog(cfg)? {
        for entry in entries {
            if !index_names.contains(&entry) {
                warnings.push(format!("orphan_catalog: {entry}"));
            }
        }
    }

    for pkg in packages.iter_mut() {
        let Some(bytes) = source.read_catalog_file(cfg, &pkg.name, "catalog.toml")? else {
            continue;
        };
        let text = String::from_utf8(bytes).context("catalog.toml is not UTF-8")?;
        let file = match toml::from_str::<CatalogFile>(&text) {
            Ok(f) => f,
            Err(e) => {
                warnings.push(format!("catalog_invalid: {}: {}", pkg.name, e));
                continue;
            }
        };
        if file.schema != SCHEMA {
            warnings.push(format!("catalog_schema: {}", pkg.name));
        }
        apply_entry(pkg, &file, source, cfg, catalog_base.as_deref(), warnings);
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn apply_entry(
    pkg: &mut SitePackage,
    file: &CatalogFile,
    source: &Source,
    cfg: &Config,
    catalog_base: Option<&Path>,
    warnings: &mut Vec<String>,
) {
    if let Some(license) = &file.app.license {
        let repo_license = pkg.license.clone().unwrap_or_default();
        if !license.trim().is_empty() && repo_license != *license {
            warnings.push(format!("catalog_license_conflict: {}", pkg.name));
        }
    }

    if let Some(display_name) = &file.app.display_name {
        if !display_name.trim().is_empty() {
            pkg.display_name = Some(display_name.clone());
        }
    }
    pkg.categories = file.app.categories.clone();
    pkg.tags = file.app.tags.clone();
    pkg.featured = file.app.featured.unwrap_or(false);
    pkg.rank = file.app.rank;
    pkg.accent = file.app.accent.clone();
    pkg.source_url = file.links.source.clone().filter(|s| !s.trim().is_empty());
    pkg.documentation_url = file
        .links
        .documentation
        .clone()
        .filter(|s| !s.trim().is_empty());

    if let Some(summary) = &file.app.summary {
        if !summary.trim().is_empty() {
            pkg.summary = Some(summary.clone());
            override_latest_version(pkg, |v| v.summary = Some(summary.clone()));
        }
    }

    if file.app.description.is_none() {
        if let Ok(Some(bytes)) = source.read_catalog_file(cfg, &pkg.name, "description.md") {
            if let Ok(text) = String::from_utf8(bytes) {
                if !text.trim().is_empty() {
                    pkg.description = Some(text.clone());
                    override_latest_version(pkg, |v| v.description = Some(text.clone()));
                }
            }
        }
    }
    if let Some(description) = &file.app.description {
        if !description.trim().is_empty() {
            pkg.description = Some(description.clone());
            override_latest_version(pkg, |v| v.description = Some(description.clone()));
        }
    }

    for shot in &file.screenshots {
        if let Some(resolved) = resolve_shot(source, cfg, &pkg.name, shot, catalog_base, warnings) {
            pkg.screenshots.push(resolved);
        }
    }
}

fn override_latest_version(pkg: &mut SitePackage, f: impl FnOnce(&mut VersionView)) {
    if let Some(idx) = pkg.versions.iter().position(|v| v.key == pkg.latest) {
        f(&mut pkg.versions[idx]);
    }
}

/// Валидация и сборка скриншота; нарушения — warnings.
fn resolve_shot(
    source: &Source,
    cfg: &Config,
    pkg_name: &str,
    shot: &CatalogShot,
    catalog_base: Option<&Path>,
    warnings: &mut Vec<String>,
) -> Option<Shot> {
    let file = shot.file.trim();
    if file.is_empty() {
        warnings.push(format!("screenshot_invalid: {pkg_name}/empty-file"));
        return None;
    }
    if shot.alt.trim().is_empty() {
        warnings.push(format!("screenshot_alt_missing: {pkg_name}/{file}"));
        return None;
    }
    let rel = Path::new(file);
    if rel.is_absolute() || rel.components().any(|c| matches!(c, Component::ParentDir)) {
        warnings.push(format!("screenshot_escape: {pkg_name}/{file}"));
        return None;
    }
    if let Some(base) = catalog_base {
        let full = base.join(pkg_name).join(rel);
        let resolved = std::fs::canonicalize(&full).unwrap_or_else(|_| full.clone());
        let base_canon = std::fs::canonicalize(base).unwrap_or_else(|_| base.to_path_buf());
        if !resolved.starts_with(&base_canon) {
            warnings.push(format!("screenshot_escape: {pkg_name}/{file}"));
            return None;
        }
    }
    let bytes = source.read_catalog_file(cfg, pkg_name, file).ok().flatten();
    if bytes.is_none() {
        warnings.push(format!("screenshot_missing: {pkg_name}/{file}"));
        return None;
    }
    let dest = rel
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| file.to_string());
    Some(Shot {
        file: dest,
        alt: shot.alt.clone(),
        caption: shot.caption.clone(),
    })
}
