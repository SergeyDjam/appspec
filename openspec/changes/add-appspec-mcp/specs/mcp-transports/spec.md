# MCP Transports Specification

## Purpose

Defines how `appspec-mcp` starts and which transports it exposes to an MCP
client: stdio by default, optional Streamable HTTP.

## Requirements

### Requirement: Default stdio transport

The server SHALL start with `transports = ["stdio"]` and communicate over
stdin/stdout. stdout MUST contain only JSON-RPC messages; diagnostics go to
stderr.

#### Scenario: Default startup

- **GIVEN** a configuration without an explicit `transports` key
- **WHEN** the server process starts
- **THEN** an MCP client can complete `initialize` over stdio
- **AND** no TCP port is opened

### Requirement: Optional HTTP transport

The server SHALL open `POST /mcp` when `"http"` is present in `transports`,
answering JSON-RPC 2.0 with `application/json` or `text/event-stream`.

#### Scenario: Both transports

- **GIVEN** `transports = ["stdio", "http"]`, `http_port = 8300`
- **WHEN** the server starts and a client sends `initialize` to `POST /mcp`
- **THEN** the response contains `protocolVersion` and `tools`, `resources`,
  `prompts` capabilities

### Requirement: Health endpoint

`GET /health` SHALL return a JSON object without authentication. `GET /`
SHALL return 404.

#### Scenario: Health probe

- **GIVEN** HTTP transport enabled
- **WHEN** `GET /health` is requested
- **THEN** the body is `{"status":"ok","name":"appspec-mcp","version":"…"}`

### Requirement: Configuration read once

The configuration SHALL be loaded once at startup. `--version` and `--help`
SHALL work without a configuration file.

#### Scenario: No config needed for version

- **GIVEN** no config file exists
- **WHEN** `appspec-mcp --version` runs
- **THEN** the version is printed and the exit code is 0

### Requirement: No transport configured

An empty `transports` list SHALL terminate startup with
`no transport configured`.

#### Scenario: Empty transports

- **GIVEN** `transports = []`
- **WHEN** the server starts
- **THEN** startup fails with a clear error and a non-zero exit code
