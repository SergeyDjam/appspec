//! Background jobs (T7.2).

mod common;

use common::{slow_appspec, McpClient};
use serde_json::{json, Value};

fn config(
    dir: &std::path::Path,
    binary: &std::path::Path,
    jobs_enabled: bool,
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
         [jobs]\n\
         enabled = {jobs_enabled}\n\
         state_dir = {:?}\n",
        binary.display().to_string(),
        dir.display().to_string(),
        dir.display().to_string(),
        dir.join("jobs").display().to_string(),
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
fn background_build_returns_job_and_completes() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path());
    let binary = slow_appspec(dir.path());
    let cfg = config(dir.path(), &binary, true);
    let mut client = McpClient::start(&cfg);

    let text = client.tool_text(
        "build_run",
        json!({"spec": spec.display().to_string(), "confirm": true, "background": true}),
    );
    let job: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(job["status"], "running", "{job}");
    let id = job["job_id"].as_str().unwrap().to_string();

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut last = Value::Null;
    while std::time::Instant::now() < deadline {
        let text = client.tool_text("job_status", json!({"job_id": id}));
        last = serde_json::from_str(&text).unwrap();
        if last["status"] != "running" {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(last["status"], "completed", "{last}");
    assert_eq!(last["exit_code"], 0, "{last}");

    let res = client.call(
        "resources/read",
        json!({"uri": format!("appspec://job/{id}")}),
    );
    let state = res["result"]["contents"][0]["text"].as_str().unwrap();
    assert!(state.contains("\"status\": \"completed\""), "{state}");
}

#[test]
fn background_jobs_can_be_disabled() {
    let dir = tempfile::tempdir().unwrap();
    let spec = write_spec(dir.path());
    let binary = slow_appspec(dir.path());
    let cfg = config(dir.path(), &binary, false);
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text(
        "build_run",
        json!({"spec": spec.display().to_string(), "confirm": true, "background": true}),
    );
    assert!(text.contains("background jobs are disabled"), "{text}");
}
