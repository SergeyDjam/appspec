# Build Tools Specification

## Purpose

Planning and execution of builds, bundles, launches, instances and cache —
with explicit read/write/destructive gates.

## Requirements

### Requirement: Build plan is side-effect free

`build_plan` SHALL report engine, image, target SIF, mtimes and the reason a
rebuild is needed, and MUST NOT spawn any process.

#### Scenario: Stale SIF

- **GIVEN** `foo.sif` older than `foo.appspec`
- **WHEN** `build_plan(spec="./foo.appspec")` is called
- **THEN** the result contains `needs_rebuild: true` with reason `spec newer`

### Requirement: Write gate

`build_run`, `bundle_build`, `run_start`, `install_apply` SHALL require
`enable_write = true` and `confirm = true`; otherwise they return
`APPSPEC_WRITE_DISABLED` or `APPSPEC_CONFIRM_REQUIRED` without starting a
process.

#### Scenario: Write disabled

- **GIVEN** `enable_write = false`
- **WHEN** `build_run(confirm=true)` is called
- **THEN** the result is `APPSPEC_WRITE_DISABLED` and no process was spawned

### Requirement: Background jobs

Operations longer than `job_timeout_secs` SHALL return a `job_id` immediately
and keep state readable via `job_status` and `appspec://job/{id}`.

#### Scenario: Long build

- **GIVEN** a build that takes minutes
- **WHEN** `build_run` is called
- **THEN** a `job_id` is returned at once and `job_status` reports progress

### Requirement: Timeout and logs

Exceeding `build_timeout_secs` SHALL terminate the job with
`APPSPEC_TIMEOUT` and preserve captured output (redacted).

#### Scenario: Build timeout

- **GIVEN** `build_timeout_secs = 1`
- **WHEN** `build_run` starts a slow build
- **THEN** the job ends with `APPSPEC_TIMEOUT` and a log excerpt

### Requirement: Bundle inspection

`bundle_inspect` SHALL report base, components, extensions and lock sources,
and MUST NOT mutate files. Nested bundles SHALL be reported as an explicit
error, matching appspec 0.6.19.

#### Scenario: Locked bundle drift

- **GIVEN** a `bundle.lock.toml` with a `sif_sha256` that no longer matches
- **WHEN** `bundle_inspect(locked=true)` is called
- **THEN** the tool reports a drift error

### Requirement: ps/cache JSON

`ps_list` and `cache_list` SHALL parse appspec's `--json` output and return
structured data, including `{instances, processes}` for `ps --processes`.

#### Scenario: Processes included

- **GIVEN** `ps --json --processes` output with two host processes
- **WHEN** `ps_list(processes=true)` is called
- **THEN** the result contains both `instances` and `processes` arrays

### Requirement: Exit codes and structured diagnostics

Tools SHALL map appspec exit codes (2 for bundle validation and `repo check`,
1 for generic errors) into `isError` plus a structured `reason`. `bundle
check` SHALL expose `Issue {level, scope, msg, detail}` as a JSON array.

#### Scenario: Validation exit 2

- **GIVEN** `bundle check` exits with code 2 and emits two `error:` lines
- **WHEN** the adapter maps the result
- **THEN** the tool returns `isError=true` and a two-element `issues` array
  with `level: "error"`
