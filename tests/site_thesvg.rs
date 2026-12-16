mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use appspec::site::cli::{BuildArgs, Command};
use common::TempDir;

const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><rect width="10" height="10"/></svg>"#;
const MANIFEST: &str = r#"[{"slug":"vscodium","aliases":["vscodium-dev"],"variants":{"default":"/icons/vscodium/default.svg"}}]"#;

fn repo_with_two_packages() -> TempDir {
    let repo = TempDir::new("thesvg-repo");
    let index = serde_json::json!({
        "schema": 1,
        "repo": "fixture",
        "updated": "2026-01-01T00:00:00Z",
        "generator": "test",
        "packages": {
            "vscodium": {"versions": {"1.0-1": {"version":"1.0","release":"1","epoch":0,"arch":"amd64","kind":"sif","built_at":"2026-01-01T00:00:00Z","sif_size":1,"sif_sha256":"00","spec_sha256":"00"}}},
            "ghidra": {"versions": {"1.0-1": {"version":"1.0","release":"1","epoch":0,"arch":"amd64","kind":"sif","built_at":"2026-01-01T00:00:00Z","sif_size":1,"sif_sha256":"00","spec_sha256":"00"}}},
            "unknown-tool": {"versions": {"1.0-1": {"version":"1.0","release":"1","epoch":0,"arch":"amd64","kind":"sif","built_at":"2026-01-01T00:00:00Z","sif_size":1,"sif_sha256":"00","spec_sha256":"00"}}}
        }
    });
    std::fs::write(
        repo.join("index.json"),
        serde_json::to_vec_pretty(&index).unwrap(),
    )
    .unwrap();
    repo
}

fn build(repo: &TempDir, out: &TempDir, base: &str, cache: &TempDir) -> i32 {
    let args = BuildArgs {
        root: Some(repo.path.clone()),
        out: Some(out.path.clone()),
        index_only: true,
        no_runtime: true,
        json: true,
        thesvg: true,
        thesvg_ref: Some("test".into()),
        thesvg_base: Some(base.to_string()),
        thesvg_cache: Some(cache.path.clone()),
        ..Default::default()
    };
    appspec::site::run(Command::Build(args)).unwrap()
}

#[test]
fn thesvg_icons_are_fetched_cached_and_attributed() {
    let stop = Arc::new(AtomicBool::new(false));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let flag = stop.clone();
    let server = std::thread::spawn(move || {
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
            let path = line.split_whitespace().nth(1).unwrap_or("/");
            let body = match path {
                "/test/src/data/icons.json" => Some(MANIFEST.as_bytes()),
                "/test/public/icons/vscodium/default.svg" => Some(SVG.as_bytes()),
                _ => None,
            };
            match body {
                Some(bytes) => {
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    )
                    .unwrap();
                    stream.write_all(bytes).unwrap();
                }
                None => {
                    stream
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                        .unwrap();
                }
            }
        }
    });

    let repo = repo_with_two_packages();
    let out = TempDir::new("thesvg-out");
    let cache = TempDir::new("thesvg-cache");
    let base = format!("http://127.0.0.1:{port}");
    assert_eq!(build(&repo, &out, &base, &cache), 0);

    assert!(out.join("assets/icons/vscodium.svg").is_file());
    assert!(out.join("assets/icons/ghidra.png").is_file());
    assert!(out.join("assets/icons/ATTRIBUTION.txt").is_file());
    let attribution = std::fs::read_to_string(out.join("assets/icons/ATTRIBUTION.txt")).unwrap();
    assert!(attribution.contains("theSVG"));
    assert!(attribution.contains("ghidra"));
    let index = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(index.contains("assets/icons/vscodium.svg"));
    assert!(index.contains("assets/icons/ghidra.png"));
    // Unknown packages get a deterministic monogram, not the shared placeholder.
    assert!(out.join("assets/icons/unknown-tool.svg").is_file());
    assert!(index.contains("assets/icons/unknown-tool.svg"));

    stop.store(true, Ordering::Relaxed);
    let _ = std::net::TcpStream::connect(("127.0.0.1", port));
    server.join().unwrap();

    // Second build with the cache and no network must stay deterministic.
    let out2 = TempDir::new("thesvg-out-cache");
    assert_eq!(build(&repo, &out2, &base, &cache), 0);
    assert!(out2.join("assets/icons/vscodium.svg").is_file());
    assert_eq!(
        std::fs::read(out.join("assets/icons/vscodium.svg")).unwrap(),
        std::fs::read(out2.join("assets/icons/vscodium.svg")).unwrap()
    );
}
