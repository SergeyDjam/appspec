//! Embedded offline IPFS backend: publish → IPNS resolve → pull without kubo,
//! plus CAR migration and GC.

use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use std::path::Path;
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

fn embedded_cmd() -> Command {
    let mut c = appspec();
    c.env("APPSPEC_IPFS", "/nonexistent/ipfs-for-test")
        .env("APPSPEC_IPNS_CACHE_TTL", "0")
        .env_remove("APPSPEC_IPFS_BACKEND")
        .env_remove("APPSPEC_IPFS_STORE")
        .env_remove("APPSPEC_IPNS_GATEWAY")
        .env_remove("APPSPEC_IPFS_GATEWAY");
    c
}

fn init_repo(root: &Path) {
    embedded_cmd()
        .args([
            "repo",
            "init",
            root.to_str().unwrap(),
            "--name",
            "test/embedded",
        ])
        .assert()
        .success();
}

fn write_server_config(path: &Path, root: &Path, store: &Path, ipns_key: Option<&str>) {
    let mut text = format!(
        "schema = 1\n\n[repo]\nroot = {:?}\nname = \"test/embedded\"\n\n[ipfs]\nbackend = \"embedded\"\nstore = {:?}\n",
        root.display().to_string(),
        store.display().to_string()
    );
    if let Some(k) = ipns_key {
        text.push_str(&format!("ipns_key = {:?}\n", k));
    }
    fs::write(path, text).unwrap();
}

fn write_pkg(root: &Path, name: &str, ver_key: &str, blob: &[u8], summary: &str) {
    let sha = sha256_hex(blob);
    let blob_path = root.join("blobs/sha256").join(&sha[..2]).join(&sha[2..]);
    fs::create_dir_all(blob_path.parent().unwrap()).unwrap();
    fs::write(&blob_path, blob).unwrap();

    let (ver, rel) = ver_key.split_once('-').unwrap_or((ver_key, "1"));
    let spec = format!("[package]\nname = \"{name}\"\nversion = \"{ver}\"\n");
    let spec_sha = sha256_hex(spec.as_bytes());
    let dir = root.join("packages").join(name).join(ver_key);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("spec.appspec"), spec.as_bytes()).unwrap();
    let meta = serde_json::json!({
        "schema": 1,
        "kind": "sif",
        "name": name,
        "version": ver,
        "release": rel,
        "epoch": 0,
        "arch": "amd64",
        "summary": summary,
        "sif_sha256": sha,
        "sif_size": blob.len(),
        "spec_sha256": spec_sha,
        "spec_size": spec.len(),
        "spec_filename": "spec.appspec",
        "generator": "appspec test",
        "built_at": "2026-12-20T00:00:00Z",
        "ipfs_cid": null,
        "raw_labels": {}
    });
    fs::write(
        dir.join("meta.json"),
        serde_json::to_vec_pretty(&meta).unwrap(),
    )
    .unwrap();
    fs::write(dir.join("sha256"), sha.as_bytes()).unwrap();
    embedded_cmd()
        .args(["repo", "reindex", "--root", root.to_str().unwrap()])
        .assert()
        .success();
}

fn read_ipns_name(sc: &Path) -> String {
    let text = fs::read_to_string(sc).unwrap();
    text.lines()
        .find_map(|l| {
            l.trim()
                .strip_prefix("ipns_name = \"")
                .and_then(|s| s.strip_suffix('"'))
                .map(str::to_string)
        })
        .unwrap_or_else(|| panic!("ipns_name not found in {}:\n{text}", sc.display()))
}

