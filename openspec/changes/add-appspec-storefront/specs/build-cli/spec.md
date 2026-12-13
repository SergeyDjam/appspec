## ADDED Requirements

### Requirement: BC-1 — Команды

Движок MUST предоставлять `appspec site init`, `appspec site build` и
`appspec site check` (в standalone-проекте — `appspec-site init/build/check`).

#### Scenario: сборка

- **GIVEN** валидный конфиг и репозиторий
- **WHEN** выполняется `appspec site build --config site.toml`
- **THEN** создаётся выходной каталог
- **AND** команда возвращает 0

#### Scenario: каркас

- **GIVEN** пустой каталог и `--source https://repo.example.org`
- **WHEN** выполняется `appspec site init --out ./site`
- **THEN** создаётся `./site/site.toml` и минимальный каркас
- **AND** команда возвращает 0

### Requirement: BC-2 — Приоритет конфигурации

CLI MUST переопределять `site.toml`, который MUST переопределять defaults.

#### Scenario: page-size

- **GIVEN** в конфиге `page_size = 10` и передан `--page-size 25`
- **WHEN** выполняется сборка
- **THEN** используется 25

### Requirement: BC-3 — Детерминизм

Два прогона с одинаковыми входами MUST давать байт-идентичное дерево файлов;
дата сборки MUST NOT браться из системного времени.

#### Scenario: повторная сборка

- **GIVEN** сборка в `out/a` и повторная сборка в `out/b`
- **WHEN** сравниваются деревья
- **THEN** списки файлов и sha256 каждого файла совпадают

### Requirement: BC-4 — Проверка выхода

`--check` MUST рендерить дерево в память/временный каталог, MUST NOT писать в `--out` и MUST
возвращать 1 при расхождении.

#### Scenario: актуальный выход

- **GIVEN** выход собран из текущего индекса
- **WHEN** выполняется `appspec site check --out public`
- **THEN** код возврата 0

#### Scenario: устаревший выход

- **GIVEN** `index.json` изменён после сборки
- **WHEN** выполняется `appspec site check --out public`
- **THEN** код возврата 1 и отчёт называет изменившиеся файлы
- **AND** `public/` не изменён

### Requirement: BC-5 — Безопасная очистка

`--clean` MUST удалять только файлы внутри канонического `--out`.

#### Scenario: выход вне рабочего каталога

- **GIVEN** `--out /tmp/site-out`
- **WHEN** выполняется сборка с `--clean`
- **THEN** файлы за пределами `/tmp/site-out` не удаляются

### Requirement: BC-6 — JSON-отчёт

`--json` MUST печатать машиночитаемый отчёт с пакетами, версиями, skip,
warnings и длительностью.

#### Scenario: отчёт о пропуске

- **GIVEN** один пакет без метаданных
- **WHEN** выполняется сборка с `--json`
- **THEN** отчёт содержит запись `skipped` с причиной `meta_missing`

### Requirement: BC-7 — Коды возврата

Коды MUST быть: `0` — успех, `1` — drift/валидация/источник, `2` — ошибка
использования CLI.

#### Scenario: неизвестный флаг

- **GIVEN** передан `--unknown`
- **WHEN** запускается CLI
- **THEN** код возврата 2

### Requirement: BC-8 — Флаги рантайма и источника

`build` MUST поддерживать `--runtime`/`--no-runtime`, `--refresh`,
`--ipns-gateway` и `--source`; CLI MUST переопределять `site.toml`.

#### Scenario: отключение рантайма

- **GIVEN** в конфиге `[runtime].enabled = true` и передан `--no-runtime`
- **WHEN** выполняется сборка
- **THEN** `runtime.js` не генерируется
- **AND** CSP не содержит `script-src 'self'` (если поиск выключен)

#### Scenario: refresh из CLI

- **GIVEN** в конфиге `refresh = "60m"` и передан `--refresh 2h`
- **WHEN** выполняется сборка
- **THEN** рантайм использует интервал `2h`
