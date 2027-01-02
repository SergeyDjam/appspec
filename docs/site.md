# appspec site — каркас, источники, рантайм

## 1. Создание каркаса

```sh
appspec site init \
  --source https://repo.example.org \
  --refresh 60m \
  --out ./site
```

`init` создаёт:

```
site/
  site.toml          # источник, refresh, языки, out
  templates/site/    # base, macros, index, package, 404
  assets/            # css, svg
  i18n/              # en.toml, ru.toml
  catalog/           # пустой каталог презентации
  .nojekyll
```

Источник (`--source`):

| Форма | `[source]` | Рантайм |
|---|---|---|
| `/path/to/repo` | `kind = "local"`, `root` | читает `data/catalog.json` |
| `http://host:port` | `kind = "http"`, `url` | читает `<url>/index.json` |
| `ipns://k51…` | `kind = "ipns"`, `ipns`, `ipns_gateway` | читает `<gateway>/ipns/<name>/index.json` |
| `ipfs://bafy…` | `kind = "ipfs"`, `ipfs`, `ipns_gateway` | читает `<gateway>/ipfs/<cid>/index.json` |
| `https://gw/ipns/k51…` | `kind = "http"`, `url`, `ipns_gateway` | первый gateway — URL, остальные из списка как fallback |

IPNS/IPFS-браузеры не разрешают нативно: используется HTTP-gateway
(`https://ipfs.io` по умолчанию, можно локальный узел). DNSLink работает тем же
путём.

**Список gateway'ей упорядочен: первый имеет приоритет.** Локальный gateway —
это просто первый элемент списка:

```toml
[source]
kind = "ipns"
ipns = "k51…"
ipns_gateway = "http://127.0.0.1:8080,https://ipfs.io,https://dweb.link"
```

- CLI: `--ipns-gateway URL1,URL2` (алиас `--gateway`);
  `[source].ipns_gateway` (алиасы `gateway`, `gateways`, `ipfs_gateway`);
  env `APPSPEC_IPNS_GATEWAY`.
- Порядок сохраняется как задан, дубликаты убираются; default —
  `https://ipfs.io`.
- Тот же порядок используется для сборки и браузерного рантайма.
- Если `--source` задан как gateway-URL вида `https://<gw>/ipns/<name>` или
  `https://<gw>/ipfs/<cid>`, он остаётся первым, а остальные элементы
  упорядоченного списка gateway'ей добавляются как fallback (по умолчанию
  `https://ipfs.io`). Так `https://ipfs.filebase.io/ipns/<name>` при 429
  автоматически переключается на следующий gateway.
- HTTP-клиент сборки повторяет запрос при 429/5xx/сетевой ошибке
  (короткий `Retry-After` соблюдается; слишком длинный — быстрый переход к
  следующему gateway; без заголовка — экспоненциальная пауза).
- Для сборки локальный gateway доступен всегда. В браузерном рантайме на
  HTTPS-странице plain-HTTP gateway отбрасывается по mixed content; чтобы
  он работал в браузере, нужен HTTPS gateway либо `[runtime] proxy`.

IPNS/IPFS-значение может указывать как на каталог репозитория, так и напрямую на
файл `index.json` (raw-CID). В обоих случаях движок и рантайм сначала
запрашивают `<base>/index.json`, а при 404 — `<base>`.

Fallback при сбоях: сборщик и рантайм перебирают gateway'и по порядку и
переходят к следующему, если gateway недоступен, ответил `404`/`429`/`5xx`
или вернул **неверный** ответ (не UTF-8/не JSON, невалидный `index.json`
или подпись, битый `meta.json`/`catalog.toml`). Для необязательных файлов
(`meta.json`, `spec.appspec`, `manifest.json`, иконки, каталог) 404
считается «файла нет» только если его не отдал ни один gateway; иначе
используется валидный ответ следующего gateway.

