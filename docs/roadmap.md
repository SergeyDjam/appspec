# Roadmap

Актуально на **2027-01-02**, appspec **0.6.54**.

Приоритеты:

- **P0** — блокирует корректную работу/безопасность;
- **P1** — следующий релиз;
- **P2** — следующий цикл;
- **P3** — процесс, документация, гигиена.

## Уже закрыто (кратко)

- 0.6.0: универсальный `spec =`, bundle-as-artifact.
- 0.6.14: единый `<root>/.lock`.
- 0.6.20–0.6.22: GC расширений, `[[mounts]]`, `pull --spec-only`.
- 0.6.24–0.6.28: repo fallback для локальных спеков, `appspec search`.
- 0.6.29: fallback-иконки theSVG.
- 0.6.30: единый `appspec build` для package/bundle.
- 0.6.31: `template = "electron"`, свежий launcher.
- 0.6.32: `run --build`, авто-пересборка устаревшего SIF.
- 0.6.33: `appspec ps`, `cache ls/clean`.
- 0.6.34: `ps --processes`, фильтры `cache clean`.
- 0.6.35: pin `index.json` для IPNS, упорядоченный вывод `repo pin`.
- 0.6.36: `appspec-mcp` перенесён в `appspec/mcp/`, добавлена обёртка
  `appspec mcp`, workspace-сборка, CI-тесты.
- 0.6.37: `appspec-site` влит в `appspec/src/site/`; добавлена команда
  `appspec site` (init/build/check), assets/templates/i18n и фикстуры.
- 0.6.38: maintenance release.
- 0.6.39: схема `appspec://CID` (run + scheme install), RSS/Atom ленты,
  GitHub Pages workflow для `appspec site`.
- 0.6.40: единая RSS/Atom иконка в шапке сайта; встроенные иконки для
  openshot/yggstack/fluffychat/mages/virt-manager/strawberry/ghidra; pages CI
  переиспользует готовый x86_64-бинарь appspec из build-матрицы, берёт
  источник из `APPSPEC_SITE_SOURCE` через `--source` и не деплоит fixture
  (только `pages-check` на PR); 429 на необязательных файлах пакета не
  валит сборку.
- 0.6.41: pages CI дополнительно отсекает fixture по префиксу
  `tests/fixtures/`, проверяет `data/catalog.json` перед upload и заменяет
  устаревший `pages.yml` отключённой заглушкой, чтобы старый workflow не
  мог задеплоить тестовые данные; рантайм добавляет новые пакеты в
  «Новые»/«Обновлённые» и `/search/` без перезагрузки; HTTP-gateway не
  попадают в runtime/CSP при HTTPS-сайте, но могут работать через
  `[runtime] proxy` (mixed content); `pages-refresh` по расписанию
  пересобирает статическую витрину из HTTP-gateway на сервере; runtime
  сохраняет SSG-иконки и обновляет страницу пакета.
- 0.6.42: релизные артефакты `appspec-mcp` для glibc и статические
  musl-сборки `appspec`/`appspec-mcp` на базе Alpine для x86_64 и aarch64.
- 0.6.43: `appspec search --installed` / `--show-installed` — показ
  установленных пакетов в user и global scope (JSON + MCP); фоновый запуск
  bundle (`persist = true`) больше не ставит cleanup-trap, а
  `appspec stop <bundle-spec>` останавливает instance'ы bundle;
  `appspec run … -- <args>` передаёт аргументы приложению.
- 0.6.44: `repo show` работает через `ipns://`/`ipfs://`, включая `--sif`
  и `--spec`; IPFS/IPNS-задачи объединены в отдельную группу в roadmap.
- 0.6.45: IPNS cache/negative cache, `APPSPEC_IPNS_TIMEOUT`, fallback на
  `APPSPEC_IPNS_GATEWAY` (`/api/v0/name/resolve`, `/ipfs`, `/ipns`) для
  resolve/read/pull/show без локального `ipfs`, `repo resolve --trace`.
- 0.6.46: федерация индексов — повторяемый `--repo`, `sources` в профилях,
  слияние/дедупликация/конфликты (`--strict`, `--trace`), `show` из
  выбранного источника, `verify` по каждому источнику; directory CID для
  `repo show`/read (`meta.json`, `spec.appspec`, blob из дерева, IPNS на
  directory CID, fallback на синтез).
