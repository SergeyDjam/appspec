//! Опциональный smoke против реального `appspec`.
//! Запуск: `APPSPEC_BIN=/path/to/appspec cargo test --test real_cli`.
//! Без переменной тест пропускается (CI без собранного appspec).

mod common;

use common::McpClient;
use serde_json::{json, Value};

#[test]
fn real_appspec_health_validate_and_plan() {
    let Ok(bin) = std::env::var("APPSPEC_BIN") else {
        eprintln!("real_cli: skipped (APPSPEC_BIN is not set)");
        return;
    };
    let root = std::path::Path::new(&bin)
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let examples = root.join("examples");
    let spec = examples.join("strawberry.appspec");
    if !spec.is_file() {
        eprintln!("real_cli: skipped (no {})", spec.display());
        return;
    }

    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("mcp.toml");
    std::fs::write(
        &cfg,
        format!(
            "schema = 1\n[mcp]\ntransports=[\"stdio\"]\n[appspec]\nbinary={:?}\n\
             allowed_roots=[{:?}]\n[policy]\nallowed_roots=[{:?}]\n",
            bin,
            root.display().to_string(),
            root.display().to_string()
        ),
    )
    .unwrap();
    let mut client = McpClient::start(&cfg);

    let health: Value =
        serde_json::from_str(&client.tool_text("appspec_health", json!({}))).unwrap();
    assert_eq!(health["status"], "ok", "{health}");
    assert!(health["appspec_version"].is_string(), "{health}");

    let validation: Value = serde_json::from_str(
        &client.tool_text("spec_validate", json!({"path": spec.display().to_string()})),
    )
    .unwrap();
    assert_eq!(validation["valid"], true, "{validation}");

    let plan: Value = serde_json::from_str(
        &client.tool_text("build_plan", json!({"path": spec.display().to_string()})),
    )
    .unwrap();
    assert_eq!(plan["kind"], "app", "{plan}");
    assert!(plan["needs_rebuild"].is_boolean(), "{plan}");
}
