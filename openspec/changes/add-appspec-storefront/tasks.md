# Tasks — add-appspec-storefront

Фазы идут по порядку; после каждой фазы `cargo test` зелёный.

## T0 — Каркас и контракт

- [x] Создать standalone `Cargo.toml` (package `appspec-site`) и `src/main.rs`
      как тонкий wrapper (BC-1, LC-1).
- [x] Создать `src/site/mod.rs` с `pub fn run(cmd: Command) -> Result<i32>`
      без imports из `main.rs` (AC-11).
- [x] Перенести ТЗ и OpenSpec-контракт в отдельный проект (BC-1).
- [x] Фикстуры `repo/` (3 пакета, 4 версии, иконки, bundle) — готовы;
      каталог с скриншотами — T3 (RS-1, CT-1).
- [x] Тест: CLI парсится, фикстуры читаются (BC-1).

## T1 — Источник репозитория

- [x] `source.rs`: локальный root, чтение `index.json` и `meta.json` (RS-1).
- [x] Чтение `icon.*`, `spec.appspec`, `manifest.json` (RS-1, SM-4).
- [x] HTTP-источник `--from`, таймауты; кеш по sha256 — T7 (RS-2, DP-4).
- [x] Проверка подписи `--trusted-key`, fail-closed (RS-3).
- [x] Latest по `(version, release, epoch)` (RS-4, SM-5).
- [x] `--index-only` и диагностика `meta_missing` (RS-5, RS-6).
- [x] Тесты: latest, битая подпись, отсутствующий meta (RS-3, RS-4, RS-5).

## T2 — Модель и рендер

- [x] `model.rs`: `SitePackage`, `VersionView`, `PageModel` (SM-1).
- [x] `render.rs`: minijinja + autoescape, `base`/`index`/`package`/`404` (RD-1).
- [x] `markdown.rs`: pulldown-cmark, экранирование raw HTML, allowlist URL (RD-2, RD-3, QL-1).
- [x] `assets.rs`: CSS, SVG, PNG; thumbnails — T3 (RD-4, QL-4).
- [x] Интеграционные проверки страницы пакета, XSS и отсутствующей иконки
      вместо snapshot-golden (QL-1, AC-4).

## T3 — Каталог и скриншоты

- [x] `catalog.rs`: `catalog.toml` schema 1, валидация (CT-1, CT-4).
- [x] Правила приоритета repo ↔ catalog (CT-2, RS-7).
- [x] `description.md` и `screenshots/` с `alt`/caption (CT-3, CT-5).
- [x] Проверка symlink escape и осиротевших записей (CT-4, CT-6).
- [x] Тесты: приоритет полей, отсутствующий файл, symlink (CT-2, CT-4).

## T4 — Навигация, SEO, доступность

- [x] `nav.rs`: категории, теги, буквы, пагинация (NV-1, NV-2, NV-3).
- [x] Статическая главная: featured, новые, категории, каталог (NV-1).
- [x] `sitemap.xml`, `robots.txt`, `404.html`, `.nojekyll` (DP-1, DP-4).
- [x] OpenGraph/Twitter/JSON-LD `SoftwareApplication` (RD-5).
- [x] Skip-link, focus, контраст, `prefers-*` (QL-2).
- [x] Проверка zero-JS и gallery через `:target` (NV-4, RD-6).
- [x] Проверка бюджетов CSS/HTML/JS (QL-3, QL-5).
- [x] Тест «все внутренние ссылки существуют» (DP-1).

## T5 — Локализация en/ru

- [x] `i18n.rs`: словари `en.toml`/`ru.toml`, `t("key")` (LC-2).
- [x] Генерация primary в корне и `ru/` под префиксом (LC-1, SM-6).
- [x] Каталожные `i18n/ru.toml`/`ru.description.md`, fallback (LC-3).
- [x] Фактовые поля остаются нетронутыми (LC-4).
- [x] `lang`, `hreflang`, переключатель без JS (LC-5, LC-6).
- [x] Bilingual `sitemap.xml` (LC-7, DP-5).
- [x] Тесты: обе локали, fallback, факты не переводятся (AC-7).

## T6 — Детерминизм, check, clean, отчёты

- [x] Стабильная сериализация `catalog.json` (BC-3).
- [x] `--check` без записи, exit 1 при drift (BC-4, AC-5).
- [x] `--clean` только внутри `--out` (BC-5).
- [x] `--json` отчёт: пакеты, версии, skip, warnings (BC-6).
- [x] Коды возврата 0/1/2 (BC-7).
- [x] Тест «два прогона → одинаковый хеш» (QL-6, AC-1).

## T7 — CI и публикация

- [x] `.github/workflows/ci.yml`: `pages-check` / `pages-build` / `pages` (+ `pages-refresh` по расписанию) — build → drift check → Pages deploy (DP-3).
- [x] Gitea-зеркало удалено после слияния storefront в основной репозиторий; остаётся GitHub Actions `ci.yml` (DP-3).
- [x] `--base-url` для project path (DP-2).
- [x] `docs/site.md`, обновление README/CHANGELOG после слияния (DP-3).
- [x] Smoke: сборка из `tests/fixtures/site/repo` + `--check` проходят.

## T8 — Опционально

