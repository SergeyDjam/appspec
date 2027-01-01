## ADDED Requirements

### Requirement: MAC-1 — Совместимость существующих макросов

Существующий синтаксис RPM-style макросов
(`%{name}`, `%{?name}`, `%{name:default}`, `%%`), встроенные макросы
(`name`, `version`, `bin`, `base`, `arch`, `_prefix`, `_bindir`, `_sbindir`,
`_libdir`, ...) и пользовательская секция `[macros]` MUST сохраняться без
изменения поведения. Предел вложенности/защита от циклов MUST
сохраняться.

#### Scenario: старые спеки с макросами

- **GIVEN** существующая спека с `%{name}`/`%{version}` и `[macros]`
- **WHEN** выполняется `appspec gen`
- **THEN** результат совпадает с baseline
- **AND** `%{...}` корректно раскрывается в `setup`/`entry`/путях

### Requirement: MAC-2 — Встроенные макросы путей и setup-фрагментов

Движок MUST предоставлять встроенные макросы для частых путей устройств
и runtime-среды (`%{_dev_dri}`, `%{_dev_snd}`, `%{_dev_kvm}`,
`%{_dev_tun}`, `%{_dev_fuse}`, `%{_dev_shm}`, `%{_x11_socket}`,
`%{_runtime_dir}`, `%{_pulse_socket}`, `%{_dbus_socket}` и др.) и
типовых setup-фрагментов (`%{_setup_xdg}`, `%{_setup_dbus_session}`,
`%{_setup_electron}`, `%{_setup_home}` — точный список фиксируется в
docs/macros.md). Они MUST быть документированы и доступны наравне с
пользовательскими макросами.

#### Scenario: использование path/setup макросов

- **GIVEN** спека с `setup = "%{_setup_xdg}\n..."` или bind через
  `%{_dev_dri}`
- **WHEN** выполняется `appspec gen`
- **THEN** макросы раскрываются в ожидаемые пути/команды
- **AND** неизвестный макрос без `?`/default остаётся видимым для
  диагностики

### Requirement: MAC-3 — List-valued макросы для повторяющихся массивов

Секция `[macros]` MUST поддерживать значения-массивы строк (наряду со
строковыми). Если элемент массива в секции спека целиком равен
`%{name}` и макрос является массивом, при раскрытии MUST происходить
flatten-включение его элементов в целевой массив (пакеты, `binds`,
`env_passthrough`, `includes` и т.п.). Строковые макросы продолжают
работать как строки. Ошибки типов, вложенные массивы и циклы MUST давать
понятную ошибку с именем макроса; лимит проходов сохраняется.

#### Scenario: список пакетов через макрос

- **GIVEN**:
  ```toml
  [macros]
  gui_packages = ["dbus", "dbus-x11", "fonts-dejavu-core"]

  [build.apt]
  extra = ["%{gui_packages}", "libgtk-3-0"]
  ```
- **WHEN** выполняется `appspec gen`
- **THEN** effective `build.apt.extra` содержит `dbus`, `dbus-x11`,
  `fonts-dejavu-core`, `libgtk-3-0` в детерминированном порядке
- **AND** строковый макрос `%{name}` внутри элемента продолжает работать

#### Scenario: цикл или неверный тип

- **GIVEN** `[macros] a = "%{b}"`, `b = "%{a}"` или макрос-таблица в
  массиве
- **WHEN** выполняется `appspec gen`
- **THEN** команда завершается ошибкой с именем макроса/секции и без
  зависания

### Requirement: MAC-4 — Единый слой раскрытия и диагностики

Макросы, `[devices]` и семантические пресеты MUST раскрываться в едином
пайплайне до генерации Dockerfile/launcher. Ошибки раскрытия MUST
содержать путь к спеку, имя макроса/секции и допустимые значения;
`appspec gen`/диагностический режим MUST позволять увидеть effective
`binds`/env/setup после раскрытия.

#### Scenario: диагностика effective-значений

- **GIVEN** спека с `[macros]`, `[devices]` и ручными `binds`
- **WHEN** выполняется `appspec gen` (или диагностический флаг)
- **THEN** видно итоговые bind/env/setup после раскрытия и источник
  (macro/device/explicit) либо документированный эквивалент

### Requirement: MAC-5 — Документация и примеры

`docs/macros.md` MUST содержать синтаксис, список встроенных макросов,
правила list-valued раскрытия и ограничения. `docs/spec.md` MUST
описывать `[devices]`, таблицу раскрытия, merge/precedence и escape
hatch. Мигрированные `examples/*.appspec` MUST демонстрировать новый
стиль и проходить parity-проверки.

#### Scenario: пример из документации

- **GIVEN** пример миграции GUI-спека из `docs/spec.md`
- **WHEN** он копируется как `.appspec` и запускается `appspec gen`
- **THEN** команда успешна и генерирует launcher с ожидаемыми
  bind/env/setup