Ограничение сборки: встроенный HTTP-клиент поддерживает `http://` и `https://`
(rustls + webpki-roots). Публичные IPNS-gateway'и могут отдавать
service-worker-бутстрап вместо данных. `*.ipns.inbrowser.link` — browser-only
Service Worker gateway и специально возвращает `403` не-браузерным HTTP-клиентам,
поэтому его нельзя использовать как `--source` в CI. Для сборки нужен raw
gateway: `https://<gateway>/ipns/<name>` или
`ipns://<name> --ipns-gateway <gateway1>,<gateway2>`. При ошибке
(`429`/`5xx`/timeout/404) сборщик переходит к следующему gateway; если все
вернули 404 — файл считается отсутствующим. Редиректы `301/302/303/307/308`
поддерживаются (например, `http://ipfs.filebase.io` → `https://`); лучше
сразу указывать `https://`.

Смешанный контент: если сайт открыт по `https://`, браузер блокирует
`http://` gateway (fetch и иконки). При `--base-url https://…` без прокси
сборщик оставляет HTTP-gateway только для серверной сборки, а в runtime и
CSP попадают лишь `https://` источники. Чтобы использовать и HTTP-gateway
из браузера, задайте `[runtime] proxy`/`--runtime-proxy`/
`APPSPEC_IPNS_PROXY` с HTTPS-прокси: рантайм будет отправлять HTTP-URL
через него. Если нет ни HTTPS-gateway, ни прокси, рантайм работает от
статического `data/catalog.json`; новые пакеты появятся после следующей
сборки сайта.

Повторный `init` не перезаписывает `site.toml` без `--force`; шаблоны,
ассеты и `catalog/` сохраняются.

## 2. Сборка

```sh
appspec site build --config site/site.toml --out site/public
appspec site check --config site/site.toml --out site/public
```

Рантайм включён по умолчанию; `--no-runtime` даёт чистый SSG без `.js`.
`--refresh 2h` переопределяет интервал.
Если задан список IPFS/IPNS-gateway'ей, браузерный рантайм перебирает их в
том же порядке при каждом refresh (первый в списке — приоритетный),
пропуская ответы с ошибкой или невалидным JSON.

### RSS/Atom

По умолчанию генерируются обе ленты для каждой локали:

```
/feed.xml, /atom.xml
/ru/feed.xml, /ru/atom.xml
```

Отключить: `--no-feeds` или `[site] feeds = false` в `site.toml`.
В `<head>` добавляются `rel="alternate"` ссылки на RSS и Atom, а в шапке
показывается одна иконка подписки (RSS; Atom доступен через `<link>`).

### GitHub Pages

`ci.yml` отвечает за проверки и сборку, а публикация storefront разделена:

- `pages-check` (pull request) собирает fixture-витрину и запускает
  `site check`, но не загружает artifact и ничего не деплоит;
- `pages-build` (push в `main`/`master`) деплоит только если
  `APPSPEC_SITE_SOURCE` задан и не указывает на `tests/fixtures/...`.
  Если переменная пуста или равна fixture, сборка и `site check` всё равно
  выполняются для проверки, но `upload-pages-artifact` и job `pages`
  пропускаются. Перед upload дополнительно проверяется `data/catalog.json`:
  fixture-каталог (`fixture/appspec-repo`) не публикуется.
- Отдельный workflow `.github/workflows/pages.yml` обновляет сайт **по
  расписанию каждые 6 часов** (`cron: '17 */6 * * *'`) и запускается вручную
  через `workflow_dispatch`. Он собирает `appspec` из исходников, строит
  витрину и деплоит её на GitHub Pages. Для ручного запуска доступны inputs
  `site_source`, `ipns_gateway` и `runtime_proxy`; они перекрывают
  `APPSPEC_SITE_SOURCE`/`APPSPEC_IPNS_GATEWAY`/`APPSPEC_IPNS_PROXY`.
  Локальный gateway при необходимости ставится первым в значении
  `ipns_gateway`. Если `APPSPEC_SITE_SOURCE` пуст или указывает на fixture,
  workflow завершается без деплоя (warning).
