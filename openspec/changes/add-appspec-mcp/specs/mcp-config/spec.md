# MCP Configuration Specification

## Purpose

Defines the single TOML configuration, its discovery order, value precedence,
validation rules and secret handling.

## Requirements

### Requirement: Configuration discovery

The server SHALL search for the config in order: `--config` /
positional path, `APPSPEC_MCP_CONFIG`, `$XDG_CONFIG_HOME/appspec/mcp.toml`,
`/etc/appspec/mcp.toml`, built-in defaults.

#### Scenario: Missing config

- **GIVEN** no config file at any discovery path
- **WHEN** the server starts
- **THEN** built-in defaults are used and a warning is written to stderr

### Requirement: Value precedence

Values SHALL resolve in order CLI > `APPSPEC_MCP__` environment variables
(`__` denotes nesting) > TOML > defaults.

#### Scenario: Override chain

- **GIVEN** TOML sets `http_port = 8300`, env sets
  `APPSPEC_MCP__MCP__HTTP_PORT=8400`, CLI passes `--http-port 8500`
- **WHEN** `appspec_config_check` is called
- **THEN** `mcp.http_port` is `8500`

### Requirement: Strict validation

`schema` MUST equal 1. Unknown keys, wrong types, unsupported transport
names and out-of-range limits SHALL fail startup with the config path in the
error message.

#### Scenario: Bad schema

- **GIVEN** `schema = 2`
- **WHEN** the server starts
- **THEN** startup fails with `unsupported schema 2`

### Requirement: All tunables external

Every timeout, port, path, model name, role, policy limit, skill directory
and agent limit SHALL be configurable. Only MCP protocol constants
(`/mcp`, `/health`, `schema = 1`) MAY remain in code.

#### Scenario: No hardcoded model

- **GIVEN** `[ollama].models.agent = "qwen2.5:7b"`
- **WHEN** the config is loaded
- **THEN** the agent uses exactly that model and no model string is required
  in code

### Requirement: Secret-free introspection

`appspec_config_check` SHALL NOT return secret values; it MUST return only
`{ source, configured }` for tokens and keys.

#### Scenario: Bearer token hidden

- **GIVEN** `bearer_token = { source = "env", value = "APPSPEC_MCP_TOKEN" }`
- **WHEN** `appspec_config_check` is called
- **THEN** the response contains `configured: true` and never the token value

### Requirement: Reuse appspec repo configs

The MCP config SHALL reference, not duplicate, `repo-server.toml` and
`repos.toml`; resolution MUST use appspec's own discovery rules.

#### Scenario: Profile resolution follows appspec

- **GIVEN** `default_profile = "corp"` and `repos.toml` defines `corp`
- **WHEN** `repo_ls` is called without `--from`
- **THEN** the `corp` source is resolved by the same code path as
  `appspec repo ls --profile corp`
