# Tasks — release-ci-sif

- [x] Добавить tag-only job `sif` в `ci.yml` (rootless buildah/apptainer,
      bootstrap appspec, сборка `appspec.appspec`, `examples/appspec-mcp.appspec`,
      `examples/appspec-site.appspec`, `examples/appspec-desktop.appspec`).
- [x] Поддержать scheme-less `source.url` через `COPY` в
      `Dockerfile.static.j2`, `Dockerfile.appspec-site.j2`,
      `Dockerfile.full.j2`; тесты `static_template_copies_local_source_tar`,
      `full_template_copies_local_source_tar`.
- [x] `build` x86_64 собирает `--features desktop`, пакует
      `appspec-desktop-<version>-linux-x86_64.tar.gz` и загружает
      `appspec-desktop-x86_64`.
- [x] Smoke-тест всех четырёх SIF и upload artifact'а `appspec-sif`.
- [x] Job `release` зависит от `sif` и `packages`, проверяет наличие
      `.deb`/`.rpm`/desktop-tarball/четырёх `.sif` и `.sha256`, включает их в
      `SHA256SUMS`, прикладывает `*.sif`/`*.deb`/`*.rpm`/tarballs к GitHub
      Release.
- [x] Обновить README/README_ru, `docs/engines.md`, `CHANGELOG.md`,
      `docs/roadmap.md`.
- [ ] Проверить на следующем теге `v*`, что release содержит четыре `.sif`,
      desktop-tarball, `.deb`, `.rpm` и `SHA256SUMS`.
