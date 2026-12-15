mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use appspec::site::cli::{BuildArgs, Command};
use appspec::site::signature::{pubkey_to_string, sign_index, test_key};
use common::{catalog_json, copy_dir, fixture_repo, TempDir};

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

#[test]
fn local_source_builds_full_catalog() {
    let out = TempDir::new("local");
    let code = build(build_args(&fixture_repo(), &out.path));
    assert_eq!(code, 0, "build failed");

    let v = catalog_json(&out.path);
    assert_eq!(v["schema"], 1);
    assert_eq!(v["repo"], "fixture/appspec-repo");
    assert_eq!(v["languages"][0], "en");
    assert_eq!(v["languages"][1], "ru");

    let packages = v["packages"].as_array().unwrap();
    assert_eq!(packages.len(), 3);
    // BTreeMap order: bar, dev, foo
    assert_eq!(packages[0]["name"], "bar");
    assert_eq!(packages[1]["name"], "dev");
    assert_eq!(packages[2]["name"], "foo");

    let foo = &packages[2];
    assert_eq!(foo["latest"], "1.10-1");
    assert_eq!(foo["versions"].as_array().unwrap().len(), 2);
    assert_eq!(
        foo["summary"], "Foo — a fixture application",
        "summary must come from latest meta, not index"
    );
    assert!(foo["description"]
        .as_str()
        .unwrap()
        .contains("Second paragraph"));
    assert_eq!(foo["kind"], "sif");
    assert_eq!(foo["arch"], "amd64");

    let old = &foo["versions"][0];
    assert_eq!(old["key"], "1.9-1");
    assert_eq!(old["summary"], "Foo old summary");
    assert_eq!(old["icon_bytes"], 7);

    let dev = &packages[1];
    assert_eq!(dev["kind"], "bundle");
    let dev_latest = &dev["versions"][0];
    assert_eq!(dev_latest["manifest_present"], true);

    assert_eq!(v["warnings"].as_array().unwrap().len(), 0);
}

#[test]
fn latest_uses_numeric_version_comparison() {
    let out = TempDir::new("latest");
    build(build_args(&fixture_repo(), &out.path));
    let v = catalog_json(&out.path);
    let foo = &v["packages"][2];
    assert_eq!(foo["latest"], "1.10-1");
    assert_eq!(foo["versions"][0]["version"], "1.9");
    assert_eq!(foo["versions"][1]["version"], "1.10");
}

