# Desktop-витрина appspec на чистом Rust (ТЗ)

> **Статус:** реализовано в 0.6.54 (opt-in feature `desktop`:
> `eframe`/`egui` + `resvg`); витрина-сайт (`appspec site init/build/check`),
> GitHub Pages и ручной workflow `pages.yml` сохранены без изменений.

## Why

Сейчас витрина `appspec site` работает только как сайт: её открывают в
браузере по HTTP(S), нужна браузерная вкладка/адресная строка и браузерный
движок (HTML/CSS/JS, fetch, CSP, mixed content).

Нужно то же самое содержимое и поведение витрины, но как обычное оконное
приложение рабочего стола, реализованное **на чистом Rust**: без WebKitGTK,
WebView, Chromium/Electron, GTK/Qt, Node.js и без встроенного браузерного
движка. Окно рисует нативная Rust-GUI по той же модели данных и тем же
правилам, что и сайт:

- та же модель данных (`index.json`, `meta.json`, `data/catalog.json`
  schema 1, `search.json`), тот же приоритет «репозиторий — факты, каталог —
  презентация»;
- тот же слой `appspec::site` (конфиг, источники, каталог, i18n, Markdown,
  навигация, иконки, безопасность);
- те же источники (`local`, `http`, `ipns`, `ipfs`) и упорядоченные
  IPFS/IPNS-gateway'и с fallback, retry/backoff и понятными ошибками;
- то же обновление данных: `ETag`/`If-None-Match`/`index.updated`, сверка
  состава, ручное обновление, пауза при скрытом/свёрнутом окне, индикатор
  «обновлено N минут назад», last-known-good кэш;
- те же локали `en`/`ru`, поиск, иконки theSVG, RSS/Atom, no-runtime режим,
  детерминизм и `--check` для сайта;
- те же действия `appspec://<cid>` (Start) и `appspec://<cid>?=install`
  (Install): в ссылке только CID и действие, клиент использует свои
  настройки репозитория/IPFS/gateway;
- те же правила безопасности: allowlist схем URL (`http`, `https`, `ipfs`,
  `ipns`, `appspec`, `mailto`), проверка имён пакетов, запрет raw HTML в
  Markdown, защита от path traversal/symlink-escape; плюс в desktop вообще
  нет исполнения HTML/JS.

## Goals

1. Открывать ту же витрину в нативном окне рабочего стола одной командой
   `appspec site desktop` (desktop-enabled сборка `appspec`).
2. Реализовать окно и UI полностью на чистом Rust (нативные виджеты/рендер,
   без системного WebView/WebKitGTK/GTK/Qt/Chromium/Node.js).
3. Переиспользовать общий слой `appspec::site` (модель, источники, каталог,
   i18n, Markdown, поиск, gateway, безопасность), чтобы desktop и сайт не
   расходились по содержимому и правилам.
4. Сохранить все существующие источники, приоритет конфигурации
   (`CLI > site.toml > defaults`), env-переменные и XDG-кэши.
5. Работать офлайн для локального источника; для удалённых источников —
   обновление в фоне, fallback по gateway'ям и last-known-good кэш между
   запусками.
6. Обеспечить desktop-навигацию: внутренние переходы в окне, внешние
   `http(s)`/`mailto` — в системном браузере/почтовом клиенте,
   `appspec://…` — через существующую логику appspec с видимым результатом и
   ошибкой.
7. Не ломать headless CLI, статические musl-сборки, SIF, `.deb`/`.rpm` и
   релизный CI: desktop-режим включается отдельно (opt-in feature/сборка).
8. Дать проверяемые acceptance-критерии и тесты паритета модели/контента с
   сайтом.

## Non-goals

- Замена сайта, GitHub Pages, `pages.yml` или `appspec site build/check`.
- Использование WebKitGTK, WebView (`wry`/`tao`), Electron/Chromium,
  GTK/Qt, Node.js, встроенного JS-движка или HTML-рендерера.
- Отдельная витрина/отдельные правила презентации/отдельный каталог для
  desktop.
- Собственный менеджер пакетов/загрузчик в обход `appspec scheme`/
  `appspec run`/`appspec install`.
- Автообновление самого desktop-приложения, магазин приложений, аккаунты,
  платежи, рейтинги.
- Изменение формата ссылок `appspec://<cid>` / `appspec://<cid>?=install`
  или добавление в них repo/gateway-параметров.
- Обязательная поддержка Windows/macOS в v1 (целевая платформа — Linux
  X11/Wayland; другие ОС могут поддерживаться, но не входят в AC v1).
- Автоматическая публикация desktop-пакета во все релизные артефакты в
  рамках этого change (сначала opt-in сборка; упаковка — отдельное решение).

