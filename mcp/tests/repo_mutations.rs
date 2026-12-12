//! Repo pin/reindex/resolve/export-oci (0.6.35 sync).

mod common;

use common::{calls, recording_appspec, McpClient};
use serde_json::json;

fn config(
    dir: &std::path::Path,
    binary: &std::path::Path,
    enable_write: bool,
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
         enable_write = {enable_write}\n",
        binary.display().to_string(),
        dir.display().to_string(),
        dir.display().to_string(),
    );
    std::fs::write(&cfg, body).unwrap();
    cfg
}

#[test]
fn repo_resolve_is_read_only() {
    let dir = tempfile::tempdir().unwrap();
    let binary = recording_appspec(dir.path());
    let cfg = config(dir.path(), &binary, false);
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text(
        "repo_resolve",
        json!({"name": "k51qzi5uqu5dtest", "timeout_secs": 5}),
    );
    assert!(text.contains("\"ok\": true"), "{text}");
    assert!(
        calls(dir.path())
            .iter()
            .any(|l| l == "repo resolve k51qzi5uqu5dtest --timeout-secs 5"),
        "{:?}",
        calls(dir.path())
    );
}

#[test]
fn repo_pin_dry_run_needs_no_write() {
    let dir = tempfile::tempdir().unwrap();
    let binary = recording_appspec(dir.path());
    let cfg = config(dir.path(), &binary, false);
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text(
        "repo_pin",
        json!({"root": dir.path().display().to_string(), "dry_run": true, "jobs": 2}),
    );
    assert!(text.contains("\"ok\": true"), "{text}");
    let logged = calls(dir.path());
    assert!(
        logged.iter().any(|l| l.starts_with("repo pin --dry-run")),
        "{logged:?}"
    );
}

#[test]
fn repo_pin_requires_confirm_and_write() {
    let dir = tempfile::tempdir().unwrap();
    let binary = recording_appspec(dir.path());
    let cfg = config(dir.path(), &binary, true);
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text(
        "repo_pin",
        json!({"root": dir.path().display().to_string()}),
    );
    assert!(text.contains("APPSPEC_CONFIRM_REQUIRED"), "{text}");

    let text = client.tool_text(
        "repo_pin",
        json!({"root": dir.path().display().to_string(), "confirm": true}),
    );
    assert!(text.contains("\"ok\": true"), "{text}");
    assert!(calls(dir.path()).iter().any(|l| l.starts_with("repo pin")));
}

#[test]
fn repo_reindex_requires_gate_and_passes_flags() {
    let dir = tempfile::tempdir().unwrap();
    let binary = recording_appspec(dir.path());
    let cfg = config(dir.path(), &binary, false);
    let mut client = McpClient::start(&cfg);
    let denied = client.tool_text(
        "repo_reindex",
        json!({"root": dir.path().display().to_string(), "backfill_cid": true, "confirm": true}),
    );
    assert!(denied.contains("APPSPEC_WRITE_DISABLED"), "{denied}");

    let cfg = config(dir.path(), &binary, true);
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text(
        "repo_reindex",
        json!({"root": dir.path().display().to_string(), "backfill_cid": true, "confirm": true}),
    );
    assert!(text.contains("\"ok\": true"), "{text}");
    assert!(
        calls(dir.path())
            .iter()
            .any(|l| l.starts_with("repo reindex --backfill-cid")),
        "{:?}",
        calls(dir.path())
    );
}

#[test]
fn repo_export_oci_dry_run_and_gate() {
    let dir = tempfile::tempdir().unwrap();
    let binary = recording_appspec(dir.path());
    let cfg = config(dir.path(), &binary, false);
    let mut client = McpClient::start(&cfg);

    let plan = client.tool_text(
        "repo_export_oci",
        json!({"target": "oci://example.org/repo", "dry_run": true}),
    );
    assert!(plan.contains("\"ok\": true"), "{plan}");
    assert!(
        calls(dir.path())
            .iter()
            .any(|l| l.starts_with("repo export-oci oci://example.org/repo --dry-run")),
        "{:?}",
        calls(dir.path())
    );

    let denied = client.tool_text(
        "repo_export_oci",
        json!({"target": "oci://example.org/repo"}),
    );
    assert!(denied.contains("APPSPEC_WRITE_DISABLED"), "{denied}");
}