- 0.6.47: новые встроенные шаблоны `full-xz` и `appimage-light`; обновлён
  `appimage` (не подмешивать `/bundle/lib` в `LD_LIBRARY_PATH`).
- 0.6.48: site упорядоченный список gateway'ей (первый — приоритетный,
  локальный ставится первым) + `ipfs://` source; fallback на следующий
  gateway при недоступности/404/5xx/невалидном ответе
  (index/meta/catalog/runtime); кнопки «Старт»/«Установить» у всех версий
  и действие схемы `appspec://<cid>?=install` (pull из репозитория,
  установка в user scope, запуск).
- 0.6.49: ссылки схемы содержат только CID и действие; установка по CID
  использует локальный репозиторий/настроенные источники и IPFS/gateway'и
  клиента, при их отсутствии выводит подсказку по настройке; ошибки
  источника показываются вместо «package not found»; обновление витрины
  вынесено в отдельный workflow `pages.yml` по расписанию каждые 6 часов и
  с ручным запуском; отдельный ручной workflow `appspec-sif.yml` собирает
  релизный `appspec-<version>.sif` через `appspec` в rootless
  buildah+apptainer.
- 0.6.50: актуализированы README (en/ru) и документация (`docs/repo.md`,
  `docs/repo-config.md`, `docs/spec.md`); разделы о лицензии перенесены в
  конец README; версия синхронизирована в Cargo.toml/Cargo.lock/
  appspec.appspec.
- 0.6.51: ручной workflow `appspec-packages.yml` собирает `.deb` (Debian,
  `debian:bookworm`) и `.el7.x86_64.rpm` (CentOS 7, `centos:7` + vault)
  со статическими musl-бинарниками `appspec`/`appspec-mcp`, документацией,
  completions и контрольными суммами (артефакт `appspec-packages-<version>`);
  для `appspec-sif.yml` исправлена установка Apptainer на Ubuntu 24.04
  через `ppa:apptainer/ppa`.
- 0.6.52: исправлена сборка релизного SIF: `Dockerfile.appspec.j2` использует
  target-specific `CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS` и
  `--target x86_64-unknown-linux-musl`, чтобы статические флаги не попадали
  в proc-macro crates (`clap_derive` и др.); `.deb` и `.el7.x86_64.rpm`
  добавлены в релизный `ci.yml` (job `build-musl` x86_64), их `.sha256`
  входят в общий `SHA256SUMS`, а сами пакеты прикладываются к GitHub Release.
- 0.6.53: пакеты вынесены в отдельный job `packages` в `ci.yml` (скачивает
  статические musl-бинарники из `build-musl`, собирает `.deb`/`.rpm` в
  `debian:bookworm`/`centos:7` и загружает `appspec-packages-x86_64`);
  добавлен tag-only job `sif`, собирающий `appspec-<version>.sif` через
  rootless buildah+apptainer и загружающий `appspec-sif`; job `release`
  зависит от `packages` и `sif`, проверяет `.deb`/`.rpm`/`.sif` и их
  `.sha256`, включает их в `SHA256SUMS` и прикладывает к GitHub Release.
- 0.6.54: в `sif` job добавлены `appspec-mcp-<version>.sif` из
  `examples/appspec-mcp.appspec` и `appspec-site-<version>.sif` из
  `examples/appspec-site.appspec` (сборка из локальных tarball'ов
  `build-musl`); шаблоны `static`/`appspec-site` поддерживают локальный
  `source.url` через `COPY`; все три SIF входят в `appspec-sif`,
  `SHA256SUMS` и релиз; реализована opt-in desktop-витрина `appspec site
  desktop` на чистом Rust (`eframe`/`egui` без WebKitGTK/WebView) над общим
  слоем `appspec::site`; добавлены `examples/appspec-desktop.appspec`,
  сборка/упаковка `appspec-desktop-<version>-linux-x86_64.tar.gz` в `build`
  job, сборка `appspec-desktop-<version>.sif` в `sif` job и публикация обоих
  в релизе (шаблон `full` также поддерживает локальный `source.url`).

## Осталось из прежнего плана

### P1. 0.7.0: удаление deprecated

- `repo = "name:ver"` в bundle-источниках → только `spec =`.
- `appspec bundle build` alias → `appspec build`.
- `repo search` alias → `appspec search`.
- `--no-pin` (no-op), `--token`, `--server-config` — ошибка/удаление.
- Migration-раздел в README/CHANGELOG.

### P1. Repo transport

