//! Навигация: slug'и, буквы, категории/теги и пагинация (NV-1…NV-3).

use std::collections::{BTreeMap, BTreeSet};

use super::model::{CatalogModel, SitePackage};

/// Нормализация категории/тега в `[a-z0-9-]` (SM-3).
pub fn slugify(input: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in input.chars() {
        let c = ch.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            out.push(c);
            dash = false;
        } else if !out.is_empty() && !dash {
            out.push('-');
            dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// Первая буква имени пакета (`a`–`z`), иначе `None`.
pub fn letter_of(name: &str) -> Option<String> {
    let c = name.chars().next()?.to_ascii_lowercase();
    if c.is_ascii_lowercase() {
        Some(c.to_string())
    } else {
        None
    }
}

/// Порядок в списках: featured → rank (больше = выше) → имя.
pub fn sort_packages(packages: &mut [&SitePackage]) {
    packages.sort_by(|a, b| {
        b.featured
            .cmp(&a.featured)
            .then_with(|| b.rank.unwrap_or(0).cmp(&a.rank.unwrap_or(0)))
            .then_with(|| a.name.cmp(&b.name))
    });
}

fn push_unique(list: &mut Vec<String>, value: String) {
    if !value.is_empty() && !list.iter().any(|v| v == &value) {
        list.push(value);
    }
}

/// Группы категорий: slug → пакеты (отсортированы).
///
/// Если каталог не задал категории, используется встроенная таксономия
/// (презентационный fallback), чтобы группы были и при index-only источнике.
pub fn categories(model: &CatalogModel) -> BTreeMap<String, Vec<&SitePackage>> {
    let mut grouped: BTreeMap<String, Vec<&SitePackage>> = BTreeMap::new();
    for pkg in &model.packages {
        for slug in effective_categories(pkg) {
            grouped.entry(slug).or_default().push(pkg);
        }
    }
    for list in grouped.values_mut() {
        sort_packages(list);
    }
    grouped
}

pub fn effective_categories(pkg: &SitePackage) -> Vec<String> {
    let mut out = Vec::new();
    for raw in &pkg.categories {
        push_unique(&mut out, slugify(raw));
    }
    if out.is_empty() {
        for slug in default_categories(pkg) {
            push_unique(&mut out, slug.to_string());
        }
    }
    out
}

/// Встроенная таксономия для index-only источника без каталога.
pub fn default_categories(pkg: &SitePackage) -> Vec<&'static str> {
    let name = pkg.name.as_str();
    const EXACT: &[(&str, &[&str])] = &[
        ("ghidra", &["security", "development"]),
        ("openshot", &["multimedia", "graphics"]),
        ("strawberry", &["multimedia"]),
        ("vlc-minimal", &["multimedia"]),
        ("vlc", &["multimedia"]),
        ("libreoffice", &["office"]),
        ("joplin", &["office"]),
        ("mattermost-desktop", &["network"]),
        ("syncthing", &["network"]),
        ("wireguard", &["network"]),
        ("megasync", &["network"]),
        ("fdroid-carrier", &["network"]),
        ("rosa-messenger-carrier", &["network"]),
        ("virt-manager", &["system"]),
        ("virt-daemon", &["system"]),
        ("android-emulator", &["system"]),
        ("mkisofs", &["system"]),
        ("portable-secret", &["security"]),
        ("git", &["development"]),
        ("uv", &["development"]),
        ("podman", &["development"]),
        ("buildah", &["development"]),
        ("apptainer", &["development"]),
        ("docker-compose", &["development"]),
        ("kubectl", &["development"]),
        ("ansible", &["development"]),
        ("opentofu", &["development"]),
        ("opentofu-libvirt", &["development"]),
        ("opencode", &["development"]),
        ("opencode-desktop", &["development"]),
        ("vscodium", &["development"]),
        ("vscodium-dev", &["development"]),
        ("ipfs-cli", &["development", "network"]),
        ("web", &["development"]),
        ("termsvg", &["development"]),
    ];
    for (known, cats) in EXACT {
        if name == *known {
            return cats.to_vec();
        }
    }
    let n = name.to_ascii_lowercase();
    if n.contains("virt") || n.contains("emulator") || n.contains("iso") {
        return vec!["system"];
    }
    if n.contains("vlc")
        || n.contains("player")
        || n.contains("music")
        || n.contains("video")
        || n.contains("openshot")
    {
        return vec!["multimedia"];
    }
    if n.contains("office") || n.contains("doc") {
        return vec!["office"];
    }
    if n.contains("vpn")
        || n.contains("wire")
        || n.contains("sync")
        || n.contains("messenger")
        || n.contains("carrier")
        || n.contains("chat")
    {
        return vec!["network"];
    }
    if n.contains("secret") || n.contains("security") {
        return vec!["security"];
    }
    if n.contains("kube")
        || n.contains("docker")
        || n.contains("podman")
        || n.contains("buildah")
        || n.contains("git")
        || n.contains("code")
        || n.contains("dev")
        || n.contains("ipfs")
        || n.contains("tofu")
        || n.contains("term")
        || n.contains("ansible")
    {
        return vec!["development"];
    }
    vec!["utilities"]
}

/// Группы тегов: slug → пакеты (отсортированы).
pub fn tags(model: &CatalogModel) -> BTreeMap<String, Vec<&SitePackage>> {
    group(model, |pkg| &pkg.tags)
}

/// Группы по первой букве имени.
pub fn letters(model: &CatalogModel) -> BTreeMap<String, Vec<&SitePackage>> {
    let mut out: BTreeMap<String, Vec<&SitePackage>> = BTreeMap::new();
    for pkg in &model.packages {
        if let Some(letter) = letter_of(&pkg.name) {
            out.entry(letter).or_default().push(pkg);
        }
    }
    for list in out.values_mut() {
        sort_packages(list);
    }
    out
}

/// Featured-пакеты (для главной).
pub fn featured(model: &CatalogModel) -> Vec<&SitePackage> {
    let mut list: Vec<&SitePackage> = model.packages.iter().filter(|p| p.featured).collect();
    sort_packages(&mut list);
    list
}

/// Статические страницы каталога.
pub fn paginate<'a>(packages: &[&'a SitePackage], page_size: usize) -> Vec<Vec<&'a SitePackage>> {
    let size = page_size.max(1);
    if packages.is_empty() {
        return vec![Vec::new()];
    }
    packages.chunks(size).map(|chunk| chunk.to_vec()).collect()
}

