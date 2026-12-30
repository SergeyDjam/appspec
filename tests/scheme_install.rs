use assert_cmd::Command;
use base64::Engine as _;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tempfile::TempDir;

fn appspec() -> Command {
    Command::cargo_bin("appspec").expect("appspec built")
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

fn spec_text(name: &str, version: &str) -> String {
    format!(
        r#"[package]
name = "{name}"
version = "{version}"

[build]
base = "alpine:3.21"
template = "alpine"

[runtime]
sif_file = "{name}.sif"
entry = "exec echo {name}"
"#
    )
}

fn fake_apptainer(bin: &Path, labels_path: &Path, marker: &Path) -> PathBuf {
    let path = bin.join("apptainer");
    fs::write(
        &path,
        format!(
            "#!/bin/sh\nif [ \"$1\" = inspect ]; then cat '{}'; exit 0; fi\necho \"$@\" >> '{}'\nexit 0\n",
            labels_path.display(),
            marker.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn labels_for(name: &str, version: &str, spec: &str) -> serde_json::Value {
    serde_json::json!({
        "data": {"attributes": {"labels": {
            "org.appspec.package.name": name,
            "org.appspec.package.version": version,
            "org.appspec.package.release": "1",
            "org.appspec.package.epoch": "0",
            "org.appspec.package.arch": "amd64",
            "org.appspec.spec.content.base64":
                base64::engine::general_purpose::STANDARD.encode(spec.as_bytes()),
            "org.appspec.spec.sha256": sha256_hex(spec.as_bytes()),
            "org.appspec.spec.filename": "spec.appspec",
            "org.appspec.generator": "appspec test"
        }}}
    })
}

#[test]
fn scheme_install_cid_downloads_installs_and_runs() {
    let tmp = TempDir::new().unwrap();
    let bin = tmp.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let data = tmp.path().join("data");
    fs::create_dir_all(&data).unwrap();

    let spec = spec_text("uri-install", "1.0.0");
    let labels_path = tmp.path().join("labels.json");
    fs::write(
        &labels_path,
        serde_json::to_vec(&labels_for("uri-install", "1.0.0", &spec)).unwrap(),
    )
    .unwrap();
    let fake_sif = tmp.path().join("fake.sif");
    fs::write(&fake_sif, b"uri install sif bytes").unwrap();

    let ipfs = bin.join("ipfs");
    fs::write(
        &ipfs,
        format!(
            "#!/bin/sh\nprintf '%s' \"$(cat '{}')\"\n",
            fake_sif.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&ipfs, fs::Permissions::from_mode(0o755)).unwrap();

    let marker = tmp.path().join("apptainer.marker");
    fake_apptainer(&bin, &labels_path, &marker);

    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    appspec()
        .env("PATH", &path)
        .env("HOME", tmp.path())
        .env("XDG_DATA_HOME", data.join("share"))
        .env("XDG_BIN_HOME", data.join("bin"))
        .env("XDG_CACHE_HOME", data.join("cache"))
        .env("APPSPEC_IPFS", &ipfs)
        .env("APPSPEC_APPTAINER", bin.join("apptainer"))
        .env("APPSPEC_NO_ICON_FALLBACK", "1")
        .args(["run", "appspec://bafkreitestinstall?=install"])
        .assert()
        .success();

    assert!(
        data.join("share/apptainer/uri-install.sif").is_file(),
        "SIF must be installed into user scope"
    );
    assert!(
        data.join("bin/uri-install").is_file(),
        "launcher must be installed"
    );
    let marker_text = fs::read_to_string(&marker).expect("installed package must be launched");
    assert!(marker_text.contains("exec"), "marker: {marker_text}");
    assert!(data
        .join("share/appspec/installed/uri-install.json")
        .is_file());
}

fn spawn_repo_server(root: PathBuf) -> (String, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let handle = std::thread::spawn(move || {
        for stream in listener.incoming() {
            if flag.load(Ordering::Relaxed) {
                break;
            }
            let Ok(mut stream) = stream else { continue };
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
            let raw = line.split_whitespace().nth(1).unwrap_or("/");
            let rel = raw.split('?').next().unwrap_or(raw).trim_start_matches('/');
            match fs::read(root.join(rel)) {
                Ok(bytes) => {
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    );
                    let _ = stream.write_all(response.as_bytes());
                    let _ = stream.write_all(&bytes);
                }
                Err(_) => {
                    let _ = stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
            }
        }
    });
    (format!("http://127.0.0.1:{port}"), stop, handle)
}

#[test]
fn scheme_install_cid_uses_client_gateway_env() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    let name = "ipns-app";
    let version = "2.6.7";
    let key = "2.6.7-1";
    let cid = "bafkreirepoapp";
    let spec = spec_text(name, version);
    let sif = b"ipns repo sif bytes".to_vec();
    let sif_sha = sha256_hex(&sif);
    let spec_sha = sha256_hex(spec.as_bytes());

    let pkg_dir = repo.join("packages").join(name).join(key);
    fs::create_dir_all(&pkg_dir).unwrap();
    fs::write(pkg_dir.join("spec.appspec"), &spec).unwrap();
    fs::write(
        repo.join("index.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "schema": 1,
            "repo": "test/ipns-repo",
            "updated": "2026-12-01T00:00:00Z",
            "generator": "test",
            "signature": "",
            "packages": {
                "ipns-app": {
                    "versions": {
                        "2.6.7-1": {
                            "kind": "sif",
                            "epoch": 0,
                            "version": version,
                            "release": "1",
                            "arch": "amd64",
                            "sif_sha256": sif_sha,
                            "sif_size": sif.len(),
                            "spec_sha256": spec_sha,
                            "spec_size": spec.len(),
                            "built_at": "2026-12-01T00:00:00Z",
                            "generator": "test",
                            "ipfs_cid": cid
                        }
                    }
                }
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let root = repo.clone();
    let sif_for_server = sif.clone();
    let server = std::thread::spawn(move || {
        for stream in listener.incoming() {
            if flag.load(Ordering::Relaxed) {
                break;
            }
            let Ok(mut stream) = stream else { continue };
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
            let raw = line.split_whitespace().nth(1).unwrap_or("/");
            let rel = raw.split('?').next().unwrap_or(raw).trim_start_matches('/');
            let bytes = if let Some(rest) = rel.strip_prefix("ipns/k51test/") {
                fs::read(root.join(rest)).ok()
            } else if rel == format!("ipfs/{cid}") {
                Some(sif_for_server.clone())
            } else {
                None
            };
            match bytes {
                Some(bytes) => {
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    );
                    let _ = stream.write_all(response.as_bytes());
                    let _ = stream.write_all(&bytes);
                }
                None => {
                    let _ = stream.write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                }
            }
        }
    });

    let bin = tmp.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let data = tmp.path().join("data");
    fs::create_dir_all(&data).unwrap();
    let labels_path = tmp.path().join("labels.json");
    fs::write(
        &labels_path,
        serde_json::to_vec(&labels_for(name, version, &spec)).unwrap(),
    )
    .unwrap();
    let marker = tmp.path().join("apptainer.marker");
    fake_apptainer(&bin, &labels_path, &marker);

    let gateway = format!("http://127.0.0.1:{port}");
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let sink = tmp.path().join("sink");
    appspec()
        .env("PATH", &path)
        .env("HOME", tmp.path())
        .env("APPSPEC_REPO", &sink)
        .env("APPSPEC_IPNS_GATEWAY", &gateway)
        .env_remove("APPSPEC_IPFS_GATEWAY")
        .env("APPSPEC_IPFS", "/nonexistent-ipfs-cli")
        .env("XDG_DATA_HOME", data.join("share"))
        .env("XDG_BIN_HOME", data.join("bin"))
        .env("XDG_CACHE_HOME", data.join("cache"))
        .env("APPSPEC_APPTAINER", bin.join("apptainer"))
        .env("APPSPEC_NO_ICON_FALLBACK", "1")
        .args(["run", "appspec://bafkreirepoapp?=install"])
        .assert()
        .success();

    stop.store(true, Ordering::Relaxed);
    let _ = std::net::TcpStream::connect(("127.0.0.1", port));
    server.join().unwrap();

    assert!(data.join("share/apptainer/ipns-app.sif").is_file());
    assert!(data.join("bin/ipns-app").is_file());
    let marker_text = fs::read_to_string(&marker).expect("installed package must be launched");
    assert!(marker_text.contains("exec"), "marker: {marker_text}");
}

#[test]
fn scheme_install_cid_without_client_settings_explains_setup() {
    let tmp = TempDir::new().unwrap();
    let bin = tmp.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let data = tmp.path().join("data");
    fs::create_dir_all(&data).unwrap();
    let sink = tmp.path().join("sink");
    let out = appspec()
        .env("HOME", tmp.path())
        .env("APPSPEC_REPO", &sink)
        .env(
            "APPSPEC_REPO_CLIENT_CONFIG",
            tmp.path().join("missing-repos.toml"),
        )
        .env_remove("APPSPEC_IPNS_GATEWAY")
        .env_remove("APPSPEC_IPFS_GATEWAY")
        .env("APPSPEC_IPFS", "/nonexistent-ipfs-cli")
        .env("XDG_DATA_HOME", data.join("share"))
        .env("XDG_BIN_HOME", data.join("bin"))
        .env("XDG_CACHE_HOME", data.join("cache"))
        .args(["run", "appspec://bafkreitestwarn?=install"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("CID"), "stderr: {stderr}");
    assert!(stderr.contains("IPFS"), "stderr: {stderr}");
    assert!(stderr.contains("gateway"), "stderr: {stderr}");
    assert!(
        stderr.contains("APPSPEC_IPNS_GATEWAY"),
        "hint must tell how to configure a gateway: {stderr}"
    );
}

#[test]
fn scheme_install_repo_pulls_installs_and_runs() {
    let tmp = TempDir::new().unwrap();
    let repo = tmp.path().join("repo");
    let name = "repo-app";
    let version = "1.2.3";
    let key = "1.2.3-1";
    let spec = spec_text(name, version);
    let sif = b"repo install sif bytes".to_vec();
    let sif_sha = sha256_hex(&sif);
    let spec_sha = sha256_hex(spec.as_bytes());

    let pkg_dir = repo.join("packages").join(name).join(key);
    fs::create_dir_all(&pkg_dir).unwrap();
    fs::create_dir_all(repo.join("blobs/sha256").join(&sif_sha[..2])).unwrap();
    fs::write(
        repo.join("blobs/sha256")
            .join(&sif_sha[..2])
            .join(&sif_sha[2..]),
        &sif,
    )
    .unwrap();
    fs::write(pkg_dir.join("spec.appspec"), &spec).unwrap();
    fs::write(
        pkg_dir.join("meta.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "schema": 1,
            "kind": "sif",
            "name": name,
            "version": version,
            "release": "1",
            "epoch": 0,
            "arch": "amd64",
            "sif_sha256": sif_sha,
            "sif_size": sif.len(),
            "spec_sha256": spec_sha,
            "spec_size": spec.len(),
            "spec_filename": "spec.appspec",
            "generator": "test",
            "built_at": "2026-12-01T00:00:00Z"
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        repo.join("index.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "schema": 1,
            "repo": "test/repo",
            "updated": "2026-12-01T00:00:00Z",
            "generator": "test",
            "signature": "",
            "packages": {
                "repo-app": {
                    "versions": {
                        "1.2.3-1": {
                            "kind": "sif",
                            "epoch": 0,
                            "version": version,
                            "release": "1",
                            "arch": "amd64",
                            "sif_sha256": sif_sha,
                            "sif_size": sif.len(),
                            "spec_sha256": spec_sha,
                            "spec_size": spec.len(),
                            "built_at": "2026-12-01T00:00:00Z",
                            "generator": "test",
                            "ipfs_cid": "bafkreirepoapp"
                        }
                    }
                }
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let (url, stop, server) = spawn_repo_server(repo.clone());

    let bin = tmp.path().join("bin");
    fs::create_dir_all(&bin).unwrap();
    let data = tmp.path().join("data");
    fs::create_dir_all(&data).unwrap();
    let labels_path = tmp.path().join("labels.json");
    fs::write(
        &labels_path,
        serde_json::to_vec(&labels_for(name, version, &spec)).unwrap(),
    )
    .unwrap();
    let marker = tmp.path().join("apptainer.marker");
    fake_apptainer(&bin, &labels_path, &marker);

    let client_cfg = tmp.path().join("repos.toml");
    fs::write(
        &client_cfg,
        format!(
            "schema = 1\ndefault = \"test\"\n\n[[repos]]\nname = \"test\"\nsource = {{ url = \"{url}\" }}\n"
        ),
    )
    .unwrap();
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let sink = tmp.path().join("sink");
    appspec()
        .env("PATH", &path)
        .env("HOME", tmp.path())
        .env("APPSPEC_REPO", &sink)
        .env("APPSPEC_REPO_CLIENT_CONFIG", &client_cfg)
        .env_remove("APPSPEC_IPNS_GATEWAY")
        .env_remove("APPSPEC_IPFS_GATEWAY")
        .env("APPSPEC_IPFS", "/nonexistent-ipfs-cli")
        .env("XDG_DATA_HOME", data.join("share"))
        .env("XDG_BIN_HOME", data.join("bin"))
        .env("XDG_CACHE_HOME", data.join("cache"))
        .env("APPSPEC_APPTAINER", bin.join("apptainer"))
        .env("APPSPEC_NO_ICON_FALLBACK", "1")
        .args(["run", "appspec://bafkreirepoapp?=install"])
        .assert()
        .success();

    stop.store(true, Ordering::Relaxed);
    let _ = std::net::TcpStream::connect(url.trim_start_matches("http://"));
    server.join().unwrap();

    assert!(
        sink.join("blobs/sha256")
            .join(&sif_sha[..2])
            .join(&sif_sha[2..])
            .is_file(),
        "artifact must be pulled into the local repository cache"
    );
    assert!(data.join("share/apptainer/repo-app.sif").is_file());
    assert!(data.join("bin/repo-app").is_file());
    let marker_text = fs::read_to_string(&marker).expect("installed package must be launched");
    assert!(marker_text.contains("exec"), "marker: {marker_text}");
}
