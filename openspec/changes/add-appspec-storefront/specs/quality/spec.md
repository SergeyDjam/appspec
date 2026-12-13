## ADDED Requirements

### Requirement: QL-1 — Безопасность

Движок MUST проходить тесты на XSS, `javascript:` URL, path traversal,
symlink escape и Content-Security-Policy.

#### Scenario: XSS в описании

- **GIVEN** метаданные содержат `<script>alert(1)</script>`
- **WHEN** выполняется сборка
- **THEN** ресурс не содержит исполняемого `<script>`

#### Scenario: CSP

- **GIVEN** сборка с `--no-runtime` без `--search`
- **WHEN** открывается любая страница
- **THEN** в `<head>` есть CSP с `script-src 'none'`
- **AND** при включённом рантайме — `script-src 'self'`
- **AND** `connect-src` ограничен настроенными источниками

### Requirement: QL-2 — Доступность

Страницы MUST иметь skip-link, семантические `header/nav/main/footer`,
видимый focus и контраст AA; у всех изображений MUST быть непустой `alt`.

#### Scenario: пропущенный alt

- **GIVEN** скриншот без `alt` и флаг `--strict`
- **WHEN** выполняется сборка
- **THEN** сборка завершается ошибкой

### Requirement: QL-3 — Бюджеты

CSS MUST быть ≤ 30 KiB, HTML страницы пакета MUST быть ≤ 150 KiB без
изображений, `runtime.js` MUST быть ≤ 20 KiB, `site.js` (поиск) MUST быть
≤ 5 KiB; суммарный JS MUST быть ≤ 25 KiB.

#### Scenario: проверка бюджета

- **GIVEN** фикстурный репозиторий и каталог
- **WHEN** выполняется сборка
- **THEN** размеры файлов укладываются в бюджеты

### Requirement: QL-4 — Отсутствие внешних зависимостей

Выход MUST NOT содержать запросов к внешним CDN или шрифтам.

#### Scenario: проверка URL

- **GIVEN** сгенерированное дерево
- **WHEN** проверяются HTML и CSS
- **THEN** все `src`/`href` ресурсов — локальные (кроме ссылок на homepage/source пакета)

### Requirement: QL-5 — Минимальный JavaScript

При включённом рантайме выход MUST содержать один vanilla `runtime.js` без
фреймворков; `--no-runtime` MUST давать сборку без `.js` (кроме `--search`,
где допускается отдельный `site.js` ≤ 5 KiB).

#### Scenario: поиск и рантайм без фреймворка

- **GIVEN** `--search` и рантайм включён
- **WHEN** проверяются JS-файлы
- **THEN** нет `import`, `require` или CDN-ссылок
- **AND** каждый файл укладывается в свой бюджет

#### Scenario: сборка без рантайма

- **GIVEN** `--no-runtime` без `--search`
- **WHEN** проверяется выход
- **THEN** `.js`-файлов нет

### Requirement: QL-7 — Безопасный клиентский рендер

Рантайм MUST экранировать недоверенные значения, MUST NOT использовать
`innerHTML` с ними и MUST применять allowlist схем URL; несовместимая схема
данных MUST приводить к баннеру и SSG-базе.

#### Scenario: XSS в рантайме

- **GIVEN** метаданные содержат `<script>` и `javascript:`-ссылку
- **WHEN** рантайм строит карточку
- **THEN** скрипт не исполняется
- **AND** ссылка с запрещённой схемой не становится кликабельной

### Requirement: QL-6 — Воспроизводимость

MUST существовать тест, сравнивающий хеши двух сборок, и тест drift-обнаружения
`--check`.

#### Scenario: детерминизм в CI

- **GIVEN** две сборки из одной фикстуры
- **WHEN** выполняется тест
- **THEN** хеши всех файлов совпадают
