mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

use appspec::site::cli::{BuildArgs, Command};
use common::{catalog_json, fixture_repo, TempDir};

struct GatewayServer {
    url: String,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Drop for GatewayServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = std::net::TcpStream::connect(self.url.trim_start_matches("http://"));
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn spawn_gateway<F>(handler: F) -> GatewayServer
where
    F: Fn(&str) -> (u16, Vec<u8>) + Send + 'static,
{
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
            let path = raw.split('?').next().unwrap_or(raw);
            let (status, body) = handler(path);
            let reason = match status {
                200 => "OK",
                404 => "Not Found",
                500 => "Internal Server Error",
                _ => "Error",
            };
            let response = format!(
                "HTTP/1.1 {status} {reason}\r\nRetry-After: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                if status == 429 { "60" } else { "0" },
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    GatewayServer {
        url: format!("http://127.0.0.1:{port}"),
        stop,
        handle: Some(handle),
    }
}

fn fixture_gateway(prefix: &'static str) -> GatewayServer {
    let root: PathBuf = fixture_repo();
    spawn_gateway(move |path| {
        let rel = path
            .strip_prefix(prefix)
            .unwrap_or(path)
            .trim_start_matches('/');
        let rel = if rel.is_empty() { "index.json" } else { rel };
        match std::fs::read(root.join(rel)) {
            Ok(bytes) => (200, bytes),
            Err(_) => (404, Vec::new()),
        }
    })
}

fn build_ipns(local: &GatewayServer, public: &GatewayServer, out: &TempDir) -> i32 {
    appspec::site::run(Command::Build(BuildArgs {
        source: Some("ipns://k51test".into()),
        ipns_gateway: Some(format!("{},{}", local.url, public.url)),
        base_url: Some("http://localhost:8080".into()),
        out: Some(out.path.clone()),
        json: true,
        ..Default::default()
    }))
    .unwrap()
}

#[test]
fn first_gateway_wins_over_broken_public() {
    let local = fixture_gateway("/ipns/k51test/");
    let public = spawn_gateway(|_| (500, b"boom".to_vec()));
    let out = TempDir::new("local-wins");
    assert_eq!(build_ipns(&local, &public, &out), 0);
    let v = catalog_json(&out.path);
    assert_eq!(v["repo"], "fixture/appspec-repo");
    let index = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(
        index.contains(&format!(
            "data-runtime-sources=\"{}/ipns/k51test,{}/ipns/k51test\"",
            local.url, public.url
        )),
        "local gateway must be first in runtime sources:\n{index}"
    );
}

#[test]
fn http_gateway_url_uses_ordered_fallback_gateways() {
    let bad = spawn_gateway(|_| (429, b"slow down".to_vec()));
    let good = fixture_gateway("/ipns/k51test/");
    let out = TempDir::new("gateway-url-fallback");
    let args = BuildArgs {
        source: Some(format!("{}/ipns/k51test", bad.url)),
        ipns_gateway: Some(good.url.clone()),
        base_url: Some("http://localhost:8080".into()),
        out: Some(out.path.clone()),
        json: true,
        ..Default::default()
    };
    assert_eq!(appspec::site::run(Command::Build(args)).unwrap(), 0);
    let v = catalog_json(&out.path);
    assert_eq!(v["repo"], "fixture/appspec-repo");
    assert!(
        v["warnings"].as_array().unwrap().is_empty(),
        "fallback gateway must supply meta/etc without warnings: {}",
        v["warnings"]
    );
    let index = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(
        index.contains(&format!(
            "data-runtime-sources=\"{}/ipns/k51test,{}/ipns/k51test\"",
            bad.url, good.url
        )),
        "source URL stays first, configured gateways follow:\n{index}"
    );
}

#[test]
fn invalid_local_index_falls_back_to_next_gateway() {
    let local = spawn_gateway(|_| (200, b"<html>not a repository</html>".to_vec()));
    let public = fixture_gateway("/ipns/k51test/");
    let out = TempDir::new("bad-local-index");
    assert_eq!(build_ipns(&local, &public, &out), 0);
    let v = catalog_json(&out.path);
    assert_eq!(v["repo"], "fixture/appspec-repo");
    assert!(v["packages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["name"] == "foo"));
}

#[test]
fn missing_local_index_falls_back_to_next_gateway() {
    let local = spawn_gateway(|_| (404, Vec::new()));
    let public = fixture_gateway("/ipns/k51test/");
    let out = TempDir::new("missing-local-index");
    assert_eq!(build_ipns(&local, &public, &out), 0);
    let v = catalog_json(&out.path);
    assert_eq!(v["repo"], "fixture/appspec-repo");
}

#[test]
fn invalid_local_meta_falls_back_to_next_gateway() {
    let root = fixture_repo();
    let local = spawn_gateway(move |path| {
        if path.ends_with("/meta.json") || path.ends_with("/catalog.toml") {
            return (200, b"{\"broken\":".to_vec());
        }
        let rel = path.strip_prefix("/ipns/k51test/").unwrap_or(path);
        let rel = rel.trim_start_matches('/');
        let rel = if rel.is_empty() { "index.json" } else { rel };
        match std::fs::read(root.join(rel)) {
            Ok(bytes) => (200, bytes),
            Err(_) => (404, Vec::new()),
        }
    });
    let public = fixture_gateway("/ipns/k51test/");
    let out = TempDir::new("bad-local-meta");
    assert_eq!(build_ipns(&local, &public, &out), 0);
    let v = catalog_json(&out.path);
    let foo = v["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "foo")
        .unwrap();
    assert!(
        foo["description"]
            .as_str()
            .unwrap()
            .contains("Second paragraph"),
        "valid meta from next gateway must be used: {foo}"
    );
    let warnings = v["warnings"].as_array().unwrap();
    assert!(
        !warnings
            .iter()
            .any(|w| w.as_str().unwrap_or("").starts_with("meta_")),
        "no meta warnings expected after fallback: {warnings:?}"
    );
}

#[test]
fn ipfs_source_uses_first_gateway() {
    let local = fixture_gateway("/ipfs/bafkreitest/");
    let public = spawn_gateway(|_| (500, b"boom".to_vec()));
    let out = TempDir::new("ipfs-local");
    let code = appspec::site::run(Command::Build(BuildArgs {
        source: Some("ipfs://bafkreitest".into()),
        ipns_gateway: Some(format!("{},{}", local.url, public.url)),
        base_url: Some("http://localhost:8080".into()),
        out: Some(out.path.clone()),
        json: true,
        ..Default::default()
    }))
    .unwrap();
    assert_eq!(code, 0);
    let v = catalog_json(&out.path);
    assert_eq!(v["repo"], "fixture/appspec-repo");
    let index = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(index.contains("data-runtime-kind=\"ipfs\""));
    assert!(index.contains(&format!("{}/ipfs/bafkreitest", local.url)));
}
