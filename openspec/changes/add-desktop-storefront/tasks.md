# Tasks — add-desktop-storefront

## T0. Решение и каркас
- [x] Зафиксировать pure-Rust GUI toolkit/рендер (`eframe`/`egui` на
      winit/glow; без WebKitGTK/WebView/GTK/Qt/Chromium).
- [x] Добавить opt-in feature `desktop` так, чтобы default/static/SIF сборки
      не получали GUI-зависимостей.
- [x] Выделить в `appspec::site` общий слой модели/источников/каталога/
      i18n/Markdown/поиска/безопасности (`load_model`, `search_json_bytes`)
      без изменения HTML-вывода сайта.

## T1. CLI и конфигурация
- [x] Добавить `appspec site desktop` с теми же флагами конфигурации/
      источника, что `appspec site build`.
- [x] Реализовать автосборку модели в `--out` или детерминированный
      XDG-кэш, проверку stale, ошибки сборки/конфигурации с ненулевым кодом.
- [x] В сборке без `desktop` feature возвращать понятную ошибку.

## T2. Pure-Rust окно и экраны
- [x] Открыть нативное окно pure-Rust GUI (заголовок, min-size, resize,
      back/forward/reload/refresh), сохранять геометрию окна.
- [x] Реализовать нативные экраны: главная/карточки (featured/newest/
      categories/tags/letters), пакет (факты, версии, скриншоты, описание,
      зависимости), история версий, категории/теги/буквы, поиск,
      404/fallback, переключатель `en`/`ru`.
- [x] Рендер иконок (resvg) и скриншотов (`image`), Markdown через
      `pulldown-cmark` в нативные блоки; безопасное отображение.
- [x] Корректно завершаться при отсутствии дисплея с понятной ошибкой.

## T3. Навигация и действия
- [x] Реализовать navigation policy: внутренние переходы в стеке окна,
      внешние `http(s)`/`mailto` — системный обработчик.
- [x] Подключить `appspec://<cid>` и `appspec://<cid>?=install` к
      существующей логике действий appspec (`appspec run appspec://...`) с
      видимым результатом/ошибкой; сохранить CID+action и игнорирование
      legacy query.
- [x] Проверить allowlist схем, path traversal/symlink-escape, безопасный
      Markdown и отсутствие доступа к произвольным файлам/шеллу.

## T4. Рантайм и desktop-интеграция
- [x] Фоновая загрузка/refresh (std::thread + каналы) без блокировки UI:
      `ETag`/`index.updated`, сверка состава, ручное обновление, индикатор
      «обновлено».
- [x] Пауза polling при свёрнутом/неактивном окне, возобновление с
      немедленным refresh; last-known-good в XDG-кэше переживает перезапуск.
- [x] Сохранить ordered gateway fallback/retry/backoff, `[runtime] proxy`,
      `--no-runtime`, локали, поиск, иконки, RSS/Atom.

## T5. Тесты, документация, гейт
- [x] Тест паритета модели/контента/`catalog.json`/`search.json` desktop ↔
      `site build` (`desktop_model_matches_site_catalog_json`).
- [x] Тесты config/cache, navigation policy, `appspec://`, security
      (`url_policy_allows_only_safe_schemes`, `cid_links_keep_cid_and_action_only`,
      `markdown_blocks_keep_raw_html_as_text_and_drop_javascript`,
      `cache_key_is_deterministic_and_source_sensitive`).
- [x] Smoke desktop-сборки: job `desktop-check` (`cargo check --features desktop`)
      в `ci.yml`; default workflows остаются зелёными.
- [x] Обновить `docs/site.md`, README/README_ru, CHANGELOG, roadmap,
      openspec/README.
- [x] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
      `cargo test` (default и `--features desktop`).
