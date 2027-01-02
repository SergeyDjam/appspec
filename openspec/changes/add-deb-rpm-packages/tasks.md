# Tasks — add-deb-rpm-packages

## T0. Design
- [x] Зафиксировать формат пакетов, имена файлов и целевую совместимость
      (Debian bookworm, CentOS 7 / el7).
- [x] Зафиксировать, что workflow ручной и не меняет `ci.yml`.

## T1. Packaging scripts
- [x] `scripts/package-deb.sh VERSION ARCH BIN_DIR OUT_DIR`:
      `dpkg-deb --root-owner-group -Zxz`, control/md5sums, docs,
      copyright/license, best-effort bash/zsh/fish completions, `.sha256`.
- [x] `scripts/package-rpm.sh VERSION ARCH BIN_DIR OUT_DIR`:
      binary-only spec с `Release: 1.el7`, xz payload, `AutoReqProv: no`,
      docs/license, `.sha256`.

## T2. Workflows
- [x] `/.github/workflows/appspec-packages.yml` с `workflow_dispatch`
      (`ref`, `version`) и сборкой статических musl-бинарников в Alpine.
- [x] Сборка `.deb` в `debian:bookworm` и `.rpm` в `centos:7` (vault-репозитории).
- [x] Smoke-тесты payload внутри целевых контейнеров.
- [x] Общий `SHA256SUMS-<version>.txt` и единый artifact
      `appspec-packages-<version>` в ручном workflow.
- [x] Интеграция в релизный `ci.yml`: отдельный job `packages`
      (`needs: build-musl`, скачивает статические musl-бинарники) собирает
      пакеты и загружает `appspec-packages-x86_64`; job `release` зависит от
      `packages` и `sif`, проверяет наличие файлов, включает `.sha256` в
      `SHA256SUMS` и прикладывает `.deb`/`.rpm` к GitHub Release.

## T3. Documentation
- [x] Обновить `README.md`, `README_ru.md`, `docs/engines.md`,
      `CHANGELOG.md`, `docs/roadmap.md`, `openspec/README.md`.

## T4. Verification gate
- [ ] Запустить `workflow_dispatch` в GitHub Actions и проверить artifact
      `appspec-packages-<version>`.
- [ ] Установить `.deb` на Debian и `.rpm` на CentOS 7 (или в контейнерах
      `debian:bookworm`/`centos:7`) и проверить `appspec --version`.
