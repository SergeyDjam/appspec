# Build and publish release SIF from release CI

## Why

The release SIF (`appspec-<version>.sif`) was only produced by the manual
`appspec-sif.yml` workflow, so GitHub Releases did not contain it together
with the tarballs and Linux packages.

## Goals

- Add a tag-only `sif` job to `ci.yml` that builds
  `appspec-<version>.sif` with rootless `buildah` + `apptainer` using
  `appspec build --force appspec.appspec`.
- Smoke-test the SIF (`apptainer exec ... appspec --version`,
  `apptainer inspect --labels`).
- Upload artifact `appspec-sif` containing the SIF and its `.sha256`.
- Make `release` depend on `sif`, validate the SIF and its checksum, include
  the checksum in `SHA256SUMS`, and attach `*.sif` to the GitHub Release.
- Keep `.github/workflows/appspec-sif.yml` for manual ad-hoc builds.

## Non-goals

- No change to the SIF format, embedded payload or `appspec.appspec`.
- No change to the bootstrap build in `appspec-sif.yml`.

## Acceptance criteria

- A `v*` tag produces one artifact `appspec-sif` with
  `appspec-<version>.sif` and `appspec-<version>.sif.sha256`.
- The GitHub Release contains `appspec-<version>.sif`.
- `SHA256SUMS` includes the SIF checksum.
- Non-tag CI runs skip the `sif` job and still pass.
