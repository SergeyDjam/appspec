# Design — release SIF in ci.yml

- `ci.yml` gets a `sif` job with `if: startsWith(github.ref, 'refs/tags/v')`
  and `needs: [test-native, test-riscv64, build-musl]`, running on
  `ubuntu-24.04`.
- It downloads `appspec-musl-x86_64` and `appspec-mcp-musl-x86_64`, copies
  `examples/appspec-mcp.appspec` and `examples/appspec-site.appspec` to
  `sif-src/`, syncs versions, copies the musl tarballs there and rewrites the
  example `source.url` to the local tarball basename.
- Templates: `Dockerfile.static.j2` and `Dockerfile.appspec-site.j2` use the
  `COPY` branch when `source.url` has no `://`; URLs keep the `wget` path.
  `APPSPEC_TEMPLATE_PATH=$PWD/templates` resolves
  `./Dockerfile.appspec-site.j2`.
- It duplicates the proven setup/build steps from `appspec-sif.yml`:
  install rootless buildah + Apptainer from `ppa:apptainer/ppa`, configure
  subuid/subgid and containers storage, build bootstrap `appspec`, run
  `appspec build --force` for `appspec.appspec`, `sif-src/appspec-mcp.appspec`
  and `sif-src/appspec-site.appspec`, smoke-test all three with `apptainer`,
  move to `dist/` with `.sha256`.
- Artifact name `appspec-sif`; files `appspec-<version>.sif`,
  `appspec-mcp-<version>.sif`, `appspec-site-<version>.sif` and their
  `.sha256`.
- `release` job: `needs: [build, build-musl, packages, sif]`; validation
  requires `.deb`, `.rpm`, all three `.sif` and their `.sha256`;
  `SHA256SUMS` is built from all `*.sha256`;
  `softprops/action-gh-release` publishes `*.tar.gz`, `*.deb`, `*.rpm`,
  `*.sif`, `SHA256SUMS`.
