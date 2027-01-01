# Tasks — unify-build-templates

Фазы идут по порядку; каждая закрывается только с зелёными тестами.
Статус: запланировано, код ещё не менялся.

## T0 — Инвентаризация и baseline (TPL-1, TPL-3)

- [ ] Зафиксировать список 17 встроенных имён и алиасов (`deb`, `tar`/
      `tgz`/`targz`, `apt`, `generic`, `rpm`, `alpine`, `alpine-slim`,
      `electron`/`electron-deb`, `full`, `full-xz`, `static`, `scratch`,
      `deb-ldd`/`ldd`, `qt-static`/`qt`, `appimage`,
      `appimage-light`/`appimage-slim`, `rpm-ldd`).
- [ ] Зафиксировать special-шаблоны (`android-x11`, `appspec`, `freecad`,
      `openttd`, `vibeprint`) как отдельную область вне первого рефакторинга.
- [ ] Создать синтетические/фикстурные спеки для каждого семейства:
      `deb`, `rpm`, `tar`, `binary`, `apt`, `appimage`, `alpine`,
      `electron`, `ldd` (с `includes`, `target_args`, `scratch.env`,
      `busybox_url`, `startscript`).
- [ ] Добавить harness нормализации и golden-снимки рендера для всех
      встроенных вариантов (до изменения кода).

## T1 — Модель профилей и реестр (TPL-1, TPL-6)

- [ ] Ввести `TemplateProfile`, `SourceStrategy`, `PackageManager`,
      `Collector`, `FinalStage`, `TemplateExtras` в
      `src/template_profiles.rs` (или `src/templates.rs`).
- [ ] Описать 17 встроенных профилей и алиасы; функция
      `resolve_profile(name) -> Option<&TemplateProfile>` + `resolve_default`
      по `source.type` (`generic`).
- [ ] Сохранить текущую ошибку неизвестного шаблона и список кандидатов.
- [ ] Юнит-тесты реестра: все имена/алиасы, дефолт, неизвестное имя.

## T2 — Единый шаблон: общие макросы и простые семейства (TPL-2, TPL-3)

- [ ] Создать `templates/Dockerfile.j2` с макросами:
      `ca_certificates`, `busybox_install(mode)`, `copy_includes`,
      `startscript`, `sysusers`, `final_env_workdir_cmd`.
- [ ] Перенести семейства `static`, `scratch`, `full`, `full-xz`, `apt`,
      `generic`, `tar`, `deb`, `rpm`, `alpine-slim`, `alpine` на макросы.
- [ ] Сравнить нормализованный вывод с baseline; отличия либо устранить,
      либо явно задокументировать.
- [ ] Тесты `appspec gen` для этих профилей.

## T3 — Collector-стратегии и сложные семейства (TPL-2, TPL-3, TPL-5)

- [ ] Реализовать `collector_ldd` с параметрами `ldd_paths`, sysusers и
      fallback-поиском; мигрировать `deb-ldd`, `rpm-ldd`, `qt-static`,
      `appimage`, `appimage-light`.
- [ ] Реализовать `collector_magicpak` с `target_args`/timeout/fallback и
      параметрами пакетов; проверить `deb`/`tar`/`apt`/`generic`/`rpm`/
      `alpine-slim`.
- [ ] Реализовать `collector_apk_root` (`alpine`) и `collector_electron_slim`
      (`electron`) с builder + runtime stage.
- [ ] Проверка несовместимых комбинаций оси (например, `electron` с
      неподдерживаемым source) даёт ошибку с именем профиля.

## T4 — Переключение резолва и удаление дублей (TPL-2, TPL-4)

- [ ] `render_dockerfile`: explicit `template_file` → поиск в dirs
      (`<name>.j2`/`Dockerfile.<name>.j2`) → встроенный профиль →
      `templates/Dockerfile.j2`.
- [ ] Тесты приоритета: custom `Dockerfile.deb.j2`/`Dockerfile.alpine.j2`
      из `template_dir` и `APPSPEC_TEMPLATE_PATH` перекрывает встроенный
      профиль.
- [ ] Удалить 17 старых встроенных `templates/Dockerfile.*.j2`; оставить
      `Dockerfile.j2` и special-файлы.
- [ ] Убедиться, что `appspec.appspec` (`template_file`) и
      `examples/android-emulator.appspec` (`template_dir`) работают без
      изменений.

## T5 — Документация и релизные проверки (TPL-3, TPL-4, TPL-7)

- [ ] Обновить `docs/templates.md`: архитектура единого шаблона/профилей,
      список вариантов/алиасов, приоритет custom override, как добавить
      новый профиль.
- [ ] Обновить `docs/spec.md`, README/README_ru, CHANGELOG, `docs/roadmap.md`.
- [ ] Добавить/расширить `tests/template_profiles.rs`; прогнать
      `cargo test --release`, `cargo fmt --check`,
      `cargo clippy --workspace --all-targets --locked -- -D warnings`.
- [ ] Проверить smoke-сборку хотя бы одного packages-варианта (`deb`/`alpine`)
      и одного `static`/`scratch` на доступном окружении/CI.

## T6 — Опционально: special-шаблоны и launcher-шаблоны

- [ ] Оценить перевод `freecad`/`openttd`/`vibeprint`/`android-x11` на
      профили/макросы без потери app-specific логики.
- [ ] Оценить объединение `run.sh.j2`/`run-cli.sh.j2`/`run.android.sh.j2`/
      `launcher.sh.j2` в отдельном change (не блокирует T0–T5).

## Гейты

| Гейт | Условие |
|---|---|
| G0 (T0) | baseline-снимки всех 17 встроенных вариантов сохранены |
| G1 (T1–T2) | реестр профилей и простые семейства проходят parity-тесты |
| G2 (T3) | все 17 профилей (включая ldd/electron) проходят parity-тесты |
| G3 (T4–T5) | custom override приоритет сохранён; старые дубли удалены; docs/tests зелёные |
