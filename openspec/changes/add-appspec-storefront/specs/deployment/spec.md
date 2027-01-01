## ADDED Requirements

### Requirement: DP-1 — Статический каркас на статическом хостинге

Сайт MUST размещаться как статический каркас (GitHub Pages/Gitea) без
серверных скриптов; клиентский рантайм MUST работать поверх статического
хостинга. Выход MUST содержать `404.html`, `robots.txt`, `sitemap.xml` и
`.nojekyll`.

#### Scenario: проверка выхода

- **GIVEN** успешная сборка
- **WHEN** проверяется корень `public/`
- **THEN** все четыре файла присутствуют
- **AND** нет серверных скриптов (PHP/CGI/Node)
- **AND** при включённом рантайме присутствует `runtime.js`

### Requirement: DP-2 — Базовый URL

Все внутренние ссылки MUST учитывать `--base-url`, включая project path GitHub
Pages (`/appspec/`).

#### Scenario: project path

- **GIVEN** `--base-url https://user.github.io/appspec/`
- **WHEN** выполняется сборка
- **THEN** canonical и ссылки на ассеты начинаются с `/appspec/`

### Requirement: DP-3 — CI

MUST существовать GitHub Actions workflow `.github/workflows/ci.yml` со
сборкой, drift check и публикацией в GitHub Pages (`pages-check` на PR,
`pages-build`/`pages` на push, только рабочий источник), а также отдельный
workflow `.github/workflows/pages.yml` для обновления витрины по расписанию
(каждые 6 часов) и вручную (`workflow_dispatch` с inputs `site_source`,
`ipns_gateway`, `runtime_proxy`). Он собирает `appspec` из исходников,
пересобирает витрину из HTTP/IPNS/IPFS gateway на сервере и деплоит её без
mixed content. Gitea-зеркало после слияния storefront в основной репозиторий
не поддерживается.

#### Scenario: публикация из main

- **GIVEN** изменение в main ветке и настроенный `APPSPEC_SITE_SOURCE`
- **WHEN** срабатывает workflow
- **THEN** сайт собран, `appspec site check` прошёл и артефакт задеплоен

#### Scenario: PR с fixture

- **GIVEN** pull request
- **WHEN** срабатывает `pages-check`
- **THEN** fixture-витрина собрана и `appspec site check` прошёл
- **AND** artifact не загружается и Pages не деплоится

#### Scenario: fixture-источник в pages-build

- **GIVEN** `APPSPEC_SITE_SOURCE` пуст или указывает на `tests/fixtures/...`
- **WHEN** срабатывает `pages-build`
- **THEN** сборка/check выполняются для валидации
- **AND** `upload-pages-artifact` и job `pages` пропускаются

#### Scenario: обновление по расписанию

- **GIVEN** HTTP-gateway доступен только на сервере (без HTTPS/прокси)
- **WHEN** срабатывает `pages.yml` по cron (каждые 6 часов) или по ручному
  `workflow_dispatch`
- **THEN** статическая витрина пересобирается и деплоится без mixed content

### Requirement: DP-4 — Sitemap и robots

`sitemap.xml` MUST содержать все страницы; `robots.txt` MUST разрешать
индексацию и указывать sitemap.

#### Scenario: количество URL

- **GIVEN** репозиторий с N пакетами
- **WHEN** выполняется сборка
- **THEN** sitemap содержит страницы всех пакетов и все служебные страницы

### Requirement: DP-5 — Двуязычная публикация

Публикация MUST включать обе локали; sitemap MUST содержать `hreflang`-
альтернативы.

#### Scenario: Pages deploy

- **GIVEN** `--lang en,ru` и GitHub Pages
- **WHEN** выполняется deploy
- **THEN** доступны `/` и `/ru/`
- **AND** sitemap содержит обе группы URL

### Requirement: DP-6 — CORS и `connect-src`/`img-src` для рантайма

HTTP-источник MUST отдавать `Access-Control-Allow-Origin` для origin сайта
(или сайт MUST использовать same-origin gateway); CSP MUST ограничивать
`connect-src`/`img-src` настроенными HTTPS-источниками. Для HTTPS-страницы
HTTP-gateway MUST использоваться только через HTTPS-прокси
(`[runtime] proxy`/`--runtime-proxy`/`APPSPEC_IPNS_PROXY`), иначе он
исключается из runtime и CSP (mixed content).

#### Scenario: кросс-доменный HTTP-источник

- **GIVEN** сайт на `https://user.github.io` и источник на `https://repo.example.org`
- **WHEN** рантайм запрашивает `index.json`
- **THEN** источник отвечает с разрешающим CORS-заголовком
- **AND** CSP содержит `connect-src https://repo.example.org`

#### Scenario: HTTP-gateway через HTTPS-прокси

- **GIVEN** сайт на `https://user.github.io` и `proxy = "https://p.example/?url={url}"`
- **WHEN** рантайм запрашивает `http://gateway/ipns/name/index.json`
- **THEN** запрос идёт на `https://p.example/?url=...`
- **AND** CSP содержит origin прокси, но не `http://gateway`

#### Scenario: HTTP-gateway без прокси

- **GIVEN** HTTPS-сайт и только `http://gateway` в источниках
- **WHEN** рантайм запускается
- **THEN** HTTP-источник не попадает в runtime/CSP
- **AND** рантайм работает от `data/catalog.json`

#### Scenario: запрещённый origin

- **GIVEN** рантайм пытается обратиться к origin вне `connect-src`
- **WHEN** браузер применяет CSP
- **THEN** запрос блокируется
- **AND** сайт остаётся на SSG/кэше