## What changes

**ADDED — команда `appspec site desktop`.** Открывает нативное окно с
витриной. Принимает те же параметры конфигурации/источника, что и
`appspec site build` (`--config`, `--out`, `--source`, `--root`, `--from`,
`--catalog`, `--lang`, `--refresh`, `--ipns-gateway`/`--gateway`,
`--runtime`/`--no-runtime`, `--search`, `--thesvg` и т.д.), при необходимости
сама собирает модель/вывод в `--out` или в пользовательский кэш
(`$XDG_CACHE_HOME/appspec/site-desktop/...`) и открывает окно. Команда
доступна только в desktop-enabled сборке; в обычной/статической сборке
возвращает понятную ошибку с подсказкой, как собрать desktop-версию.

**ADDED — чистая Rust-оконная оболочка.** Отдельное окно с заголовком,
минимальным размером, стандартными кнопками окна, историей назад/вперёд,
перезагрузкой данных и масштабированием; без вкладок и адресной строки.
UI строится нативными pure-Rust виджетами/рендером (рекомендуется
`iced`/`egui` + `wgpu`/софт-рендер; без WebView/GTK/Qt/Chromium). Иконки
SVG растрируются pure-Rust (`resvg`/`usvg`), изображения — `image`;
Markdown — `pulldown-cmark` в нативные блоки/инлайн-элементы.

**ADDED — общий слой `appspec::site` для двух frontend'ов.** Слой данных
(конфиг, источники, `SitePackage`, presentation-каталог, i18n, Markdown,
nav, поиск, data contract `data/catalog.json` schema 1 / `search.json`)
используется и генератором сайта (HTML/minijinja), и desktop-UI (нативные
экраны). Desktop повторяет маршруты/экраны витрины: главная с
featured/newest/categories/tags/letters, страница пакета с фактами,
версиями, скриншотами, описанием, зависимостями и командами, история версий,
категории/теги/буквы, поиск, 404/fallback, переключатель `en`/`ru`.

**ADDED — desktop-рантайм и действия.** Обновление модели в фоновом
потоке без блокировки UI: те же `ETag`/`index.updated`, сверка состава,
ручное обновление, индикатор «обновлено», пауза при свёрнутом/скрытом окне,
возобновление с немедленным refresh, last-known-good в XDG-кэше. Внутренние
переходы — в стеке навигации окна; внешние `http(s)`/`mailto` — системным
обработчиком; `appspec://` — существующей логикой appspec с показом
прогресса/результата/ошибки.

**ADDED — безопасность без браузерного движка.** Исполнения HTML/JS нет
вообще; сохраняются allowlist схем URL, валидация имён пакетов, проверка
путей/симлинков при чтении репозитория/каталога/иконок/скриншотов,
ограничение доступа к файлам каноническими каталогами и безопасный
Markdown-рендер.

**ADDED — совместимость и тесты.** Desktop-режим opt-in и не добавляет
GUI/WebView-зависимостей в default/static/SIF сборки. Тесты паритета
модели/контента/поиска с `site build`, config/cache, навигационной
политики, `appspec://`, refresh/gateway, security; smoke desktop-сборки.

## Impact

- Rust: опциональный feature/крейт desktop-UI, новые pure-Rust зависимости
  (GUI/окно/рендер, `resvg` для SVG); в default/static/SIF-сборках не
  используются. MSRV/версии зависимостей фиксируются при реализации.
- Существующий `appspec::site` разделяется на слой модели/источников и
  HTML-frontend без изменения поведения сайта и его вывода.
- Новые XDG-каталоги: кэш desktop-витрины и состояние окна; репозиторий и
  `site.toml` не изменяются.
- Существующие релизные артефакты и CI не меняются (desktop-сборка
  добавляется отдельным opt-in шагом/артефактом при необходимости).
- Документация: `docs/site.md`, README/README_ru, CHANGELOG, roadmap,
  openspec.

## Requirements (observable)

- **DSK-1:** `appspec site desktop` открывает нативное окно на чистом Rust
  (без WebKitGTK/WebView/Chromium/GTK/Qt/Node) и показывает ту же витрину:
  для одинаковых входов модель/факты/презентация/i18n/поиск совпадают с
  `appspec site build`, а `data/catalog.json`/`search.json` соответствует
  schema 1; отдельных desktop-правил презентации нет.
- **DSK-2:** Команда использует ту же конфигурацию (`site.toml`, CLI, env),
  автосборку/кэш модели/вывода и локальные XDG-пути; локальный источник
  работает офлайн; ошибки сборки/конфигурации возвращают ненулевой код и
  понятное сообщение.
