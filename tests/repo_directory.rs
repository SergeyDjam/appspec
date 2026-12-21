//! Directory CID support for `repo show`/`repo ls` via HTTP gateways and IPNS.

use assert_cmd::Command;
use predicates::prelude::*;
use std::collections::BTreeMap;
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tempfile::TempDir;

fn appspec() -> Command {
    Command::cargo_bin("appspec").expect("appspec built")
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

struct Gateway {
    url: String,
    stop: Arc<AtomicBool>,
}

impl Gateway {
    fn start(routes: BTreeMap<String, Vec<u8>>) -> Self {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if flag.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(mut stream) = stream else { continue };
                let mut buf = [0u8; 8192];
                let Ok(n) = stream.read(&mut buf) else {
                    continue;
                };
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.split_whitespace().nth(1).unwrap_or("/");
                let key = path.split('?').next().unwrap_or(path);
                let body = routes.get(key);
                match body {
                    Some(body) => {
                        let head = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = stream.write_all(head.as_bytes());
                        let _ = stream.write_all(body);
                    }
                    None => {
                        let _ = stream.write_all(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                    }
                }
            }
        });
        Self {
            url: format!("http://{addr}"),
            stop,
        }
    }

    fn cmd(&self) -> Command {
        let mut cmd = appspec();
        cmd.env("APPSPEC_IPFS", "/nonexistent/ipfs-for-test")
            .env("APPSPEC_IPNS_GATEWAY", &self.url)
            .env("APPSPEC_IPNS_CACHE_TTL", "0");
        cmd
    }
}

impl Drop for Gateway {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let target = self.url.trim_start_matches("http://");
        let _ = std::net::TcpStream::connect(target);
    }
}

const DIR_CID: &str = "bafkreidirtree";
const IPNS_NAME: &str = "k51dirtest";

fn spec_text() -> &'static str {
    "[package]\nname = \"demo\"\nversion = \"0.0.1\"\n"
}

fn index_json(spec_sha: &str, sif_sha: &str) -> Vec<u8> {
    let idx = serde_json::json!({
        "schema": 1,
        "repo": "test/dir",
        "updated": "2026-12-20T00:00:00Z",
        "generator": "appspec test",
        "signature": "",
        "packages": {
            "demo": {
                "summary": "index summary",
                "license": "MIT",
                "versions": {
                    "0.0.1-1": {
                        "epoch": 0,
                        "version": "0.0.1",
                        "release": "1",
                        "arch": "amd64",
                        "sif_sha256": sif_sha,
                        "sif_size": 8,
                        "spec_sha256": spec_sha,
                        "spec_size": spec_text().len(),
                        "built_at": "2026-12-20T00:00:00Z",
                        "generator": "appspec test",
                        "tags": [],
                        "requires": [],
                        "provides": []
                    }
                }
            }
        }
    });
    serde_json::to_vec_pretty(&idx).unwrap()
}

fn meta_json(spec_sha: &str, sif_sha: &str) -> Vec<u8> {
    let meta = serde_json::json!({
        "schema": 1,
        "name": "demo",
        "version": "0.0.1",
        "release": "1",
        "epoch": 0,
        "arch": "amd64",
        "summary": "real meta summary",
        "description": "from directory tree",
        "sif_sha256": sif_sha,
        "sif_size": 8,
        "spec_sha256": spec_sha,
        "spec_size": spec_text().len(),
        "spec_filename": "spec.appspec",
        "generator": "appspec test",
        "built_at": "2026-12-20T00:00:00Z"
    });
    serde_json::to_vec_pretty(&meta).unwrap()
}

fn directory_routes() -> BTreeMap<String, Vec<u8>> {
    let spec = spec_text().as_bytes().to_vec();
    let spec_sha = sha256_hex(&spec);
    let sif = b"fake-sif".to_vec();
    let sif_sha = sha256_hex(&sif);
    let mut routes = BTreeMap::new();
    routes.insert(
        format!("/ipfs/{DIR_CID}/index.json"),
        index_json(&spec_sha, &sif_sha),
    );
    routes.insert(
        format!("/ipfs/{DIR_CID}/packages/demo/0.0.1-1/meta.json"),
        meta_json(&spec_sha, &sif_sha),
    );
    routes.insert(
        format!("/ipfs/{DIR_CID}/packages/demo/0.0.1-1/spec.appspec"),
        spec,
    );
    routes.insert(
        format!(
            "/ipfs/{DIR_CID}/blobs/sha256/{}/{}",
            &sif_sha[..2],
            &sif_sha[2..]
        ),
        sif,
    );
    routes
}

