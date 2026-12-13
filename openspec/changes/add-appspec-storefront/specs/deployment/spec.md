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

MUST существовать GitHub Actions workflow со сборкой, drift check и
публикацией в GitHub Pages, а также зеркало Gitea Actions.

#### Scenario: публикация из main

- **GIVEN** изменение в main ветке
- **WHEN** срабатывает workflow
- **THEN** сайт собран, `appspec-site check` прошёл и артефакт задеплоен

#### Scenario: PR с устаревшим сайтом

- **GIVEN** PR, меняющий индекс без пересборки сайта
- **WHEN** срабатывает check job
- **THEN** job падает с указанием расхождений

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

### Requirement: DP-6 — CORS и `connect-src` для рантайма

HTTP-источник MUST отдавать `Access-Control-Allow-Origin` для origin сайта
(или сайт MUST использовать same-origin gateway); CSP MUST ограничивать
`connect-src` настроенными источниками.

#### Scenario: кросс-доменный HTTP-источник

- **GIVEN** сайт на `https://user.github.io` и источник на `https://repo.example.org`
- **WHEN** рантайм запрашивает `index.json`
- **THEN** источник отвечает с разрешающим CORS-заголовком
- **AND** CSP содержит `connect-src https://repo.example.org`

#### Scenario: запрещённый origin

- **GIVEN** рантайм пытается обратиться к origin вне `connect-src`
- **WHEN** браузер применяет CSP
- **THEN** запрос блокируется
- **AND** сайт остаётся на SSG/кэше
