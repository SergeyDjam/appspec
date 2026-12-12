//! Контракт конфигурации: discovery, приоритеты, валидация, секреты.

use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

use appspec_mcp::config::{Config, LoadOptions};

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn write_config(dir: &Path, body: &str) -> std::path::PathBuf {
    let path = dir.join("mcp.toml");
    let mut f = std::fs::File::create(&path).unwrap();
    f.write_all(body.as_bytes()).unwrap();
    path
}

#[test]
fn defaults_are_loaded_without_file() {
    let _g = ENV_LOCK.lock().unwrap();
    std::env::remove_var("APPSPEC_MCP_CONFIG");
    std::env::remove_var("APPSPEC_MCP__MCP__HTTP_PORT");
    let cfg = Config::load(&LoadOptions::default()).unwrap();
    assert_eq!(cfg.schema, 1);
    assert_eq!(cfg.mcp.transports, vec!["stdio"]);
    assert_eq!(cfg.mcp.http_port, 8300);
    assert!(!cfg.policy.enable_write);
}

#[test]
fn toml_values_are_applied() {
    let _g = ENV_LOCK.lock().unwrap();
    std::env::remove_var("APPSPEC_MCP__MCP__HTTP_PORT");
    let dir = tempfile::tempdir().unwrap();
    let path = write_config(
        dir.path(),
        "schema = 1\n[mcp]\nhttp_port = 8311\ntransports = [\"http\"]\n",
    );
    let cfg = Config::load(&LoadOptions {
        path: Some(path),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(cfg.mcp.http_port, 8311);
    assert_eq!(cfg.mcp.transports, vec!["http"]);
}

#[test]
fn precedence_env_over_toml_and_cli_over_env() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = write_config(dir.path(), "schema = 1\n[mcp]\nhttp_port = 8300\n");

    std::env::set_var("APPSPEC_MCP__MCP__HTTP_PORT", "8400");
    let from_env = Config::load(&LoadOptions {
        path: Some(path.clone()),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(from_env.mcp.http_port, 8400);

    let from_cli = Config::load(&LoadOptions {
        path: Some(path),
        http_port: Some(8500),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(from_cli.mcp.http_port, 8500);
    std::env::remove_var("APPSPEC_MCP__MCP__HTTP_PORT");
}

#[test]
fn env_arrays_and_bools() {
    let _g = ENV_LOCK.lock().unwrap();
    std::env::set_var("APPSPEC_MCP__MCP__TRANSPORTS", "stdio,http");
    std::env::set_var("APPSPEC_MCP__POLICY__ENABLE_WRITE", "true");
    let cfg = Config::load(&LoadOptions::default()).unwrap();
    assert_eq!(cfg.mcp.transports, vec!["stdio", "http"]);
    assert!(cfg.policy.enable_write);
    std::env::remove_var("APPSPEC_MCP__MCP__TRANSPORTS");
    std::env::remove_var("APPSPEC_MCP__POLICY__ENABLE_WRITE");
}

#[test]
fn bad_schema_fails() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = write_config(dir.path(), "schema = 2\n");
    let err = Config::load(&LoadOptions {
        path: Some(path),
        ..Default::default()
    })
    .unwrap_err();
    assert!(err.to_string().contains("unsupported schema"), "{err}");
}

#[test]
fn unknown_key_fails() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = write_config(dir.path(), "schema = 1\n[mcp]\nunknown_key = 1\n");
    let err = Config::load(&LoadOptions {
        path: Some(path),
        ..Default::default()
    })
    .unwrap_err();
    assert!(err.to_string().contains("unknown_key"), "{err}");
}

#[test]
fn empty_transports_fails() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = write_config(dir.path(), "schema = 1\n[mcp]\ntransports = []\n");
    let err = Config::load(&LoadOptions {
        path: Some(path),
        ..Default::default()
    })
    .unwrap_err();
    assert!(err.to_string().contains("transports"), "{err}");
}

#[test]
fn secrets_never_appear_in_sanitized_config() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = write_config(
        dir.path(),
        "schema = 1\n[mcp]\nbearer_token = { source = \"plain\", value = \"top-secret\" }\n",
    );
    let cfg = Config::load(&LoadOptions {
        path: Some(path),
        ..Default::default()
    })
    .unwrap();
    let text = cfg.sanitized().to_string();
    assert!(!text.contains("top-secret"), "{text}");
    assert!(text.contains("\"configured\":true") || text.contains("\"configured\": true"));
}

#[test]
fn ollama_enabled_requires_models() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = write_config(
        dir.path(),
        "schema = 1\n[ollama]\nenabled = true\nurl = \"http://127.0.0.1:11434\"\n",
    );
    let err = Config::load(&LoadOptions {
        path: Some(path),
        ..Default::default()
    })
    .unwrap_err();
    assert!(err.to_string().contains("ollama.models.planner"), "{err}");
}
