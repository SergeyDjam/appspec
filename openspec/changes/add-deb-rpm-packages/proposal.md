# Add Debian (.deb) and CentOS 7 (.rpm) packages

## Why

Release artifacts currently ship as tarballs and an Apptainer SIF. Users on
Debian/Ubuntu and CentOS 7/RHEL-compatible hosts expect native packages that
install `appspec` (and `appspec-mcp`) into `/usr/bin` with documentation,
completions and package-manager metadata.

## Goals

- Build packages in the release CI (`ci.yml`, dedicated `packages` job that
  reuses the x86_64 static musl binaries from `build-musl`) and attach them
  to GitHub Releases alongside the tarballs:
  - `appspec_<version>_amd64.deb` for Debian (`debian:bookworm`);
  - `appspec-<version>-1.el7.x86_64.rpm` for CentOS 7 (`centos:7`).
- Keep a separate manual GitHub Actions workflow `appspec-packages.yml`
  (`workflow_dispatch`, optional `ref`/`version` inputs) for ad-hoc builds.
- Ship statically linked musl binaries (`appspec`, `appspec-mcp`) so the
  packages have no glibc/libstdc++ version constraints.
- Include docs, license/copyright, completions where applicable, and
  checksums (`.sha256`, included in the release `SHA256SUMS`; manual workflow
  also produces combined `SHA256SUMS-<version>.txt`).
- Smoke-test each package's payload on its target distribution before upload.
- Provide reusable local scripts `scripts/package-deb.sh` and
  `scripts/package-rpm.sh`.

## Non-goals

- No multi-architecture packages (amd64/x86_64 only for now) and no APT/YUM
  repository publishing.
- No package signing.
- No changes to existing tarball/SIF artifacts or `.appspec`/template/CLI
  behavior.

## Acceptance criteria

- Release CI uploads `appspec-packages-x86_64`; the `release` job requires
  both packages, includes their `.sha256` in `SHA256SUMS`, and publishes
  `.deb`/`.rpm` as GitHub Release assets.
- Manual `workflow_dispatch` run produces one artifact
  `appspec-packages-<version>` containing both packages, per-file `.sha256`
  files and `SHA256SUMS-<version>.txt`.
- `.deb` installs on Debian-compatible hosts and ships `/usr/bin/appspec` and
  `/usr/bin/appspec-mcp`.
- `.rpm` has `el7` release, xz payload, no auto-generated host dependencies,
  and ships `/usr/bin/appspec` and `/usr/bin/appspec-mcp`.
- Extracted payload binaries run (`appspec --version`,
  `appspec-mcp --help`) inside their target containers.
- Documentation (`README.md`, `README_ru.md`, `docs/engines.md`,
  `CHANGELOG.md`, `docs/roadmap.md`) describes the workflow and artifacts.
