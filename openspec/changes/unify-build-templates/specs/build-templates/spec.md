## ADDED Requirements

### Requirement: TPL-1 — Резолвинг существующих вариантов

Любое существующее имя или алиас встроенного шаблона MUST разрешаться в
`TemplateProfile` и рендериться через единый встроенный шаблон.
Неизвестное имя MUST давать ошибку со списком доступных вариантов.
Если `[build].template` не задан, MUST сохраняться прежний выбор по
`[build.source].type` с fallback на `generic`.

#### Scenario: все имена и алиасы

- **GIVEN** спеки с `template` = `deb`, `tar`, `tgz`, `targz`, `apt`,
  `generic`, `rpm`, `alpine`, `alpine-slim`, `electron`, `electron-deb`,
  `full`, `full-xz`, `deb-ldd`, `ldd`, `qt-static`, `qt`, `appimage`,
  `appimage-light`, `appimage-slim`, `static`, `scratch`, `rpm-ldd`
- **WHEN** выполняется `appspec gen`
- **THEN** каждый вариант успешно рендерит Dockerfile
- **AND** алиасы дают эквивалентный профилю вывод

#### Scenario: неизвестный шаблон

- **GIVEN** `template = "no-such-template"`
- **WHEN** выполняется `appspec gen`
- **THEN** команда завершается ошибкой с именем неизвестного шаблона и
  списком известных вариантов

### Requirement: TPL-2 — Единый встроенный Dockerfile-шаблон

Встроенные Dockerfile-варианты MUST рендериться одним
`templates/Dockerfile.j2` с параметрами из Rust-реестра профилей.
Отдельные встроенные `Dockerfile.<variant>.j2` для 17 стандартных
вариантов MUST быть удалены. Special-шаблоны (`android-x11`, `appspec`,
`freecad`, `openttd`, `vibeprint`) MAY оставаться файловыми.

#### Scenario: состав встроенных шаблонов

- **GIVEN** дерево репозитория после миграции
- **WHEN** проверяется каталог `templates/`
- **THEN** встроенный Dockerfile-шаблон один — `templates/Dockerfile.j2`
- **AND** для всех 17 стандартных вариантов отсутствуют отдельные
  встроенные `.j2`-файлы
- **AND** `templates/Dockerfile.appspec.j2` и остальные special-шаблоны
  остаются доступными через обычный поиск

#### Scenario: добавление нового варианта

- **GIVEN** новый вариант с существующими осями (например, другая
  комбинация collector/extras)
- **WHEN** в реестр добавляется запись профиля
- **THEN** новый `[build].template` рендерится без добавления нового
  `.j2` файла

### Requirement: TPL-3 — Поведенческая совместимость вариантов

Рендер каждого существующего встроенного варианта MUST сохранять
наблюдаемое поведение baseline: порядок и назначение стадий, набор
пакетов, источник, collector-команды, busybox/CA/startscript/includes и
финальный слой. Нормализованный вывод (без комментариев и пустых строк)
MUST совпадать с baseline, кроме явно задокументированных исправлений.

#### Scenario: parity-проверка всех вариантов

- **GIVEN** фикстурные спеки для каждого семейства (`deb`, `rpm`, `tar`,
  `binary`, `apt`, `appimage`, `alpine`, `electron`, `ldd`, `static`,
  `scratch`, `full`)
- **WHEN** запускается parity-тест
- **THEN** нормализованный Dockerfile для каждого из 17 вариантов совпадает
  с сохранённым baseline
- **AND** тест сообщает имя варианта и первую различающуюся стадию/команду
  при расхождении

#### Scenario: специфичные параметры не теряются

- **GIVEN** спек с `[build.collect].includes`, `target_args`,
  `timeout_secs`, `[build.scratch.env]`, непустым `build.apt.extra` и
  `busybox_url`
- **WHEN** выполняется `appspec gen` для magicpak/ldd/static/alpine
  вариантов
- **THEN** соответствующие значения присутствуют в Dockerfile в тех же
  местах, что и в baseline

### Requirement: TPL-4 — Приоритет пользовательских шаблонов

Порядок поиска шаблонов MUST сохраняться: явный `template_file`, затем
`template_dir`/`APPSPEC_TEMPLATE_PATH`/XDG/`spec_dir/templates`/
`spec_dir` с именами `<name>.j2` и `Dockerfile.<name>.j2`, затем
встроенный профиль. Пользовательский файл с именем встроенного варианта
MUST перекрывать встроенный профиль.

#### Scenario: custom override встроенного варианта

- **GIVEN** в `template_dir` лежит `Dockerfile.deb.j2` с маркером
  `CUSTOM_OVERRIDE` и спек с `template = "deb"`, `template_dir = "..."`
- **WHEN** выполняется `appspec gen`
- **THEN** сгенерированный Dockerfile содержит `CUSTOM_OVERRIDE`
- **AND** встроенный профиль `deb` не используется

#### Scenario: template_file и special-шаблоны

- **GIVEN** спек с `template_file = "templates/Dockerfile.appspec.j2"`
  или `template = "android-x11"`, `template_dir = "../templates"`
- **WHEN** выполняется `appspec gen`
- **THEN** рендерится указанный файл без изменения поведения

### Requirement: TPL-5 — Понятные ошибки несовместимых осей

При несовместимой комбинации профиля и входных данных (например,
`electron` с неподдерживаемым `source.type`) рендер MUST завершаться
ошибкой с именем профиля и указанием допустимых значений; ошибка MUST NOT
содержать сырой необработанный Jinja-контекст.

#### Scenario: несовместимый source для electron

- **GIVEN** спек с `template = "electron"` и `source.type = "rpm"`
- **WHEN** выполняется `appspec gen`
- **THEN** команда завершается ошибкой
- **AND** сообщение содержит имя профиля `electron` и допустимые source
  типы

### Requirement: TPL-6 — Детерминированный рендер и тестируемость

Рендер единого шаблона MUST быть детерминированным: одинаковый спек даёт
байт-идентичный Dockerfile при повторных запусках. Все встроенные профили
MUST иметь автоматические тесты рендера/паритета.

#### Scenario: повторный рендер

- **GIVEN** один и тот же спек для любого встроенного профиля
- **WHEN** `appspec gen` выполняется дважды
- **THEN** содержимое `Dockerfile.<name>` байт-идентично
- **AND** golden/parity-тест проходит в CI

### Requirement: TPL-7 — Документация и обратная совместимость пользователей

`docs/templates.md`, `docs/spec.md`, README/README_ru и CHANGELOG MUST
описывать новую архитектуру профилей, список сохраняемых вариантов и
приоритет custom-шаблонов. Значения `[build].template`, используемые в
существующих спеках/примерах, MUST продолжать работать без изменений.

#### Scenario: существующий спек не требует правок

- **GIVEN** любой существующий `examples/*.appspec` с `template = "..."`
- **WHEN** проект обновлён до новой архитектуры
- **THEN** `appspec gen` работает без изменения `.appspec`
- **AND** имя варианта остаётся в документации и списке доступных профилей