- HTTPS-клиент в core repo (сейчас `repo/http.rs` — только `http://`).
- chunked/keep-alive/HTTP2.
- remote `repo sign`, remote `repo search`.
- resumable push.
- federation индексов.
- layout v2 (`versions[ver][arch]`), `repo migrate --to-layout 2`.
- `token = "keyring:…"`, `proxy`, mTLS `client_ca`.

### P2. Repo/сборка

- **Унификация встроенных Dockerfile-шаблонов:** один `Dockerfile.j2` +
  декларативные Rust-профили (`SourceStrategy`/`PackageManager`/`Collector`/
  `FinalStage`/extras), существующие 17 имён и алиасов сохраняются,
  custom `template_file`/`template_dir` приоритетнее. План и OpenSpec:
  [`openspec/changes/unify-build-templates/`](../openspec/changes/unify-build-templates/proposal.md).
- **Рефакторинг `.appspec`:** секция `[devices]` (`video`, `audio`,
  `virtual`, `x11`, `dbus`, `shm`, ...) вместо ручных mount/env/setup,
  расширенные RPM-style макросы (включая list-valued) и миграция
  примеров. План и OpenSpec:
  [`openspec/changes/simplify-spec-format/`](../openspec/changes/simplify-spec-format/proposal.md).
- **Самодостаточный и самоисполняемый SIF:** встроенные в SIF launcher,
  спек, шаблон/Dockerfile и manifest; `exec ./package.sif` /
  `apptainer run`, автономные метаданные и `appspec run ./package.sif`.
  План и OpenSpec:
  [`openspec/changes/self-contained-sif/`](../openspec/changes/self-contained-sif/proposal.md).
- Реальная проверка `template = "electron"` на хосте с buildah/apptainer.
- Уменьшение зависимости GUI-шаблонов от magicpak.
- Опция `fakeroot` в спеке.
- virt-stack: SLIRP/passt, `/dev/kvm`, polkit, smoke на вложенной виртуализации.

### P3. MCP и гигиена

- MCP: MCP Tasks extension (`T7.2b`), перевод write-операций на библиотечный
  API (`T7.1c`), метрики/tracing (`T7.3b`), локализация промптов (`T7.5`).
- **Desktop-витрина:** та же витрина `appspec site` в нативном оконном
  приложении на чистом Rust (opt-in feature, без WebView/WebKitGTK, общий
  слой `appspec::site`, та же модель данных/рантайм/локализация/gateway
  fallback/`appspec://`).
  ТЗ, дизайн, задачи и спецификация:
  [`openspec/changes/add-desktop-storefront/`](../openspec/changes/add-desktop-storefront/proposal.md).
- Storefront: T8 — дополнительные языки и внешняя тема `--theme`
  (RSS/Atom уже реализованы в 0.6.39); обновление полного Markdown-описания
  из `meta.json`/каталога в рантайме (`RT-2`) — сейчас только пересборкой.
- Обновить/архивировать `SUMMARY_AND_ROADMAP.md`, `appspec-latest-files.tar.gz`.
- CI: mock-smoke и nightly `--full` с apptainer/buildah.

---

## IPFS / IPNS

Единая группа задач по IPFS/IPNS (вместо разрозненных пунктов в P1/P2/новых
направлениях).

### Сделано

- `repo publish --ipns` / `--pin-all`, `repo pin`, `pull --from ipns://…|ipfs://…`,
  `install --from ipns://…`.
- Read-команды `repo ls` / `search` / `verify` / `show` через
  `--repo ipns://NAME` и `--repo ipfs://CID`.
- `repo show --spec` / `--sif` через `ipfs_cid` версии (SIF-лейблы или
  bundle-blob).
- Directory CID: index из `<cid>/index.json`, `repo show` берёт настоящие
  `meta.json`/`spec.appspec`/blob из дерева, IPNS на directory CID и прямой
  gateway `/ipns/<name>/<path>`; fallback на синтез из индекса и SIF-лейблы.
- IPNS: кэш resolved CID + negative cache, `APPSPEC_IPNS_TIMEOUT`,
  fallback на `APPSPEC_IPNS_GATEWAY` (`/api/v0/name/resolve`, `/ipfs/<cid>`,
  `/ipns/<name>/index.json`) для `resolve`/read/pull/show без локального
  `ipfs`, `repo resolve --trace`.
