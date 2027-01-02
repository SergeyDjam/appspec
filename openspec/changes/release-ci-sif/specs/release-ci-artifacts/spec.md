# Release CI artifacts

## Requirement: RCI-1 — Tag-only SIF job

`ci.yml` MUST build the release SIF on `v*` tags in a dedicated `sif` job
using rootless `buildah` + `apptainer` and `appspec build --force appspec.appspec`.

### Scenario: tag builds SIF
- **GIVEN** a `v<version>` tag
- **WHEN** `ci.yml` runs
- **THEN** the `sif` job produces `dist/appspec-<version>.sif` and
  `dist/appspec-<version>.sif.sha256`, smoke-tests it with `apptainer`, and
  uploads artifact `appspec-sif`.

### Scenario: branch/PR skips SIF
- **GIVEN** a non-tag branch or pull request
- **WHEN** `ci.yml` runs
- **THEN** the `sif` job is skipped.

## Requirement: RCI-2 — Release contains all artifacts

The `release` job MUST depend on `build`, `build-musl`, `packages` and `sif`,
validate presence of both tarballs, `.deb`, `.rpm`, `.sif` and their
`.sha256` files, include all checksums in `SHA256SUMS`, and upload
`*.tar.gz`, `*.deb`, `*.rpm`, `*.sif` and `SHA256SUMS` to the GitHub Release.

### Scenario: release assets
- **GIVEN** a successful tag pipeline
- **WHEN** the GitHub Release is created
- **THEN** its assets include `appspec-<version>.sif`,
  `appspec_<version>_amd64.deb`, `appspec-<version>-1.el7.x86_64.rpm`,
  the tarballs and `SHA256SUMS`.

### Scenario: missing artifact fails release
- **GIVEN** the `.deb`, `.rpm` or `.sif` is missing from downloaded artifacts
- **WHEN** `release` runs the checksum collection step
- **THEN** the step fails with `ERROR: missing ...` and no release is
  published.
