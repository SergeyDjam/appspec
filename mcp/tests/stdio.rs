//! Stdio smoke: initialize, tools/list, tools/call (config + health).

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use serde_json::{json, Value};

struct McpClient {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<String>,
}

impl McpClient {
    fn start(config: &Path) -> Self {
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
            for line in reader.lines() {
                match line {
                    Ok(line) => {
                        if tx.send(line).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        Self { child, stdin, rx }
    }

    fn send(&mut self, value: Value) {
        writeln!(self.stdin, "{}", value).unwrap();
        self.stdin.flush().unwrap();
    }

    fn recv_id(&self, id: u64) -> Value {
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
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

    fn initialize(&mut self) -> Value {
        self.send(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "appspec-mcp-test", "version": "1"}
            }
        }));
        let init = self.recv_id(1);
        self.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        init
    }

    fn call(&mut self, id: u64, method: &str, params: Value) -> Value {
        self.send(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }));
        self.recv_id(id)
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn fake_appspec(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("appspec");
    let mut f = std::fs::File::create(&path).unwrap();
    writeln!(f, "#!/bin/sh").unwrap();
    writeln!(
        f,
        "if [ \"$1\" = \"--version\" ]; then echo 'appspec 0.6.35'; exit 0; fi"
    )
    .unwrap();
    writeln!(f, "exit 0").unwrap();
    drop(f);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    path
}

#[test]
fn stdio_initialize_tools_and_secret_redaction() {
    let dir = tempfile::tempdir().unwrap();
    let fake = fake_appspec(dir.path());
    let config_path = dir.path().join("mcp.toml");
    std::fs::write(
        &config_path,
        format!(
            "schema = 1\n\
             [mcp]\n\
             transports = [\"stdio\"]\n\
             bearer_token = {{ source = \"plain\", value = \"top-secret\" }}\n\
             [appspec]\n\
             binary = {:?}\n",
            fake.display().to_string()
        ),
    )
    .unwrap();

    let mut client = McpClient::start(&config_path);

    let init = client.initialize();
    assert!(init.get("result").is_some(), "initialize failed: {init}");
    let server = &init["result"]["serverInfo"];
    assert_eq!(server["name"], "appspec-mcp");

    let tools = client.call(2, "tools/list", json!({}));
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(names.contains(&"appspec_health"), "{names:?}");
    assert!(names.contains(&"appspec_config_check"), "{names:?}");

    let cfg = client.call(
        3,
        "tools/call",
        json!({"name": "appspec_config_check", "arguments": {}}),
    );
    let text = cfg["result"]["content"][0]["text"]
        .as_str()
        .expect("text content");
    assert!(!text.contains("top-secret"), "{text}");
    assert!(text.contains("transports"), "{text}");

    let health = client.call(
        4,
        "tools/call",
        json!({"name": "appspec_health", "arguments": {}}),
    );
    let text = health["result"]["content"][0]["text"]
        .as_str()
        .expect("health text");
    assert!(text.contains("\"status\": \"ok\""), "{text}");
    assert!(text.contains("0.6.35"), "{text}");
}
