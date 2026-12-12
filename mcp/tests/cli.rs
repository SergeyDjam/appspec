//! CLI surface: --help/--version/--check-config.

use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_appspec-mcp"))
}

#[test]
fn help_and_version_work_without_config() {
    let dir = tempfile::tempdir().unwrap();
    let out = bin()
        .arg("--help")
        .env("APPSPEC_MCP_CONFIG", dir.path().join("missing.toml"))
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("check-config"));

    let out = bin()
        .arg("--version")
        .env("APPSPEC_MCP_CONFIG", dir.path().join("missing.toml"))
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("appspec-mcp"));
}

#[test]
fn check_config_prints_sanitized_config_without_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("mcp.toml");
    std::fs::write(
        &config,
        "schema = 1\n[mcp]\ntransports = [\"stdio\"]\n\
         bearer_token = { source = \"plain\", value = \"super-secret\" }\n",
    )
    .unwrap();
    let out = bin()
        .arg("--config")
        .arg(&config)
        .arg("--check-config")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\"schema\": 1"), "{stdout}");
    assert!(stdout.contains("\"transports\""), "{stdout}");
    assert!(!stdout.contains("super-secret"), "{stdout}");
    assert!(stdout.contains("\"configured\": true"), "{stdout}");
}

#[test]
fn check_config_reports_missing_file() {
    let out = bin()
        .arg("--config")
        .arg("/nonexistent/appspec-mcp.toml")
        .arg("--check-config")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("config file not found"));
}