fn group<F>(model: &CatalogModel, keys: F) -> BTreeMap<String, Vec<&SitePackage>>
where
    F: Fn(&SitePackage) -> &Vec<String>,
{
    let mut grouped: BTreeMap<String, Vec<&SitePackage>> = BTreeMap::new();
    for pkg in &model.packages {
        let mut slugs = Vec::new();
        for raw in keys(pkg) {
            push_unique(&mut slugs, slugify(raw));
        }
        for slug in slugs {
            grouped.entry(slug).or_default().push(pkg);
        }
    }
    for list in grouped.values_mut() {
        sort_packages(list);
    }
    grouped
}

/// Все буквы, встречающиеся в каталоге (для меню).
pub fn letter_index(model: &CatalogModel) -> Vec<String> {
    let mut set: BTreeSet<String> = BTreeSet::new();
    for pkg in &model.packages {
        if let Some(letter) = letter_of(&pkg.name) {
            set.insert(letter);
        }
    }
    set.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_normalized() {
        assert_eq!(slugify("Editor Tools"), "editor-tools");
        assert_eq!(slugify("C++ / IDE"), "c-ide");
        assert_eq!(slugify("-- x --"), "x");
        assert_eq!(slugify(""), "");
    }

    #[test]
    fn letters_and_empty() {
        assert_eq!(letter_of("foo"), Some("f".into()));
        assert_eq!(letter_of("Bar"), Some("b".into()));
        assert_eq!(letter_of("3d"), None);
        assert_eq!(letter_of(""), None);
    }

    #[test]
    fn pagination_splits() {
        assert_eq!(paginate(&[], 48).len(), 1);
        let pkgs: Vec<SitePackage> = (0..100).map(dummy).collect();
        let refs: Vec<&SitePackage> = pkgs.iter().collect();
        let pages = paginate(&refs, 48);
        assert_eq!(pages.len(), 3);
        assert_eq!(pages[0].len(), 48);
        assert_eq!(pages[2].len(), 4);
    }

    #[test]
    fn default_taxonomy_covers_known_apps() {
        let mut pkg = dummy(1);
        pkg.name = "vlc-minimal".into();
        assert_eq!(default_categories(&pkg), vec!["multimedia"]);
        pkg.name = "ghidra".into();
        assert_eq!(default_categories(&pkg), vec!["security", "development"]);
        pkg.name = "libreoffice".into();
        assert_eq!(default_categories(&pkg), vec!["office"]);
        pkg.name = "syncthing".into();
        assert_eq!(default_categories(&pkg), vec!["network"]);
        pkg.name = "unknown-thing".into();
        assert_eq!(default_categories(&pkg), vec!["utilities"]);
    }

    fn dummy(name: usize) -> SitePackage {
        SitePackage {
            name: format!("pkg{name:03}"),
            kind: "sif".into(),
            arch: "noarch".into(),
            latest: "1.0-1".into(),
            license: None,
            vendor: None,
            url: None,
            summary: None,
            description: None,
            packager: None,
            versions: Vec::new(),
            display_name: None,
            categories: Vec::new(),
            tags: Vec::new(),
            featured: false,
            rank: None,
            accent: None,
            screenshots: Vec::new(),
            source_url: None,
            documentation_url: None,
        }
    }
}
