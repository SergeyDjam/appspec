# Tasks — release-ci-sif

- [x] Добавить tag-only job `sif` в `ci.yml` (rootless buildah/apptainer,
      bootstrap appspec, `appspec build --force appspec.appspec`).
- [x] Smoke-тест SIF и upload artifact'а `appspec-sif` (`.sif` + `.sha256`).
- [x] Job `release` зависит от `sif` и `packages`, проверяет наличие
      `.deb`/`.rpm`/`.sif` и `.sha256`, включает их в `SHA256SUMS`,
      прикладывает `*.sif`/`*.deb`/`*.rpm` к GitHub Release.
- [x] Обновить README/README_ru, `docs/engines.md`, `CHANGELOG.md`,
      `docs/roadmap.md`.
- [ ] Проверить на следующем теге `v*`, что release содержит `.sif`,
      `.deb`, `.rpm` и `SHA256SUMS`.
