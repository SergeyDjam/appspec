# Design — release SIF in ci.yml

- `ci.yml` gets a `sif` job with `if: startsWith(github.ref, 'refs/tags/v')`
  and `needs: [test-native, test-riscv64]`, running on `ubuntu-24.04`.
- It duplicates the proven setup/build steps from `appspec-sif.yml`:
  install rootless buildah + Apptainer from `ppa:apptainer/ppa`, configure
  subuid/subgid and containers storage, build bootstrap `appspec`, sync
  `appspec.appspec` version from `Cargo.toml`, run
  `APPSPEC_ENGINE=buildah BUILDAH_ISOLATION=chroot appspec build --force appspec.appspec`,
  smoke-test with `apptainer`, move to `dist/` with `.sha256`.
- Artifact name `appspec-sif`; files `appspec-<version>.sif` and `.sha256`.
- `release` job: `needs: [build, build-musl, packages, sif]`; validation
  requires `.deb`, `.rpm`, `.sif` and their `.sha256`; `SHA256SUMS` is built
  from all `*.sha256`; `softprops/action-gh-release` publishes `*.tar.gz`,
  `*.deb`, `*.rpm`, `*.sif`, `SHA256SUMS`.
