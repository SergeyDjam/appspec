# Design — appspec-mcp

## Architecture

```
MCP client (OpenCode / Claude / IDE)
        │  MCP: stdio | Streamable HTTP POST /mcp
        ▼
┌───────────────────────────────────────────────────────────────┐
│ appspec-mcp                                                   │
│  config.rs    Config, discovery, validation, sanitization     │
│  transport.rs stdio + axum (Bearer, /health, CORS)            │
│  server.rs    rmcp Server: tools / resources / prompts        │
│  tools.rs     declarative tool registry + JSON Schema         │
│  backend.rs   trait AppspecBackend {CliBackend, MockBackend}  │
│  policy.rs    enable_write, confirm, roots, allowlist, audit  │
│  skills.rs    SKILL.md loader, registry, two execution kinds  │
│  ollama.rs    /api/tags, /api/generate, /api/chat             │
│  agent.rs     tool loop, state, approval, cancellation        │
│  jobs.rs      long-running builds, appspec://job/{id}         │
└───────────────────────────────────────────────────────────────┘
        │  appspec binary (buildah/podman/docker, apptainer,
        │  ipfs, oras — all spawned by appspec itself)
        ▼
   .appspec / SIF / bundle / appspec repo
```

`appspec` remains the single executor. No build, signing or repo logic is
duplicated in the MCP crate.

## ADRs

### ADR-001 — Backend: CLI adapter first, library later

`appspec` is a binary-only crate (`[[bin]]`, `src/main.rs` declares all
modules). Two options were considered:

- **Chosen:** `CliBackend` spawns `appspec` with typed arguments and consumes
  `--json` stdout + exit codes. It needs no changes to appspec internals and
  keeps version coupling explicit (`appspec --version` in health).
- **Implemented (read-only):** `appspec/src/lib.rs` exposes
  `parse_spec_text`, `load_spec_from_text`, `load_spec`, cache helpers and the
  `spec`/`bundle`/`repo` modules. With `[appspec].backend = "lib"` the MCP
  `spec_parse`/`spec_validate` use this typed API for `[package]` specs
  (exact `load_spec` parity); bundles still use the MCP parser and all write
  operations still use the CLI adapter. Moving writes to the library is a
  separate follow-up (7.1c).

`AppspecBackend` is the seam: swapping it does not change tool contracts.

### ADR-002 — One config, layered, no duplication

All tunables live in `appspec-mcp.toml`; `repo-server.toml` and `repos.toml`
are referenced and loaded via appspec's own discovery. Precedence:
CLI > `APPSPEC_MCP__` env > TOML > defaults. Unknown keys and wrong types
fail at startup. Only protocol constants (`/mcp`, `/health`, `schema = 1`)
remain in code.

### ADR-003 — Streamable HTTP via rmcp + axum

appspec's `repo/http.rs` is synchronous HTTP/1.1 without SSE, keep-alive or
JSON-RPC. It cannot serve MCP Streamable HTTP. Use `rmcp` 3 with
`transport-streamable-http-server[-session]` and `axum` 0.8, mirroring
`abf-mcp`. Binding defaults to loopback; TLS is terminated by a reverse
proxy (v1).

### ADR-004 — Skills are files with two execution kinds

`SKILL.md` with YAML frontmatter (`name`, `description`, `allowed-tools`)
is compatible with OpenCode skills and keeps new scenarios out of releases.
Optional `skill.toml` carries machine-readable policy. Two kinds:
`prompt` (server returns instruction + context; client agent executes) in v1
and `workflow` (deterministic DAG through the shared tool dispatcher) behind
`allow_workflow_skills` in v2.

### ADR-005 — Ollama has roles, not privileges

`planner`/`explainer`/`coder` are advisors using `/api/generate` (JSON where
needed). The `agent` role is the only one using `/api/chat` with tools and is
opt-in. A model can never change policy; logs and specs are untrusted input
wrapped in explicit delimiters.

### ADR-006 — Policy is centralized

Every tool call — from MCP client, skill workflow or agent loop — goes through
one `Policy::authorize(tool, args, origin)` gate: write gate, confirm gate,
path sandbox, tool allowlist, audit. There is no second, weaker path.

### ADR-007 — Errors are structured

`anyhow` errors from appspec are mapped to stable codes (`APPSPEC_CLI`,
`APPSPEC_TIMEOUT`, `APPSPEC_CONFIRM_REQUIRED`, …) plus `reason`, `exit_code`
and (when available) `stdout`/`stderr` excerpts with secrets redacted.
Exit codes matter: 2 for bundle validation and `repo check`, 1 for generic
errors, 0/1 for `token check`. `repo_add` reports `added` vs `no-op`.

## Tool registry

Tools are declared once (name, description, JSON Schema from `schemars`,
annotations `readOnlyHint`/`destructiveHint`/`idempotentHint`, gate class).
The same registry drives `tools/list`, the agent's `tools` array for
`/api/chat`, skill validation and contract tests. This prevents schema drift
between the three consumers.

## Request flow

1. Transport decodes JSON-RPC and resolves the session.
2. Server looks up the tool, validates arguments against its schema.
3. `Policy::authorize` decides allow / deny / `awaiting_confirmation`.
4. `AppspecBackend::call` spawns appspec with a timeout and captures output.
5. Adapter maps exit code + stdout/stderr to the tool's structured result.
6. Audit records origin, tool, redacted args, result hash and duration.
7. Long operations return `job_id` immediately and continue in `jobs.rs`.

## Policy decisions

- `enable_write = false` (default) → all write tools return
  `APPSPEC_WRITE_DISABLED`.
- Destructive tools require `confirm = true` → `APPSPEC_CONFIRM_REQUIRED`.
- Paths canonicalized and checked against `allowed_roots`; `..` and escaping
  symlinks → `APPSPEC_PATH_NOT_ALLOWED`.
- `command_allowlist = ["appspec"]` — no generic shell.
- Agent adds `allow_write` and `allowed_tools` on top, never widening the
  server policy. Write steps inside an agent run pause for `agent_approve`.

## Ollama integration

- `GET /api/tags` at startup when `verify_on_start=true`; failure is reflected
  in health, not fatal.
- Advisors: `POST /api/generate` with `format="json"` for planner/explainer.
- Agent: `POST /api/chat` with tool schemas; loop guards from flipper-mcp
  (max rounds, timeout, repeated `(name,args)` detection, malformed-call
  retry, empty-final retry) plus audit and `awaiting_confirmation`.

## Testing strategy

- `MockAppspecBackend` with golden outputs from `appspec-specs/` and the
  existing integration fixtures; no real buildah/apptainer needed for unit
  and contract tests.
- Mock Ollama via wiremock (tags/generate/chat/tool_calls/malformed/timeout).
- Fixture config files for discovery, precedence and validation failures.
- Contract test pins `tools/list` names and required arguments.
- Gated e2e: real stdio handshake and HTTP smoke; full build disabled unless
  `APPSPEC_MCP_E2E=1` (mirrors `smoke-e2e.sh --full`).

## Rollout

- T0–T1: read-only surface and contract green.
- T2–T3: Ollama advisors, then gated write tools.
- T4: skill registry.
- T5: agent mode (opt-in).
- T6: HTTP, docs, CI, OpenCode skill.
- T7: optional `appspec-core`/`LibBackend`, MCP Tasks, observability.

See `tasks.md` for the executable checklist.
