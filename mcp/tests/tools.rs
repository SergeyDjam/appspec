//! Read-only tool contract (T1): specs, bundle, ps/cache, repo.

mod common;

use common::{base_config, failing_check_appspec, fake_appspec, McpClient};
use serde_json::json;

fn write(dir: &std::path::Path, name: &str, body: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(&path, body).unwrap();
    path
}

fn start(dir: &std::path::Path, binary: &std::path::Path, extra: &str) -> McpClient {
    let cfg = dir.join("mcp.toml");
    let mut body = base_config(binary, dir);
    body.push_str(extra);
    std::fs::write(&cfg, body).unwrap();
    McpClient::start(&cfg)
}

#[test]
fn spec_list_get_parse_validate() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "demo.appspec",
        "[package]\nname = \"demo\"\nversion = \"1.2\"\n\
         [build]\nbase = \"debian:trixie\"\n\
         [runtime]\nsetup = \"install %{_bindir}/%{name}\"\n",
    );
    write(
        dir.path(),
        "sub/other.appspec",
        "[package]\nname = \"other\"\nversion = \"2.0\"\n",
    );
    let binary = fake_appspec(dir.path());
    let mut client = start(dir.path(), &binary, "");

    let list = client.tool_text("spec_list", json!({"pattern": ".appspec"}));
    assert!(list.contains("demo.appspec"), "{list}");
    assert!(list.contains("other.appspec"), "{list}");

    let got = client.tool_text(
        "spec_get",
        json!({"path": dir.path().join("demo.appspec").display().to_string()}),
    );
    assert!(got.contains("[package]"), "{got}");

    let parsed = client.tool_text(
        "spec_parse",
        json!({"path": dir.path().join("demo.appspec").display().to_string()}),
    );
    assert!(parsed.contains("\"kind\": \"app\""), "{parsed}");
    assert!(
        parsed.contains("/usr/bin/demo"),
        "macro not expanded: {parsed}"
    );

    let valid = client.tool_text(
        "spec_validate",
        json!({"path": dir.path().join("demo.appspec").display().to_string()}),
    );
    assert!(valid.contains("\"valid\": true"), "{valid}");
}

#[test]
fn spec_validate_reports_errors() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "bad.appspec",
        "[package]\nname = \"Bad Name\"\nversion = \"\"\n[build]\nbase_digest = \"sha256:xyz\"\n",
    );
    let binary = fake_appspec(dir.path());
    let mut client = start(dir.path(), &binary, "");
    let path = dir.path().join("bad.appspec").display().to_string();
    let text = client.tool_text("spec_validate", json!({"path": path}));
    assert!(text.contains("APPSPEC_BAD_REQUEST"), "{text}");
    assert!(text.contains("base_digest"), "{text}");
}

#[test]
fn spec_get_rejects_path_outside_roots() {
    let dir = tempfile::tempdir().unwrap();
    let binary = fake_appspec(dir.path());
    let mut client = start(dir.path(), &binary, "");
    let text = client.tool_text("spec_get", json!({"path": "/etc/hostname"}));
    assert!(text.contains("APPSPEC_PATH_NOT_ALLOWED"), "{text}");
}

#[test]
fn spec_render_dry_run_is_side_effect_free() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write(
        dir.path(),
        "demo.appspec",
        "[package]\nname = \"demo\"\nversion = \"1\"\n",
    );
    let binary = fake_appspec(dir.path());
    let mut client = start(dir.path(), &binary, "");

    let text = client.tool_text(
        "spec_render",
        json!({"path": spec.display().to_string(), "dry_run": true}),
    );
    assert!(text.contains("\"dry_run\": true"), "{text}");
    assert!(text.contains("Dockerfile.demo"), "{text}");
    assert!(!dir.path().join("Dockerfile.demo").exists());
    assert!(!dir.path().join("run.demo.sh").exists());
}

