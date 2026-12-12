//! Аудит write-команд на уровне CLI-бэкенда.

mod common;

use common::{calls, recording_appspec, McpClient};
use serde_json::json;

fn config(
    dir: &std::path::Path,
    binary: &std::path::Path,
    audit: &std::path::Path,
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
         enable_write = true\n\
         audit_writes = true\n\
         [agent]\n\
         audit_file = {:?}\n",
        binary.display().to_string(),
        dir.display().to_string(),
        dir.display().to_string(),
        audit.display().to_string(),
    );
    std::fs::write(&cfg, body).unwrap();
    cfg
}

#[test]
fn write_command_is_audited_and_read_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let spec = dir.path().join("demo.appspec");
    std::fs::write(&spec, "[package]\nname = \"demo\"\nversion = \"1\"\n").unwrap();
    let binary = recording_appspec(dir.path());
    let audit = dir.path().join("audit.jsonl");
    let cfg = config(dir.path(), &binary, &audit);
    let mut client = McpClient::start(&cfg);

    // read-only tool: no write command, no audit
    let _ = client.tool_text("ps_list", json!({}));
    assert!(!audit.exists(), "read command must not be audited");

    // write tool
    let text = client.tool_text(
        "build_run",
        json!({"spec": spec.display().to_string(), "confirm": true}),
    );
    assert!(text.contains("\"ok\": true"), "{text}");
    assert!(calls(dir.path()).iter().any(|l| l.starts_with("build")));

    let audit_text = std::fs::read_to_string(&audit).unwrap();
    assert!(
        audit_text.contains("\"origin\":\"cli\"") || audit_text.contains("\"origin\": \"cli\""),
        "{audit_text}"
    );
    assert!(audit_text.contains("build"), "{audit_text}");
    assert!(
        audit_text.contains("\"exit_code\":0") || audit_text.contains("\"exit_code\": 0"),
        "{audit_text}"
    );
}
