mod common;

use assert_cmd::Command;
use serde_json::json;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

fn appspec() -> Command {
    Command::cargo_bin("appspec").expect("appspec binary built")
}

fn ver(version: &str, release: &str, sha: &str) -> serde_json::Value {
    json!({
        "epoch": 0,
        "version": version,
        "release": release,
        "arch": "amd64",
        "sif_sha256": sha,
        "sif_size": 1,
        "spec_sha256": "00",
        "spec_size": 1,
        "built_at": "2026-12-01T00:00:00Z",
        "generator": "test",
        "tags": [],
        "requires": [],
        "provides": []
    })
}

fn make_repo(root: &Path, name: &str, packages: serde_json::Value) {
    appspec()
        .args(["repo", "init", root.to_str().unwrap(), "--name", name])
        .assert()
        .success();
    let idx = json!({
        "schema": 1,
        "repo": name,
        "updated": "2026-12-01T00:00:00Z",
        "generator": "test",
        "signature": "",
        "packages": packages,
    });
    fs::write(
        root.join("index.json"),
        serde_json::to_vec_pretty(&idx).unwrap(),
    )
    .unwrap();
}

fn write_meta(root: &Path, name: &str, key: &str, summary: &str) {
    let dir = root.join("packages").join(name).join(key);
    fs::create_dir_all(&dir).unwrap();
    let meta = json!({
        "schema": 1,
        "name": name,
        "version": "1.0",
        "release": "1",
        "epoch": 0,
        "arch": "amd64",
        "summary": summary,
        "sif_sha256": "00",
        "sif_size": 1,
        "spec_sha256": "00",
        "spec_size": 1,
        "spec_filename": "spec.appspec",
        "generator": "test",
        "built_at": "2026-12-01T00:00:00Z"
    });
    fs::write(
        dir.join("meta.json"),
        serde_json::to_vec_pretty(&meta).unwrap(),
    )
    .unwrap();
    fs::write(
        dir.join("spec.appspec"),
        "[package]\nname = \"foo\"\nversion = \"1.0\"\n",
    )
    .unwrap();
}

#[test]
fn federated_ls_search_and_conflicts() {
    let tmp = TempDir::new().unwrap();
    let a = tmp.path().join("a");
    let b = tmp.path().join("b");
    make_repo(
        &a,
        "repo-a",
        json!({
            "foo": {"summary": "foo from a", "versions": {"1.0-1": ver("1.0", "1", "aaaa")}},
            "clash": {"summary": "clash from a", "versions": {"1.0-1": ver("1.0", "1", "1111")}}
        }),
    );
    make_repo(
        &b,
        "repo-b",
        json!({
            "foo": {"summary": "foo from b", "versions": {"1.0-1": ver("1.0", "1", "aaaa")}},
            "baz": {"summary": "baz", "versions": {"1.0-1": ver("1.0", "1", "bbbb")}},
            "clash": {"summary": "clash from b", "versions": {"1.0-1": ver("1.0", "1", "2222")}}
        }),
    );

    let out = appspec()
        .args([
            "repo",
            "ls",
            "--repo",
            a.to_str().unwrap(),
            "--repo",
            b.to_str().unwrap(),
            "--json",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert!(v.get("foo").is_some());
    assert!(v.get("baz").is_some());
    assert_eq!(
        v["foo"]["versions"]["1.0-1"]["sources"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(v["clash"]["versions"]["1.0-1"]["conflicts"].is_array());

    let out = appspec()
        .args([
            "repo",
            "search",
            "clash",
            "--repo",
            a.to_str().unwrap(),
            "--repo",
            b.to_str().unwrap(),
            "--json",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(v[0]["versions"][0]["sif_sha256"], "1111");
    assert_eq!(v[0]["versions"][0]["sources"].as_array().unwrap().len(), 2);
    assert!(v[0]["versions"][0]["conflicts"].is_array());

    appspec()
        .args([
            "repo",
            "ls",
            "--repo",
            a.to_str().unwrap(),
            "--repo",
            b.to_str().unwrap(),
            "--strict",
        ])
        .assert()
        .failure();
}

#[test]
fn federated_show_uses_first_source() {
    let tmp = TempDir::new().unwrap();
    let a = tmp.path().join("a");
    let b = tmp.path().join("b");
    make_repo(
        &a,
        "repo-a",
        json!({"foo": {"versions": {"1.0-1": ver("1.0", "1", "aaaa")}}}),
    );
    make_repo(
        &b,
        "repo-b",
        json!({"foo": {"versions": {"1.0-1": ver("1.0", "1", "aaaa")}}}),
    );
    write_meta(&a, "foo", "1.0-1", "summary from a");
    write_meta(&b, "foo", "1.0-1", "summary from b");

    let out = appspec()
        .args([
            "repo",
            "show",
            "foo:1.0-1",
            "--repo",
            a.to_str().unwrap(),
            "--repo",
            b.to_str().unwrap(),
            "--json",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(v["summary"], "summary from a");
}

#[test]
fn profile_sources_federate() {
    let tmp = TempDir::new().unwrap();
    let a = tmp.path().join("a");
    let b = tmp.path().join("b");
    make_repo(
        &a,
        "repo-a",
        json!({"foo": {"versions": {"1.0-1": ver("1.0", "1", "aaaa")}}}),
    );
    make_repo(
        &b,
        "repo-b",
        json!({"bar": {"versions": {"1.0-1": ver("1.0", "1", "bbbb")}}}),
    );
    let cfg = tmp.path().join("repos.toml");
    fs::write(
        &cfg,
        format!(
            "schema = 1\n\n[[repos]]\nname = \"fed\"\n\n[[repos.sources]]\npath = \"{}\"\n\n[[repos.sources]]\npath = \"{}\"\n",
            a.display(),
            b.display()
        ),
    )
    .unwrap();

    let out = appspec()
        .env("APPSPEC_REPO_CLIENT_CONFIG", &cfg)
        .args(["repo", "ls", "--repo", "fed", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let v: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert!(v.get("foo").is_some());
    assert!(v.get("bar").is_some());
}
