//! Write tools and gates (T3).

mod common;

use common::{calls, recording_appspec, McpClient};
use serde_json::json;

fn config(
    dir: &std::path::Path,
    binary: &std::path::Path,
    enable_write: bool,
    extra: &str,
) -> std::path::PathBuf {
    let cfg = dir.join("mcp.toml");
    let body = format!(
        "schema = 1\n\
         [mcp]\n\
         transports = [\"stdio\"]\n\
         [appspec]\n\
         binary = {:?}\n\
         allowed_roots = [{:?}]\n\
         [policy]\n\
         allowed_roots = [{:?}]\n\
         enable_write = {enable_write}\n\
         {extra}\n",
        binary.display().to_string(),
        dir.display().to_string(),
        dir.display().to_string(),
    );
    std::fs::write(&cfg, body).unwrap();
    cfg
}

fn write_spec(dir: &std::path::Path) -> std::path::PathBuf {
    let path = dir.join("demo.appspec");
    std::fs::write(&path, "[package]\nname = \"demo\"\nversion = \"1.0\"\n").unwrap();
    path
}

#[test]
fn build_run_is_blocked_without_write() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path());
    let binary = recording_appspec(dir.path());
    let cfg = config(dir.path(), &binary, false, "");
    let mut client = McpClient::start(&cfg);

    let text = client.tool_text(
        "build_run",
        json!({"spec": spec.display().to_string(), "confirm": true}),
    );
    assert!(text.contains("APPSPEC_WRITE_DISABLED"), "{text}");
    assert!(calls(dir.path()).is_empty(), "{:?}", calls(dir.path()));
}

#[test]
fn build_run_requires_confirm_even_when_write_is_enabled() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path());
    let binary = recording_appspec(dir.path());
    let cfg = config(dir.path(), &binary, true, "");
    let mut client = McpClient::start(&cfg);

    let text = client.tool_text(
        "build_run",
        json!({"spec": spec.display().to_string(), "confirm": false}),
    );
    assert!(text.contains("APPSPEC_CONFIRM_REQUIRED"), "{text}");
    assert!(calls(dir.path()).is_empty());
}

#[test]
fn build_run_executes_when_allowed() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path());
    let binary = recording_appspec(dir.path());
    let cfg = config(dir.path(), &binary, true, "");
    let mut client = McpClient::start(&cfg);

    let text = client.tool_text(
        "build_run",
        json!({"spec": spec.display().to_string(), "confirm": true, "force": true}),
    );
    assert!(text.contains("\"ok\": true"), "{text}");
    let logged = calls(dir.path());
    assert!(
        logged.iter().any(|l| l.starts_with("build --force")),
        "{logged:?}"
    );
}

#[test]
fn build_plan_is_read_only_and_detects_stale() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path());
    let binary = recording_appspec(dir.path());
    let cfg = config(dir.path(), &binary, false, "");
    let mut client = McpClient::start(&cfg);

    let text = client.tool_text("build_plan", json!({"path": spec.display().to_string()}));
    assert!(text.contains("\"needs_rebuild\": true"), "{text}");
    assert!(calls(dir.path()).is_empty());

    std::fs::write(dir.path().join("demo.sif"), b"sif").unwrap();
    let text = client.tool_text("build_plan", json!({"path": spec.display().to_string()}));
    assert!(text.contains("\"needs_rebuild\": false"), "{text}");
}

#[test]
fn cache_clean_dry_run_needs_no_write() {
    let dir = tempfile::tempdir().unwrap();
    let binary = recording_appspec(dir.path());
    let cfg = config(dir.path(), &binary, false, "");
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text("cache_clean", json!({"kind": "run", "dry_run": true}));
    assert!(text.contains("\"ok\": true"), "{text}");
    assert!(
        calls(dir.path()).iter().any(|l| l.contains("cache clean")),
        "{:?}",
        calls(dir.path())
    );
}

#[test]
fn cache_clean_requires_gate_without_dry_run() {
    let dir = tempfile::tempdir().unwrap();
    let binary = recording_appspec(dir.path());
    let cfg = config(dir.path(), &binary, false, "");
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text("cache_clean", json!({"kind": "run", "confirm": true}));
    assert!(text.contains("APPSPEC_WRITE_DISABLED"), "{text}");
}

#[test]
fn repo_add_dry_run_reports_without_writing() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path());
    let binary = recording_appspec(dir.path());
    let cfg = config(dir.path(), &binary, true, "");
    let mut client = McpClient::start(&cfg);

    let text = client.tool_text(
        "repo_add",
        json!({"path": spec.display().to_string(), "dry_run": true}),
    );
    assert!(text.contains("\"dry_run\": true"), "{text}");
    assert!(text.contains("\"name\": \"demo\""), "{text}");
    assert!(calls(dir.path()).is_empty());
}

#[test]
fn repo_add_requires_gate() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path());
    let binary = recording_appspec(dir.path());
    let cfg = config(dir.path(), &binary, false, "");
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text(
        "repo_add",
        json!({"path": spec.display().to_string(), "confirm": true}),
    );
    assert!(text.contains("APPSPEC_WRITE_DISABLED"), "{text}");
}

#[test]
fn repo_gc_dry_run_and_uninstall_gate() {
    let dir = tempfile::tempdir().unwrap();
    let binary = recording_appspec(dir.path());
    let cfg = config(dir.path(), &binary, false, "");
    let mut client = McpClient::start(&cfg);

    let gc = client.tool_text(
        "repo_gc",
        json!({"root": dir.path().display().to_string(), "dry_run": true}),
    );
    assert!(gc.contains("\"ok\": true"), "{gc}");

    let un = client.tool_text(
        "uninstall",
        json!({"spec": dir.path().join("demo.appspec").display().to_string()}),
    );
    assert!(un.contains("APPSPEC_WRITE_DISABLED"), "{un}");
}

#[test]
fn run_plan_for_package_uses_dry_run() {
    let dir = tempfile::tempdir().unwrap();
    let binary = recording_appspec(dir.path());
    // fake_appspec is not needed; recording scripts answers run.
    let cfg = config(dir.path(), &binary, false, "");
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text("run_plan", json!({"target": "demo"}));
    assert!(text.contains("\"ok\": true"), "{text}");
    assert!(
        calls(dir.path()).iter().any(|l| l == "run demo --dry-run"),
        "{:?}",
        calls(dir.path())
    );
}
