## ADDED Requirements

### Requirement: RD-1 — Шаблоны с autoescape

Движок MUST рендерить страницы через `minijinja` с autoescape для HTML и MUST
использовать шаблоны `base`, `index`, `package`, `list`, `404`, `macros`.

#### Scenario: экранирование имени

- **GIVEN** summary содержит `<script>alert(1)</script>`
- **WHEN** выполняется сборка
- **THEN** HTML содержит экранированный текст
- **AND** не содержит исполняемого тега `<script>`

### Requirement: RD-2 — Markdown

Длинные описания MUST рендериться `pulldown-cmark` с таблицами, списками,
кодом и сносками.

#### Scenario: код и таблица

- **GIVEN** `description.md` содержит таблицу и fenced code block
- **WHEN** выполняется сборка
- **THEN** HTML содержит `<table>` и `<pre><code>`

### Requirement: RD-3 — Санитизация

Raw HTML MUST экранироваться; URL MUST проверяться по allowlist
`http`, `https`, `ipfs`, `ipns`, `appspec`, `mailto`.

#### Scenario: javascript: в ссылке

- **GIVEN** `url` пакета равен `javascript:alert(1)`
- **WHEN** выполняется сборка
- **THEN** ссылка не попадает в HTML как `href`

#### Scenario: raw HTML в Markdown

- **GIVEN** описание содержит `<img onerror=...>`
- **WHEN** выполняется сборка
- **THEN** строка выведена как текст

### Requirement: RD-4 — Ассеты

Движок MUST копировать CSS/SVG/PNG, генерировать thumbnails и MUST NOT
ссылаться на внешние CDN.

#### Scenario: иконка пакета

- **GIVEN** у пакета есть `icon.png` в репозитории
- **WHEN** выполняется сборка
- **THEN** файл скопирован в `public/assets/icons/`
- **AND** страница ссылается на локальный путь

### Requirement: RD-5 — SEO-разметка

Страницы MUST содержать `title`, meta description, canonical, OpenGraph и
Twitter card; страница пакета MUST содержать JSON-LD `SoftwareApplication`.

#### Scenario: метаданные пакета

- **GIVEN** пакет `foo` версии `1.0-1`
- **WHEN** выполняется сборка
- **THEN** `public/p/foo/index.html` содержит JSON-LD с `name = foo`
- **AND** `rel="canonical"` указывает на `--base-url`

#### Scenario: описание сайта не подменяет пакет

- **GIVEN** у пакета нет summary, а у сайта задан `[site].description`
- **WHEN** строится страница пакета
- **THEN** `meta description`/OG содержат факты пакета (имя, версия, arch)
- **AND** описание сайта не попадает в метаданные пакета

### Requirement: RD-8 — История версий

История версий MUST находиться в конце страницы пакета. Три последние версии
MUST быть видны всегда, в порядке от актуальной к самой старой; более старые
версии MUST быть свёрнуты в `<details>`/`<summary>`. Ссылки
(homepage/source/documentation) MUST находиться выше истории версий.

#### Scenario: три видимых и остальные в спойлере

- **GIVEN** пакет с версиями `1.0-1` … `1.5-1`
- **WHEN** открывается `/p/<name>/`
- **THEN** видимая таблица содержит `1.5-1`, `1.4-1`, `1.3-1` и не содержит `1.2-1`
- **AND** `1.5-1` идёт раньше `1.4-1`
- **AND** `<details>` содержит `1.2-1`, `1.1-1`, `1.0-1`
- **AND** `<summary>` содержит число старых версий
- **AND** блок ссылок расположен выше истории версий

#### Scenario: ровно три версии

- **GIVEN** пакет с тремя версиями
- **WHEN** открывается `/p/<name>/`
- **THEN** все три видны
- **AND** спойлер `<details>` не выводится

### Requirement: RD-6 — Галерея без JS

Просмотр скриншотов MUST работать через CSS `:target`; без JS страница MUST
оставаться навигируемой.

#### Scenario: открытие скриншота

- **GIVEN** страница пакета с двумя скриншотами и без `--search`
- **WHEN** пользователь кликает по миниатюре
- **THEN** full-size изображение показывается overlay-блоком через `:target`
- **AND** закрытие работает ссылкой без JavaScript

### Requirement: RD-9 — Метаданные пакета

Кнопка «Метаданные» на странице пакета MUST вести на
`data/packages/<name>.json` с метаданными только этого пакета и MUST NOT
вести на общий `data/catalog.json`.

#### Scenario: метаданные одного пакета

- **GIVEN** пакет `foo` с двумя версиями
- **WHEN** открывается `/p/foo/`
- **THEN** ссылка ведёт на `data/packages/foo.json`
- **AND** файл содержит `name = foo`, `latest` и массив `versions`
- **AND** в файле нет списка всех пакетов сайта

### Requirement: RD-7 — Кнопки карточки

Карточка MUST содержать кнопку «Источник» (если известен URL) и кнопку
«Старт» со ссылкой `appspec://<cid>` при наличии IPFS CID. Обработчик
`appspec://<cid>` сам скачивает и запускает пакет, поэтому отдельные кнопки
установки и запуска MUST NOT выводиться. Схема `appspec` MUST быть в
allowlist и MUST NOT подменяться `javascript:`.

#### Scenario: кнопка «Старт»

- **GIVEN** пакет `foo` с `ipfs_cid = "bafkrei…"`
- **WHEN** строится карточка
- **THEN** есть ссылка `appspec://bafkrei…`
- **AND** у ссылки видимый текст «Старт» (локализовано)
- **AND** отдельных кнопок «Установить»/«Запустить» нет

#### Scenario: кнопка источника

- **GIVEN** у пакета `source = "https://example.org/foo"`
- **WHEN** строится карточка
- **THEN** есть ссылка «Источник» на этот URL
- **AND** ссылка открывается в новой вкладке с `rel="noopener"`

#### Scenario: запрещённая схема

- **GIVEN** `ipfs_cid` содержит `javascript:alert(1)`
- **WHEN** строится карточка
- **THEN** кнопка «Старт» не выводится
- **AND** в HTML нет `javascript:`