- Федерация индексов: повторяемый `--repo`/`--root` для `ls`/`search`/
  `show`/`verify`, профили с `sources`, слияние пакетов/версий, дедупликация
  по sha256, конфликты по принципу «первый источник побеждает» + `--strict`,
  `--trace` и JSON `sources`/`conflicts`.
- Встроенный IPFS (offline + gateway): `IpfsBackend` (`external` CLI +
  `embedded`), `[ipfs] backend = "external" | "embedded"` / `store`,
  blockstore CIDv1 raw/dag-pb, pin/gc, CARv1 export/import, ed25519 IPNS
  keygen/publish/resolve, `repo ipfs id|gc|keygen|export-car|import-car|
  gateway`; read-only HTTP gateway только на loopback/Unix socket
  (`/ipfs/<cid>`, `/ipns/<name>`, `/api/v0/name/resolve`); `publish --ipns
  --pin-all`, `pull`, `resolve` и read-команды работают без kubo.
- Сетевой доступ embedded: opt-in `[ipfs] network = "http"` + `peers`
  allowlist (env `APPSPEC_IPFS_NETWORK`/`APPSPEC_IPFS_PEERS`), загрузка
  недостающих блоков `/ipfs/<cid>` с проверкой sha256 по CID и IPNS resolve
  через `/api/v0/name/resolve`; по умолчанию offline.
- Короткий путь интеграции с kubo (клиентский seed полученного из IPFS):
  переключатель `repos.toml::share = "on"|true|"off"|false|"ask"` (env
  `APPSPEC_IPFS_SHARE`, CLI `--share-ipfs`/`--no-share-ipfs`); read-команды
  (`ls/search/show/verify`) сидят полученные index/directory/метаданные,
  pull/run/install — root CID + SIF/bundle/manifest/зависимости; всё
  пинится в локальном kubo (`ipfs pin add` / `add --pin`) и анонсируется
  (`ipfs routing provide`); `repo share PKG:VER` — клиентский кэш, не
  публикация в репозиторий (публикация — только админ репо).
- Site: список IPNS-gateway с fallback, mixed-content/прокси, отдельный
  `pages.yml` по расписанию (6ч) и с ручным запуском.
- Overlay-сети (Yggdrasil/Mycelium): клиентские схемы `ygg://`/`yggdrasil://`/
  `mycelium://` в `--from`, `--repo`, профилях и `$APPSPEC_REPO`; IPv6 HTTP
  клиент (скобочный хост); `repo serve --listen ygg://[addr]:port`; overlay-
  IPv6 loopback тесты; `onion://`/`i2p://` — явная ошибка о proxy.

### Осталось (в порядке приоритета)

1. **Встроенный IPFS: Bitswap/DHT/provider** — полноценная pure-Rust нода
   вынесена в отдельный backlog: план и ТЗ —
   [`openspec/changes/add-ipfs-p2p-node/`](../openspec/changes/add-ipfs-p2p-node/proposal.md)
   (`proposal.md`, `design.md`, `tasks.md`). Короткий путь для сети —
   интеграция с kubo (`repo share` + `--share-ipfs`).
2. **Legacy `source.ipfs`** — удалить в v2 с миграцией на `source.ipns`/`url`.
3. **Overlay underlay / Tor-I2P:** proxy в профилях (`socks5h://` для
   `.onion`, HTTP proxy для `.i2p`), серверная публикация onion/I2P, underlay
   для Bitswap (Yggdrasil/Mycelium клиент+сервер уже готовы).

### Встроенный IPFS

**Цель:** `appspec repo publish --ipns --pin-all` и `pull` работают без
внешнего `ipfs` binary и без запущенного kubo.

Выбран **A. In-process Rust IPFS (offline)** — без новых внешних
зависимостей: собственный blockstore и минимальный UnixFS/CAR/IPNS-слой.
Sidecar kubo не нужен.

Что сделано (0.6.46):

- **Spike/решение:** A (in-process offline), networking отложен.
- **Абстракция backend:** `IpfsBackend` trait (`add`, `cat`, `pin`, `gc`,
  `name publish/resolve`, `id`), реализации `ExternalBackend` (kubo CLI) и
  `EmbeddedStore`.
- **Embedded offline:** blockstore CIDv1 raw/dag-pb (sha2-256), pin/gc,
  CARv1 export/import, ed25519 IPNS keygen/publish/resolve (локальные
  подписанные записи).
