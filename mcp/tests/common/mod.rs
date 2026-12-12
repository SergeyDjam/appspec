//! Общие helpers для интеграционных тестов MCP.

#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

pub struct McpClient {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<String>,
    next_id: u64,
}

impl McpClient {
    pub fn start(config: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_appspec-mcp"))
            .arg("--config")
            .arg(config)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn appspec-mcp");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut client = Self {
            child,
            stdin,
            rx,
            next_id: 1,
        };
        client.initialize();
        client
    }

    fn send(&mut self, value: Value) {
        writeln!(self.stdin, "{}", value).unwrap();
        self.stdin.flush().unwrap();
    }

    fn recv_id(&self, id: u64) -> Value {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let line = self
                .rx
                .recv_timeout(left)
                .unwrap_or_else(|_| panic!("no response for id {id}"));
            let value: Value = serde_json::from_str(&line).expect("valid JSON-RPC line");
            if value.get("id").and_then(Value::as_u64) == Some(id) {
                return value;
            }
        }
    }

    pub fn initialize(&mut self) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "appspec-mcp-test", "version": "1"}
            }
        }));
        let init = self.recv_id(id);
        self.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        init
    }

    pub fn call(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }));
        self.recv_id(id)
    }

    pub fn tool(&mut self, name: &str, arguments: Value) -> Value {
        self.call("tools/call", json!({"name": name, "arguments": arguments}))
    }

    pub fn tool_text(&mut self, name: &str, arguments: Value) -> String {
        let resp = self.tool(name, arguments);
        resp["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("no text content: {resp}"))
            .to_string()
    }

    pub fn tool_is_error(&mut self, name: &str, arguments: Value) -> bool {
        let resp = self.tool(name, arguments);
        resp["result"]["isError"].as_bool().unwrap_or(false)
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Записать executable-скрипт.
#[cfg(unix)]
pub fn write_script(path: &Path, body: &str) {
    std::fs::write(path, body).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(not(unix))]
pub fn write_script(path: &Path, body: &str) {
    std::fs::write(path, body).unwrap();
}

pub fn fake_appspec(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("appspec");
    write_script(
        &path,
        r#"#!/bin/sh
cmd="$1"
case "$cmd" in
  --version|-V) echo "appspec 0.6.35" ;;
  gen)
    for a in "$@"; do last="$a"; done
    d=$(dirname "$last")
    printf 'FROM debian:trixie\n' > "$d/Dockerfile.demo"
    printf '#!/bin/sh\nexec true\n' > "$d/run.demo.sh"
    ;;
  ps) echo '{"instances":[],"processes":[]}' ;;
  cache) echo '{"entries":[],"total_bytes":0}' ;;
  repo)
    case "$2" in
      ls) echo '{"foo":{"versions":{"1.0-1":{"kind":"sif"}},"summary":"demo"}}' ;;
      show) echo '{"name":"foo","version":"1.0","kind":"sif"}' ;;
      check) echo "ok" ;;
      verify) echo "signature ok" ;;
    esac
    ;;
  search) echo '{"results":[]}' ;;
esac
exit 0
"#,
    );
    path
}

/// Скрипт, который пишет каждый вызов в `calls.log` рядом с собой.
pub fn recording_appspec(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("appspec");
    write_script(
        &path,
        r#"#!/bin/sh
d=$(dirname "$0")
echo "$@" >> "$d/calls.log"
case "$1" in
  --version|-V) echo "appspec 0.6.35" ;;
  repo)
    case "$2" in
      ls) echo '{}' ;;
      check) echo "ok" ;;
      verify) echo "signature ok" ;;
    esac
    ;;
esac
exit 0
"#,
    );
    path
}

pub fn slow_appspec(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("appspec");
    write_script(
        &path,
        r#"#!/bin/sh
d=$(dirname "$0")
echo "$@" >> "$d/calls.log"
sleep 0.4
exit 0
"#,
    );
    path
}

pub fn calls(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("calls.log"))
        .unwrap_or_default()
        .lines()
        .map(|s| s.to_string())
        .collect()
}

pub fn failing_check_appspec(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("appspec");
    write_script(
        &path,
        r#"#!/bin/sh
if [ "$1" = "repo" ] && [ "$2" = "check" ]; then
  echo "error: broken blob deadbeef" >&2
  echo "warn: orphan ref" >&2
  exit 2
fi
exit 0
"#,
    );
    path
}

pub struct MockOllama {
    pub url: String,
    _handle: std::thread::JoinHandle<()>,
}

impl MockOllama {
    pub fn start<F>(expected: usize, responder: F) -> Self
    where
        F: Fn(&str) -> String + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            for _ in 0..expected {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 16 * 1024];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let body = responder(&req);
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        Self {
            url,
            _handle: handle,
        }
    }
}

pub fn base_config(binary: &Path, allowed_root: &Path) -> String {
    format!(
        "schema = 1\n\
         [mcp]\n\
         transports = [\"stdio\"]\n\
         [appspec]\n\
         binary = {:?}\n\
         allowed_roots = [{:?}]\n\
         [policy]\n\
         allowed_roots = [{:?}]\n",
        binary.display().to_string(),
        allowed_root.display().to_string(),
        allowed_root.display().to_string()
    )
}
