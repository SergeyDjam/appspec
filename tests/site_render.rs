mod common;

use std::path::Path;

use appspec::site::cli::{BuildArgs, Command};
use common::{copy_dir, fixture_repo, TempDir};

fn build(repo: &Path, out: &Path, base_url: Option<&str>) -> i32 {
    let args = BuildArgs {
        root: Some(repo.to_path_buf()),
        out: Some(out.to_path_buf()),
        base_url: base_url.map(str::to_string),
        json: true,
        // The no-JS baseline tests run without the client runtime.
        no_runtime: true,
        ..Default::default()
    };
    appspec::site::run(Command::Build(args)).unwrap()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn renders_both_locales_and_package_pages() {
    let out = TempDir::new("render-locales");
    assert_eq!(
        build(&fixture_repo(), &out.path, Some("https://example.org/app")),
        0
    );

    for rel in [
        "index.html",
        "ru/index.html",
        "p/foo/index.html",
        "p/foo/v/1.9-1/index.html",
        "p/foo/v/1.10-1/index.html",
        "ru/p/foo/index.html",
        "404.html",
        "ru/404.html",
        "assets/site.css",
        "assets/icons/foo.png",
    ] {
        assert!(out.join(rel).is_file(), "missing {rel}");
    }

    let en = read(&out.join("index.html"));
    assert!(en.contains("<html lang=\"en\">"));
    assert!(en.contains("Appspec Store"));
    assert!(en.contains("href=\"https://example.org/app/\""));
    assert!(en.contains("hreflang=\"ru\" href=\"https://example.org/app/ru/\""));
    assert!(en.contains("assets/site.css"));
    assert!(!en.contains("<script src="), "no JS by default");
    assert!(!en.contains(".js\""), "no JS assets by default");
    assert!(
        en.contains("Русский"),
        "language switch must name the target language"
    );
    assert!(en.contains("Foo — a fixture application"));
    assert!(en.contains("Bar CLI tool"));

    let ru = read(&out.join("ru/index.html"));
    assert!(ru.contains("<html lang=\"ru\">"));
    assert!(ru.contains("English"));
    assert!(ru.contains("https://example.org/app/ru/"));

    let pkg = read(&out.join("p/foo/index.html"));
    assert!(!pkg.contains("appspec install foo"));
    assert!(!pkg.contains("appspec run foo"));
    assert!(pkg.contains("<p>Second paragraph.</p>"));
    assert!(pkg.contains("Version history"));
    assert!(!pkg.contains("<details"), "2 versions need no spoiler");
    // Newest first.
    assert!(pkg.find("1.10-1").unwrap() < pkg.find("1.9-1").unwrap());
    // Links above the history.
    assert!(pkg.find("Links").unwrap() < pkg.find("Version history").unwrap());
    assert!(pkg.contains("assets/icons/foo.png"));
    assert!(pkg.contains("https://ipfs.io/ipfs/bafkrei-foo-110"));
    assert!(pkg.contains("appspec://bafkrei-foo-110?=install"));
    assert!(
        pkg.contains("appspec://bafkrei-foo-19"),
        "previous versions in the history must have a Start action"
    );
    assert!(
        pkg.contains("appspec://bafkrei-foo-110?=install")
            && pkg.contains("appspec://bafkrei-foo-19?=install"),
        "every version row must have an Install action"
    );
    assert!(
        pkg.contains("data/packages/foo.json"),
        "metadata button must point at the package JSON"
    );
    assert!(
        !pkg.contains("href=\"data/catalog.json\""),
        "metadata button must not point at the whole-site catalog"
    );
    let meta: serde_json::Value =
        serde_json::from_str(&read(&out.path.join("data/packages/foo.json"))).unwrap();
    assert_eq!(meta["name"], "foo");
    assert_eq!(meta["latest"], "1.10-1");
    assert_eq!(meta["versions"].as_array().unwrap().len(), 2);
    assert!(
        meta.get("packages").is_none(),
        "single package, not catalog"
    );
    assert!(out.path.join("assets/shots/foo/01-main.png").is_file());
    assert!(pkg.contains("assets/shots/foo/01-main.png"));
    assert!(pkg.contains("alt=\"Foo running\""));

    let version = read(&out.join("p/foo/v/1.9-1/index.html"));
    assert!(version.contains("This is an older version."));
    assert!(version.contains("1.9 (release 1, epoch 0)"));
    assert!(version.contains("appspec://bafkrei-foo-19"));
    assert!(version.contains("appspec://bafkrei-foo-19?=install"));

    let ru_pkg = read(&out.join("ru/p/foo/index.html"));
    assert!(!ru_pkg.contains("Это устаревшая версия."));
    assert!(ru_pkg.contains("Старт"));
    assert!(ru_pkg.contains("Установить"));
    assert!(ru_pkg.contains("История версий"));
}

#[test]
fn version_history_shows_three_latest_and_collapses_older() {
    let repo = TempDir::new("versions-repo");
    let mut versions = serde_json::Map::new();
    for i in 0..=5 {
        let key = format!("1.{i}-1");
        versions.insert(
            key,
            serde_json::json!({
                "version": format!("1.{i}"),
                "release": "1",
                "epoch": 0,
                "arch": "noarch",
                "kind": "sif",
                "built_at": format!("2026-01-0{i}T00:00:00Z"),
                "sif_size": 100 + i,
                "sif_sha256": "00",
                "spec_sha256": "00"
            }),
        );
    }
    let index = serde_json::json!({
        "schema": 1,
        "repo": "fixture",
        "updated": "2026-01-06T00:00:00Z",
        "generator": "test",
        "packages": {"many": {"versions": versions}},
    });
    std::fs::write(
        repo.join("index.json"),
        serde_json::to_vec_pretty(&index).unwrap(),
    )
    .unwrap();

    let out = TempDir::new("versions-out");
    let args = BuildArgs {
        root: Some(repo.path.clone()),
        out: Some(out.path.clone()),
        index_only: true,
        no_runtime: true,
        json: true,
        ..Default::default()
    };
    assert_eq!(appspec::site::run(Command::Build(args)).unwrap(), 0);

    let pkg = read(&out.path.join("p/many/index.html"));
    let split = pkg.find("<details").expect("older versions must collapse");
    let (visible, hidden) = pkg.split_at(split);

    assert!(visible.contains("1.5-1"));
    assert!(visible.contains("1.4-1"));
    assert!(visible.contains("1.3-1"));
    assert!(!visible.contains("1.2-1"), "only three visible versions");
    let p5 = visible.find("1.5-1").unwrap();
    let p4 = visible.find("1.4-1").unwrap();
    let p3 = visible.find("1.3-1").unwrap();
    assert!(p5 < p4 && p4 < p3, "newest first");

    assert!(hidden.contains("Previous versions (3)"));
    assert!(hidden.contains("1.2-1"));
    assert!(hidden.contains("1.1-1"));
    assert!(hidden.contains("1.0-1"));
    let h2 = hidden.find("1.2-1").unwrap();
    let h1 = hidden.find("1.1-1").unwrap();
    let h0 = hidden.find("1.0-1").unwrap();
    assert!(h2 < h1 && h1 < h0, "older versions newest first");
}

#[test]
fn package_meta_is_package_specific_not_site_description() {
    let repo = TempDir::new("pkgmeta-repo");
    let index = serde_json::json!({
        "schema": 1,
        "repo": "fixture",
        "updated": "2026-01-01T00:00:00Z",
        "generator": "test",
        "packages": {
            "bare": {
                "versions": {
                    "1.0-1": {
                        "version": "1.0",
                        "release": "1",
                        "epoch": 0,
                        "arch": "noarch",
                        "kind": "sif",
                        "built_at": "2026-01-01T00:00:00Z",
                        "sif_size": 1,
                        "sif_sha256": "00",
                        "spec_sha256": "00"
                    }
                }
            }
        }
    });
    std::fs::write(
        repo.join("index.json"),
        serde_json::to_vec_pretty(&index).unwrap(),
    )
    .unwrap();

    let cfg_dir = TempDir::new("pkgmeta-cfg");
    let cfg = cfg_dir.join("site.toml");
    std::fs::write(&cfg, "[site]\ndescription = \"SITE DESCRIPTION ONLY\"\n").unwrap();

    let out = TempDir::new("pkgmeta-out");
    let args = BuildArgs {
        config: Some(cfg),
        root: Some(repo.path.clone()),
        out: Some(out.path.clone()),
        index_only: true,
        no_runtime: true,
        json: true,
        ..Default::default()
    };
    assert_eq!(appspec::site::run(Command::Build(args)).unwrap(), 0);

    let pkg = read(&out.path.join("p/bare/index.html"));
    assert!(
        !pkg.contains("SITE DESCRIPTION ONLY"),
        "site description leaked into package metadata"
    );
    assert!(pkg.contains("name=\"description\" content=\"bare 1.0-1 (noarch)\""));
    assert!(pkg.contains("property=\"og:description\" content=\"bare 1.0-1 (noarch)\""));
    assert!(pkg.contains("\"description\": \"bare 1.0-1 (noarch)\""));
    assert!(!pkg.contains("class=\"package-summary\""));

    // The site description still belongs to the catalog page.
    let home = read(&out.path.join("index.html"));
    assert!(home.contains("SITE DESCRIPTION ONLY"));
}

#[test]
fn metadata_is_escaped_and_markdown_is_sanitized() {
    let repo = TempDir::new("xss-repo");
    copy_dir(&fixture_repo(), &repo.path);
    let meta_path = repo.join("packages/foo/1.10-1/meta.json");
    let text = std::fs::read_to_string(&meta_path).unwrap();
    let text = text.replace(
        "Newer foo release with a longer description.\\n\\nSecond paragraph.",
        "<script>alert(1)</script>\\n\\n[x](javascript:alert(2))\\n\\n| a | b |\\n|---|---|\\n| 1 | 2 |",
    );
    std::fs::write(&meta_path, text).unwrap();

    let out = TempDir::new("xss-out");
    assert_eq!(build(&repo.path, &out.path, None), 0);
    let html = read(&out.join("p/foo/index.html"));

    assert!(!html.contains("<script>alert(1)</script>"));
    assert!(html.contains("&lt;script&gt;"));
    assert!(!html.contains("javascript:"));
    assert!(html.contains("<table>"), "markdown tables must render");
}

#[test]
fn missing_icon_gets_generated_monogram() {
    let repo = TempDir::new("icon-repo");
    copy_dir(&fixture_repo(), &repo.path);
    std::fs::remove_file(repo.join("packages/bar/2.0-1/icon.svg")).unwrap();

    let out = TempDir::new("icon-out");
    assert_eq!(build(&repo.path, &out.path, None), 0);
    let html = read(&out.join("p/bar/index.html"));
    assert!(html.contains("assets/icons/bar.svg"));
    let svg = read(&out.join("assets/icons/bar.svg"));
    assert!(svg.contains("<svg"));
    assert!(
        svg.contains(">B</text>"),
        "monogram uses the package initial"
    );
}

#[test]
fn builtin_icon_is_used_for_known_package_without_repo_icon() {
    let repo = TempDir::new("builtin-icon-repo");
    copy_dir(&fixture_repo(), &repo.path);
    let index_path = repo.join("index.json");
    let mut index: serde_json::Value = serde_json::from_str(&read(&index_path)).unwrap();
    let mut pkg = index["packages"]["bar"].clone();
    for (_, version) in pkg["versions"].as_object_mut().unwrap().iter_mut() {
        let fields = version.as_object_mut().unwrap();
        for key in ["icon_filename", "icon_sha256", "icon_mimetype", "icon_size"] {
            fields.remove(key);
        }
    }
    index["packages"]["ghidra"] = pkg;
    std::fs::write(&index_path, serde_json::to_vec_pretty(&index).unwrap()).unwrap();

    let out = TempDir::new("builtin-icon-out");
    assert_eq!(build(&repo.path, &out.path, None), 0);
    assert!(out.join("assets/icons/ghidra.png").is_file());
    let html = read(&out.join("p/ghidra/index.html"));
    assert!(html.contains("assets/icons/ghidra.png"));
    let attribution = read(&out.join("assets/icons/ATTRIBUTION.txt"));
    assert!(attribution.contains("ghidra"));
    assert!(attribution.contains("Apache-2.0"));
}

#[test]
fn sitemap_robots_and_json_ld_are_written() {
    let out = TempDir::new("seo");
    assert_eq!(
        build(&fixture_repo(), &out.path, Some("https://example.org/app")),
        0
    );

    assert!(out.path.join("sitemap.xml").is_file());
    assert!(out.path.join("robots.txt").is_file());
    assert!(out.path.join(".nojekyll").is_file());

    let sitemap = read(&out.path.join("sitemap.xml"));
    assert!(sitemap.contains("<urlset"));
    assert!(sitemap.contains("https://example.org/app/p/foo/"));

    let robots = read(&out.path.join("robots.txt"));
    assert!(robots.contains("Sitemap: https://example.org/app/sitemap.xml"));

    let html = read(&out.path.join("p/foo/index.html"));
    assert!(html.contains("application/ld+json"));
    assert!(html.contains("SoftwareApplication"));

    let index = read(&out.path.join("index.html"));
    assert!(index.contains("application/ld+json"));
    assert!(index.contains("WebSite"));
}

#[test]
fn internal_links_resolve() {
    let out = TempDir::new("internal-links");
    assert_eq!(build(&fixture_repo(), &out.path, None), 0);

    let mut bad = Vec::new();
    check_dir(&out.path, &out.path, &mut bad);
    assert!(bad.is_empty(), "unresolved internal links: {bad:?}");
}

fn check_dir(dir: &std::path::Path, _out_root: &std::path::Path, bad: &mut Vec<String>) {
    if dir.is_file() {
        if dir.extension().and_then(|e| e.to_str()) == Some("html") {
            let text = std::fs::read_to_string(dir).unwrap();
            for attr in ["href", "src"] {
                for value in extract_attrs(&text, attr) {
                    if is_external(&value) || value.starts_with('#') {
                        continue;
                    }
                    let base = dir.parent().unwrap();
                    let resolved = base.join(&value);
                    if !resolved.exists() {
                        bad.push(format!("{} -> {}", dir.display(), value));
                    }
                }
            }
        }
        return;
    }
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        check_dir(&entry.path(), _out_root, bad);
    }
}

