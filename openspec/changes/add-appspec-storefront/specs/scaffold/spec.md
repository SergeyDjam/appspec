## ADDED Requirements

### Requirement: SC-1 — Команда `init`

Движок MUST предоставлять `appspec site init` (в standalone — `appspec-site
init`), создающую каркас сайта: `site.toml`, `templates/site/`,
`assets/`, `i18n/`, пустой `catalog/` и `.nojekyll`.

#### Scenario: создание каркаса

- **GIVEN** пустой каталог
- **WHEN** выполняется `appspec site init --source https://repo.example.org --out ./site`
- **THEN** создаётся `./site/site.toml` с источником и `refresh`
- **AND** создаётся минимальный набор шаблонов и ассетов
- **AND** команда возвращает 0

### Requirement: SC-2 — Первичные настройки

`init` MUST записывать в `site.toml` как минимум: `[source].kind`
(`local|http|ipns`), источник (`root`/`url`/`ipns`), `ipns_gateway` при IPNS,
`[runtime].refresh`, `languages`, `out`.

#### Scenario: HTTP-источник

- **GIVEN** `--source https://repo.example.org --refresh 1h`
- **WHEN** выполняется `init`
- **THEN** `site.toml` содержит `kind = "http"`, `url = "https://repo.example.org"`
- **AND** `[runtime].refresh = "1h"`

#### Scenario: IPNS-источник

- **GIVEN** `--source ipns://k51… --ipns-gateway https://dweb.link`
- **WHEN** выполняется `init`
- **THEN** `site.toml` содержит `kind = "ipns"`, `ipns = "k51…"`
- **AND** `ipns_gateway = "https://dweb.link"`

### Requirement: SC-3 — Валидация источника

`init` MUST отклонять некорректный источник (неизвестная схема, пустой URL,
IPNS без gateway) с кодом 2 и понятным сообщением, не создавая частичный
каркас.

#### Scenario: неизвестная схема

- **GIVEN** `--source ftp://example.org/repo`
- **WHEN** выполняется `init`
- **THEN** код возврата 2
- **AND** `site.toml` не создан

### Requirement: SC-4 — Идемпотентность и `--force`

Повторный `init` MUST NOT перезаписывать существующий `site.toml` без
`--force`; с `--force` MUST перезаписывать настройки, сохраняя пользовательские
шаблоны и каталог презентации.

#### Scenario: повторный запуск

- **GIVEN** уже созданный каркас с изменённым `site.toml`
- **WHEN** выполняется `init` без `--force`
- **THEN** существующий `site.toml` не изменяется
- **AND** команда сообщает, что файл уже существует

### Requirement: SC-5 — Каркас собирается и проверяется

Сразу после `init` MUST работать `build` и `check` на настроенном источнике (с
учётом доступности сети или `--index-only`).

#### Scenario: init → build → check

- **GIVEN** `init` выполнен для локального фикстурного репозитория
- **WHEN** выполняются `build` и `check`
- **THEN** оба возвращают 0
- **AND** выход содержит `index.html`, `data/catalog.json`, `sitemap.xml`
