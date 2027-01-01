# Linux release packages (deb/rpm)

## Requirement: PKG-1 — Manual package workflow

The repository MUST provide `.github/workflows/appspec-packages.yml` triggered
by `workflow_dispatch` with optional `ref` and `version` inputs. The workflow
MUST be independent of `ci.yml` and MUST NOT change its release pipeline.

### Scenario: default version
- **GIVEN** no `version` input
- **WHEN** the workflow runs
- **THEN** it uses the `version` from the root `Cargo.toml`.

### Scenario: manual version override
- **GIVEN** `version` input is set
- **WHEN** the workflow runs
- **THEN** package filenames and metadata use that version.

## Requirement: PKG-2 — Static musl binaries

Packages MUST contain statically linked `appspec` and `appspec-mcp` built in
Alpine for `x86_64-unknown-linux-musl`, verified with `file`.

### Scenario: static check
- **GIVEN** the build completed in `rust:alpine`
- **WHEN** the workflow inspects both binaries
- **THEN** `file` reports `statically linked` or `static-pie linked`.

## Requirement: PKG-3 — Debian package

The workflow MUST build `appspec_<version>_amd64.deb` inside
`debian:bookworm` with `Package: appspec`, `Architecture: amd64`,
`Depends: ca-certificates` and `Recommends` for apptainer/buildah/podman/docker.

### Scenario: package payload
- **GIVEN** a built `.deb`
- **WHEN** its payload is extracted
- **THEN** it contains `/usr/bin/appspec`, `/usr/bin/appspec-mcp`,
  documentation, Debian `copyright`, license, and bash/zsh/fish completions.

### Scenario: payload runs
- **GIVEN** the `.deb` is extracted inside `debian:bookworm`
- **WHEN** `/usr/bin/appspec --version` and `/usr/bin/appspec-mcp --help` run
- **THEN** both exit successfully.

## Requirement: PKG-4 — CentOS 7 RPM package

The workflow MUST build `appspec-<version>-1.el7.x86_64.rpm` inside
`centos:7` using `rpm-build` from the CentOS vault archive.

### Scenario: RPM metadata
- **GIVEN** a built `.rpm`
- **WHEN** `rpm -qip` is run
- **THEN** name is `appspec`, version matches, and release is `1.el7`.
- **AND** the payload uses xz compression and `AutoReqProv` is disabled.

### Scenario: RPM payload
- **GIVEN** a built `.rpm`
- **WHEN** it is unpacked with `rpm2cpio | cpio`
- **THEN** `/usr/bin/appspec`, `/usr/bin/appspec-mcp`, docs and license are
  present and `appspec --version`/`appspec-mcp --help` exit successfully.

## Requirement: PKG-5 — Checksums and artifact

The workflow MUST produce per-file `.sha256` files and verify a combined
`SHA256SUMS-<version>.txt`, then upload ONE artifact
`appspec-packages-<version>` containing both packages, their `.sha256` files
and the combined checksum file.

### Scenario: artifact contents
- **GIVEN** a successful workflow run
- **WHEN** the `appspec-packages-<version>` artifact is downloaded
- **THEN** it contains the `.deb`, `.rpm`, both `.sha256` files and
  `SHA256SUMS-<version>.txt`, and `sha256sum -c` passes.