#[test]
fn spec_render_write_requires_gate() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write(
        dir.path(),
        "demo.appspec",
        "[package]\nname = \"demo\"\nversion = \"1\"\n",
    );
    let binary = fake_appspec(dir.path());
    let mut client = start(dir.path(), &binary, "");
    let text = client.tool_text(
        "spec_render",
        json!({"path": spec.display().to_string(), "dry_run": false, "confirm": true}),
    );
    assert!(text.contains("APPSPEC_WRITE_DISABLED"), "{text}");
}

#[test]
fn ps_and_cache_tools_parse_json() {
    let dir = tempfile::tempdir().unwrap();
    let binary = fake_appspec(dir.path());
    let mut client = start(dir.path(), &binary, "");
    let ps = client.tool_text("ps_list", json!({"processes": true}));
    assert!(ps.contains("instances"), "{ps}");
    let cache = client.tool_text("cache_list", json!({"kind": "all"}));
    assert!(cache.contains("entries"), "{cache}");
}

#[test]
fn bundle_inspect_returns_components() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write(
        dir.path(),
        "bundle.appspec",
        "[bundle]\nname = \"demo-bundle\"\nversion = \"1\"\n\
         [[components]]\nname = \"git\"\nspec = \"./git.appspec\"\n",
    );
    let binary = fake_appspec(dir.path());
    let mut client = start(dir.path(), &binary, "");
    let text = client.tool_text(
        "bundle_inspect",
        json!({"path": spec.display().to_string()}),
    );
    assert!(text.contains("\"kind\": \"bundle\""), "{text}");
    assert!(text.contains("\"git\""), "{text}");
}

#[test]
fn repo_read_tools_use_json_output() {
    let dir = tempfile::tempdir().unwrap();
    let binary = fake_appspec(dir.path());
    let mut client = start(dir.path(), &binary, "");

    let ls = client.tool_text("repo_ls", json!({}));
    assert!(ls.contains("foo"), "{ls}");

    let show = client.tool_text("repo_show", json!({"name": "foo:1.0-1"}));
    assert!(show.contains("\"kind\": \"sif\""), "{show}");

    let search = client.tool_text("repo_search", json!({"query": "foo"}));
    assert!(search.contains("results"), "{search}");

    let info = client.tool_text("repo_index_info", json!({}));
    assert!(info.contains("\"packages\": 1"), "{info}");
}

#[test]
fn resources_list_and_read() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        "demo.appspec",
        "[package]\nname = \"demo\"\nversion = \"1\"\n",
    );
    let binary = fake_appspec(dir.path());
    let mut client = start(dir.path(), &binary, "");

    let list = client.call("resources/list", json!({}));
    let uris: Vec<&str> = list["result"]["resources"]
        .as_array()
        .expect("resources")
        .iter()
        .filter_map(|r| r["uri"].as_str())
        .collect();
    assert!(uris.contains(&"appspec://specs"), "{uris:?}");
    assert!(uris.contains(&"appspec://repo/index"), "{uris:?}");

    let specs = client.call("resources/read", json!({"uri": "appspec://specs"}));
    let text = specs["result"]["contents"][0]["text"].as_str().unwrap();
    assert!(text.contains("demo.appspec"), "{text}");

    let repo = client.call("resources/read", json!({"uri": "appspec://repo/index"}));
    let text = repo["result"]["contents"][0]["text"].as_str().unwrap();
    assert!(text.contains("\"packages\": 1"), "{text}");
}

#[test]
fn repo_check_maps_exit_code_and_issues() {
    let dir = tempfile::tempdir().unwrap();
    let binary = failing_check_appspec(dir.path());
    let mut client = start(dir.path(), &binary, "");
    let text = client.tool_text(
        "repo_check",
        json!({"root": dir.path().display().to_string()}),
    );
    assert!(text.contains("APPSPEC_CLI"), "{text}");
    assert!(text.contains("broken blob"), "{text}");
    assert!(text.contains("\"level\": \"error\""), "{text}");
}