fn is_external(value: &str) -> bool {
    value.starts_with("http://")
        || value.starts_with("https://")
        || value.starts_with("ipfs://")
        || value.starts_with("ipns://")
        || value.starts_with("appspec://")
        || value.starts_with("mailto:")
        || value.starts_with("data:")
        || value.starts_with('/')
}

fn extract_attrs(text: &str, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(idx) = rest.find(&format!("{name}=\"")) {
        let after = &rest[idx + name.len() + 2..];
        let end = after.find('"').unwrap();
        out.push(after[..end].to_string());
        rest = &after[end + 1..];
    }
    out
}

#[test]
fn catalog_overlay_i18n_localizes_package_page() {
    let repo = TempDir::new("i18n-overlay");
    copy_dir(&fixture_repo(), &repo.path);
    let dir = repo.path.join("catalog/foo/i18n");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("ru.toml"),
        "display_name = \"Фау\"\nsummary = \"Фау — тестовое приложение\"\n",
    )
    .unwrap();

    let out = TempDir::new("i18n-overlay-out");
    assert_eq!(build(&repo.path, &out.path, None), 0);

    let ru = read(&out.path.join("ru/p/foo/index.html"));
    assert!(ru.contains("Фау — тестовое приложение"));
    assert!(ru.contains("Фау"));

    let en = read(&out.path.join("p/foo/index.html"));
    assert!(en.contains("Foo — a fixture application"));

    // Факты из репозитория не переводятся.
    assert!(ru.contains("1.10"));
    assert!(ru.contains("amd64"));
}

#[test]
fn html_budgets_and_no_scripts() {
    let out = TempDir::new("budgets");
    assert_eq!(build(&fixture_repo(), &out.path, None), 0);

    let index = read(&out.path.join("index.html"));
    assert!(!index.contains("<script src="));
    let pkg = read(&out.path.join("p/foo/index.html"));
    assert!(!pkg.contains("<script src="));
    assert!(
        pkg.len() <= 150 * 1024,
        "package page too big: {}",
        pkg.len()
    );

    let css = std::fs::read(out.path.join("assets/site.css")).unwrap();
    assert!(css.len() <= 30 * 1024, "css too big: {}", css.len());
}
