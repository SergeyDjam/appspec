mod common;

use std::path::Path;

use appspec::site::cli::{BuildArgs, Command};
use common::{fixture_repo, TempDir};

fn build(root: &Path, out: &Path, page_size: Option<usize>, index_only: bool) -> i32 {
    let args = BuildArgs {
        root: Some(root.to_path_buf()),
        out: Some(out.to_path_buf()),
        page_size,
        index_only,
        no_runtime: true,
        json: true,
        base_url: Some("https://example.org/app".into()),
        ..Default::default()
    };
    appspec::site::run(Command::Build(args)).unwrap()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn card_count(html: &str) -> usize {
    html.matches("class=\"card\"").count()
}

#[test]
fn categories_tags_and_letters_are_generated() {
    let out = TempDir::new("nav-groups");
    assert_eq!(build(&fixture_repo(), &out.path, None, false), 0);

    for rel in [
        "c/demo/index.html",
        "c/cli/index.html",
        "t/fixture/index.html",
        "a/f/index.html",
        "a/b/index.html",
        "a/d/index.html",
        "page/1/index.html",
        "ru/c/demo/index.html",
    ] {
        assert!(out.join(rel).is_file(), "missing {rel}");
    }

    let demo = read(&out.join("c/demo/index.html"));
    assert_eq!(card_count(&demo), 1, "demo has only foo");
    assert!(demo.contains("data-package=\"foo\""));

    let cli = read(&out.join("c/cli/index.html"));
    assert!(cli.contains("data-package=\"bar\""));
    assert!(!cli.contains("data-package=\"foo\""));

    let letter = read(&out.join("a/f/index.html"));
    assert!(letter.contains("data-package=\"foo\""));

    let index = read(&out.join("index.html"));
    assert!(!index.contains("Featured"));
    assert!(index.contains("Groups"));
    assert!(index.contains("New"));
    assert!(index.contains("Recently updated"));
    assert!(index.contains("Alphabet"));
    assert!(index.contains("href=\"c/demo/\""), "category link on home");
    assert!(index.contains("href=\"a/f/\""), "letter link on home");
    assert!(index.contains("href=\"new/\""), "new section link");
    assert!(index.contains("href=\"updated/\""), "updated section link");
    assert!(index.contains("href=\"page/1/\""), "all section link");
    assert!(
        !index.contains("class=\"group-block\""),
        "group card blocks must not be on the home page"
    );
}

#[test]
fn sitemap_contains_navigation_routes() {
    let out = TempDir::new("nav-sitemap");
    assert_eq!(build(&fixture_repo(), &out.path, None, false), 0);
    let xml = read(&out.join("sitemap.xml"));
    for route in [
        "c/demo/",
        "c/cli/",
        "t/fixture/",
        "a/f/",
        "page/1/",
        "new/",
        "updated/",
    ] {
        assert!(
            xml.contains(&format!("/app/{route}")),
            "sitemap misses {route}"
        );
    }
}

#[test]
fn default_groups_work_without_catalog() {
    let repo = TempDir::new("groups-repo");
    let mut packages = serde_json::Map::new();
    for name in [
        "ghidra",
        "vlc-minimal",
        "libreoffice",
        "syncthing",
        "buildah",
    ] {
        packages.insert(
            name.into(),
            serde_json::json!({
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
            }),
        );
    }
    let index = serde_json::json!({
        "schema": 1,
        "repo": "fixture",
        "updated": "2026-01-01T00:00:00Z",
        "generator": "test",
        "packages": packages,
    });
    std::fs::write(
        repo.join("index.json"),
        serde_json::to_vec_pretty(&index).unwrap(),
    )
    .unwrap();

    let out = TempDir::new("groups-out");
    assert_eq!(build(&repo.path, &out.path, None, true), 0);

    for group in ["security", "development", "multimedia", "office", "network"] {
        assert!(
            out.path.join(format!("c/{group}/index.html")).is_file(),
            "missing group page {group}"
        );
    }
    let index = read(&out.join("index.html"));
    for label in [
        "Groups",
        "Security",
        "Multimedia",
        "Office",
        "Network",
        "Development",
    ] {
        assert!(index.contains(label), "home misses group label {label}");
    }
    assert!(index.contains("Alphabet"));
    assert!(index.contains("All packages"));
    for page in ["new", "updated"] {
        assert!(
            out.path.join(format!("{page}/index.html")).is_file(),
            "missing {page} page"
        );
    }

    let new_page = read(&out.join("new/index.html"));
    assert!(new_page.contains("data-package=\"ghidra\""));
    let updated_page = read(&out.join("updated/index.html"));
    assert!(!updated_page.contains("data-package=\"ghidra\""));

    let security = read(&out.join("c/security/index.html"));
    assert!(security.contains("Category: Security"));
    assert!(security.contains("data-package=\"ghidra\""));
    assert!(!security.contains("data-package=\"libreoffice\""));
}

#[test]
fn pagination_splits_hundred_packages() {
    let repo = TempDir::new("nav-100-repo");
    let mut packages = serde_json::Map::new();
    for i in 0..100 {
        let name = format!("pkg{i:03}");
        packages.insert(
            name,
            serde_json::json!({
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
            }),
        );
    }
    let index = serde_json::json!({
        "schema": 1,
        "repo": "fixture",
        "updated": "2026-01-01T00:00:00Z",
        "generator": "test",
        "packages": packages,
    });
    std::fs::write(
        repo.join("index.json"),
        serde_json::to_vec_pretty(&index).unwrap(),
    )
    .unwrap();

    let out = TempDir::new("nav-100-out");
    assert_eq!(build(&repo.path, &out.path, Some(48), true), 0);

    for page in 1..=3 {
        assert!(
            out.path.join(format!("page/{page}/index.html")).is_file(),
            "missing page {page}"
        );
    }
    let first = read(&out.join("page/1/index.html"));
    let third = read(&out.join("page/3/index.html"));
    assert_eq!(card_count(&first), 48);
    assert_eq!(card_count(&third), 4, "100 = 48 + 48 + 4");
    assert!(third.contains("rel=\"prev\""));
    assert!(!third.contains("rel=\"next\""));
    assert!(third.contains("Page 3 / 3"));
    assert!(third.contains("canonical\" href=\"https://example.org/app/page/3/\""));
}