#[test]
fn show_directory_cid_uses_tree_meta_spec_and_sif() {
    let gw = Gateway::start(directory_routes());

    gw.cmd()
        .args([
            "repo",
            "show",
            "demo:0.0.1-1",
            "--repo",
            &format!("ipfs://{DIR_CID}"),
            "--json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("real meta summary"))
        .stdout(predicate::str::contains("from directory tree"));

    gw.cmd()
        .args([
            "repo",
            "show",
            "demo:0.0.1-1",
            "--repo",
            &format!("ipfs://{DIR_CID}"),
            "--spec",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(spec_text()));

    let tmp = TempDir::new().unwrap();
    let out = tmp.path().join("demo.sif");
    gw.cmd()
        .args([
            "repo",
            "show",
            "demo:0.0.1-1",
            "--repo",
            &format!("ipfs://{DIR_CID}"),
            "--sif",
            out.to_str().unwrap(),
        ])
        .assert()
        .success();
    assert_eq!(fs::read(&out).unwrap(), b"fake-sif");
}

#[test]
fn ipns_pointing_to_directory_uses_tree_meta() {
    let mut routes = directory_routes();
    routes.insert(
        "/api/v0/name/resolve".into(),
        format!("{{\"Path\":\"/ipfs/{DIR_CID}\"}}").into_bytes(),
    );
    let gw = Gateway::start(routes);

    gw.cmd()
        .args([
            "repo",
            "show",
            "demo:0.0.1-1",
            "--repo",
            &format!("ipns://{IPNS_NAME}"),
            "--json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("real meta summary"));

    gw.cmd()
        .args(["repo", "ls", "--repo", &format!("ipns://{IPNS_NAME}")])
        .assert()
        .success()
        .stdout(predicate::str::contains("demo"));
}

#[test]
fn ipns_direct_gateway_paths_read_directory_tree() {
    let mut dir = directory_routes();
    let routes = BTreeMap::from([
        (
            format!("/ipns/{IPNS_NAME}/index.json"),
            dir.remove(&format!("/ipfs/{DIR_CID}/index.json")).unwrap(),
        ),
        (
            format!("/ipns/{IPNS_NAME}/packages/demo/0.0.1-1/meta.json"),
            dir.remove(&format!("/ipfs/{DIR_CID}/packages/demo/0.0.1-1/meta.json"))
                .unwrap(),
        ),
    ]);
    let gw = Gateway::start(routes);

    gw.cmd()
        .args([
            "repo",
            "show",
            "demo:0.0.1-1",
            "--repo",
            &format!("ipns://{IPNS_NAME}"),
            "--json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("real meta summary"));
}

#[test]
fn directory_cid_falls_back_to_synthesized_meta_without_tree_files() {
    let spec_sha = sha256_hex(spec_text().as_bytes());
    let routes = BTreeMap::from([(
        format!("/ipfs/{DIR_CID}/index.json"),
        index_json(&spec_sha, "00"),
    )]);
    let gw = Gateway::start(routes);

    gw.cmd()
        .args([
            "repo",
            "show",
            "demo:0.0.1-1",
            "--repo",
            &format!("ipfs://{DIR_CID}"),
            "--json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"summary\": \"index summary\""))
        .stdout(predicate::str::contains("\"version\": \"0.0.1\""));
}

#[test]
fn raw_cid_gateway_index_fallback_unchanged() {
    let spec_sha = sha256_hex(spec_text().as_bytes());
    let routes = BTreeMap::from([("/ipfs/bafkreirawindex".into(), index_json(&spec_sha, "00"))]);
    let gw = Gateway::start(routes);

    gw.cmd()
        .args([
            "repo",
            "show",
            "demo:0.0.1-1",
            "--repo",
            "ipfs://bafkreirawindex",
            "--json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"summary\": \"index summary\""))
        .stdout(predicate::str::contains("\"version\": \"0.0.1\""));
}
