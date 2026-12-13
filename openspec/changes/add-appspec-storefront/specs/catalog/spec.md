## ADDED Requirements

### Requirement: CT-1 — Схема каталога

Движок MUST читать `catalog/<name>/catalog.toml` схемы 1 и MUST отвергать
неизвестные фактовые поля.

#### Scenario: корректный каталог

- **GIVEN** `catalog/foo/catalog.toml` с `[app]` и `[[screenshots]]`
- **WHEN** выполняется сборка
- **THEN** данные каталога 적용ены к пакету `foo`

#### Scenario: неизвестное поле

- **GIVEN** в `catalog.toml` есть неизвестный ключ
- **WHEN** выполняется `--strict` сборка
- **THEN** сборка завершается с указанием файла и ключа

### Requirement: CT-2 — Приоритет слияния

Репозиторий MUST быть авторитетным для фактов; каталог MAY задавать только
presentation-поля согласно таблице слияния ТЗ.

#### Scenario: конфликт summary

- **GIVEN** summary в `meta.json` и другое summary в каталоге
- **WHEN** выполняется сборка
- **THEN** на странице используется summary из каталога
- **AND** версия и лицензия остаются из репозитория

#### Scenario: конфликт лицензии

- **GIVEN** лицензия в каталоге не совпадает с репозиторием
- **WHEN** выполняется сборка
- **THEN** выдаётся warning; с `--strict` — ошибка

### Requirement: CT-3 — Скриншоты

Движок MUST копировать и при необходимости масштабировать изображения в
`assets/shots/<name>/`, сохранять порядок из `catalog.toml` и требовать
непустой `alt`.

#### Scenario: два скриншота

- **GIVEN** пакет `foo` с двумя записями `[[screenshots]]`
- **WHEN** выполняется сборка
- **THEN** два файла лежат в `public/assets/shots/foo/`
- **AND** на странице они идут в порядке из каталога
- **AND** у каждого изображения непустой `alt`

#### Scenario: отсутствует alt

- **GIVEN** скриншот без `alt`
- **WHEN** выполняется `--strict` сборка
- **THEN** сборка завершается ошибкой с именем файла

### Requirement: CT-4 — Валидация путей

Отсутствующий файл, путь вне каталога, неподдерживаемый формат и дубликаты
MUST давать ошибку (или warning без `--strict`).

#### Scenario: symlink escape

- **GIVEN** `catalog/foo/screenshots/01.png` — symlink за пределы каталога
- **WHEN** выполняется сборка
- **THEN** ссылка отклоняется и файл не копируется

### Requirement: CT-5 — Markdown-описание

`description.md` MUST рендериться в HTML на этапе сборки; raw HTML MUST
экранироваться.

#### Scenario: таблица в описании

- **GIVEN** `description.md` с таблицей и code block
- **WHEN** выполняется сборка
- **THEN** HTML содержит `<table>` и `<pre><code>`

### Requirement: CT-6 — Осиротевшие записи

Каталог для несуществующего пакета MUST давать warning; с `--strict` — ошибку.

#### Scenario: лишний каталог

- **GIVEN** `catalog/ghost/` нет в `index.json`
- **WHEN** выполняется сборка
- **THEN** в отчёте есть `orphan_catalog: ghost`

### Requirement: CT-7 — Локализованный каталог

Каталог MAY содержать `i18n/<lang>.toml` и `i18n/<lang>.description.md` для
`display_name`, `summary` и подписей скриншотов.

#### Scenario: русский summary

- **GIVEN** `catalog/foo/i18n/ru.toml` с `summary`
- **WHEN** выполняется сборка с `--lang en,ru`
- **THEN** страница `/ru/p/foo/` показывает русский summary
- **AND** страница `/p/foo/` показывает primary summary
