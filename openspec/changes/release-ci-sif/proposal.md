# Build and publish release SIF from release CI

## Why

The release SIF (`appspec-<version>.sif`) was only produced by the manual
`appspec-sif.yml` workflow, so GitHub Releases did not contain it together
with the tarballs and Linux packages.

## Goals

- Add a tag-only `sif` job to `ci.yml` that builds four SIFs with rootless
  `buildah` + `apptainer`:
  - `appspec-<version>.sif` from `appspec.appspec`;
  - `appspec-mcp-<version>.sif` from `examples/appspec-mcp.appspec`;
  - `appspec-site-<version>.sif` from `examples/appspec-site.appspec`;
  - `appspec-desktop-<version>.sif` from `examples/appspec-desktop.appspec`.
- Build the example SIFs from local tarballs: `examples/appspec-*.appspec` use
  `[build.source].url` from GitHub Releases by default; CI copies them to a
  temp build dir, points `url` at the local file, and
  `Dockerfile.static.j2`/`Dockerfile.appspec-site.j2`/`Dockerfile.full.j2`
  support local files via `COPY` instead of `wget`.
- `build` x86_64 builds `--features desktop`, packages
  `appspec-desktop-<version>-linux-x86_64.tar.gz` with
  `scripts/package-desktop-release.sh` and uploads `appspec-desktop-x86_64`.
- Smoke-test each SIF (`apptainer exec ...`, `apptainer inspect --labels`).
- Upload artifact `appspec-sif` containing all SIFs and their `.sha256`.
- Make `release` depend on `sif`, validate all SIFs and checksums, include
  them in `SHA256SUMS`, and attach `*.sif` to the GitHub Release.
- Keep `.github/workflows/appspec-sif.yml` for manual ad-hoc builds.

## Non-goals

- No change to the SIF format, embedded payload or `appspec.appspec`.
- No change to the bootstrap build in `appspec-sif.yml`.

## Acceptance criteria

- A `v*` tag produces one artifact `appspec-sif` with
  `appspec-<version>.sif`, `appspec-mcp-<version>.sif`,
  `appspec-site-<version>.sif`, `appspec-desktop-<version>.sif` and their
  `.sha256` files.
- The GitHub Release contains all four SIFs and
  `appspec-desktop-<version>-linux-x86_64.tar.gz`.
- `SHA256SUMS` includes all SIF/desktop-tarball checksums.
- Non-tag CI runs skip the `sif` job and still pass.
- Static/site/full templates with a scheme-less `source.url` use `COPY` from
  the build context.
