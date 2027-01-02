# Release CI artifacts

## Requirement: RCI-1 — Tag-only SIF job

`ci.yml` MUST build the release SIFs on `v*` tags in a dedicated `sif` job
using rootless `buildah` + `apptainer`: `appspec-<version>.sif` from
`appspec.appspec`, `appspec-mcp-<version>.sif` from
`examples/appspec-mcp.appspec`, `appspec-site-<version>.sif` from
`examples/appspec-site.appspec`, and `appspec-desktop-<version>.sif` from
`examples/appspec-desktop.appspec`, using local `build-musl`/`build` tarballs.
`build` x86_64 MUST build `--features desktop`, package
`appspec-desktop-<version>-linux-x86_64.tar.gz` and upload
`appspec-desktop-x86_64`.

### Scenario: tag builds SIFs
- **GIVEN** a `v<version>` tag
- **WHEN** `ci.yml` runs
- **THEN** the `sif` job produces `dist/appspec-<version>.sif`,
  `dist/appspec-mcp-<version>.sif`, `dist/appspec-site-<version>.sif`,
  `dist/appspec-desktop-<version>.sif` and their `.sha256` files,
  smoke-tests all four with `apptainer`, and uploads artifact `appspec-sif`.

### Scenario: local source in templates
- **GIVEN** a static/appspec-site/full spec with scheme-less `build.source.url`
- **WHEN** the Dockerfile is rendered
- **THEN** it contains `COPY <url>` and does not use `wget` for the source.

### Scenario: branch/PR skips SIF
- **GIVEN** a non-tag branch or pull request
- **WHEN** `ci.yml` runs
- **THEN** the `sif` job is skipped.

## Requirement: RCI-2 — Release contains all artifacts

The `release` job MUST depend on `build`, `build-musl`, `packages` and `sif`,
validate presence of both tarballs, the desktop tarball, `.deb`, `.rpm`, all
four SIFs and their `.sha256` files, include all checksums in `SHA256SUMS`, and
upload `*.tar.gz`, `*.deb`, `*.rpm`, `*.sif` and `SHA256SUMS` to the GitHub
Release.

### Scenario: release assets
- **GIVEN** a successful tag pipeline
- **WHEN** the GitHub Release is created
- **THEN** its assets include `appspec-<version>.sif`,
  `appspec-mcp-<version>.sif`, `appspec-site-<version>.sif`,
  `appspec-desktop-<version>.sif`,
  `appspec-desktop-<version>-linux-x86_64.tar.gz`,
  `appspec_<version>_amd64.deb`, `appspec-<version>-1.el7.x86_64.rpm`,
  the tarballs and `SHA256SUMS`.

### Scenario: missing artifact fails release
- **GIVEN** the `.deb`, `.rpm` or `.sif` is missing from downloaded artifacts
- **WHEN** `release` runs the checksum collection step
- **THEN** the step fails with `ERROR: missing ...` and no release is
  published.
