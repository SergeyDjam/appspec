//! Реестр установленных пакетов (`appspec install`) в user и global scope.
//!
//! User scope: `$XDG_DATA_HOME/appspec` (или `$HOME/.local/share/appspec`);
//! global scope: `/var/lib/appspec`. Основной источник — `installed/<name>.json`
//! (его пишет `appspec install`), fallback — старый
//! `<name>/manifest.json` для SIF-установок, сделанных до реестра.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstalledPackage {
    pub name: String,
    /// `user` или `global`
    pub scope: String,
    /// `sif` / `bundle` (если известно)
    pub kind: Option<String>,
    /// Версия или ключ версии (`1.2-1`) в зависимости от источника
    pub version: String,
    pub launcher: Option<String>,
    pub installed_at: Option<String>,
}

impl InstalledPackage {
    pub fn summary(&self) -> String {
        let mut s = self.scope.clone();
        if !self.version.is_empty() {
            s.push(' ');
            s.push_str(&self.version);
        }
        if let Some(kind) = &self.kind {
            if !kind.is_empty() {
                s.push_str(" (");
                s.push_str(kind);
                s.push(')');
            }
        }
        if let Some(launcher) = &self.launcher {
            if !launcher.is_empty() {
                s.push_str(" -> ");
                s.push_str(launcher);
            }
        }
        s
    }
}

#[derive(Deserialize, Default)]
struct RegistryRecord {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    launcher: Option<String>,
    #[serde(default)]
    installed_at: Option<String>,
}

#[derive(Deserialize, Default)]
struct ManifestRecord {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    launcher: Option<String>,
    #[serde(default)]
    installed_at: Option<String>,
}

fn user_data_dir() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("XDG_DATA_HOME") {
        if !v.is_empty() {
            return Some(PathBuf::from(v));
        }
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
}

/// Все установленные пакеты в обоих scope (user + global).
pub fn scan() -> Vec<InstalledPackage> {
    let mut map: BTreeMap<(String, String), InstalledPackage> = BTreeMap::new();
    if let Some(base) = user_data_dir() {
        scan_root(&mut map, &base.join("appspec"), "user");
    }
    scan_root(&mut map, Path::new("/var/lib/appspec"), "global");
    let mut out: Vec<InstalledPackage> = map.into_values().collect();
    out.sort_by(|a, b| {
        let scope_rank = |s: &str| if s == "user" { 0 } else { 1 };
        a.name
            .cmp(&b.name)
            .then_with(|| scope_rank(&a.scope).cmp(&scope_rank(&b.scope)))
    });
    out
}

fn scan_root(map: &mut BTreeMap<(String, String), InstalledPackage>, root: &Path, scope: &str) {
    // Старые SIF-установки: <root>/<name>/manifest.json.
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if path.file_name().and_then(|n| n.to_str()) == Some("installed") {
                continue;
            }
            let manifest = path.join("manifest.json");
            let Ok(text) = fs::read_to_string(&manifest) else {
                continue;
            };
            let Ok(rec) = serde_json::from_str::<ManifestRecord>(&text) else {
                continue;
            };
            let name = rec.name.or_else(|| {
                path.file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string)
            });
            let Some(name) = name.filter(|n| !n.is_empty()) else {
                continue;
            };
            let entry = InstalledPackage {
                name: name.clone(),
                scope: scope.to_string(),
                kind: Some("sif".to_string()),
                version: rec.version.unwrap_or_default(),
                launcher: rec.launcher,
                installed_at: rec.installed_at,
            };
            map.entry((scope.to_string(), name)).or_insert(entry);
        }
    }

    // Реестр, который пишет текущий `appspec install`.
    let reg_dir = root.join("installed");
    let Ok(entries) = fs::read_dir(&reg_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(rec) = serde_json::from_str::<RegistryRecord>(&text) else {
            continue;
        };
        let name = rec.name.or_else(|| {
            path.file_stem()
                .and_then(|n| n.to_str())
                .map(str::to_string)
        });
        let Some(name) = name.filter(|n| !n.is_empty()) else {
            continue;
        };
        let key = (scope.to_string(), name.clone());
        let prev = map.get(&key);
        let entry = InstalledPackage {
            name,
            scope: scope.to_string(),
            kind: rec.kind.or_else(|| prev.and_then(|p| p.kind.clone())),
            version: rec
                .version
                .filter(|v| !v.is_empty())
                .or_else(|| prev.map(|p| p.version.clone()))
                .unwrap_or_default(),
            launcher: rec
                .launcher
                .or_else(|| prev.and_then(|p| p.launcher.clone())),
            installed_at: rec
                .installed_at
                .or_else(|| prev.and_then(|p| p.installed_at.clone())),
        };
        map.insert(key, entry);
    }
}