- **DSK-3:** Рантайм сохраняет поведение витрины: `index.json` определяет
  состав карточек, repo↔catalog приоритет, `ETag`/`index.updated`, сверка
  состава, поиск, `en`/`ru`, иконки; polling паузится при скрытом/свёрнутом
  окне и возобновляется с refresh; last-known-good переживает перезапуск.
- **DSK-4:** Внутренние переходы остаются в окне; внешние
  `http(s)`/`mailto` — системным обработчиком; `appspec://<cid>` и
  `appspec://<cid>?=install` выполняют те же действия с теми же правилами
  CID+action и настройками клиента; результат/ошибка видимы пользователю.
- **DSK-5:** Gateway'и используются в том же порядке с fallback/retry/
  backoff; параметры `[runtime] proxy`/HTTP-gateway'и обрабатываются по тем
  же правилам, что в витрине, без браузерных ограничений mixed content.
- **DSK-6:** Безопасность: нет исполнения HTML/JS; экранирование/безопасный
  Markdown, allowlist схем, запрет `javascript:`, защита от path traversal и
  symlink-escape, доступ к файлам только в разрешённых канонических
  каталогах; `appspec://` и внешний opener получают только валидированные
  URL.
- **DSK-7:** Desktop-режим opt-in: сборка без desktop feature, статические
  musl-бинарники, SIF, `.deb`/`.rpm` и сайт работают как раньше; в сборке без
  desktop feature команда даёт понятную ошибку и ненулевой код.
- **DSK-8:** Оконная оболочка: заголовок, минимальный размер, resize,
  back/forward/reload/refresh, сохранение геометрии окна; при отсутствии
  дисплея/графического backend — понятная ошибка без зависания.
- **DSK-9:** Тесты и документация: паритет модели/контента/поиска с
  `site build`, config/cache, навигационная политика, security, smoke
  desktop-сборки; обновлены `docs/site.md`, README/README_ru, CHANGELOG,
  OpenSpec.

Детальные сценарии — в
[`specs/desktop-storefront/spec.md`](specs/desktop-storefront/spec.md).

## Acceptance criteria

- **AC-1:** Для одинаковых конфига/источника desktop-модель и контент
  (пакеты, факты, версии, описания, i18n, поиск) совпадают с
  `appspec site build`; `data/catalog.json` соответствует schema 1, а
  `search.json` — тем же результатам поиска.
- **AC-2:** `appspec site desktop --config ...` открывает окно без браузерной
  адресной строки/вкладок; внутренние экраны и язык переключаются внутри
  окна; внешние ссылки уходят в системный браузер.
- **AC-3:** Клик по `appspec://<cid>` и `appspec://<cid>?=install` в окне
  приводит к тем же действиям/диагностике, что и в браузере; в ссылке только
  CID и действие.
- **AC-4:** Рантайм обновляет карточки по refresh/ручному действию, не
  перерисовывает модель при 304, переживает недоступность gateway (fallback
  и last-known-good), паузит polling при свёрнутом/скрытом окне.
- **AC-5:** Security-тесты витрины проходят: allowlist схем, отказ от
  `javascript:`, path traversal/symlink-escape, безопасный Markdown,
  отсутствие доступа к произвольным файлам/шеллу; в desktop нет
  HTML/JS-движка.
- **AC-6:** `--no-runtime` даёт статический снимок без фонового обновления
  и сетевых refresh-запросов в desktop-окне.
- **AC-7:** Сборка без desktop feature не тянет GUI-зависимости; `appspec
  --help`/`site --help` без feature не меняются; статические/SIF/пакетные
  workflow зелёные; `cargo fmt --check`, `cargo clippy --all-targets -- -D
  warnings`, `cargo test` проходят.
- **AC-8:** Документация (`docs/site.md`, README/README_ru, CHANGELOG,
  roadmap, openspec) описывает запуск, ограничения, opt-in сборку и
  desktop-only поведение.

## Open decisions

Не блокируют ТЗ/спецификацию; фиксируются в `design.md` на этапе реализации:

1. Конкретный pure-Rust GUI toolkit и рендер-бэкенд (`iced` + `wgpu` /
   `egui`/`eframe` + `wgpu` или software renderer) и совместимость с MSRV.
2. Feature `desktop` в `appspec` против отдельного workspace-бинарника
   `appspec-desktop` (влияет только на упаковку/запуск).
3. Нужен ли в v1 встроенный просмотр лент или RSS/Atom открываются системным
   браузером (по ТЗ — системным браузером).
4. Упаковка desktop-сборки в `.deb`/`.rpm`/релизные артефакты (в этом
   change — вне scope, только opt-in сборка).
5. Точный набор горячих клавиш/меню сверх back/forward/reload/refresh/zoom.