- **Интеграция:** `[ipfs] backend = "external" | "embedded"`, `store`
  (плюс env `APPSPEC_IPFS_BACKEND`/`APPSPEC_IPFS_STORE`); `repo pin`,
  `publish --ipns --pin-all`, `pull --from ipns://|ipfs://`, `resolve`,
  read-команды и `bundle` публикация без `ipfs` в PATH; `repo ipfs
  id|gc|keygen|export-car|import-car`.
- **Безопасность и gateway:** отдельный `<store>`, read-only HTTP gateway
  `repo ipfs gateway` только на loopback TCP (`127.0.0.1`/`::1`/`localhost`)
  или Unix-сокете (`0600`), публичный bind отклоняется; маршруты
  `/ipfs/<cid>`, `/ipns/<name>`, `/api/v0/name/resolve`.
- **Networking (opt-in HTTP peers):** `[ipfs] network = "http"` + `peers`
  allowlist; недостающие блоки тянутся с пиров `/ipfs/<cid>` с проверкой
  sha256 по CID и кэшируются в store, IPNS resolve — через
  `/api/v0/name/resolve`. По умолчанию offline.

Осталось по встроенному IPFS:

- **Bitswap/DHT/provider (P2P):** вынесено в отдельный backlog-план и ТЗ —
  [`openspec/changes/add-ipfs-p2p-node/`](../openspec/changes/add-ipfs-p2p-node/proposal.md).
  Текущая сборка закрывает сетевой сценарий через kubo (`repo share`:
  pin + `routing provide`) и opt-in HTTP peers allowlist.
- Проверка CIDv1 dag-pb на реальном kubo в CI с `ipfs` binary (raw-CID уже
  покрыт; dag-pb реализован по спецификации UnixFS; опциональный тест
  добавлен и пропускается без `ipfs`).

Критерии (выполнено в 0.6.46):

- тест: publish → IPNS resolve → pull на встроенном backend без kubo;
- CID raw совместим с kubo, dag-pb — по спецификации UnixFS (chunker 256 KiB,
  raw-leaves, balanced, sha2-256);
- `appspec cache`/`repo gc` не удаляют pinned, `repo ipfs gc` сохраняет
  pinned-замыкание;
- миграция external → embedded через CARv1 (`repo ipfs import-car`).

## Новые направления

### 1. TUI

**Цель:** `appspec tui` — интерактивный обзор и управление без запоминания
команд.

Фазы:

1. **Read-only v1**
   - dashboard: запущенные instances, кеш, размеры;
   - список локальных `.appspec`/bundle;
   - repo: index, версии, поиск;
   - JSON/фильтры, клавиатурная навигация, `q`.
2. **Действия**
   - build/run/stop/install/clean;
   - прогресс и логи дочерних процессов;
   - подтверждение destructive-операций.
3. **Repo/IPFS**
   - publish/pin/gc, IPNS resolve;
   - отображение pinned/unpinned и предупреждений.
4. **Без TTY**
   - `appspec tui --json`/`--snapshot` для CI и скриншотов;
   - graceful fallback на обычный help.

Архитектура:

- выделить библиотечный API команд из `main.rs` (build/run/repo/cache);
- `appspec tui` как subcommand с optional feature `tui`
  (`ratatui` + `crossterm`) или отдельный crate, решить по размеру бинаря;
- никаких shell-конкатенаций: действия через typed API.

Критерии:

- TUI не требует root/apptainer для read-only;
- build/run в TUI дают тот же результат, что CLI;
- есть тест рендера без TTY и smoke-сценарий.

### 2. Мониторинг

**Цель:** единый источник правды о том, что происходит с appspec: запущенные
контейнеры, сборки, кеш, repo, IPFS/IPNS и узкие места. CLI и TUI должны
показывать одни и те же данные.

Предполагаемые команды:

```sh
appspec monitor                 # live-таблица (аналог top)
appspec monitor --once --json   # снимок для скриптов/CI
appspec monitor --interval 2s
appspec monitor --format prometheus --listen 127.0.0.1:9464
appspec top                     # alias/краткий режим
```

Что собирать:

- **instances:** имя, PID, SIF, uptime, состояние;
- **cgroups v2:** CPU, memory.current/peak, io.stat, pids.current;
  fallback на `/proc/<pid>/{stat,status,io}`;
- **сеть:** counters из netns, при network isolation — только разрешённые
  интерфейсы;