- Для удалённого источника (`http(s)://`, `ipns://`, `ipfs://`) deploy-jobs
  запускают только `site build`: повторный `site check` заново скачивал бы
  весь репозиторий, удваивал нагрузку на gateway и давал ложный drift при
  429 или изменении репозитория между запросами. `site check` остаётся для
  локальных/fixture-источников и PR-проверки `pages-check`.

Так тестовые данные никогда не попадают на опубликованный сайт.

## 3. Маршруты

| Маршрут | Содержимое |
|---|---|
| `/` | hero, группы (ссылки), новые/обновлённые/все по 3 карточки + ссылки, алфавит внизу |
| `/new/` | все пакеты с одной версией |
| `/updated/` | все пакеты с несколькими версиями |
| `/search/` | поиск по всем пакетам (при `--search`, `?q=…`) |
| `/p/<name>/` | пакет (latest) |
| `/p/<name>/v/<version>-<release>/` | версия |
| `/c/<category>/` | категория |
| `/t/<tag>/` | тег |
| `/a/<letter>/` | первая буква имени |
| `/page/<n>/` | пагинация (page_size, prev/next) |
| `/ru/...` | те же маршруты на русском |
| `feed.xml`, `atom.xml` | RSS / Atom (каждая локаль, `--no-feeds`) |
| `404.html` | ошибка |

## 4. Конфиг `site.toml`

```toml
schema = 1

[site]
title = "Appspec Store"
languages = ["en", "ru"]
out = "public"
feeds = true

[source]
kind = "ipns"                         # local | http | ipns | ipfs
ipns = "k51…"                         # или ipfs = "bafy…"
# упорядоченный список; локальный gateway первым = приоритетный
ipns_gateway = "http://127.0.0.1:8080,https://ipfs.io,https://dweb.link"

[runtime]
enabled = true
refresh = "60m"         # интервал опроса
proxy = "https://proxy.example/fetch?url={url}"  # HTTPS-прокси для HTTP-источников
service_worker = false  # кэш оболочки (same-origin)
cache = "localStorage"
```

## 5. Рантайм

- Состав карточек = пакеты в `index.json`; `meta.json` только обогащает.
- Карточка: latest-версия, число версий/релизов, arch, лицензия,
  «Источник», «Старт» `appspec://<cid>` и «Установить»
  `appspec://<cid>?=install`.
- История версий: у каждой прошлой версии есть «Старт» и «Установить»;
  три последних релиза видны сразу, остальные — в сворачиваемом блоке
  «Прошлые версии» (для `ipfs://`/HTTP-источника ссылка «Установить»
  дополнительно несёт `repo`, `name` и `version`).
- `refresh` (60 минут): `ETag`/`If-None-Match`, сверка `index.updated`,
  пауза на скрытой вкладке, backoff при ошибках, кнопка «Обновить».
- При недоступности источника: баннер + последняя успешная модель из
  `localStorage` + SSG-база.
- Новые пакеты появляются без перезагрузки в блоках «Новые»/«Обновлённые»
  на главной, на страницах `/new/`, `/updated/` и в `/search/`; карточка
  получает иконку из gateway. Пока пакет не попал в SSG-сборку, ссылка
  заголовка ведёт на `/search/?q=<name>` вместо несуществующей `/p/<name>/`.
  Пагинированный `/page/<n>/` сохраняет статический порядок
  featured/rank и обновляется следующей сборкой.
- Обновлённые карточки сохраняют SSG-иконку, если в индексе нет
  `icon_filename`; блок «Все» на главной обновляет поля существующих карточек
  без перестановки. Страница пакета после refresh обновляет бейдж версии,
  summary, facts (`sha256`, `built`, `generator`, `requires`/`provides`),
  ссылки «Старт»/«Установить»/IPFS и таблицу версий (со сворачиванием
  прошлых версий); на странице прошлой версии обновляются именно её поля.
- CSP: `script-src 'self'`, `connect-src`/`img-src` ограничены origin
  источника; с `--no-runtime` (и без поиска) — `script-src 'none'`.
