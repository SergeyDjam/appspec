# Tasks — simplify-spec-format

Фазы идут по порядку; каждая закрывается только с зелёными тестами.
Статус: запланировано, код ещё не менялся.

## T0 — Baseline и инвентаризация спеков (DEV-4, MAC-1)

- [ ] Зафиксировать golden-снимки `appspec gen` для существующих
      `examples/*.appspec` и тестовых спеков (до изменений).
- [ ] Составить таблицу повторяющихся паттернов: devices/binds/env/setup,
      package lists, state dirs, X11/audio/DBus/Electron/virtual.
- [ ] Зафиксировать текущий контракт `[macros]` и встроенных макросов.

## T1 — Секция `[devices]` и модель раскрытия (DEV-1, DEV-2, DEV-5)

- [ ] Добавить `Devices` в `Spec`/парсер TOML, валидацию boolean-ключей и
      ошибки unknown/invalid с путём к спеку.
- [ ] Реализовать `devices::expand` для `x11`, `video`, `audio`,
      `virtual` (базовый набор), с ветками `dbus`/`shm`/`wayland`/
      `fuse`/`usb`/`input`/`fonts` (состав уточнить в open decision).
- [ ] Генерация `optional_binds`, `env_passthrough`, `xauthority_auto`,
      `pulse_auto`, `setup`, `create_dirs`; детерминированный merge и
      дедупликация.
- [ ] Тесты: `[devices] video/audio/virtual/x11` → launcher содержит
      нужные bind/env/setup; отсутствие устройств в host не ломает запуск.

## T2 — Правила merge и обратная совместимость (DEV-3, DEV-4)

- [ ] Presence-map для явных скалярных полей; explicit flags win.
- [ ] Dedup/конфликты binds/env; сохранение пользовательского `setup`
      после сгенерированных фрагментов; предупреждение/ошибка при
      конфликте target.
- [ ] Тест: старые спеки без `[devices]` рендерятся байт-в-байт как
      baseline.
- [ ] Тест: old binds + new devices комбинируются без дублей.

## T3 — Расширение RPM-style макросов (MAC-1…MAC-4)

- [ ] Строковые встроенные макросы путей/устройств и setup-фрагментов
      (`%{_dev_dri}`, `%{_x11_socket}`, `%{_runtime_dir}`,
      `%{_setup_xdg}`, `%{_setup_dbus_session}`, ...).
- [ ] List-valued `[macros]` и раскрытие `%{name}` в элементах массивов
      (flatten, циклы, ошибки типов).
- [ ] Сохранить существующие builtins/`%{?}`/default/`%%` и лимит проходов.
- [ ] Тесты macro expansion: списки пакетов/binds/env, вложенность/цикл,
      неизвестный макрос.
- [ ] Опционально (open decision): distro-aware группы пакетов.

## T4 — SIF-лейблы и восстановление (DEV-5, MAC-4)

- [ ] Решить и реализовать хранение raw + expanded spec (или
      `spec.format = 2`); тест round-trip:
      `appspec build` → `apptainer inspect` / `repo add` / `run` / `install`.
- [ ] `appspec gen`/`build` раскрывают macros+devices до рендера;
      диагностический вывод effective binds/env/setup.
- [ ] Ошибки раскрытия содержат путь спека, секцию/макрос и допустимые
      значения.

## T5 — Миграция примеров и документация (AC-3, AC-5)

- [ ] Мигрировать `examples/*.appspec`:
      GUI/Electron/X11/audio/video/virtual — на `[devices]` + макросы;
      заменить дублирующиеся `env_passthrough`/`binds`/`setup`-блоки.
- [ ] Сохранить app-specific `binds`/`setup` (музыка, libvirt, openbox,
      gstreamer/Qt includes, пути VSCodium и т.п.).
- [ ] Обновить `docs/spec.md` (секция `[devices]`, таблица раскрытия,
      merge/precedence, escape hatch), `docs/macros.md` (list-valued и
      built-in macros), `docs/templates.md`, README/README_ru, CHANGELOG.
- [ ] Добавить parity/примеры для мигрированных спеков; прогнать
      `cargo test --release`, `cargo test --release --locked -p appspec-mcp`,
      `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked
      -- -D warnings`.

## Гейты

| Гейт | Условие |
|---|---|
| G0 (T0) | baseline всех примеров/спеков сохранён |
| G1 (T1–T2) | `[devices]` генерирует эквивалентный runtime; старые спеки без изменений |
| G2 (T3) | макросы (строковые и list-valued) проходят тесты, циклы/ошибки корректны |
| G3 (T4–T5) | SIF round-trip, миграция примеров, docs/tests зелёные |
