//! Agent mode (T5): tool loop, limits, approval, audit.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use common::{calls, fake_appspec, recording_appspec, McpClient, MockOllama};
use serde_json::{json, Value};

fn config(
    dir: &std::path::Path,
    binary: &std::path::Path,
    enable_write: bool,
    agent_extra: &str,
    ollama_url: &str,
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
         [ollama]\n\
         enabled = true\n\
         url = {:?}\n\
         verify_on_start = false\n\
         models = {{ planner = \"p1\", explainer = \"e1\", coder = \"c1\" }}\n\
         [agent]\n\
         enabled = true\n\
         model = \"agent1\"\n\
         state_dir = {:?}\n\
         audit_file = {:?}\n\
         {agent_extra}\n",
        binary.display().to_string(),
        dir.display().to_string(),
        dir.display().to_string(),
        ollama_url,
        dir.join("state").display().to_string(),
        dir.join("audit.jsonl").display().to_string(),
    );
    std::fs::write(&cfg, body).unwrap();
    cfg
}

fn write_spec(dir: &std::path::Path) -> std::path::PathBuf {
    let path = dir.join("demo.appspec");
    std::fs::write(&path, "[package]\nname = \"demo\"\nversion = \"1\"\n").unwrap();
    path
}

#[test]
fn agent_disabled_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let binary = fake_appspec(dir.path());
    let cfg = dir.path().join("mcp.toml");
    std::fs::write(
        &cfg,
        format!(
            "schema = 1\n[mcp]\ntransports=[\"stdio\"]\n[appspec]\nbinary={:?}\n\
             [ollama]\nenabled=true\nurl=\"http://127.0.0.1:1\"\n\
             models={{planner=\"p\",explainer=\"e\",coder=\"c\"}}\n",
            binary.display().to_string()
        ),
    )
    .unwrap();
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text("agent_run", json!({"goal": "build demo"}));
    assert!(text.contains("AGENT_DISABLED"), "{text}");
}

#[test]
fn agent_read_tool_loop_completes() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path());
    let binary = fake_appspec(dir.path());
    let counter = Arc::new(AtomicUsize::new(0));
    let spec_path = spec.display().to_string();
    let mock = MockOllama::start(2, move |_req| {
        let n = counter.fetch_add(1, Ordering::SeqCst);
        if n == 0 {
            format!(
                r#"{{"message":{{"role":"assistant","content":"","tool_calls":[{{"function":{{"name":"spec_get","arguments":{{"path":{:?}}}}}}}]}}}}"#,
                spec_path
            )
        } else {
            r#"{"message":{"role":"assistant","content":"done: spec is readable"}}"#.to_string()
        }
    });
    let cfg = config(dir.path(), &binary, false, "", &mock.url);
    let mut client = McpClient::start(&cfg);

    let text = client.tool_text("agent_run", json!({"goal": "inspect demo"}));
    assert!(text.contains("\"status\": \"completed\""), "{text}");
    assert!(text.contains("done: spec is readable"), "{text}");

    let run: Value = serde_json::from_str(&text).unwrap();
    let id = run["id"].as_str().unwrap();
    let res = client.call(
        "resources/read",
        json!({"uri": format!("appspec://agent/{id}")}),
    );
    let state = res["result"]["contents"][0]["text"].as_str().unwrap();
    assert!(state.contains("done: spec is readable"), "{state}");
}

#[test]
fn agent_write_is_denied_without_allow_write() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path());
    let binary = recording_appspec(dir.path());
    let counter = Arc::new(AtomicUsize::new(0));
    let spec_path = spec.display().to_string();
    let mock = MockOllama::start(2, move |_req| {
        let n = counter.fetch_add(1, Ordering::SeqCst);
        if n == 0 {
            format!(
                r#"{{"message":{{"role":"assistant","content":"","tool_calls":[{{"function":{{"name":"build_run","arguments":{{"spec":{:?},"confirm":true}}}}}}]}}}}"#,
                spec_path
            )
        } else {
            r#"{"message":{"role":"assistant","content":"could not build"}}"#.to_string()
        }
    });
    let cfg = config(
        dir.path(),
        &binary,
        true,
        "allow_write = false\nallowed_tools = [\"appspec_health\", \"spec_*\", \"build_run\"]",
        &mock.url,
    );
    let mut client = McpClient::start(&cfg);

    let text = client.tool_text("agent_run", json!({"goal": "build demo"}));
    assert!(text.contains("\"status\": \"completed\""), "{text}");
    assert!(calls(dir.path()).is_empty(), "{:?}", calls(dir.path()));
}