#[test]
fn meta_facts_cannot_override_index() {
    let repo = TempDir::new("conflict-repo");
    copy_dir(&fixture_repo(), &repo.path);
    let meta_path = repo.join("packages/foo/1.10-1/meta.json");
    let text = std::fs::read_to_string(&meta_path).unwrap();
    std::fs::write(
        &meta_path,
        text.replace("\"version\":\"1.10\"", "\"version\":\"9.9\""),
    )
    .unwrap();

    let out = TempDir::new("conflict-out");
    build(build_args(&repo.path, &out.path));
    let v = catalog_json(&out.path);
    assert_eq!(v["packages"][2]["latest"], "1.10-1");
    assert!(v["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w.as_str().unwrap().contains("meta_fact_conflict")));

    let strict_out = TempDir::new("conflict-strict");
    let mut args = build_args(&repo.path, &strict_out.path);
    args.strict = true;
    assert_eq!(build(args), 1, "strict must fail on warnings");
}

#[test]
fn index_only_mode_marks_missing_meta() {
    let out = TempDir::new("index-only");
    let mut args = build_args(&fixture_repo(), &out.path);
    args.index_only = true;
    assert_eq!(build(args), 0);

    let v = catalog_json(&out.path);
    let warnings = v["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 4);
    assert!(warnings
        .iter()
        .all(|w| w.as_str().unwrap().starts_with("meta_missing:")));
    assert!(v["packages"][2]["description"].is_null());
}

#[test]
fn signature_is_fail_closed() {
    let repo = TempDir::new("signed-repo");
    copy_dir(&fixture_repo(), &repo.path);
    let key = test_key(7);
    let index_path = repo.join("index.json");
    let unsigned = std::fs::read_to_string(&index_path).unwrap();
    let sig = sign_index(&unsigned, &key).unwrap();
    let signed = unsigned.replace("\"signature\": \"\"", &format!("\"signature\": \"{sig}\""));
    std::fs::write(&index_path, &signed).unwrap();

    let pubkey = TempDir::new("pubkey");
    let pubkey_path = pubkey.join("pub.txt");
    std::fs::write(
        &pubkey_path,
        format!("{}\n", pubkey_to_string(&key.verifying_key())),
    )
    .unwrap();

    let out = TempDir::new("signed-out");
    let mut args = build_args(&repo.path, &out.path);
    args.trusted_keys = vec![pubkey_path.clone()];
    assert_eq!(build(args), 0, "valid signature must be accepted");

    // tamper with the index after signing
    let tampered = signed.replace("2026-12-09T00:00:00Z", "2026-12-10T00:00:00Z");
    std::fs::write(&index_path, &tampered).unwrap();
    let tampered_out = TempDir::new("tampered-out");
    let mut args = build_args(&repo.path, &tampered_out.path);
    args.trusted_keys = vec![pubkey_path.clone()];
    assert!(appspec::site::run(Command::Build(args)).is_err());
    assert!(!tampered_out.join("data/catalog.json").exists());

    // unsigned index with a trusted key is rejected unless explicitly allowed
    std::fs::write(&index_path, &unsigned).unwrap();
    let unsigned_out = TempDir::new("unsigned-out");
    let mut args = build_args(&repo.path, &unsigned_out.path);
    args.trusted_keys = vec![pubkey_path.clone()];
    assert!(appspec::site::run(Command::Build(args)).is_err());

    let mut args = build_args(&repo.path, &unsigned_out.path);
    args.trusted_keys = vec![pubkey_path];
    args.allow_unsigned = true;
    assert_eq!(
        build(args),
        0,
        "--allow-unsigned must accept unsigned index"
    );
}

#[test]
fn output_is_deterministic_and_check_detects_drift() {
    let repo = TempDir::new("det-repo");
    copy_dir(&fixture_repo(), &repo.path);
    let a = TempDir::new("det-a");
    let b = TempDir::new("det-b");
    build(build_args(&repo.path, &a.path));
    build(build_args(&repo.path, &b.path));
    let left = std::fs::read(a.join("data/catalog.json")).unwrap();
    let right = std::fs::read(b.join("data/catalog.json")).unwrap();
    assert_eq!(left, right, "two builds must be byte-identical");

    let check = appspec::site::run(Command::Check(build_args(&repo.path, &a.path))).unwrap();
    assert_eq!(check, 0, "check must pass on fresh output");

    let index_path = repo.join("index.json");
    let text = std::fs::read_to_string(&index_path).unwrap();
    std::fs::write(
        &index_path,
        text.replace("2026-12-09T00:00:00Z", "2026-12-10T00:00:00Z"),
    )
    .unwrap();
    let check = appspec::site::run(Command::Check(build_args(&repo.path, &a.path))).unwrap();
    assert_eq!(check, 1, "check must detect drift");
    assert_eq!(std::fs::read(a.join("data/catalog.json")).unwrap(), left);

    // `--check` itself never writes
    let fresh = TempDir::new("det-check-only");
    let _ = appspec::site::run(Command::Check(build_args(&repo.path, &fresh.path))).unwrap();
    assert!(!fresh.join("data/catalog.json").exists());
}

#[test]
fn check_detects_full_tree_drift_and_clean_removes_stale() {
    let out = TempDir::new("check-drift");
    build(build_args(&fixture_repo(), &out.path));

    std::fs::write(out.path.join("stale.html"), "stale").unwrap();
    let check = appspec::site::run(Command::Check(build_args(&fixture_repo(), &out.path))).unwrap();
    assert_eq!(check, 1, "check must fail on extra file in output");
    assert!(out.path.join("stale.html").exists(), "check must not clean");

    let mut args = build_args(&fixture_repo(), &out.path);
    args.clean = true;
    assert_eq!(build(args), 0);
    assert!(
        !out.path.join("stale.html").exists(),
        "clean must remove stale"
    );

    std::fs::write(out.path.join("index.html"), "tampered").unwrap();
    let check = appspec::site::run(Command::Check(build_args(&fixture_repo(), &out.path))).unwrap();
    assert_eq!(check, 1, "check must fail on content drift");
    assert_eq!(
        std::fs::read_to_string(out.path.join("index.html")).unwrap(),
        "tampered",
        "check must not rewrite output"
    );
}

#[test]
fn http_source_matches_local_source() {
    let stop = Arc::new(AtomicBool::new(false));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let flag = stop.clone();
    let server = std::thread::spawn(move || {
        let root = fixture_repo();
        for stream in listener.incoming() {
            if flag.load(Ordering::Relaxed) {
                break;
            }
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).is_err() || h.trim().is_empty() {
                    break;
                }
            }
            let rel = line
                .split_whitespace()
                .nth(1)
                .unwrap_or("/")
                .trim_start_matches('/');
            let path = root.join(rel);
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    );
                    stream.write_all(response.as_bytes()).unwrap();
                    stream.write_all(&bytes).unwrap();
                }
                Err(_) => {
                    stream
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .unwrap();
                }
            }
        }
    });

    let local_out = TempDir::new("http-local");
    build(build_args(&fixture_repo(), &local_out.path));

    let http_out = TempDir::new("http-remote");
    let args = BuildArgs {
        from: Some(format!("http://127.0.0.1:{port}")),
        out: Some(http_out.path.clone()),
        json: true,
        ..Default::default()
    };
    let code = build(args);
    stop.store(true, Ordering::Relaxed);
    let _ = std::net::TcpStream::connect(("127.0.0.1", port));
    server.join().unwrap();

    assert_eq!(code, 0);
    let left = std::fs::read(local_out.join("data/catalog.json")).unwrap();
    let right = std::fs::read(http_out.join("data/catalog.json")).unwrap();
    assert_eq!(
        left, right,
        "HTTP and local sources must produce identical catalog"
    );
}