- HTTP-gateway из `[source]`/`APPSPEC_IPNS_GATEWAY` сборка использует
  напрямую, но HTTPS-страница не может обращаться к `http://` из браузера.
  Задайте `[runtime] proxy = "https://proxy.example/fetch?url={url}"`
  (CLI `--runtime-proxy`, env `APPSPEC_IPNS_PROXY`): рантайм отправляет
  HTTP-URL через HTTPS-прокси, а CSP разрешает origin прокси. Без прокси
  HTTP-источники отбрасываются из runtime/CSP.

### Поиск (`--search`)

`--search` добавляет в шапку форму быстрого поиска, `assets/site.js` (≤ 5 КБ),
`data/search.json` и страницу `/search/` со всеми пакетами. Форма отправляет
`GET ?q=…`; с JS результаты фильтруются на месте (имя, описание, категории,
теги), без JS — открывается полный список. Ссылки «Catalog» в шапке нет —
бренд уже ведёт на главную.

### Service worker

`[runtime].service_worker = true` добавляет `assets/sw.js`: кэш только
same-origin оболочки (CSS/JS/HTML), JSON-файлы не кэшируются; при новой
версии показывается баннер «Доступна новая версия» с кнопкой перезагрузки.

### Иконки

Порядок: иконка репозитория `icon.*` → встроенная иконка для известных
проектов (`assets/package-icons/`) → fallback из theSVG (`--thesvg`) →
детерминированная монограмма (первая буква, фиксированный цвет) → placeholder
(только для runtime-шаблона новых карточек). Иконка скачивается один раз за
сборку и встраивается в `assets/icons/`; `site check` должен получать те же
флаги (`--thesvg`, `--thesvg-ref`, `--thesvg-cache`), иначе он обоснованно
покажет drift. theSVG-провайдер:

- `--thesvg` или `[icons].thesvg = true` (по умолчанию выключен, чтобы
  локальные сборки не ходили в сеть; GitHub Pages workflow включает его
  явно и кэширует результат между запусками);
- маппинг по манифесту: `slug`, `aliases`, нормализация и суффиксы
  (`opencode-desktop` → `opencode`), явные алиасы
  (`docker-compose` → `docker`, `kubectl` → `kubernetes`);
- кэш по `ref` (`[icons].ref`, по умолчанию `thesvg@4.1.2`) в
  `[icons].cache`/`$XDG_CACHE_HOME/appspec-site`; повторные сборки идут без
  сети и детерминированы;
- не найденные в theSVG пакеты (`ghidra`, `openshot`, `strawberry`,
  `virt-manager`, …) получают монограмму;
- при использовании theSVG пишется `assets/icons/ATTRIBUTION.txt`.
- встроенные иконки (`assets/package-icons/`) используются для openshot,
  yggstack, fluffychat, mages, virt-manager, strawberry и ghidra; источники
  и лицензии также попадают в `assets/icons/ATTRIBUTION.txt`.

## 6. Требования к HTTP-источнику

- `GET /index.json` и `/packages/<name>/<ver_key>/meta.json`.
- `Access-Control-Allow-Origin` для origin сайта (иначе используйте
  same-origin reverse proxy).
- `ETag` желателен; `index.updated` обязателен.
- Без per-package meta допустим `--index-only` при сборке.
- `meta.json`, `spec.appspec`, `manifest.json`, иконки и скриншоты
  считаются необязательными: `429`/`5xx` по ним даёт warning и fallback,
  а не падение всей сборки. `index.json` обязателен.

## 7. `appspec://`

Кнопка «Старт» ведёт на `appspec://<cid>`; обработчик схемы скачивает SIF по
IPFS CID, восстанавливает спек из SIF-лейблов и запускает пакет.

Кнопка «Установить» ведёт на `appspec://<cid>?=install` (поддерживаются также
`?action=install` и `?install`). Ссылка несёт только CID и действие — никаких
настроек сайта (repo/gateway) в ней нет; клиент использует собственные
настройки репозиториев, источников и gateway'ей. Обработчик:

- ищет версию с этим `ipfs_cid` в локальном репозитории и настроенных
  источниках (`repos.toml`, `APPSPEC_REPO`, включая IPFS/IPNS/HTTP), затем
  тянет и устанавливает найденный пакет;