/// Сгруппировать по имени пакета (lowercase) для поиска/аннотации.
pub fn by_name(list: &[InstalledPackage]) -> BTreeMap<String, Vec<InstalledPackage>> {
    let mut map: BTreeMap<String, Vec<InstalledPackage>> = BTreeMap::new();
    for pkg in list {
        map.entry(pkg.name.to_lowercase())
            .or_default()
            .push(pkg.clone());
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("appspec-installed-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn scans_registry_and_manifest_with_scope() {
        let root = tmpdir("scan");
        fs::create_dir_all(root.join("installed")).unwrap();
        fs::write(
            root.join("installed/demo.json"),
            r#"{"name":"demo","kind":"bundle","version":"1.2-1","launcher":"/bin/demo","installed_at":"2026-01-01T00:00:00Z"}"#,
        )
        .unwrap();
        fs::create_dir_all(root.join("oldpkg")).unwrap();
        fs::write(
            root.join("oldpkg/manifest.json"),
            r#"{"name":"oldpkg","version":"0.9","launcher":"/bin/oldpkg","installed_at":"2025-01-01T00:00:00Z"}"#,
        )
        .unwrap();
        let mut map = BTreeMap::new();
        scan_root(&mut map, &root, "user");
        let list: Vec<_> = map.into_values().collect();
        assert_eq!(list.len(), 2);
        let demo = list.iter().find(|p| p.name == "demo").unwrap();
        assert_eq!(demo.scope, "user");
        assert_eq!(demo.kind.as_deref(), Some("bundle"));
        let old = list.iter().find(|p| p.name == "oldpkg").unwrap();
        assert_eq!(old.kind.as_deref(), Some("sif"));
        assert_eq!(old.version, "0.9");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn registry_overrides_manifest_fields() {
        let root = tmpdir("merge");
        fs::create_dir_all(root.join("demo")).unwrap();
        fs::write(
            root.join("demo/manifest.json"),
            r#"{"name":"demo","version":"1.0","launcher":"/old/demo"}"#,
        )
        .unwrap();
        fs::create_dir_all(root.join("installed")).unwrap();
        fs::write(
            root.join("installed/demo.json"),
            r#"{"name":"demo","kind":"sif","version":"1.0-2","launcher":"/new/demo"}"#,
        )
        .unwrap();
        let mut map = BTreeMap::new();
        scan_root(&mut map, &root, "global");
        let list: Vec<_> = map.into_values().collect();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].scope, "global");
        assert_eq!(list[0].version, "1.0-2");
        assert_eq!(list[0].kind.as_deref(), Some("sif"));
        assert_eq!(list[0].launcher.as_deref(), Some("/new/demo"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_and_malformed_entries_are_ignored() {
        let root = tmpdir("bad");
        fs::create_dir_all(root.join("installed")).unwrap();
        fs::write(root.join("installed/bad.json"), "{not json").unwrap();
        let mut map = BTreeMap::new();
        scan_root(&mut map, &root, "user");
        assert!(map.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn combines_user_and_global() {
        let user = tmpdir("scopes-user");
        let global = tmpdir("scopes-global");
        fs::create_dir_all(user.join("installed")).unwrap();
        fs::create_dir_all(global.join("installed")).unwrap();
        fs::write(
            user.join("installed/demo.json"),
            r#"{"name":"demo","kind":"bundle","version":"1.0-1","launcher":"/u/demo"}"#,
        )
        .unwrap();
        fs::write(
            global.join("installed/demo.json"),
            r#"{"name":"demo","kind":"sif","version":"1.0-1","launcher":"/g/demo"}"#,
        )
        .unwrap();
        let mut map = BTreeMap::new();
        scan_root(&mut map, &user, "user");
        scan_root(&mut map, &global, "global");
        let mut list: Vec<_> = map.into_values().collect();
        list.sort_by(|a, b| {
            let rank = |s: &str| if s == "user" { 0 } else { 1 };
            a.name
                .cmp(&b.name)
                .then(rank(&a.scope).cmp(&rank(&b.scope)))
        });
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].scope, "user");
        assert_eq!(list[1].scope, "global");
        let _ = fs::remove_dir_all(&user);
        let _ = fs::remove_dir_all(&global);
    }
}
