//! Overlay URL transport: ygg:// and mycelium:// over IPv6 HTTP.

use assert_cmd::Command;
use predicates::prelude::*;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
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

struct OverlayServer {
    authority: String,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Drop for OverlayServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn start_overlay_server() -> Option<OverlayServer> {
    let listener = TcpListener::bind("[::1]:0").ok()?;
    listener.set_nonblocking(true).ok()?;
    let addr = listener.local_addr().ok()?;
    let authority = format!("[{}]:{}", addr.ip(), addr.port());

    let spec = b"[package]\nname = \"demo\"\nversion = \"0.0.1\"\n".to_vec();
    let blob = b"overlay-blob-content".to_vec();
    let spec_sha = sha256_hex(&spec);
    let blob_sha = sha256_hex(&blob);
    let index = serde_json::json!({
        "schema": 1,
        "repo": "test/overlay",
        "updated": "2026-12-20T00:00:00Z",
        "generator": "appspec test",
        "signature": "",
        "packages": {
            "demo": {
                "summary": "overlay summary",
                "license": "MIT",
                "versions": {
                    "0.0.1-1": {
                        "epoch": 0,
                        "version": "0.0.1",
                        "release": "1",
                        "arch": "amd64",
                        "sif_sha256": blob_sha,
                        "sif_size": blob.len(),
                        "spec_sha256": spec_sha,
                        "spec_size": spec.len(),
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
    let meta = serde_json::json!({
        "schema": 1,
        "kind": "sif",
        "name": "demo",
        "version": "0.0.1",
        "release": "1",
        "epoch": 0,
        "arch": "amd64",
        "summary": "overlay summary",
        "sif_sha256": blob_sha,
        "sif_size": blob.len(),
        "spec_sha256": spec_sha,
        "spec_size": spec.len(),
        "spec_filename": "spec.appspec",
        "generator": "appspec test",
        "built_at": "2026-12-20T00:00:00Z"
    });
    let mut routes: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    routes.insert(
        "/index.json".into(),
        serde_json::to_vec_pretty(&index).unwrap(),
    );
    routes.insert(
        "/packages/demo/0.0.1-1/meta.json".into(),
        serde_json::to_vec_pretty(&meta).unwrap(),
    );
    routes.insert("/packages/demo/0.0.1-1/spec.appspec".into(), spec);
    routes.insert(
        format!("/blobs/sha256/{}/{}", &blob_sha[..2], &blob_sha[2..]),
        blob,
    );

    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let handle = std::thread::spawn(move || {
        while !flag.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    // Read until end of headers; a single read() may return a
                    // partial request line under load / on IPv6.
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    loop {
                        match stream.read(&mut tmp) {
                            Ok(0) => break,
                            Ok(n) => {
                                buf.extend_from_slice(&tmp[..n]);
                                if buf.windows(4).any(|w| w == b"\r\n\r\n")
                                    || buf.len() >= 64 * 1024
                                {
                                    break;
                                }
                            }
                            Err(_) => break,
                        }
                    }
                    if buf.is_empty() {
                        continue;
                    }
                    let req = String::from_utf8_lossy(&buf);
                    let mut parts = req.lines().next().unwrap_or("").split_whitespace();
                    let method = parts.next().unwrap_or("");
                    let target = parts.next().unwrap_or("");
                    let path = target.split('?').next().unwrap_or(target);
                    if method == "POST" && path == "/api/v1/push" {
                        let body = br#"{"sha256":"00","package":"demo","version":"1","already_present":false}"#;
                        let head = format!(
                            "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = stream.write_all(head.as_bytes());
                        let _ = stream.write_all(body);
                    } else if let Some(body) = routes.get(path) {
                        let head = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = stream.write_all(head.as_bytes());
                        let _ = stream.write_all(body);
                    } else {
                        let _ = stream.write_all(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(_) => break,
            }
        }
    });
    Some(OverlayServer {
        authority,
        stop,
        handle: Some(handle),
    })
}

#[test]
fn ygg_and_mycelium_origins_work_for_read_show_pull_push() {
    let Some(server) = start_overlay_server() else {
        eprintln!("SKIP: IPv6 loopback unavailable");
        return;
    };
    let tmp = TempDir::new().unwrap();

    for scheme in ["ygg", "mycelium"] {
        let origin = format!("{scheme}://{}", server.authority);
        appspec()
            .args(["repo", "ls", "--repo", &origin, "--json"])
            .assert()
            .success()
            .stdout(predicate::str::contains("demo"));
        appspec()
            .args(["repo", "show", "demo:0.0.1-1", "--repo", &origin, "--json"])
            .assert()
            .success()
            .stdout(predicate::str::contains("\"summary\": \"overlay summary\""));
    }

    let sink = tmp.path().join("sink");
    appspec()
        .args(["repo", "init", sink.to_str().unwrap(), "--name", "sink"])
        .assert()
        .success();
    appspec()
        .args([
            "repo",
            "pull",
            "demo:0.0.1-1",
            "--from",
            &format!("ygg://{}", server.authority),
            "--root",
            sink.to_str().unwrap(),
            "--allow-unsigned",
        ])
        .assert()
        .success();
    let blob = b"overlay-blob-content";
    let sha = sha256_hex(blob);
    let pulled = sink.join("blobs/sha256").join(&sha[..2]).join(&sha[2..]);
    assert_eq!(fs::read(&pulled).unwrap(), blob);

    // profile with overlay source.url
    let cfg = tmp.path().join("repos.toml");
    fs::write(
        &cfg,
        format!(
            "schema = 1\ndefault = \"ov\"\n\n[[repos]]\nname = \"ov\"\nsource = {{ url = \"mycelium://{}\" }}\n",
            server.authority
        ),
    )
    .unwrap();
    appspec()
        .env("APPSPEC_REPO_CLIENT_CONFIG", &cfg)
        .args(["repo", "ls", "--repo", "ov"])
        .assert()
        .success()
        .stdout(predicate::str::contains("demo"));

    // push via overlay URL
    let sif = tmp.path().join("demo.sif");
    fs::write(&sif, b"sif-for-push").unwrap();
    appspec()
        .args([
            "repo",
            "push",
            "--to",
            &format!("ygg://{}", server.authority),
            "--token",
            "test",
            sif.to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("pushed:"));
}

#[test]
fn onion_and_i2p_urls_report_proxy_requirement() {
    let tmp = TempDir::new().unwrap();
    let sink = tmp.path().join("sink");
    appspec()
        .args(["repo", "init", sink.to_str().unwrap(), "--name", "sink"])
        .assert()
        .success();

    appspec()
        .args(["repo", "ls", "--repo", "onion://abc.onion/repo"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("SOCKS5 proxy"));

    appspec()
        .args([
            "repo",
            "pull",
            "demo:1.0-1",
            "--from",
            "i2p://abc.b32.i2p/repo",
            "--root",
            sink.to_str().unwrap(),
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("HTTP proxy"));
}

struct ChildGuard(std::process::Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn repo_serve_binds_overlay_ipv6_listen() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let Ok(probe) = TcpListener::bind("[::1]:0") else {
        eprintln!("SKIP: IPv6 loopback unavailable");
        return;
    };
    let port = probe.local_addr().unwrap().port();
    drop(probe);

    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("repo");
    appspec()
        .args([
            "repo",
            "init",
            root.to_str().unwrap(),
            "--name",
            "overlay/serve",
        ])
        .assert()
        .success();

    // Parse the actual listen address from stderr (robust on slow
    // cross/QEMU runs where polling a fixed 3s window is too short).
    // Honor CARGO_TARGET_*_RUNNER for cross/QEMU runs.
    use assert_cmd::prelude::CommandCargoExt;
    let mut child = std::process::Command::cargo_bin("appspec")
        .expect("appspec binary")
        .args([
            "repo",
            "serve",
            "--root",
            root.to_str().unwrap(),
            "--listen",
            &format!("ygg://[::1]:{port}"),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stderr = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        let reader = BufReader::new(stderr);
        for line in reader.lines() {
            match line {
                Ok(l) => {
                    if tx.send(l).is_err() {
                        return;
                    }
                }
                Err(_) => break,
            }
        }
        let _ = tx.send("<EOF>".to_string());
    });
    let _guard = ChildGuard(child);

    let deadline = Instant::now() + Duration::from_secs(60);
    let mut log = Vec::new();
    let authority = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            panic!(
                "overlay repo serve did not report listening within 60s; stderr:\n{}",
                log.join("\n")
            );
        }
        match rx.recv_timeout(left) {
            Ok(line) if line == "<EOF>" => {
                panic!(
                    "overlay repo serve exited before listening; stderr:\n{}",
                    log.join("\n")
                );
            }
            Ok(line) => {
                if let Some(rest) = line.split("listening on http://").nth(1) {
                    break rest.split_whitespace().next().unwrap_or("").to_string();
                }
                log.push(line);
            }
            Err(_) => panic!(
                "timeout waiting for overlay repo serve listening line; stderr:\n{}",
                log.join("\n")
            ),
        }
    };

    appspec()
        .args(["repo", "ls", "--repo", &format!("ygg://{authority}")])
        .assert()
        .success();
}

#[test]
fn client_init_accepts_overlay_url_and_rejects_onion() {
    let tmp = TempDir::new().unwrap();
    let xdg = tmp.path().join("xdg");
    appspec()
        .env("XDG_CONFIG_HOME", &xdg)
        .args([
            "repo",
            "client",
            "init",
            "--profile",
            "ygg",
            "--source-url",
            "ygg://[200::1]:8844/repo",
        ])
        .assert()
        .success();
    appspec()
        .env("XDG_CONFIG_HOME", &xdg)
        .args([
            "repo",
            "client",
            "init",
            "--profile",
            "onion",
            "--source-url",
            "onion://abc.onion/repo",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--source-url"));
}
