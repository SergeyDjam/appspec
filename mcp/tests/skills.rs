//! Skills registry (T4).

mod common;

use common::{fake_appspec, McpClient};
use serde_json::json;

fn make_skill(dir: &std::path::Path, id: &str, frontmatter: &str, body: &str) {
    let d = dir.join(id);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        d.join("SKILL.md"),
        format!("---\n{frontmatter}\n---\n{body}\n"),
    )
    .unwrap();
}

fn config(
    dir: &std::path::Path,
    skills_dirs: &[std::path::PathBuf],
    extra: &str,
) -> std::path::PathBuf {
    let binary = fake_appspec(dir);
    let dirs = skills_dirs
        .iter()
        .map(|p| format!("{:?}", p.display().to_string()))
        .collect::<Vec<_>>()
        .join(", ");
    let cfg = dir.join("mcp.toml");
    let body = format!(
        "schema = 1\n\
         [mcp]\n\
         transports = [\"stdio\"]\n\
         [appspec]\n\
         binary = {:?}\n\
         allowed_roots = [{:?}]\n\
         [skills]\n\
         dirs = [{dirs}]\n\
         {extra}\n",
        binary.display().to_string(),
        dir.display().to_string(),
    );
    std::fs::write(&cfg, body).unwrap();
    cfg
}

#[test]
fn skill_list_get_and_run_prompt_mode() {
    let dir = tempfile::tempdir().unwrap();
    let skills = dir.path().join("skills");
    make_skill(
        &skills,
        "spec-author",
        "name: appspec-spec-author\ndescription: create specs\nallowed-tools: spec_*, build_plan",
        "# Spec author\nCreate a spec for {{url}}. Use spec_validate.",
    );
    let cfg = config(dir.path(), &[skills], "");
    let mut client = McpClient::start(&cfg);

    let list = client.tool_text("skill_list", json!({}));
    assert!(list.contains("spec-author"), "{list}");
    assert!(list.contains("appspec-spec-author"), "{list}");

    let got = client.tool_text("skill_get", json!({"id": "spec-author"}));
    assert!(got.contains("Create a spec"), "{got}");
    assert!(got.contains("spec_*"), "{got}");

    let run = client.tool_text(
        "skill_run",
        json!({"id": "spec-author", "inputs": {"url": "https://example.org/a.AppImage"}}),
    );
    assert!(run.contains("https://example.org/a.AppImage"), "{run}");
    assert!(run.contains("\"kind\": \"prompt\""), "{run}");
}

#[test]
fn skill_is_exposed_as_mcp_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let skills = dir.path().join("skills");
    make_skill(
        &skills,
        "spec-author",
        "name: appspec-spec-author\ndescription: create specs\nallowed-tools: spec_*",
        "Create a spec for {{url}}.",
    );
    let cfg = config(dir.path(), &[skills], "");
    let mut client = McpClient::start(&cfg);

    let prompts = client.call("prompts/list", json!({}));
    let names: Vec<&str> = prompts["result"]["prompts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["name"].as_str())
        .collect();
    assert!(names.contains(&"skill-spec-author"), "{names:?}");

    let got = client.call(
        "prompts/get",
        json!({
            "name": "skill-spec-author",
            "arguments": {"url": "https://example.org/x.AppImage"}
        }),
    );
    let text = got["result"]["messages"][0]["content"]["text"]
        .as_str()
        .unwrap();
    assert!(text.contains("https://example.org/x.AppImage"), "{text}");
}

#[test]
fn workflow_skill_executes_read_only_steps() {
    let dir = tempfile::tempdir().unwrap();
    let spec = dir.path().join("demo.appspec");
    std::fs::write(&spec, "[package]\nname = \"demo\"\nversion = \"1\"\n").unwrap();

    let skills = dir.path().join("skills");
    let flow = skills.join("flow");
    std::fs::create_dir_all(&flow).unwrap();
    std::fs::write(
        flow.join("SKILL.md"),
        "---\nname: flow\ndescription: validate and render\nkind: workflow\n---\n# flow\n",
    )
    .unwrap();
    std::fs::write(
        flow.join("skill.toml"),
        "schema = 1\nkind = \"workflow\"\n\
         allowed_tools = [\"spec_validate\", \"spec_render\"]\nmax_steps = 5\n\
         [[steps]]\ntool = \"spec_validate\"\nargs = { path = \"{{path}}\" }\n\
         [[steps]]\ntool = \"spec_render\"\nargs = { path = \"{{path}}\", dry_run = true }\n",
    )
    .unwrap();

    let cfg = config(dir.path(), &[skills], "allow_workflow_skills = true");
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text(
        "skill_run",
        json!({"id": "flow", "inputs": {"path": spec.display().to_string()}}),
    );
    assert!(text.contains("\"kind\": \"workflow\""), "{text}");
    assert!(text.contains("\"ok\": true"), "{text}");
    assert!(text.contains("spec_validate"), "{text}");
    assert!(text.contains("spec_render"), "{text}");
}

#[test]
fn duplicate_skill_ids_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    make_skill(&a, "dup", "name: dup\ndescription: a", "body");
    make_skill(&b, "dup", "name: dup\ndescription: b", "body");
    let cfg = config(dir.path(), &[a, b], "");
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text("skill_list", json!({}));
    assert!(text.contains("SKILL_INVALID"), "{text}");
    assert!(text.contains("duplicate"), "{text}");
}

#[test]
fn workflow_skill_is_rejected_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let skills = dir.path().join("skills");
    make_skill(
        &skills,
        "flow",
        "name: flow\ndescription: a workflow\nkind: workflow",
        "steps",
    );
    let cfg = config(dir.path(), &[skills], "");
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text("skill_list", json!({}));
    assert!(text.contains("SKILL_INVALID"), "{text}");
    assert!(text.contains("workflow"), "{text}");
}

#[test]
fn oversized_skill_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let skills = dir.path().join("skills");
    make_skill(
        &skills,
        "big",
        "name: big\ndescription: big",
        &"x".repeat(500),
    );
    let cfg = config(dir.path(), &[skills], "max_skill_bytes = 100");
    let mut client = McpClient::start(&cfg);
    let text = client.tool_text("skill_list", json!({}));
    assert!(text.contains("SKILL_INVALID"), "{text}");
    assert!(text.contains("max_skill_bytes"), "{text}");
}
