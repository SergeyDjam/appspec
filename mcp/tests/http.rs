//! HTTP transport: /health public, /mcp Bearer, / 404.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

fn http_request(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> (u16, String) {
    let owned: Vec<(String, String)> = headers
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    http_request_owned(port, method, path, &owned, body)
}

fn http_request_owned(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(String, String)],
    body: Option<&str>,
) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut req =
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }

    if let Some(b) = body {
        req.push_str(&format!("Content-Length: {}\r\n", b.len()));
    }
    req.push_str("\r\n");
    if let Some(b) = body {
        req.push_str(b);
    }
    stream.write_all(req.as_bytes()).unwrap();
    let mut resp = Vec::new();
    stream.read_to_end(&mut resp).unwrap();
    let text = String::from_utf8_lossy(&resp).to_string();
    let status = text
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    (status, text)
}

fn wait_health(port: u16) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if let Ok(mut s) = TcpStream::connect(("127.0.0.1", port)) {
            let _ = s
                .write_all(b"GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
            let mut buf = Vec::new();
            let _ = s.read_to_end(&mut buf);
            if String::from_utf8_lossy(&buf).contains("\"status\":\"ok\"") {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("HTTP server did not become ready on port {port}");
}

struct Server {
    child: Child,
    port: u16,
}

impl Server {
    fn start(config: &Path, port: u16) -> Self {
        let child = Command::new(env!("CARGO_BIN_EXE_appspec-mcp"))
            .arg("--config")
            .arg(config)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn appspec-mcp");
        let server = Self { child, port };
        wait_health(port);
        server
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn http_health_auth_and_mcp_initialize() {
    let dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let config_path = dir.path().join("mcp.toml");
    std::fs::write(
        &config_path,
        format!(
            "schema = 1\n\
             [mcp]\n\
             transports = [\"http\"]\n\
             http_host = \"127.0.0.1\"\n\
             http_port = {port}\n\
             http_path = \"/mcp\"\n\
             bearer_token = {{ source = \"plain\", value = \"test-token\" }}\n"
        ),
    )
    .unwrap();

    let server = Server::start(&config_path, port);

    // health is public
    let (status, body) = http_request(server.port, "GET", "/health", &[], None);
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("appspec-mcp"), "{body}");

    // root is 404
    let (status, _) = http_request(server.port, "GET", "/", &[], None);
    assert_eq!(status, 404);

    // /mcp without Bearer is 401
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#;
    let (status, _) = http_request(
        server.port,
        "POST",
        "/mcp",
        &[("Content-Type", "application/json")],
        Some(init),
    );
    assert_eq!(status, 401);

    // with Bearer it initializes
    let (status, body) = http_request(
        server.port,
        "POST",
        "/mcp",
        &[
            ("Content-Type", "application/json"),
            ("Accept", "application/json, text/event-stream"),
            ("Authorization", "Bearer test-token"),
        ],
        Some(init),
    );
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("serverInfo"), "{body}");
    assert!(body.contains("appspec-mcp"), "{body}");
}

fn header_value(raw: &str, name: &str) -> Option<String> {
    raw.lines().take_while(|l| !l.is_empty()).find_map(|line| {
        let (k, v) = line.split_once(':')?;
        if k.trim().eq_ignore_ascii_case(name) {
            Some(v.trim().to_string())
        } else {
            None
        }
    })
}

#[test]
fn http_tools_list_and_call_with_session() {
    let dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let config_path = dir.path().join("mcp.toml");
    std::fs::write(
        &config_path,
        format!(
            "schema = 1\n[mcp]\ntransports=[\"http\"]\nhttp_host=\"127.0.0.1\"\n\
             http_port={port}\nbearer_token={{ source=\"plain\", value=\"test-token\" }}\n"
        ),
    )
    .unwrap();
    let server = Server::start(&config_path, port);

    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#;
    let (status, raw) = http_request(
        server.port,
        "POST",
        "/mcp",
        &[
            ("Content-Type", "application/json"),
            ("Accept", "application/json, text/event-stream"),
            ("Authorization", "Bearer test-token"),
        ],
        Some(init),
    );
    assert_eq!(status, 200, "{raw}");
    let session = header_value(&raw, "mcp-session-id");
    let mut headers = vec![
        ("Content-Type".to_string(), "application/json".to_string()),
        (
            "Accept".to_string(),
            "application/json, text/event-stream".to_string(),
        ),
        ("Authorization".to_string(), "Bearer test-token".to_string()),
    ];
    if let Some(sid) = &session {
        headers.push(("Mcp-Session-Id".to_string(), sid.clone()));
    }

    let (status, _) = http_request_owned(
        server.port,
        "POST",
        "/mcp",
        &headers,
        Some(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
    );
    assert!(status == 200 || status == 202 || status == 204, "{status}");

    let (status, body) = http_request_owned(
        server.port,
        "POST",
        "/mcp",
        &headers,
        Some(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#),
    );
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("appspec_health"), "{body}");

    let (status, body) = http_request_owned(
        server.port,
        "POST",
        "/mcp",
        &headers,
        Some(
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"appspec_config_check","arguments":{}}}"#,
        ),
    );
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("transports"), "{body}");
}

#[test]
fn http_without_token_is_open_on_loopback() {
    let dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let config_path = dir.path().join("mcp.toml");
    std::fs::write(
        &config_path,
        format!(
            "schema = 1\n[mcp]\ntransports = [\"http\"]\nhttp_host = \"127.0.0.1\"\nhttp_port = {port}\n"
        ),
    )
    .unwrap();
    let server = Server::start(&config_path, port);
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#;
    let (status, body) = http_request(
        server.port,
        "POST",
        "/mcp",
        &[
            ("Content-Type", "application/json"),
            ("Accept", "application/json, text/event-stream"),
        ],
        Some(init),
    );
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("serverInfo"), "{body}");
}
