# Project context — appspec

## What this project is

`appspec` is a Rust CLI (v0.6.43, edition 2021, MSRV 1.74) that reads a
declarative `*.appspec` TOML file and:

1. expands RPM-style macros (`%{name}`, `%{?name}`, `%{name:default}`, `%%`);
2. renders a Dockerfile and a shell launcher with `minijinja`;
3. builds an image with `buildah` / `podman` / `docker` and packs it into an
   Apptainer SIF;
4. composes **bundles** (base SIF + autonomous components + extensions) with
   deterministic `bundle.lock.toml` and `manifest.json`;
5. maintains a content-addressed **repository** (`appspec repo`) with
   `index.json`, `meta.json`, blobs, ed25519+JCS signatures, an HTTP
   server/client, IPFS/IPNS pin/publish and OCI export/import;
6. installs/uninstalls SIFs and launchers with `.desktop` entries and icons.

## Repository layout

- `appspec/` — the Rust crate: `src/main.rs` (CLI) and `src/lib.rs`
  (library façade used by `appspec-mcp`). The library exposes
  `parse_spec_text`, `load_spec_from_text`, `load_spec`, cache helpers and
  the `spec`/`bundle`/`repo` modules.
- `appspec/mcp/` — `appspec-mcp` workspace member (MCP server, config,
  Ollama, skills, agent).
- `appspec/src/site/` — `appspec-site` generator (merged from standalone
  project); `appspec site` subcommand.
- `appspec/assets/`, `appspec/templates/site/`, `appspec/i18n/` — site
  assets, templates and translations.
- `appspec/openspec/` — OpenSpec contracts for the MCP and storefront changes.
- `appspec-specs/` — real specs used as fixtures (37+ files, `icons/`).
- `README.md`, `sessions.csv`, `SUMMARY_AND_ROADMAP.md` — session archive.
  NB: the roadmap is an archived 18.11 snapshot (0.5.x); use the source and
  `CHANGELOG.md` for current behavior.

## Technical constraints for the MCP change

- The MCP server is a **new Rust crate**. The CLI adapter is the default;
  `[appspec].backend = "lib"` switches `spec_parse`/`spec_validate` to the
  typed `appspec` library, while write operations still use the CLI.
- appspec has no async runtime, no MCP SDK, no HTTP client crate; its
  `src/repo/http.rs` is a synchronous HTTP/1.1 helper (no chunked/keep-alive,
  `https://` rejected in v1). MCP HTTP transport therefore uses `rmcp` +
  `axum` + `tokio`.
- `appspec repo` configs (`repo-server.toml`, `repos.toml`) live outside the
  repository root and are reused, never duplicated by the MCP config.
- External binaries are substituted through env: `APPSPEC_ENGINE`,
  `APPSPEC_APPTAINER`, `APPSPEC_IPFS`, `APPSPEC_ORAS`, plus XDG paths.
- Tests mock external binaries via `PATH` and env locks; integration tests
  include internal modules with `#[path = "../src/repo/mod.rs"]` and a stub
  `log()`. Adding `src/lib.rs` must preserve this pattern (ADR-001).

## Conventions

- Tool names use the `appspec_` prefix and carry JSON Schema + hints.
- Error codes use the `APPSPEC_*`, `OLLAMA_*`, `SKILL_*`, `AGENT_*` families.
- All requirements in `openspec/` are observable; library names, private
  module layout and algorithms belong in `design.md`.