#[test]
fn agent_write_pauses_for_approval() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path());
    let binary = recording_appspec(dir.path());
    let counter = Arc::new(AtomicUsize::new(0));
    let spec_path = spec.display().to_string();
    let mock = MockOllama::start(2, move |_req| {
        let n = counter.fetch_add(1, Ordering::SeqCst);
        if n == 0 {
            format!(
                r#"{{"message":{{"role":"assistant","content":"","tool_calls":[{{"function":{{"name":"build_run","arguments":{{"spec":{:?},"confirm":true}}}}}}]}}}}"#,
                spec_path
            )
        } else {
            r#"{"message":{"role":"assistant","content":"build approved and done"}}"#.to_string()
        }
    });
    let cfg = config(
        dir.path(),
        &binary,
        true,
        "allow_write = true\nallowed_tools = [\"appspec_health\", \"spec_*\", \"build_run\"]",
        &mock.url,
    );
    let mut client = McpClient::start(&cfg);

    let text = client.tool_text("agent_run", json!({"goal": "build demo"}));
    assert!(
        text.contains("\"status\": \"awaiting_confirmation\""),
        "{text}"
    );
    let run: Value = serde_json::from_str(&text).unwrap();
    let id = run["id"].as_str().unwrap();
    let action = run["pending"]["action_id"].as_str().unwrap();

    let approved = client.tool_text(
        "agent_approve",
        json!({"agent_id": id, "action_id": action, "confirm": true}),
    );
    assert!(approved.contains("\"status\": \"completed\""), "{approved}");
    assert!(
        calls(dir.path()).iter().any(|l| l.starts_with("build")),
        "{:?}",
        calls(dir.path())
    );

    let audit = std::fs::read_to_string(dir.path().join("audit.jsonl")).unwrap_or_default();
    assert!(audit.contains("build_run"), "{audit}");
}

#[test]
fn agent_repeat_limit_stops_the_loop() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path());
    let binary = fake_appspec(dir.path());
    let spec_path = spec.display().to_string();
    let mock = MockOllama::start(2, move |_req| {
        format!(
            r#"{{"message":{{"role":"assistant","content":"","tool_calls":[{{"function":{{"name":"spec_get","arguments":{{"path":{:?}}}}}}}]}}}}"#,
            spec_path
        )
    });
    let cfg = config(dir.path(), &binary, false, "repeat_limit = 1", &mock.url);
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text("agent_run", json!({"goal": "loop"}));
    assert!(text.contains("\"status\": \"limit\""), "{text}");
    assert!(text.contains("repeated tool call"), "{text}");
}

#[test]
fn agent_cancel_marks_run_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let binary = fake_appspec(dir.path());
    // Create a state file directly, then cancel it.
    let state_dir = dir.path().join("state");
    std::fs::create_dir_all(&state_dir).unwrap();
    let run = json!({
        "id": "agent-test",
        "goal": "x",
        "model": "m",
        "status": "running",
        "rounds": 0,
        "created": 0,
        "updated": 0,
        "messages": [],
        "events": []
    });
    std::fs::write(
        state_dir.join("agent-test.json"),
        serde_json::to_string_pretty(&run).unwrap(),
    )
    .unwrap();
    let cfg = config(dir.path(), &binary, false, "", "http://127.0.0.1:1");
    // Ollama is irrelevant for cancel, but config requires a URL.
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text("agent_cancel", json!({"agent_id": "agent-test"}));
    assert!(text.contains("\"status\": \"cancelled\""), "{text}");
}
