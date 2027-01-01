# Tasks — self-contained-sif

Фазы идут по порядку; каждая закрывается только с зелёными тестами.
Статус: запланировано, код ещё не менялся.

## T0 — Feasibility: Apptainer runscript / executable SIF (SIF-2, SIF-3)

- [ ] На реальном Apptainer проверить: `%runscript`/`/.singularity.d/runscript`,
      `chmod +x package.sif` и `exec ./package.sif`, `apptainer run`,
      поведение `--contain`/default binds (`/dev`, `/tmp`, `$HOME`),
      `instance start` vs one-shot.
- [ ] Зафиксировать, какие host-binds/devices достижимы в direct-run,
      какие требуют host launcher/portable profile.
- [ ] Снять baseline/golden текущих `run.sh.j2`, `run-cli.sh.j2`,
      `launcher.sh.j2` для последующих parity-тестов.

## T1 — Payload layout и сборка (SIF-1, SIF-5, SIF-6)

- [ ] Определить `/.appspec/` layout, `manifest.json` schema=1
      (spec, launcher_host, launcher_container, template, Dockerfile,
      profile, checksums, capabilities) и `SHA256SUMS`.
- [ ] Генерировать payload в build context (включая `SHA256SUMS`; hash
      `SHA256SUMS` — в метке `checksums_sha256`, без цикла manifest↔SUMS);
      inject `COPY`/`chmod` после последнего `FROM` (rootfs `/` и
      `/bundle` collector) для всех встроенных шаблонов; fallback для
      custom/special.
- [ ] Метки `org.appspec.embedded.*` с путями/checksums/версией формата
      (включая `checksums_sha256`); `--no-embed`/`[build].embed_payload =
      false` даёт побайтовый baseline SIF.
- [ ] Тесты injection/manifest/`SHA256SUMS`/`sha256sum -c`/conflict путей.

## T2 — Embedded launchers и self-execute (SIF-2, SIF-3, SIF-6)

- [ ] Разделить генерацию launcher:
      `launcher-container.sh` (setup/entry/command/args/env) и
      `launcher-host.sh` (текущая оркестрация binds/devices/instance).
- [ ] `/.singularity.d/runscript` → container launcher; startscript для
      instance; `chmod +x` SIF.
- [ ] Прямой запуск: `exec ./package.sif` (при поддержке) и
      `apptainer run ./package.sif`; передача аргументов/exit code/env.
- [ ] Host-orchestration: `appspec run ./package.sif`/extract-launcher
      исполняет встроенный host launcher без `.appspec`; portable/ошибка
      для direct-run при явных binds/instance согласно design.
- [ ] Golden/parity тесты launcher'ов и direct-run smoke в CI.

## T3 — Спек, шаблон и метаданные внутри SIF (SIF-4, SIF-5)

- [ ] Встроить `spec.appspec` (raw/канонический), `template.j2`,
      rendered `Dockerfile`, `profile.json`; обновить `inspect`/labels.
- [ ] `appspec repo add/show`, `run`, `install` читают spec/manifest из
      SIF без `package.appspec`; старые SIF fallback на labels.
- [ ] `appspec inspect ./package.sif` (или существующий view) показывает
      embedded payload/checksums/template.
- [ ] Round-trip `build → inspect → repo add → push/pull → run/install`
      и проверка checksums.

## T4 — Безопасность, ошибки, совместимость (SIF-6, SIF-7)

- [ ] Валидация manifest/checksums, schema guard, безопасные пути,
      запрет перезаписи пользовательских файлов.
- [ ] Ошибки для повреждённого payload/неизвестного режима; fallback
      старых SIF; `--no-embed` parity.
- [ ] Оценить размер SIF/влияние на `sif_sha256`/labels и зафиксировать
      ограничения.

## T5 — Документация и релизные проверки (SIF-7)

- [ ] Обновить `docs/spec.md`, `docs/engines.md`, `docs/repo.md`,
      `docs/troubleshooting.md`, README/README_ru, CHANGELOG.
- [ ] Описать `exec ./package.sif` / `apptainer run`, payload layout,
      ограничения host-binds, `appspec run ./package.sif`, `--no-embed`.
- [ ] Прогнать `cargo test --release`, `cargo test --release --locked -p
      appspec-mcp`, `cargo fmt --check`, `cargo clippy --workspace
      --all-targets --locked -- -D warnings`, smoke на apptainer/buildah.

## Гейты

| Гейт | Условие |
|---|---|
| G0 (T0) | поведение Apptainer runscript/direct-run зафиксировано, baseline снят |
| G1 (T1–T2) | payload/launchers встроены; CLI direct-run и host launcher работают в тестах |
| G2 (T3–T4) | metadata/template round-trip и checksums/безопасность/`--no-embed` зелёные |
| G3 (T5) | docs/tests/clippy/fmt и smoke-сборка зелёные |