- иначе скачивает SIF по CID через локальный IPFS backend и/или настроенные
  `APPSPEC_IPNS_GATEWAY`/`APPSPEC_IPFS_GATEWAY`, восстанавливает спек,
  устанавливает в пользовательский scope (`$XDG_DATA_HOME`, `$XDG_BIN_HOME`)
  и запускает launcher;
- если локальный IPFS недоступен, gateway'и не настроены и CID не найден в
  настроенных источниках, выводит предупреждение с перечнем необходимых
  настроек;
- `appspec://<cid>` без действия (или `?action=start`) сохраняет прежнее
  поведение «Старт»: скачать SIF по CID (локальный IPFS → gateway'и клиента)
  и запустить без установки.

```sh
# зарегистрировать обработчик для текущего пользователя
appspec scheme install

# проверить/удалить
appspec scheme status
appspec scheme uninstall

# ручной запуск (в т.ч. из браузера)
appspec run 'appspec://bafy...'

# установка + запуск
appspec run 'appspec://bafy...?=install'
```

`scheme install` создаёт
`$XDG_DATA_HOME/applications/appspec-uri-handler.desktop` с
`MimeType=x-scheme-handler/appspec;` и вызывает `update-desktop-database`/
`xdg-mime`, если они есть. Для системной установки — `--global`.

`appspec run appspec://<cid>` использует `ipfs cat` для загрузки SIF и
`apptainer inspect` для извлечения спека. Для установки из репозитория
допустимы только сетевые источники `http://`, `https://`, `ipns://`,
`ipfs://`; локальные пути в URI не принимаются. Если обработчик не
зарегистрирован, ссылка остаётся обычной — CID можно скопировать.

## 8. Desktop-витрина

Та же витрина открывается как нативное оконное приложение на чистом Rust
(без WebKitGTK/WebView/GTK/Qt/Chromium/Node). Реализация — opt-in feature
`desktop`; обычные/статические musl/SIF-сборки её не включают.

```sh
cargo build --release --features desktop
./target/release/appspec site desktop --config site/site.toml
```

- Команда принимает те же флаги конфигурации/источника, что и
  `appspec site build` (`--config`, `--source`, `--root`, `--from`,
  `--catalog`, `--lang`, `--refresh`, `--ipns-gateway`/`--gateway`,
  `--runtime`/`--no-runtime`, `--search`, `--thesvg`, `--out`).
- Без `--out` данные/кэш пишутся в
  `$XDG_CACHE_HOME/appspec/site-desktop/<hash>`; репозиторий и `site.toml`
  не изменяются. Геометрия окна хранится в
  `$XDG_STATE_HOME/appspec/site-desktop-window.txt`.
- UI использует общий слой `appspec::site`: те же пакеты/факты, presentation-
  каталог, i18n, поиск, Markdown, иконки (repo → встроенные → theSVG →
  монограмма), скриншоты, версии и `appspec://CID` / `?=install`.
- Обновление модели идёт в фоновом потоке: те же `ETag`/`index.updated`,
  ordered gateway fallback/retry/backoff, ручное обновление и last-known-good
  кэш (`last-known-good.json`). При свёрнутом/неактивном окне polling
  приостанавливается и возобновляется с немедленным refresh.
- Навигация — внутренний стек (назад/вперёд/перезагрузка); внешние
  `http(s)`/`mailto` открываются системным обработчиком, `appspec://` —
  через существующую логику `appspec run appspec://...`; остальные схемы
  отклоняются.
- В сборке без feature `appspec site desktop` печатает подсказку собрать с
  `--features desktop` и возвращает ненулевой код.
- Релизный SIF: `examples/appspec-desktop.appspec` собирает
  `appspec-desktop-<version>.sif` из glibc desktop-tarball на Debian bookworm
  с GL/X11/Wayland/шрифтами (`full`-шаблон); CI публикует и tarball
  `appspec-desktop-<version>-linux-x86_64.tar.gz`, и SIF.
