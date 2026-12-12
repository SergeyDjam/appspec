# HTTP Transport Specification

## Purpose

Secure Streamable HTTP endpoint for remote MCP clients: `POST /mcp`,
diagnostic `/health`, no web UI, Bearer authentication.

## Requirements

### Requirement: Endpoint and methods

`POST /mcp` SHALL accept JSON-RPC 2.0 methods `initialize`, `tools/list`,
`tools/call`, `resources/list`, `resources/read`, `prompts/list` and
`prompts/get`.

#### Scenario: Remote initialize

- **GIVEN** HTTP transport enabled on port 8300
- **WHEN** a client POSTs `initialize` with `Accept: application/json,
  text/event-stream`
- **THEN** a valid JSON-RPC response with capabilities is returned

### Requirement: Response format

The response SHALL be `application/json` or `text/event-stream` according to
the client's `Accept` header.

#### Scenario: SSE client

- **GIVEN** `Accept: text/event-stream`
- **WHEN** `tools/list` is requested
- **THEN** the body uses SSE `data:` frames

### Requirement: Bearer authentication

When `bearer_token` is configured, every MCP request SHALL require
`Authorization: Bearer <token>`; missing or invalid tokens SHALL yield 401.
`/health` remains public.

#### Scenario: Bad token

- **GIVEN** `bearer_token = {source="env", value="APPSPEC_MCP_TOKEN"}`
- **WHEN** `POST /mcp` is sent without the header
- **THEN** the server returns HTTP 401

### Requirement: Loopback default

`http_host` SHALL default to `127.0.0.1`. A non-loopback bind without a
Bearer token SHALL emit a warning at startup.

#### Scenario: Public bind without token

- **GIVEN** `http_host = "0.0.0.0"` and no `bearer_token`
- **WHEN** the server starts
- **THEN** a security warning is logged

### Requirement: No web interface

`GET /` SHALL return 404. Only `/health` is available over GET.

#### Scenario: Root request

- **GIVEN** HTTP transport enabled
- **WHEN** `GET /` is requested
- **THEN** the status is 404
