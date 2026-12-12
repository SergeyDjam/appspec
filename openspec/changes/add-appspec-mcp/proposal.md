# Add appspec-mcp (ТЗ)

## Why

`appspec` already provides a rich Rust CLI for building SIF images, bundles
and a signed repository, but it is not addressable by AI agents: it has no
MCP interface, no typed tool schemas, no policy layer and no way for a model
to plan or explain a build. The session archive (`ses_da7cbb673…`,
`ses_da7f8ea88…`, `ses_dcdc3a42…`) shows that:

- configuration must be external (the OpenCode profile with MCP/models/
  providers was broken by a home-directory migration);
- adjacent projects (`abf-mcp`, `flipper-mcp`) already validated the pattern
  of a Rust MCP server with Ollama, write gates and HTTP transport;
- appspec itself has no MCP/skill/agent/Ollama semantics — this is a new
  external layer, not a refactor of the build engine.

## Goals

1. Expose appspec capabilities as typed MCP tools/resources/prompts with
   stable JSON Schema and machine-readable results.
2. Move every tunable (transports, ports, models, timeouts, paths, policies,
   skill directories, agent limits) into one TOML config with strict
   validation and a secret-free `appspec_config_check`.
3. Support stdio (default) and Streamable HTTP (`POST /mcp` + `GET /health`).
4. Integrate Ollama by role (`planner`, `explainer`, `coder`, `agent`) while
   keeping the server fully functional without a model.
5. Provide a file-based skill registry compatible with OpenCode `SKILL.md`,
   in two forms: prompt skills (v1) and workflow skills (v2).
6. Plan and implement an opt-in server-side agent mode with tool calling,
   bounded loops, approval gates and audit.
7. Make write/destructive operations gated and path-sandboxed by default.

## Non-goals

- Replacing or forking the appspec CLI/build engine.
- Duplicating `repo-server.toml` / `repos.toml` or reimplementing repo E1–E10.
- Exposing a generic shell or arbitrary `Command` to a model.
- TLS termination in v1 (reverse proxy, same policy as `appspec repo`).
- Auto-publishing, auto-building or auto-installing without `confirm`.

## What changes

**[Workspace crate]** `appspec/mcp/` with `rmcp`, `axum`, `tokio`, `serde`, `toml`,
`schemars`, `reqwest` and mockable backends. No changes to appspec build logic.

**[Backend abstraction]** `AppspecBackend` trait: `CliBackend` in v1
(spawns the `appspec` binary, parses `--json` and exit codes), optional
`LibBackend` in v2 after extracting `appspec-core`.

**[Configuration]** `appspec-mcp.toml` discovered from CLI/env/XDG/`/etc`;
priority CLI > env > TOML > defaults; no secret values in responses.

**[Tools]** ~45 tools across diagnostics, specs, build/bundle/run, repo,
install, Ollama, skills and agent — see `docs/tools.md` (to be written) and
section 2.4 of the plan.

**[Skills]** `SKILL.md` (OpenCode-compatible frontmatter) + optional
`skill.toml` policy; registry exposed as `skills/list|get|run`, resources
`appspec://skills[/{id}]` and MCP prompts.

**[Agent]** `/api/chat` + tools loop, `agent_run/status/approve/cancel`,
state in `state_dir`, resource `appspec://agent/{id}`, audit JSONL.

**[appspec CLI additions]** optional `--json` for `repo check`,
`bundle check/lock`, fix ignored `bundle ls --json`, expose
`validate::Issue` as JSON. No semantic changes to builds.

## Impact

- New files: `appspec-mcp/` crate, `openspec/`, docs, example config/skills.
- Modified files in appspec: only new `--json` flags and their tests.
- Breaking changes: none for existing CLI users; MCP is additive.
- New runtime deps: `tokio`, `axum`, `rmcp`, `reqwest`, `schemars`, `thiserror`.

## Acceptance criteria

- AC-1: `cargo build --release`, `cargo test`, `cargo clippy --all-targets --
  -D warnings` green for both crates.
- AC-2: stdio `initialize` + `tools/list` exposes all tools with valid schemas.
- AC-3: config precedence CLI > env > TOML > defaults proven by test; bad
  keys/types fail fast with the config path.
- AC-4: `appspec_config_check` contains no secret values.
- AC-5: HTTP `POST /mcp` works, `/health` is public, `/` is 404, bad Bearer → 401.
- AC-6: server works with Ollama disabled; `OLLAMA_DISABLED`/`OLLAMA_ERROR` distinguish cases.
- AC-7: write tools blocked by `enable_write=false`; destructive need `confirm`.
- AC-8: paths outside `allowed_roots` (incl. `..`/symlinks) rejected.
- AC-9: skills visible in list/get/resource/prompt; duplicates rejected; no
  skill can call a tool outside its `allowed-tools`.
- AC-10: agent with mock-Ollama performs ≥2 rounds, stops on limits, requires
  `agent_approve` for writes, supports `agent_cancel` and persisted state.
- AC-11: prompt-injection text in logs/specs cannot change policy; audit masks secrets.
- AC-12: OpenCode connects via `mcp.servers` (local and remote) and sees the skill.

## Open decisions

1. Backend: CLI adapter first vs. immediate `appspec-core` extraction —
   recommended CLI first behind the trait.
2. Skill execution: client-side prompts in v1 vs. server-side workflow DAG in v2.
3. HTTP auth scope: authorize all MCP calls vs. read-only public — recommended
   authorize all when a token is configured.
4. TLS: reverse proxy vs. built-in rustls — recommended reverse proxy in v1.
5. Agent default: disabled with write disabled — recommended.

Full plan: `/config/legacy/home/.opencode/plan/appspec-mcp-plan.md`.
