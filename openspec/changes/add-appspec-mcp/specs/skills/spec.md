# Skills Specification

## Purpose

A file-based registry of skills/navyki compatible with OpenCode `SKILL.md`,
with machine-readable policy and two execution modes.

## Requirements

### Requirement: Skill file format

A skill SHALL be loaded from `<dir>/<id>/SKILL.md` with YAML frontmatter
containing `name` and `description`, and MAY have `skill.toml` with `schema`,
`version`, `kind`, `allowed_tools`, `confirm_tools`, `inputs` and
`requires_ollama_role`.

#### Scenario: Valid skill

- **GIVEN** `spec-author/SKILL.md` with `name: appspec-spec-author`
- **WHEN** the registry loads `~/.config/appspec/mcp/skills`
- **THEN** `skills/list` contains that name with a description

### Requirement: Exposure to clients

Loaded skills SHALL appear in `skills/list`, `skills/get`, resource
`appspec://skills/{id}` and (when enabled) as MCP prompts.

#### Scenario: Prompt exposure

- **GIVEN** `expose_as_prompts = true`
- **WHEN** a client calls `prompts/list`
- **THEN** the skill appears with its description and input schema

### Requirement: Policy intersection

A skill's `allowed-tools` MUST be intersected with the server policy. A
skill SHALL NOT call any tool outside that set or bypass write gates.

#### Scenario: Forbidden tool in workflow

- **GIVEN** a workflow skill with `allowed-tools: ["spec_*"]` whose step calls
  `repo_add`
- **WHEN** `skill_run` executes
- **THEN** that step is rejected with `APPSPEC_TOOL_NOT_ALLOWED`

### Requirement: Validation and limits

Duplicate names, invalid frontmatter, a file larger than `max_skill_bytes`
and symlinks escaping the skill directory SHALL be rejected.

#### Scenario: Duplicate skill name

- **GIVEN** two directories declaring `name: appspec-spec-author`
- **WHEN** the registry loads
- **THEN** startup or reload fails with both paths in the error

### Requirement: Prompt mode (v1)

With `allow_workflow_skills = false`, `skill_run` SHALL return the skill's
instruction and context for the client agent and MUST NOT mutate files.

#### Scenario: Prompt-mode run

- **GIVEN** a valid prompt skill and `inputs = {url = "..."}`
- **WHEN** `skill_run` is called
- **THEN** a rendered instruction is returned and no tool was executed by
  the server

### Requirement: Workflow mode (v2)

With `allow_workflow_skills = true`, a workflow SHALL execute its DAG of
`call`/`prompt`/`assert`/`confirm` steps through the shared tool dispatcher
under the same policy.

#### Scenario: Two-step workflow

- **GIVEN** a workflow `spec_validate → spec_render(dry_run=true)`
- **WHEN** `skill_run` executes
- **THEN** both tools are called once and the result contains their outputs
