mod common;

use std::path::Path;

use appspec::site::cli::{BuildArgs, Command};
use common::{copy_dir, fixture_repo, TempDir};

fn build_args(root: &Path, out: &Path) -> BuildArgs {
    BuildArgs {
        root: Some(root.to_path_buf()),
        out: Some(out.to_path_buf()),
        json: true,
        ..Default::default()
    }
}

fn build(args: BuildArgs) -> i32 {
    appspec::site::run(Command::Build(args)).unwrap()
}

fn write_catalog(repo: &Path, name: &str, body: &str) {
    let dir = repo.join("catalog").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("catalog.toml"), body).unwrap();
}

fn read_warnings(out: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(out.join("data/catalog.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn catalog_overlay_applies_presentation_fields() {
    let out = TempDir::new("cat-overlay");
    assert_eq!(build(build_args(&fixture_repo(), &out.path)), 0);

    let v = std::fs::read_to_string(out.path.join("data/catalog.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&v).unwrap();
    let packages = v["packages"].as_array().unwrap();
    let foo = &packages[2];
    assert_eq!(foo["name"], "foo");
    assert_eq!(foo["display_name"], "Foo");
    assert_eq!(foo["categories"][0], "demo");
    assert_eq!(foo["featured"], true);
    assert_eq!(foo["rank"], 10);
    assert_eq!(foo["screenshots"].as_array().unwrap().len(), 1);
    assert_eq!(foo["source_url"], "https://example.org/foo");
    assert_eq!(foo["documentation_url"], "https://example.org/foo/docs");
}

#[test]
fn unknown_factual_field_is_reported_and_strict_fails() {
    let repo = TempDir::new("cat-unknown");
    copy_dir(&fixture_repo(), &repo.path);
    write_catalog(
        &repo.path,
        "foo",
        r#"
schema = 1

[app]
display_name = "Foo"
version = "9.9"
"#,
    );

    let out = TempDir::new("cat-unknown-out");
    assert_eq!(build(build_args(&repo.path, &out.path)), 0);
    let warnings = read_warnings(&out.path);
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("catalog_invalid") && w.contains("version")),
        "warning must name file and key: {warnings:?}"
    );

    let strict_out = TempDir::new("cat-unknown-strict");
    let mut args = build_args(&repo.path, &strict_out.path);
    args.strict = true;
    assert_eq!(build(args), 1, "strict must fail on unknown catalog field");
}

#[test]
fn license_mismatch_is_a_warning() {
    let repo = TempDir::new("cat-license");
    copy_dir(&fixture_repo(), &repo.path);
    write_catalog(
        &repo.path,
        "bar",
        r#"
schema = 1

[app]
license = "Apache-2.0"
"#,
    );

    let out = TempDir::new("cat-license-out");
    assert_eq!(build(build_args(&repo.path, &out.path)), 0);
    let warnings = read_warnings(&out.path);
    assert!(warnings
        .iter()
        .any(|w| w == "catalog_license_conflict: bar"));
}

#[test]
fn screenshot_validation_and_symlink_escape() {
    let repo = TempDir::new("cat-shots");
    copy_dir(&fixture_repo(), &repo.path);
    write_catalog(
        &repo.path,
        "bar",
        r#"
schema = 1

[[screenshots]]
file = "screenshots/missing.png"
alt = "Missing screenshot"
caption = "Nothing"
"#,
    );

    let foo_shots = repo.join("catalog/foo/screenshots/01-main.png");
    std::fs::remove_file(&foo_shots).unwrap();
    std::os::unix::fs::symlink("/etc/hostname", &foo_shots).unwrap();

    let out = TempDir::new("cat-shots-out");
    assert_eq!(build(build_args(&repo.path, &out.path)), 0);
    let warnings = read_warnings(&out.path);
    assert!(warnings
        .iter()
        .any(|w| w == "screenshot_missing: bar/screenshots/missing.png"));
    assert!(warnings
        .iter()
        .any(|w| w == "screenshot_escape: foo/screenshots/01-main.png"));
}

#[test]
fn orphan_catalog_is_reported() {
    let repo = TempDir::new("cat-orphan");
    copy_dir(&fixture_repo(), &repo.path);
    write_catalog(&repo.path, "ghost", "schema = 1\n");

    let out = TempDir::new("cat-orphan-out");
    assert_eq!(build(build_args(&repo.path, &out.path)), 0);
    let warnings = read_warnings(&out.path);
    assert!(warnings.iter().any(|w| w == "orphan_catalog: ghost"));
}

#[test]
fn description_md_renders_as_markdown() {
    let repo = TempDir::new("cat-desc");
    copy_dir(&fixture_repo(), &repo.path);
    std::fs::write(
        repo.join("catalog/foo/description.md"),
        "# Foo\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```rust\nlet x = 1;\n```\n",
    )
    .unwrap();

    let out = TempDir::new("cat-desc-out");
    assert_eq!(build(build_args(&repo.path, &out.path)), 0);
    let html = std::fs::read_to_string(out.path.join("p/foo/index.html")).unwrap();
    assert!(html.contains("<table>"), "markdown table must render");
    assert!(html.contains("<pre><code"), "code block must render");
}