- **builds:** активные build/job, этап, elapsed, последние строки лога,
  stale SIF, ошибки;
- **cache:** размеры run/bundles/icons, top-N записей, старые записи;
- **repo:** index size, packages/versions, blobs, dangling;
- **IPFS/IPNS:** pinned/unpinned, repo stat, index CID, IPNS resolve,
  доступность провайдера;
- **ошибки/предупреждения:** unpinned index, failed pin, GC risk.

Фазы:

1. **Snapshot v1**
   - `appspec monitor --once --json` со стабильной схемой;
   - read-only, без root;
   - те же коллекторы используют `ps`, `cache ls`, `repo check`.
2. **Live/TUI**
   - `appspec monitor` с интервалом, цветовые пороги;
   - отдельная вкладка `Monitor` в TUI;
   - пауза/фильтры по package/bundle/instance.
3. **История**
   - sampled JSONL в `$XDG_STATE_HOME/appspec/monitor/`
     (не cache: не должна удаляться `cache clean`);
   - retention, `--since`, `--last`, простые графики.
4. **Export**
   - Prometheus/OpenMetrics endpoint (bind loopback по умолчанию);
   - JSON-lines stream;
   - опционально webhook/desktop notifications.
5. **Alerts**
   - пороги CPU/RAM/disk/cache;
   - unpinned IPNS index, missing blob, failed build, stale SIF;
   - только явно включённые правила.

Ограничения:

- cgroups v2 может быть недоступен (Apptainer уже предупреждает об этом);
  в таком случае показываем `n/a`, а не падаем;
- мониторинг не должен сам запускать сборки/пины;
- экспорт metrics — только read-only и loopback по умолчанию.

Критерии:

- `appspec monitor --once --json` валидируется схемой и работает в CI;
- TUI Monitor и CLI показывают одинаковые значения;
- нет root-требований;
- метрики не раскрывают секреты/токены.

### 3. Изоляция сети

**Цель:** приложение/компонент не видит host network по умолчанию там, где
это требуется, и не может ходить в произвольные адреса.

Черновой формат:

```toml
[runtime.network]
mode  = "host"       # host | none | isolated | slirp
allow = ["tcp:443", "udp:53"]
ports = ["8080:80"]  # host:container
dns   = ["1.1.1.1"]
```

Для bundle:

```toml
[bundle.network]
mode = "isolated"

[[components]]
# network наследуется от bundle, можно переопределить
```

Фазы:

1. **Design/spike**
   - проверить rootless Apptainer: `--net`, CNI, `slirp4netns`/`pasta`;
   - определить, что доступно без root и без SUID;
   - зафиксировать, что `--contain` **не** изолирует сеть.
2. **`mode = "none"`**
   - отдельный netns, только loopback;
   - тест: `curl` наружу падает, Unix-сокеты работают.
3. **`mode = "isolated"`**
   - slirp/pasta или CNI, DNS, allowlist, port publishing;
   - интеграция с X11/D-Bus/pulse (это не TCP, но проверять).
4. **Bundle**
   - наследование/override для base и components;
   - instance-компоненты и их сокеты (`socket_dir`, `daemon_socket`);
   - bridge-скрипты не должны обходить политику.
5. **Безопасность**
   - host network остаётся default только для совместимости;
   - для новых спеков рекомендовать `none`/`isolated`;
   - deny-by-default для исходящих, если включён allowlist.

Критерии:

- `appspec run --network none` не имеет внешней сети;
- allowlist разрешает только указанные адреса/порты;
- bundle-компоненты видят только разрешённые сокеты;
- тесты на отсутствие утечки host network.

### 4. Overlay-сети: Yggdrasil, Mycelium, I2P, Onion

**Цель:** repo и приложения могут публиковаться и потребляться через
децентрализованные/анонимные сети без изменения модели подписи и доверия.

Важно разделять:

- **Yggdrasil / Mycelium** — IPv6-overlay. Адрес — обычный IPv6, TCP/UDP
  работают напрямую; это шифрование/маршрутизация, но не анонимность.
- **I2P / Onion** — скрытые сервисы. Прямого IP нет; клиент ходит через
  HTTP/SOCKS-прокси, сервер публикует tunnel/onion service.

Предполагаемые схемы:

```text
ygg://[200:…]/repo
mycelium://[4xx:…]/repo
i2p://<b32>.b32.i2p/repo
onion://<v3>.onion/repo
```

Клиент:

