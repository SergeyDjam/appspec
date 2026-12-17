mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use appspec::site::cli::{BuildArgs, Command};
use common::{fixture_repo, TempDir};

/// Serve the fixture repo under `/ipns/<name>/...` and check that
/// `--source ipns://<name> --ipns-gateway http://127.0.0.1:PORT` builds the
/// site and wires the runtime source to the gateway (RS-8, RT-1, DP-6).
#[test]
fn ipns_gateway_builds_and_wires_runtime() {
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
            let raw = line.split_whitespace().nth(1).unwrap_or("/");
            let path = if raw == "/ipns/k51file" || raw == "/ipns/k51file/" {
                // File-target IPNS: the record points at index.json itself.
                Some(root.join("index.json"))
            } else if raw.starts_with("/ipns/k51file/index.json") {
                None
            } else {
                let rel = raw
                    .strip_prefix("/ipns/k51test/")
                    .or_else(|| raw.strip_prefix("/ipns/k51file/"))
                    .unwrap_or_else(|| raw.trim_start_matches('/'));
                Some(root.join(rel))
            };
            match path.and_then(|p| std::fs::read(p).ok()) {
                Some(bytes) => {
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    );
                    stream.write_all(response.as_bytes()).unwrap();
                    stream.write_all(&bytes).unwrap();
                }
                None => {
                    stream
                        .write_all(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .unwrap();
                }
            }
        }
    });

    let out = TempDir::new("ipns-gateway");
    let gateway = format!("http://127.0.0.1:{port}");
    let args = BuildArgs {
        source: Some("ipns://k51test".into()),
        ipns_gateway: Some(gateway.clone()),
        out: Some(out.path.clone()),
        json: true,
        ..Default::default()
    };
    let code = appspec::site::run(Command::Build(args)).unwrap();

    // File-target IPNS: the record points at index.json itself, so the
    // gateway must serve it at /ipns/<name> without a child path.
    let out2 = TempDir::new("ipns-file");
    let args = BuildArgs {
        source: Some("ipns://k51file".into()),
        ipns_gateway: Some(gateway.clone()),
        out: Some(out2.path.clone()),
        json: true,
        no_runtime: true,
        ..Default::default()
    };
    let code2 = appspec::site::run(Command::Build(args)).unwrap();

    stop.store(true, Ordering::Relaxed);
    let _ = std::net::TcpStream::connect(("127.0.0.1", port));
    server.join().unwrap();

    assert_eq!(code, 0);
    assert!(out.join("data/catalog.json").is_file());
    let index = std::fs::read_to_string(out.join("index.html")).unwrap();
    assert!(
        index.contains(&format!("data-runtime-source=\"{gateway}/ipns/k51test\"")),
        "runtime source must point at the IPNS gateway"
    );
    assert!(
        index.contains(&format!("connect-src 'self' {gateway}")),
        "CSP connect-src must allow self and the gateway origin"
    );
    assert!(
        index.contains(&format!("img-src 'self' {gateway}")),
        "CSP img-src must allow runtime icons from the gateway"
    );
    assert!(index.contains("appspec://bafkrei-foo-110"));

    assert_eq!(code2, 0, "file-target IPNS must build via the root URL");
    assert!(out2.join("data/catalog.json").is_file());
    let catalog: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out2.join("data/catalog.json")).unwrap())
            .unwrap();
    assert_eq!(catalog["index_root"], true);
    let dir_catalog: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out.join("data/catalog.json")).unwrap())
            .unwrap();
    assert_eq!(dir_catalog["index_root"], false);
}

#[test]
fn ipns_gateway_list_falls_back_after_429() {
    let stop = Arc::new(AtomicBool::new(false));

    let bad = TcpListener::bind("127.0.0.1:0").unwrap();
    let bad_port = bad.local_addr().unwrap().port();
    let bad_flag = stop.clone();
    let bad_server = std::thread::spawn(move || {
        for stream in bad.incoming() {
            if bad_flag.load(Ordering::Relaxed) {
                break;
            }
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).is_err() || h.trim().is_empty() {
                    break;
                }
            }
            stream
                .write_all(
                    b"HTTP/1.1 429 Too Many Requests\r\nContent-Length: 3\r\nConnection: close\r\n\r\n429",
                )
                .unwrap();
        }
    });

    let good = TcpListener::bind("127.0.0.1:0").unwrap();
    let good_port = good.local_addr().unwrap().port();
    let good_flag = stop.clone();
    let good_server = std::thread::spawn(move || {
        let root = fixture_repo();
        for stream in good.incoming() {
            if good_flag.load(Ordering::Relaxed) {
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
            let raw = line.split_whitespace().nth(1).unwrap_or("/");
            let rel = raw
                .strip_prefix("/ipns/k51test/")
                .unwrap_or_else(|| raw.trim_start_matches('/'));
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

    let out = TempDir::new("ipns-gateway-list");
    let args = BuildArgs {
        source: Some("ipns://k51test".into()),
        ipns_gateway: Some(format!(
            "http://127.0.0.1:{bad_port}, http://127.0.0.1:{good_port}"
        )),
        out: Some(out.path.clone()),
        json: true,
        ..Default::default()
    };
    let code = appspec::site::run(Command::Build(args)).unwrap();

    stop.store(true, Ordering::Relaxed);
    let _ = std::net::TcpStream::connect(("127.0.0.1", bad_port));
    let _ = std::net::TcpStream::connect(("127.0.0.1", good_port));
    let _ = bad_server.join();
    let _ = good_server.join();

    assert_eq!(code, 0);
    assert!(out.path.join("data/catalog.json").is_file());
    let index = std::fs::read_to_string(out.path.join("index.html")).unwrap();
    assert!(index.contains(&format!(
        "data-runtime-sources=\"http://127.0.0.1:{bad_port}/ipns/k51test,http://127.0.0.1:{good_port}/ipns/k51test\""
    )));
    let csp = index
        .split("connect-src ")
        .nth(1)
        .and_then(|s| s.split(';').next())
        .unwrap_or("");
    assert!(csp.contains(&format!("http://127.0.0.1:{bad_port}")));
    assert!(csp.contains(&format!("http://127.0.0.1:{good_port}")));
}
