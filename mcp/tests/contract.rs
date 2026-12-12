//! Contract test: the exposed tool set and schemas are pinned (QA-2).

mod common;

use common::{fake_appspec, McpClient};
use serde_json::{json, Value};

const EXPECTED: &[&str] = &[
    "agent_approve",
    "agent_cancel",
    "agent_run",
    "agent_status",
    "appspec_config_check",
    "appspec_health",
    "build_clean",
    "build_plan",
    "build_run",
    "bundle_build",
    "bundle_inspect",
    "bundle_plan",
    "cache_clean",
    "cache_list",
    "explain_build",
    "install_apply",
    "install_plan",
    "job_status",
    "ollama_models",
    "plan_build",
    "ps_list",
    "repo_add",
    "repo_check",
    "repo_export_oci",
    "repo_gc",
    "repo_index_info",
    "repo_pin",
    "repo_reindex",
    "repo_resolve",
    "repo_ls",
    "repo_publish",
    "repo_pull",
    "repo_search",
    "repo_show",
    "repo_sign",
    "repo_verify",
    "run_plan",
    "run_start",
    "run_stop",
    "skill_get",
    "skill_list",
    "skill_run",
    "spec_get",
    "spec_list",
    "spec_parse",
    "spec_render",
    "spec_suggest",
    "spec_validate",
    "uninstall",
];

#[test]
fn tool_contract_is_pinned() {
    let dir = tempfile::tempdir().unwrap();
    let binary = fake_appspec(dir.path());
    let cfg = dir.path().join("mcp.toml");
    std::fs::write(
        &cfg,
        format!(
            "schema = 1\n[mcp]\ntransports=[\"stdio\"]\n[appspec]\nbinary={:?}\n\
             allowed_roots=[{:?}]\n",
            binary.display().to_string(),
            dir.path().display().to_string()
        ),
    )
    .unwrap();
    let mut client = McpClient::start(&cfg);

    let resp = client.call("tools/list", json!({}));
    let tools = resp["result"]["tools"].as_array().expect("tools").clone();
    let mut names: Vec<String> = tools
        .iter()
        .map(|t| t["name"].as_str().unwrap_or("").to_string())
        .collect();
    names.sort();

    let mut expected: Vec<String> = EXPECTED.iter().map(|s| s.to_string()).collect();
    expected.sort();
    assert_eq!(names, expected);

    for tool in &tools {
        let name = tool["name"].as_str().unwrap();
        let schema: &Value = &tool["inputSchema"];
        assert!(schema.is_object(), "{name} has no inputSchema: {}", tool);
        assert_eq!(schema["type"], "object", "{name}: {schema}");
        assert!(
            tool.get("description").and_then(|d| d.as_str()).is_some(),
            "{name} has no description"
        );
    }

    let by_name = |n: &str| {
        tools
            .iter()
            .find(|t| t["name"].as_str() == Some(n))
            .unwrap()
    };
    assert_eq!(
        by_name("spec_validate")["annotations"]["readOnlyHint"],
        true
    );
    assert_eq!(
        by_name("build_clean")["annotations"]["destructiveHint"],
        true
    );
}

#[test]
fn resources_and_prompts_are_advertised() {
    let dir = tempfile::tempdir().unwrap();
    let binary = fake_appspec(dir.path());
    let cfg = dir.path().join("mcp.toml");
    std::fs::write(
        &cfg,
        format!(
            "schema = 1\n[mcp]\ntransports=[\"stdio\"]\n[appspec]\nbinary={:?}\n\
             allowed_roots=[{:?}]\n",
            binary.display().to_string(),
            dir.path().display().to_string()
        ),
    )
    .unwrap();
    let mut client = McpClient::start(&cfg);

    let resources = client.call("resources/list", json!({}));
    let uris: Vec<&str> = resources["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["uri"].as_str())
        .collect();
    for uri in [
        "appspec://config",
        "appspec://health",
        "appspec://specs",
        "appspec://skills",
        "appspec://templates",
        "appspec://docs",
        "appspec://repo/index",
    ] {
        assert!(uris.contains(&uri), "missing {uri}: {uris:?}");
    }

    let prompts = client.call("prompts/list", json!({}));
    let names: Vec<&str> = prompts["result"]["prompts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["name"].as_str())
        .collect();
    for name in [
        "appspec-author",
        "appspec-bundle",
        "appspec-publish",
        "appspec-troubleshoot",
        "appspec-agent",
    ] {
        assert!(names.contains(&name), "missing {name}: {names:?}");
    }
}
