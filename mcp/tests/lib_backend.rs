//! LibBackend (T7.1): spec_parse/spec_validate через библиотеку appspec.

mod common;

use common::{fake_appspec, McpClient};
use serde_json::{json, Value};

fn config(dir: &std::path::Path, backend: &str) -> std::path::PathBuf {
    let binary = fake_appspec(dir);
    let cfg = dir.join("mcp.toml");
    let body = format!(
        "schema = 1\n\
         [mcp]\n\
         transports = [\"stdio\"]\n\
         [appspec]\n\
         binary = {:?}\n\
         backend = {backend:?}\n\
         allowed_roots = [{:?}]\n",
        binary.display().to_string(),
        dir.display().to_string(),
    );
    std::fs::write(&cfg, body).unwrap();
    cfg
}

#[test]
fn lib_backend_parses_and_expands_macros() {
    let dir = tempfile::tempdir().unwrap();
    let spec = dir.path().join("demo.appspec");
    std::fs::write(
        &spec,
        "[package]\nname = \"demo\"\nversion = \"1.2\"\n\
         [build]\nbase = \"debian:trixie\"\n\
         [runtime]\nsetup = \"install %{_bindir}/%{name}\"\n",
    )
    .unwrap();
    let cfg = config(dir.path(), "lib");
    let mut client = McpClient::start(&cfg);

    let text = client.tool_text("spec_parse", json!({"path": spec.display().to_string()}));
    assert!(text.contains("\"backend\": \"lib\""), "{text}");
    assert!(text.contains("\"kind\": \"app\""), "{text}");
    assert!(text.contains("/usr/bin/demo"), "{text}");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["spec"]["package"]["name"], "demo", "{v}");
}

#[test]
fn lib_backend_validates_with_appspec_rules() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path(), "lib");
    let mut client = McpClient::start(&cfg);

    let ok = client.tool_text(
        "spec_validate",
        json!({"text": "[package]\nname=\"demo\"\nversion=\"1\"\n"}),
    );
    assert!(ok.contains("\"valid\": true"), "{ok}");
    assert!(ok.contains("\"backend\": \"lib\""), "{ok}");

    let bad = client.tool_text(
        "spec_validate",
        json!({"text": "[package]\nname=\"demo\"\nversion=\"1\"\n[build]\nbase_digest=\"sha256:xyz\"\n"}),
    );
    assert!(bad.contains("APPSPEC_BAD_REQUEST"), "{bad}");
    assert!(bad.contains("base_digest"), "{bad}");
}

#[test]
fn lib_backend_falls_back_for_bundles() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path(), "lib");
    let mut client = McpClient::start(&cfg);

    let text = client.tool_text(
        "spec_validate",
        json!({"text": "[bundle]\nname=\"b\"\n[[components]]\nname=\"c\"\nspec=\"./c.appspec\"\n"}),
    );
    assert!(text.contains("\"valid\": true"), "{text}");
    assert!(text.contains("\"backend\": \"cli\""), "{text}");
}

#[test]
fn cli_backend_reports_cli_mode() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path(), "cli");
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text(
        "spec_parse",
        json!({"text": "[package]\nname=\"demo\"\nversion=\"1\"\n"}),
    );
    assert!(text.contains("\"backend\": \"cli\""), "{text}");
}
