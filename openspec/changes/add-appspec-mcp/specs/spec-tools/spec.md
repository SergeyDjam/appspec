# Spec Tools Specification

## Purpose

Read-only tools for discovering, parsing, validating and rendering
`.appspec` files without side effects.

## Requirements

### Requirement: Path sandbox

`spec_get`, `spec_parse`, `spec_validate` and `spec_render` SHALL operate only
inside `allowed_roots`, rejecting `..` and symlinks that escape the root with
`APPSPEC_PATH_NOT_ALLOWED`.

#### Scenario: Escaping symlink

- **GIVEN** a symlink inside `allowed_roots` pointing outside it
- **WHEN** `spec_get` is called with that path
- **THEN** the tool errors with `APPSPEC_PATH_NOT_ALLOWED`

### Requirement: Macro expansion parity

`spec_parse` SHALL expand `%{name}`, `%{?name}`, `%{name:default}`, `%%` and
the builtin path macros identically to `appspec load_spec`, returning the
resulting `Spec` as JSON.

#### Scenario: Default macro

- **GIVEN** text containing `%{version:0.0.0}` and no `[package].version`
- **WHEN** `spec_parse(text=…)` is called
- **THEN** the returned JSON uses `0.0.0`

### Requirement: Validation parity

`spec_validate` SHALL run the same checks as `Spec::validate()`: `base_digest`
format, `requires` operators and absence of commas, bare names in
`provides/conflicts/replaces`, package name rules.

#### Scenario: Invalid digest

- **GIVEN** a spec with `base_digest = "sha256:xyz"`
- **WHEN** `spec_validate` is called
- **THEN** `isError=true`, code `APPSPEC_BAD_REQUEST`, reason mentions
  `base_digest`

### Requirement: Spec kind distinction

Tools SHALL distinguish `[package]` and `[bundle]`, rejecting a file that
contains both sections and one that contains neither.

#### Scenario: Both sections

- **GIVEN** a file with `[package]` and `[bundle]`
- **WHEN** `spec_validate` is called
- **THEN** the tool returns an error naming both sections

### Requirement: Dry-run render

`spec_render(dry_run=true)` SHALL return a diff of Dockerfile/launcher and
MUST NOT write files. `dry_run=false` SHALL require write permission.

#### Scenario: Dry-run leaves filesystem unchanged

- **GIVEN** a valid spec and no existing generated files
- **WHEN** `spec_render(path, dry_run=true)` is called
- **THEN** diff text is returned and no new file exists

### Requirement: Spec from SIF label

When no local `.appspec` is available, tools SHALL be able to recover spec
text from the SIF label `org.appspec.spec.content.base64`.

#### Scenario: Repo package without local spec

- **GIVEN** only a SIF in the repo with the spec label present
- **WHEN** `spec_get` is called with a package ref
- **THEN** the decoded spec is returned
