# Linux release packages (deb/rpm)

## Requirement: PKG-1 — Release and manual package workflows

The release CI (`ci.yml`) MUST build `.deb` and `.rpm` packages in a dedicated
`packages` job (reusing static x86_64 musl binaries from `build-musl`) and
attach them to the GitHub Release along with the existing artifacts. A
separate manual workflow `.github/workflows/appspec-packages.yml`
(`workflow_dispatch`, optional `ref` and `version` inputs) MUST also build the
packages on demand.

### Scenario: release publishes packages
- **GIVEN** a tag `v<version>` pushed to the repository
- **WHEN** `ci.yml` completes
- **THEN** the GitHub Release contains `appspec_<version>_amd64.deb` and
  `appspec-<version>-1.el7.x86_64.rpm` in addition to the tarballs and SIF.

### Scenario: default version in manual workflow
- **GIVEN** no `version` input
- **WHEN** the manual workflow runs
- **THEN** it uses the `version` from the root `Cargo.toml`.

### Scenario: manual version override
- **GIVEN** `version` input is set
- **WHEN** the manual workflow runs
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

## Requirement: PKG-5 — Checksums and artifacts

Release CI MUST upload the packages with their `.sha256` files and include
those checksums in the release `SHA256SUMS`. The manual workflow MUST produce
per-file `.sha256` files, verify a combined `SHA256SUMS-<version>.txt`, and
upload ONE artifact `appspec-packages-<version>` containing both packages,
their `.sha256` files and the combined checksum file.

### Scenario: release checksums
- **GIVEN** a successful release CI run
- **WHEN** `release` collects checksums
- **THEN** `SHA256SUMS` contains entries for the `.deb` and `.rpm` and
  `sha256sum -c SHA256SUMS` passes.

### Scenario: manual artifact contents
- **GIVEN** a successful manual workflow run
- **WHEN** the `appspec-packages-<version>` artifact is downloaded
- **THEN** it contains the `.deb`, `.rpm`, both `.sha256` files and
  `SHA256SUMS-<version>.txt`, and `sha256sum -c` passes.
