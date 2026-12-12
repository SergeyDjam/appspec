# Quality Specification

## Purpose

Verifiability of the contract: tests, lint gates, documentation accuracy and
end-to-end smoke checks.

## Requirements

### Requirement: Fixture tests per capability

Every capability SHALL have fixture-based tests using a mock appspec backend
and a mock Ollama server. Real buildah/apptainer SHALL NOT be required for
unit and contract tests.

#### Scenario: Full build not needed

- **GIVEN** no `apptainer` in PATH
- **WHEN** `cargo test` runs
- **THEN** all unit and contract tests pass; only gated e2e is skipped

### Requirement: Tool contract pin

A contract test SHALL pin the set of tool names and required arguments from
`tools/list` and compare it with the declared registry.

#### Scenario: Accidental tool rename

- **GIVEN** a developer renamed `spec_validate` to `spec_check`
- **WHEN** the contract test runs
- **THEN** it fails with the expected and actual tool lists

### Requirement: Linters and build

`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo build --release` and `cargo test` SHALL pass for both crates.

#### Scenario: CI gate

- **GIVEN** a pull request
- **WHEN** CI runs
- **THEN** all four commands exit 0

### Requirement: Documentation accuracy

README and `docs/*.md` SHALL match the actual configuration keys, tools and
error codes. Stale statements from the old roadmap (0.5.x, "HTTP only",
"76 tests", "bundle-as-artifact not implemented") MUST NOT be copied.

#### Scenario: Config table check

- **GIVEN** `mcp.http_port` is defined in config
- **WHEN** documentation is reviewed/tested
- **THEN** `docs/configuration.md` lists it with the same default

### Requirement: End-to-end smoke

A smoke script SHALL exercise stdio initialize → tools/list →
spec_validate → health, plus HTTP initialize/health/401.

#### Scenario: Mock smoke

- **GIVEN** built binaries and fixture config
- **WHEN** `scripts/smoke-mcp.sh --mock` runs
- **THEN** all steps exit 0 and no external build is started