```sh
appspec repo pull foo:1.0 --from onion://abc…onion
appspec repo pull foo:1.0 --from i2p://abc…b32.i2p
appspec repo pull foo:1.0 --from ygg://[200:…]
appspec repo pull foo:1.0 --from mycelium://[4xx:…]
```

Сервер:

```sh
appspec repo serve --listen yggdrasil
appspec repo serve --listen mycelium
appspec repo serve --listen onion --onion-control 127.0.0.1:9051
appspec repo serve --listen i2p --i2p-proxy 127.0.0.1:4444
```

Фазы:

1. **Transport abstraction** — частично (Yggdrasil/Mycelium)
   - `overlay::normalize_http_url` + IPv6-скобочный HTTP-клиент;
   - proxy-поддержка в профилях: `socks5h://` (Tor), HTTP-прокси (I2P) —
     осталось;
   - схемы URL, таймауты, TLS/redirect policy, тесты — для overlay/IPv6 есть.
2. **Клиент** — частично (Yggdrasil/Mycelium)
   - Yggdrasil/Mycelium: HTTP по IPv6, `--from`, `--repo`, `$APPSPEC_REPO`,
     `repos.toml` — готово;
   - Tor: `HTTP over SOCKS5`, `.onion` только через proxy — осталось;
   - I2P: HTTP proxy, `.i2p`/b32-адреса — осталось.
3. **Сервер/публикация** — частично
   - Yggdrasil/Mycelium: `repo serve --listen ygg://[addr]:port` /
     `mycelium://...`, bind на overlay-IPv6, вывод адреса — готово;
   - Tor: `ADD_ONION` через ControlPort (ephemeral или persistent key),
     `--onion-target-port`; либо генерация `torrc`-сниппета — осталось;
   - I2P: server tunnel через i2pd `tunnels.conf` или генерация сниппета —
     осталось;
   - `repo serve` печатает `.onion`/`.i2p`/IPv6-адрес и проверяет
     доступность локально.
4. **Публикация и доверие**
   - подпись `index.json` и `trusted_keys` обязательны независимо от сети;
   - overlay не заменяет проверку целостности;
   - в `repo publish` — опционально `--announce-ygg/--announce-onion/…`
     (просто печать/запись адресов, без внешнего реестра).
5. **Мониторинг и сеть**
   - статус peers/tunnel/onion, latency, ошибки proxy;
   - network isolation: приложение не должно само ходить в overlay,
     если ему не разрешено; прокси — только host-side;
   - TUI/Monitor: отдельная колонка transport/network.

Зависимости:

- proxy и `repos.toml` — из repo transport v2;
- Tor/I2P daemon’ы остаются внешними; appspec генерирует конфиг/управляет
  ControlPort, но не встраивает анонимную сеть;
- Yggdrasil/Mycelium можно поддержать без новых зависимостей (IPv6 + bind);
- embedded IPFS может использовать эти сети как underlay для Bitswap.

Критерии:

- `repo pull` работает через каждый из четырёх transport’ов (mock-прокси
  для Tor/I2P, loopback IPv6 для Ygg/Mycelium);
- `repo serve --listen onion/i2p` печатает рабочий адрес и не требует
  root;
- подпись/`trusted_keys` проверяются одинаково;
- нет утечки overlay-трафика в host network при network isolation.

---

## Зависимости и порядок

- TUI и monitoring используют общий слой коллекторов; `monitor --once --json`
  можно сделать раньше полноценного TUI.
- TUI зависит от выделения библиотечного API команд.
- Embedded IPFS зависит от `IpfsBackend`; сеть embedded-узла должна
  учитывать network isolation.
- Network isolation нужен до того, как встроенный IPFS начнёт слушать
  TCP/gateway по умолчанию; мониторинг должен показывать сетевые counters
  по netns.
- Overlay-сети зависят от proxy/transport v2 и должны учитывать
  network isolation; Yggdrasil/Mycelium — минимальная зависимость (IPv6 + bind).
- 0.7.0 cleanup не блокирует новые направления, но уменьшает legacy.

## Предлагаемый следующий релиз

1. **0.7.0**: удалить deprecated + migration notes.
2. **Network isolation, phase 1–2**: `none`, тесты, документация.
3. **Monitoring snapshot + TUI read-only v1**: общий collector,
   `monitor --once --json`, простая live-таблица/вкладка.
4. **Embedded IPFS spike** и решение A/B.