#[test]
fn publish_ipns_resolve_pull_embedded_without_kubo() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("repo");
    let store = tmp.path().join("ipfs-store");
    let sc = tmp.path().join("repo-server.toml");
    init_repo(&root);
    let blob = b"embedded-sif-payload".to_vec();
    write_pkg(&root, "demo", "0.0.1-1", &blob, "embedded pkg");
    write_server_config(&sc, &root, &store, Some("appspec-test"));

    let out = embedded_cmd()
        .args([
            "repo",
            "publish",
            "--config",
            sc.to_str().unwrap(),
            "--ipns",
            "--pin-all",
        ])
        .assert()
        .success()
        .stderr(predicate::str::contains("published: k51"))
        .get_output()
        .stdout
        .clone();
    let index_cid = String::from_utf8(out).unwrap().trim().to_string();
    assert!(index_cid.starts_with("bafkrei"), "got {index_cid}");

    let ipns_name = read_ipns_name(&sc);
    assert!(ipns_name.starts_with("k51"), "got {ipns_name}");
    assert!(store.join("blocks").join(&index_cid).is_file());

    // resolve uses the embedded IPNS record via server config
    embedded_cmd()
        .args([
            "repo",
            "resolve",
            "--config",
            sc.to_str().unwrap(),
            "--trace",
            &ipns_name,
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(&index_cid))
        .stderr(predicate::str::contains("embedded ipfs"));

    // read commands use env backend/store
    embedded_cmd()
        .env("APPSPEC_IPFS_BACKEND", "embedded")
        .env("APPSPEC_IPFS_STORE", &store)
        .args([
            "repo",
            "show",
            "demo:0.0.1-1",
            "--repo",
            &format!("ipns://{ipns_name}"),
            "--json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"summary\": \"embedded pkg\""));

    // pull into a sink using the same embedded store, without kubo
    let sink = tmp.path().join("sink");
    let sc_sink = tmp.path().join("sink-server.toml");
    init_repo(&sink);
    write_server_config(&sc_sink, &sink, &store, None);
    embedded_cmd()
        .args([
            "repo",
            "pull",
            "demo:0.0.1-1",
            "--from",
            &format!("ipns://{ipns_name}"),
            "--root",
            sink.to_str().unwrap(),
            "--config",
            sc_sink.to_str().unwrap(),
            "--allow-unsigned",
        ])
        .assert()
        .success();

    let sha = sha256_hex(&blob);
    let pulled = sink.join("blobs/sha256").join(&sha[..2]).join(&sha[2..]);
    assert_eq!(fs::read(&pulled).unwrap(), blob);
    embedded_cmd()
        .args(["repo", "ls", "--root", sink.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("demo"));
}

#[test]
fn embedded_car_export_import_migrates_blocks_and_pins() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("repo");
    let store1 = tmp.path().join("store1");
    let store2 = tmp.path().join("store2");
    let sc1 = tmp.path().join("sc1.toml");
    let sc2 = tmp.path().join("sc2.toml");
    init_repo(&root);
    write_pkg(&root, "demo", "0.0.1-1", b"car-migration-blob", "car pkg");
    write_server_config(&sc1, &root, &store1, Some("appspec-test"));

    let out = embedded_cmd()
        .args([
            "repo",
            "publish",
            "--config",
            sc1.to_str().unwrap(),
            "--ipns",
            "--pin-all",
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let index_cid = String::from_utf8(out).unwrap().trim().to_string();
    let ipns_name = read_ipns_name(&sc1);

    let car = tmp.path().join("migration.car");
    embedded_cmd()
        .args([
            "repo",
            "ipfs",
            "export-car",
            car.to_str().unwrap(),
            "--config",
            sc1.to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("exported:"));

    write_server_config(&sc2, &root, &store2, None);
    embedded_cmd()
        .args([
            "repo",
            "ipfs",
            "import-car",
            car.to_str().unwrap(),
            "--config",
            sc2.to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("newly pinned"));

    embedded_cmd()
        .args(["repo", "ipfs", "gc", "--config", sc2.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("removed 0"));

    // Index is readable from the imported store; IPNS record stays in store1,
    // so pull via raw index CID using store2 config.
    let sink = tmp.path().join("sink");
    let sc_sink = tmp.path().join("sink.toml");
    init_repo(&sink);
    write_server_config(&sc_sink, &sink, &store2, None);
    embedded_cmd()
        .args([
            "repo",
            "pull",
            "demo:0.0.1-1",
            "--from",
            &format!("ipfs://{index_cid}"),
            "--root",
            sink.to_str().unwrap(),
            "--config",
            sc_sink.to_str().unwrap(),
            "--allow-unsigned",
        ])
        .assert()
        .success();

    // store2 still does not know the IPNS mapping; store1 does.
    embedded_cmd()
        .args([
            "repo",
            "resolve",
            "--config",
            sc1.to_str().unwrap(),
            &ipns_name,
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(&index_cid));
}

struct ChildGuard(std::process::Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_gateway(sc: &Path) -> (ChildGuard, String) {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    // Let the child choose a free port (`--listen 127.0.0.1:0`) and read the
    // actual address from stderr. This avoids port races and is robust on slow
    // cross/QEMU test runs.
    // Use CommandCargoExt: it honors CARGO_TARGET_*_RUNNER (cross/QEMU
    // targets), unlike a direct Command::new(CARGO_BIN_EXE_*).
    use assert_cmd::prelude::CommandCargoExt;
    let mut child = std::process::Command::cargo_bin("appspec")
        .expect("appspec binary")
        .args([
            "repo",
            "ipfs",
            "gateway",
            "--listen",
            "127.0.0.1:0",
            "--config",
            sc.to_str().unwrap(),
        ])
        .env("APPSPEC_IPFS", "/nonexistent/ipfs-for-test")
        .env_remove("APPSPEC_IPFS_BACKEND")
        .env_remove("APPSPEC_IPFS_STORE")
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
    let guard = ChildGuard(child);

    let deadline = Instant::now() + Duration::from_secs(60);
    let mut log = Vec::new();
    let addr = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            panic!(
                "gateway did not report listening within 60s; stderr:\n{}",
                log.join("\n")
            );
        }
        match rx.recv_timeout(left) {
            Ok(line) if line == "<EOF>" => {
                panic!(
                    "gateway exited before listening; stderr:\n{}",
                    log.join("\n")
                );
            }
            Ok(line) => {
                if let Some(rest) = line.strip_prefix("listening: http://") {
                    break rest.trim().to_string();
                }
                log.push(line);
            }
            Err(_) => panic!(
                "timeout waiting for gateway listening line; stderr:\n{}",
                log.join("\n")
            ),
        }
    };
    (guard, format!("http://{addr}"))
}

fn enable_http_peers(sc: &Path, peers: &[String]) {
    let mut text = fs::read_to_string(sc).unwrap();
    let list = peers
        .iter()
        .map(|p| format!("{:?}", p))
        .collect::<Vec<_>>()
        .join(", ");
    text.push_str(&format!("network = \"http\"\npeers = [{list}]\n"));
    fs::write(sc, text).unwrap();
}

#[test]
fn embedded_gateway_serves_ipns_ipfs_for_remote_client() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("repo");
    let store = tmp.path().join("store");
    let sc = tmp.path().join("sc.toml");
    init_repo(&root);
    write_pkg(&root, "demo", "0.0.1-1", b"gateway-blob", "gateway pkg");
    write_server_config(&sc, &root, &store, Some("gwkey"));
    embedded_cmd()
        .args([
            "repo",
            "publish",
            "--config",
            sc.to_str().unwrap(),
            "--ipns",
            "--pin-all",
        ])
        .assert()
        .success();
    let ipns_name = read_ipns_name(&sc);

    let (_guard, gateway) = spawn_gateway(&sc);
    // A client with no local ipfs and no embedded backend env still works
    // through the gateway fallback (/api/v0/name/resolve + /ipfs/<cid>).
    embedded_cmd()
        .env("APPSPEC_IPNS_GATEWAY", &gateway)
        .args(["repo", "ls", "--repo", &format!("ipns://{ipns_name}")])
        .assert()
        .success()
        .stdout(predicate::str::contains("demo"));

    embedded_cmd()
        .env("APPSPEC_IPNS_GATEWAY", &gateway)
        .args([
            "repo",
            "show",
            "demo:0.0.1-1",
            "--repo",
            &format!("ipns://{ipns_name}"),
            "--json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"version\": \"0.0.1\""));
}

#[test]
fn embedded_http_peers_fetch_from_allowlisted_gateway() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("repo");
    let store = tmp.path().join("store");
    let sc = tmp.path().join("sc.toml");
    init_repo(&root);
    let blob = b"peer-networked-blob".to_vec();
    write_pkg(&root, "demo", "0.0.1-1", &blob, "peer pkg");
    write_server_config(&sc, &root, &store, Some("peerkey"));
    embedded_cmd()
        .args([
            "repo",
            "publish",
            "--config",
            sc.to_str().unwrap(),
            "--ipns",
            "--pin-all",
        ])
        .assert()
        .success();
    let ipns_name = read_ipns_name(&sc);
    let (_guard, gateway) = spawn_gateway(&sc);

    let sink = tmp.path().join("sink");
    let store2 = tmp.path().join("store2");
    let sc_sink = tmp.path().join("sink.toml");
    init_repo(&sink);
    write_server_config(&sc_sink, &sink, &store2, None);

    // Default offline embedded consumer must NOT reach out to the network.
    embedded_cmd()
        .args([
            "repo",
            "pull",
            "demo:0.0.1-1",
            "--from",
            &format!("ipns://{ipns_name}"),
            "--root",
            sink.to_str().unwrap(),
            "--config",
            sc_sink.to_str().unwrap(),
            "--allow-unsigned",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("not found locally"));

    // Opt-in allowlist enables HTTP peer fetches (IPNS resolve + /ipfs/<cid>).
    enable_http_peers(&sc_sink, &[gateway]);
    embedded_cmd()
        .args([
            "repo",
            "pull",
            "demo:0.0.1-1",
            "--from",
            &format!("ipns://{ipns_name}"),
            "--root",
            sink.to_str().unwrap(),
            "--config",
            sc_sink.to_str().unwrap(),
            "--allow-unsigned",
        ])
        .assert()
        .success();

    let sha = sha256_hex(&blob);
    let pulled = sink.join("blobs/sha256").join(&sha[..2]).join(&sha[2..]);
    assert_eq!(fs::read(&pulled).unwrap(), blob);
    let fetched_blocks = fs::read_dir(store2.join("blocks")).unwrap().count();
    assert!(
        fetched_blocks >= 2,
        "expected index + blob cached in embedded store, got {fetched_blocks}"
    );
}

#[test]
fn embedded_network_http_requires_peers_allowlist() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("repo");
    let store = tmp.path().join("store");
    let sc = tmp.path().join("sc.toml");
    init_repo(&root);
    write_server_config(&sc, &root, &store, None);
    let mut text = fs::read_to_string(&sc).unwrap();
    text.push_str("network = \"http\"\n");
    fs::write(&sc, text).unwrap();

    embedded_cmd()
        .args(["repo", "ipfs", "id", "--config", sc.to_str().unwrap()])
        .assert()
        .failure()
        .stderr(predicate::str::contains("requires non-empty [ipfs].peers"));
}

#[test]
fn embedded_gateway_rejects_public_listen_address() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("repo");
    let store = tmp.path().join("store");
    let sc = tmp.path().join("sc.toml");
    init_repo(&root);
    write_server_config(&sc, &root, &store, None);
    embedded_cmd()
        .args([
            "repo",
            "ipfs",
            "gateway",
            "--listen",
            "0.0.0.0:8844",
            "--config",
            sc.to_str().unwrap(),
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("non-loopback"));
}

#[test]
fn repo_ipfs_keygen_is_idempotent() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("repo");
    let store = tmp.path().join("store");
    let sc = tmp.path().join("sc.toml");
    init_repo(&root);
    write_server_config(&sc, &root, &store, Some("mykey"));

    let out1 = embedded_cmd()
        .args([
            "repo",
            "ipfs",
            "keygen",
            "mykey",
            "--config",
            sc.to_str().unwrap(),
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let name1 = String::from_utf8(out1).unwrap().trim().to_string();
    assert!(name1.starts_with("k51"), "got {name1}");

    let out2 = embedded_cmd()
        .args([
            "repo",
            "ipfs",
            "keygen",
            "mykey",
            "--config",
            sc.to_str().unwrap(),
        ])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let name2 = String::from_utf8(out2).unwrap().trim().to_string();
    assert_eq!(name1, name2);
}
