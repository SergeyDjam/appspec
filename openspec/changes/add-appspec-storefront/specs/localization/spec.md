## ADDED Requirements

### Requirement: LC-1 — Две локали

Движок MUST генерировать все языки из `languages` (по умолчанию `["en","ru"]`);
первый язык MUST быть primary и жить в корне, остальные — под `<lang>/`.

#### Scenario: default languages

- **GIVEN** конфиг без явного `languages`
- **WHEN** выполняется сборка
- **THEN** существуют `/index.html` и `/ru/index.html`
- **AND** `/index.html` имеет `lang="en"`

#### Scenario: один язык

- **GIVEN** `--lang en`
- **WHEN** выполняется сборка
- **THEN** каталог `public/ru/` не создаётся

### Requirement: LC-2 — Словари интерфейса

Строки интерфейса MUST храниться в `i18n/en.toml` и `i18n/ru.toml` и
подставляться через `t("key")`.

#### Scenario: кнопки карточки

- **GIVEN** ключи `action.start` и `action.source` переведены
- **WHEN** строится карточка пакета
- **THEN** в `en` кнопки называются `Start` и `Source`
- **AND** в `ru` — `Старт` и `Источник`
- **AND** факты (CID, версия) не переводятся

### Requirement: LC-3 — Переводы каталога

Каталог MAY содержать `i18n/<lang>.toml` и `i18n/<lang>.description.md`; при
отсутствии MUST использоваться primary-значение с warning.

#### Scenario: fallback на primary

- **GIVEN** нет `catalog/foo/i18n/ru.toml`
- **WHEN** выполняется сборка с `--lang en,ru`
- **THEN** `/ru/p/foo/` показывает primary `summary`
- **AND** отчёт содержит warning `missing_translation: foo/ru`

#### Scenario: строгий режим

- **GIVEN** отсутствует перевод и задан `--strict`
- **WHEN** выполняется сборка
- **THEN** сборка завершается ошибкой

### Requirement: LC-4 — Факты не переводятся

Имена, версии, `release`, `epoch`, `arch`, лицензии, хеши, даты, команды
`appspec …` MUST оставаться в исходном виде во всех локалях.

#### Scenario: версия в ru

- **GIVEN** пакет `foo:1.2.3-1`
- **WHEN** выполняется сборка с `--lang en,ru`
- **THEN** и `/p/foo/`, и `/ru/p/foo/` показывают `1.2.3-1`

### Requirement: LC-5 — Разметка языка

Каждая страница MUST иметь корректный атрибут `lang` и
`<link rel="alternate" hreflang>` на ту же страницу в других локалях.

#### Scenario: alternates

- **GIVEN** две локали и страница `/p/foo/`
- **WHEN** выполняется сборка
- **THEN** `/p/foo/` содержит `hreflang="ru"` со ссылкой `/ru/p/foo/`
- **AND** `/ru/p/foo/` содержит `hreflang="en"` со ссылкой `/p/foo/`

### Requirement: LC-6 — Переключатель без JS

Каждая страница MUST содержать видимую ссылку на ту же страницу в другой
локали, без JavaScript.

#### Scenario: переключение языка

- **GIVEN** пользователь на `/ru/p/foo/`
- **WHEN** он кликает по переключателю языка
- **THEN** браузер открывает `/p/foo/`
- **AND** для этого не загружается `.js`

### Requirement: LC-7 — Двуязычный sitemap

`sitemap.xml` MUST содержать все страницы обеих локалей с alternates.

#### Scenario: две локали в sitemap

- **GIVEN** `--lang en,ru` и пакет `foo`
- **WHEN** выполняется сборка
- **THEN** sitemap содержит `/p/foo/` и `/ru/p/foo/`
- **AND** каждая запись содержит `xhtml:link` с `hreflang`
