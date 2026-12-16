//! Модели метаданных репозитория и модели витрины.
//!
//! Поля совпадают с `appspec::repo::meta` (MetaV1 / IndexV1 / IndexVersion),
//! чтобы после слияния можно было заменить локальные структуры импортом.
//! Все поля имеют `#[serde(default)]` — витрина должна читать и старые индексы.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PackageKind {
    #[default]
    Sif,
    Bundle,
}

impl PackageKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            PackageKind::Sif => "sif",
            PackageKind::Bundle => "bundle",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MetaV1 {
    #[serde(default)]
    pub schema: u32,
    #[serde(default)]
    pub kind: PackageKind,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub release: String,
    #[serde(default)]
    pub epoch: u32,
    #[serde(default)]
    pub arch: String,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub vendor: Option<String>,
    #[serde(default)]
    pub packager: Option<String>,
    #[serde(default)]
    pub sif_sha256: String,
    #[serde(default)]
    pub sif_size: u64,
    #[serde(default)]
    pub bundle_sha256: Option<String>,
    #[serde(default)]
    pub bundle_size: Option<u64>,
    #[serde(default)]
    pub manifest_sha256: Option<String>,
    #[serde(default)]
    pub manifest_size: Option<u64>,
    #[serde(default)]
    pub spec_sha256: String,
    #[serde(default)]
    pub spec_size: u64,
    #[serde(default)]
    pub spec_filename: String,
    #[serde(default)]
    pub generator: String,
    #[serde(default)]
    pub built_at: String,
    #[serde(default)]
    pub base_digest: Option<String>,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub provides: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
    #[serde(default)]
    pub ipfs_cid: Option<String>,
    #[serde(default)]
    pub icon_sha256: Option<String>,
    #[serde(default)]
    pub icon_mimetype: Option<String>,
    #[serde(default)]
    pub icon_size: Option<u64>,
    #[serde(default)]
    pub icon_filename: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IndexV1 {
    #[serde(default)]
    pub schema: u32,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub generator: String,
    #[serde(default)]
    pub signature: String,
    #[serde(default)]
    pub packages: BTreeMap<String, IndexPackage>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IndexPackage {
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub vendor: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub versions: BTreeMap<String, IndexVersion>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IndexVersion {
    #[serde(default)]
    pub kind: PackageKind,
    #[serde(default)]
    pub epoch: u32,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub release: String,
    #[serde(default)]
    pub arch: String,
    #[serde(default)]
    pub sif_sha256: String,
    #[serde(default)]
    pub sif_size: u64,
    #[serde(default)]
    pub bundle_sha256: Option<String>,
    #[serde(default)]
    pub bundle_size: Option<u64>,
    #[serde(default)]
    pub manifest_sha256: Option<String>,
    #[serde(default)]
    pub manifest_size: Option<u64>,
    #[serde(default)]
    pub spec_sha256: String,
    #[serde(default)]
    pub spec_size: u64,
    #[serde(default)]
    pub built_at: String,
    #[serde(default)]
    pub generator: String,
    #[serde(default)]
    pub base_digest: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub icon_sha256: Option<String>,
    #[serde(default)]
    pub icon_mimetype: Option<String>,
    #[serde(default)]
    pub icon_size: Option<u64>,
    #[serde(default)]
    pub icon_filename: Option<String>,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub provides: Vec<String>,
    #[serde(default)]
    pub ipfs_cid: Option<String>,
}

/// Компаратор `(version, release, epoch)`, идентичный `appspec::repo::meta::ver_key`.
pub fn ver_key(version: &str, release: &str, epoch: u32) -> (Vec<i64>, String, i64) {
    let nums: Vec<i64> = version.split('.').map(|s| s.parse().unwrap_or(0)).collect();
    (nums, release.to_string(), epoch as i64)
}

impl IndexVersion {
    pub fn sort_key(&self) -> (Vec<i64>, String, i64) {
        ver_key(&self.version, &self.release, self.epoch)
    }
}

// ===========================================================================
// Модель витрины
// ===========================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionView {
    pub key: String,
    pub kind: String,
    pub epoch: u32,
    pub version: String,
    pub release: String,
    pub arch: String,
    pub sif_sha256: String,
    pub sif_size: u64,
    pub bundle_sha256: Option<String>,
    pub bundle_size: Option<u64>,
    pub manifest_sha256: Option<String>,
    pub manifest_size: Option<u64>,
    pub spec_sha256: String,
    pub spec_size: u64,
    pub spec_filename: String,
    pub ipfs_cid: Option<String>,
    pub built_at: String,
    pub generator: String,
    pub base_digest: Option<String>,
    pub tags: Vec<String>,
    pub summary: Option<String>,
    pub description: Option<String>,
    pub packager: Option<String>,
    pub requires: Vec<String>,
    pub provides: Vec<String>,
    pub conflicts: Vec<String>,
    pub icon_filename: Option<String>,
    pub icon_sha256: Option<String>,
    pub icon_mimetype: Option<String>,
    pub icon_size: Option<u64>,
    pub license: Option<String>,
    pub vendor: Option<String>,
    pub url: Option<String>,
    pub meta_missing: bool,
    pub icon_bytes: Option<usize>,
    /// Raw icon bytes fetched while collecting the catalog.
    ///
    /// Kept out of `data/catalog.json`; the renderer reuses them so an icon is
    /// fetched only once per build (important for gateways with rate limits).
    #[serde(skip)]
    pub icon_data: Option<Vec<u8>>,
    pub spec_present: Option<bool>,
    pub manifest_present: Option<bool>,
}

impl VersionView {
    pub fn sort_key(&self) -> (Vec<i64>, String, i64) {
        ver_key(&self.version, &self.release, self.epoch)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Shot {
    /// Имя файла скриншота относительно `catalog/<name>/`.
    pub file: String,
    pub alt: String,
    pub caption: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SitePackage {
    pub name: String,
    pub kind: String,
    pub arch: String,
    pub latest: String,
    pub license: Option<String>,
    pub vendor: Option<String>,
    pub url: Option<String>,
    pub summary: Option<String>,
    pub description: Option<String>,
    pub packager: Option<String>,
    pub versions: Vec<VersionView>,
    /// Presentation-only поля, задаются каталогом (`catalog/<name>/catalog.toml`).
    pub display_name: Option<String>,
    pub categories: Vec<String>,
    pub tags: Vec<String>,
    pub featured: bool,
    pub rank: Option<i64>,
    pub accent: Option<String>,
    pub screenshots: Vec<Shot>,
    pub source_url: Option<String>,
    pub documentation_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogModel {
    pub schema: u32,
    pub generator: String,
    pub repo: String,
    pub index_updated: String,
    pub languages: Vec<String>,
    pub packages: Vec<SitePackage>,
    pub skipped: usize,
    pub warnings: Vec<String>,
    /// IPNS/file-source: `index.json` был получен из корня источника,
    /// а не по пути `<base>/index.json`.
    #[serde(default)]
    pub index_root: bool,
}

#[cfg(test)]
mod tests {
    use super::ver_key;

    #[test]
    fn numeric_version_comparison() {
        assert!(ver_key("1.10", "1", 0) > ver_key("1.9", "1", 0));
    }

    #[test]
    fn release_and_epoch_tiebreak() {
        assert!(ver_key("1.0", "2", 0) > ver_key("1.0", "1", 0));
        assert!(ver_key("1.0", "1", 1) > ver_key("1.0", "1", 0));
    }
}