- [x] `--search`: `site.js` ≤ 5 КБ + `search.json`, без JS-фреймворков (NV-5).
- [x] RSS/Atom ленты для каждой локали + видимая иконка подписки (реализовано в 0.6.39).
- [ ] Дополнительные языки (LC-1) — сейчас словари только `en`/`ru`.
- [ ] Внешняя тема `--theme` — поле `theme` в конфиге есть, но рендер его не использует.
- [ ] Обновление Markdown-описания из `meta.json`/каталога в рантайме (RT-2) —
      сейчас описание обновляется только пересборкой сайта.

## T9 — Рантайм, HTTP и IPNS

- [x] `runtime.js`: vanilla JS, без фреймворков; карточки, факты, описания
      из модели; DOM API без `innerHTML` (RT-1, RT-2, RT-6).
- [x] Состав карточек строго по `index.json`; полнота и отсутствие лишних
      пакетов (RT-8, SM-7).
- [x] Версии/релизы в карточке: latest, счётчики версий/релизов, ссылка на
      историю версий (RT-2, SM-7).
- [x] Кнопки карточки: «Источник» и «Старт» (`appspec://<cid>`); скрытие
      без URL/CID (RD-7, SM-7).
- [x] Источник HTTP: `ETag`/`If-None-Match`, таймауты, backoff (RT-3, RT-5).
- [x] Источник IPNS: `ipns://`/DNSLink → `https://<gateway>/ipns/<name>/…`,
      настраиваемый gateway (RS-8, RT-1).
- [x] Сверка состава: add/update/remove без перезагрузки (RT-4).
- [x] `refresh` из конфига (по умолчанию `60m`), пауза при `document.hidden`,
      кнопка «Обновить», индикатор «обновлено N минут назад» (RT-3, RT-5).
- [x] CSP `connect-src`, fallback на SSG/кэш, schema guard (RT-5, RT-6, DP-6).
- [x] Тесты: IPNS URL mapping, fetch/304 mock, reconciliation, XSS, no-JS (RT-1…RT-8).

## T10 — Каркас и первичные настройки (`init`)

- [x] `appspec site init`: `site.toml`, `templates/site/`, `assets/`,
      `i18n/`, пустой `catalog/`, `.nojekyll` (SC-1).
- [x] `site.toml`: `[source].kind` (`local|http|ipns`), источник,
      `ipns_gateway`, `[runtime].refresh`, языки, `out` (SC-2).
- [x] Валидация источника; код 2 и отсутствие частичного каркаса (SC-3).
- [x] Идемпотентность, `--force`, сохранение пользовательских шаблонов (SC-4).
- [x] Тест: `init` → `build` → `check`; повторный `init` (SC-5).

## T11 — Самообновление оболочки

- [x] `sw.js` (опционально, `[runtime].service_worker`): precache только
      same-origin shell, versioned cache, cache-first + revalidate.
- [x] Баннер «Доступна новая версия», безопасное обновление без потери данных.
- [x] Тест: SW не кеширует чужие origin; CSP совместим; `--no-runtime` без SW.

## T12 — Документация и публикация рантайма

- [x] `docs/site.md`: `init`, источники local/http/ipns, `refresh`, CORS,
      CSP `connect-src`, ограничения IPNS-gateway.
- [x] CI: сборка с рантаймом, smoke `init` в пустом каталоге, проверка
      отсутствия JS при `--no-runtime`.
- [x] TLS-клиент для `build` из `https://` IPNS-gateway (`rustls`).
- [x] Обновить README/CHANGELOG и `MERGE.md` под рантайм.

## T13 — Fallback-иконки theSVG

- [x] `thesvg.rs`: манифест, slug/aliases/суффиксы, кэш по ref (IC-1, IC-2, IC-4).
- [x] `--thesvg` / `[icons]` + `--thesvg-ref/base/cache` (IC-1).
- [x] Валидация SVG и placeholder для неизвестных (IC-3).
- [x] `assets/icons/ATTRIBUTION.txt` (IC-5).
- [x] Тесты: маппинг, mock-gateway, повторная сборка из кэша без сети.

## Post-merge (0.6.40–0.6.42)

- [x] Встроенные иконки для openshot/yggstack/fluffychat/mages/virt-manager/
      strawberry/ghidra + атрибуция.
- [x] Runtime: прокси `[runtime] proxy` / `APPSPEC_IPNS_PROXY`, фильтрация
      mixed content, обновление карточек и страницы пакета.
- [x] Pages CI: `pages-check`, запрет fixture-деплоя, отдельный `pages.yml`
      по расписанию (каждые 6 часов) и с ручным запуском.
- [x] Релизные артефакты `appspec-mcp` (glibc и static musl) и `appspec`
      (static musl) — 0.6.42.

## Гейты

| Гейт | Условие |
|---|---|
| G1 (T0–T1) | фикстуры читаются, latest и подпись проверены |
| G2 (T2–T3) | golden-страница пакета совпадает, каталог валидируется |
| G3 (T4–T5) | обе локали, sitemap, a11y-тесты зелёные |
| G4 (T6–T7) | детерминизм, `--check`, CI и Pages deploy работают |
| G5 (merge) | `src/site/` переносится в `appspec` по `MERGE.md` |
| G6 (T9–T12) | рантайм HTTP/IPNS, self-update, `init`, no-JS fallback |

## Merge — выполнено

- [x] `src/site/` перенесён в `appspec/src/site/`.
- [x] `assets/`, `templates/site/`, `i18n/`, `docs/site.md` перенесены.
- [x] Фикстуры и 63 интеграционных теста перенесены (`tests/site_*`).
- [x] Добавлена команда `appspec site`; standalone `appspec-site` больше не нужен.
- [x] OpenSpec change/specs перенесены в `appspec/openspec/`.