#[test]
fn missing_root_is_reported() {
    let out = TempDir::new("missing-root");
    let path = PathBuf::from("/definitely/not/a/repository");
    let result = appspec::site::run(Command::Build(build_args(&path, &out.path)));
    assert!(result.is_err());
}

/// A 429 on per-package spec.appspec must not abort the whole storefront;
/// index/meta stay authoritative, the spec link is marked unavailable.
#[test]
fn http_429_on_spec_is_a_warning_not_a_failure() {
    let stop = Arc::new(AtomicBool::new(false));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let flag = stop.clone();
    let server = std::thread::spawn(move || {
        let root = fixture_repo();
        for stream in listener.incoming() {
            if flag.load(Ordering::Relaxed) {
                break;
            }
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).is_err() || h.trim().is_empty() {
                    break;
                }
            }
            let rel = line
                .split_whitespace()
                .nth(1)
                .unwrap_or("/")
                .trim_start_matches('/');
            if rel.ends_with("spec.appspec") {
                stream
                    .write_all(
                        b"HTTP/1.1 429 Too Many Requests\r\nContent-Length: 3\r\nConnection: close\r\n\r\n429",
                    )
                    .unwrap();
                continue;
            }
            match std::fs::read(root.join(rel)) {
                Ok(bytes) => {
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    );
                    stream.write_all(response.as_bytes()).unwrap();
                    stream.write_all(&bytes).unwrap();
                }
                Err(_) => {
                    stream
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .unwrap();
                }
            }
        }
    });

    let out = TempDir::new("http-429-spec");
    let code = build(BuildArgs {
        from: Some(format!("http://127.0.0.1:{port}")),
        out: Some(out.path.clone()),
        json: true,
        ..Default::default()
    });
    stop.store(true, Ordering::Relaxed);
    let _ = std::net::TcpStream::connect(("127.0.0.1", port));
    server.join().unwrap();

    assert_eq!(code, 0);
    let v = catalog_json(&out.path);
    let warnings = v["warnings"].as_array().unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| w.as_str().unwrap_or("").contains("spec_unreadable")),
        "expected spec_unreadable warning, got {warnings:?}"
    );
}
