# Roadmap

Актуально на **2026-12-19**, appspec **0.6.45**.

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

- Реальная проверка `template = "electron"` на хосте с buildah/apptainer.
- Уменьшение зависимости GUI-шаблонов от magicpak.
- Опция `fakeroot` в спеке.
- virt-stack: SLIRP/passt, `/dev/kvm`, polkit, smoke на вложенной виртуализации.

### P3. MCP и гигиена

- MCP: MCP Tasks extension (`T7.2b`), перевод write-операций на библиотечный
  API (`T7.1c`), метрики/tracing (`T7.3b`), локализация промптов (`T7.5`).
- Storefront: T8 — дополнительные языки и внешняя тема `--theme`
  (RSS/Atom уже реализованы в 0.6.39); обновление полного Markdown-описания
  из `meta.json`/каталога в рантайме (`RT-2`) — сейчас только пересборкой.
- Обновить `docs/repo.md` (устаревшие «76 тестов», «HTTP only»).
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
- IPNS: кэш resolved CID + negative cache, `APPSPEC_IPNS_TIMEOUT`,
  fallback на `APPSPEC_IPNS_GATEWAY` (`/api/v0/name/resolve`, `/ipfs/<cid>`,
  `/ipns/<name>/index.json`) для `resolve`/read/pull/show без локального
  `ipfs`, `repo resolve --trace`.
- Site: список IPNS-gateway с fallback, mixed-content/прокси, `pages-refresh`
  по расписанию.

### Осталось (в порядке приоритета)

1. **Федерация индексов**
   - несколько IPNS/HTTP-источников для read-команд (`ls`/`search`/`show`/
     `verify`) и профилей, а не только fallback-цепочка в `pull`;
   - выбор/слияние версий между федеративными индексами, диагностика
     конфликтов и источник каждой версии.
2. **Repo через IPFS/HTTP gateway: directory CID**
   - `repo show` берёт настоящий `meta.json` из directory CID, если
     репозиторий опубликован деревом; fallback на синтез из индекса уже есть.
3. **Встроенный IPFS** (см. ниже).
4. **Legacy `source.ipfs`** — удалить в v2 с миграцией на `source.ipns`/`url`.
5. **Overlay underlay** — Yggdrasil/Mycelium как транспорт для Bitswap (см.
   раздел Overlay-сети).

### Встроенный IPFS

**Цель:** `appspec repo publish --ipns --pin-all` и `pull` работают без
внешнего `ipfs` binary и без запущенного kubo.

Два варианта, выбрать после spike:

- **A. In-process Rust IPFS**
  - blockstore + CIDv1 (raw/dag-pb, sha2-256), pin/gc, CAR import/export;
  - HTTP gateway (read-only) и локальный API;
  - IPNS key gen/publish/resolve;
  - Bitswap/DHT/provider — опционально, по умолчанию private/offline.
- **B. Embedded kubo sidecar**
  - appspec управляет приватным kubo-процессом (Unix socket, отдельный repo,
    auto-start/stop), бинарь поставляется отдельно/пакетом;
  - проще для 100% совместимости, но не «in-process».

План:

1. **Spike** (1–2 дня): оценить `rust-ipfs`/`iroh`/`libp2p` на совместимость
   CID/IPNS; зафиксировать решение.
2. **Абстракция backend:** `IpfsBackend` trait (`add`, `cat`, `pin`, `gc`,
   `name publish/resolve`, `id`); текущий CLI kubo — первый backend.
3. **Embedded offline:** blockstore, pin, CAR, gateway, IPNS keys.
4. **Networking:** Bitswap/DHT/provider, allowlist, opt-in.
5. **Интеграция:** `[ipfs] backend = "external" | "embedded"`,
   `publish --ipns --pin-all` без `ipfs` в PATH.
6. **Безопасность:** gateway только loopback/Unix socket, отдельный repo,
   запрет публичного API по умолчанию.

Критерии:

- тест: publish → IPNS resolve → pull на встроенном backend без kubo;
- CID совместим с kubo для SIF/index;
- `appspec cache`/`repo gc` не удаляют pinned;
- миграция external → embedded через CAR.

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

1. **Transport abstraction**
   - `RepoTransport`: HTTP/HTTPS, IPFS/IPNS, OCI, overlay;
   - proxy-поддержка в профилях: `socks5h://` (Tor), HTTP-прокси (I2P);
   - схемы URL, таймауты, TLS/redirect policy, тесты с mock-прокси.
2. **Клиент**
   - Yggdrasil/Mycelium: обычный HTTP по IPv6, выбор локального адреса;
   - Tor: `HTTP over SOCKS5`, `.onion` только через proxy;
   - I2P: HTTP proxy, `.i2p`/b32-адреса;
   - `--from`, `--profile`, `$APPSPEC_REPO` и `repos.toml`.
3. **Сервер/публикация**
   - Yggdrasil/Mycelium: bind на overlay-IPv6, вывод готового URL;
   - Tor: `ADD_ONION` через ControlPort (ephemeral или persistent key),
     `--onion-target-port`; либо генерация `torrc`-сниппета;
   - I2P: server tunnel через i2pd `tunnels.conf` или генерация сниппета;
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
