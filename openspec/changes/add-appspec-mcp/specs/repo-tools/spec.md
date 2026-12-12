# Repository Tools Specification

## Purpose

Read and mutate an `appspec repo` through the same resolution and trust rules
as the `appspec` CLI (profiles, local/remote, signatures, IPFS/OCI).

## Requirements

### Requirement: Source resolution parity

Read tools SHALL resolve sources in the order `--profile`, `--from`/`--root`,
`APPSPEC_REPO`, `default` profile, mirroring `docs/repo-config.md`.

#### Scenario: Profile name vs token name

- **GIVEN** `--profile corp` and a server-side token also named `corp`
- **WHEN** `repo_ls(profile="corp")` is called
- **THEN** the `corp` profile from `repos.toml` is used, not the token

### Requirement: Fail-closed signatures

With at least one `trusted_key`, tools SHALL reject an unsigned or invalid
`index.json` and MUST NOT return its data. `--allow-unsigned` is the only
bypass and must be explicitly passed in tool arguments.

#### Scenario: Tampered index

- **GIVEN** a signed index whose payload was changed and `trusted_keys` set
- **WHEN** `repo_show` is called
- **THEN** the tool errors with a signature mismatch and returns no package data

### Requirement: Dry-run and confirmation

`repo_add` SHALL support `dry_run=true` without writing. `repo_add`, `repo_sign`,
`repo_pull`, `repo_publish` and `repo_gc` SHALL require `enable_write` and
`confirm`.

#### Scenario: Dry-run add

- **GIVEN** a SIF and `dry_run=true`
- **WHEN** `repo_add` is called
- **THEN** the plan is returned and no blob, meta or index file changed

### Requirement: Idempotency reporting

`repo_add` SHALL distinguish `added` from `no-op` by the key
`(name, version, release, epoch, arch)`; `reindex` MUST be idempotent.

#### Scenario: Repeated add

- **GIVEN** a package already present with the same key
- **WHEN** `repo_add` is called again
- **THEN** the result contains `status: "no-op"` and the index stays byte-identical

### Requirement: Local vs remote operations

`add`, `check`, `gc`, `reindex`, `sign`, `serve`, `publish-index` and
`export-oci` SHALL require a local path; `ls`, `search`, `show`, `verify`,
`pull` and `push` SHALL accept `path|url|ipns|ipfs|oci|profile`.

#### Scenario: HTTP repo for local operation

- **GIVEN** `from = "http://host:8080"`
- **WHEN** `repo_check` is called
- **THEN** the tool errors with a hint to pass a local `--root`

### Requirement: HTTP source

`repo_ls` SHALL read `index.json` over HTTP with `repo.http_timeout_secs` and
MUST treat `https://` as supported only via reverse proxy.

#### Scenario: HTTP timeout

- **GIVEN** a server that never answers and `http_timeout_secs = 1`
- **WHEN** `repo_ls` is called
- **THEN** the tool returns `APPSPEC_TIMEOUT` after about one second

### Requirement: Pin, reindex, resolve and OCI export

`repo_pin`, `repo_reindex`, `repo_resolve` and `repo_export_oci` SHALL expose
the corresponding appspec commands with the same gates: `repo_resolve` is
read-only; `repo_pin`/`repo_export_oci` accept `dry_run=true` as a plan;
real mutations require `enable_write + confirm`.

#### Scenario: Pin plan

- **GIVEN** `enable_write=false`
- **WHEN** `repo_pin(dry_run=true)` is called
- **THEN** the command runs with `--dry-run` and no write gate is required

#### Scenario: Reindex requires confirmation

- **GIVEN** `enable_write=true`
- **WHEN** `repo_reindex` is called without `confirm=true`
- **THEN** the tool returns `APPSPEC_CONFIRM_REQUIRED` and does not spawn appspec

### Requirement: Spec recovery from SIF

When no local `.appspec` exists, `repo_pull --spec-only` SHALL recover spec
text from the SIF label and write only spec and meta.

#### Scenario: Pull spec-only over IPFS

- **GIVEN** an IPFS-published SIF with `org.appspec.spec.content.base64`
- **WHEN** `repo_pull(spec_only=true)` is called
- **THEN** `meta.json` and `spec.appspec` are written and the SIF is not kept

## Acceptance note

No tool SHALL return plaintext tokens or key material; `token ls` data must
be sanitized to hash prefixes only.
