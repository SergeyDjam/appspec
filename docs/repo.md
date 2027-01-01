# appspec repo — локальный и удалённый репозиторий SIF

`appspec repo` — централизованный репозиторий SIF-образов, построенный
на метаданных, вкомпилированных в SIF при `appspec build`. Один SIF —
источник истины; репозиторий — индекс поверх него.

## Быстрый старт

```sh
# 1. Собрать SIF (как обычно)
appspec build examples/strawberry.appspec

# 2. Инициализировать репозиторий (по умолчанию — ~/.local/share/appspec/repo)
appspec repo init

# 3. Добавить SIF
appspec repo add examples/strawberry.sif

# 4. Посмотреть, что есть
appspec repo ls
appspec repo show strawberry:1.2.31-1
appspec repo search player
```

## Конфигурация

Phase 1: server и client config **разделены** и живут вне repository root.

* `repo-server.toml` — один репозиторий: `[repo].root`, `[policy]`,
  `[signing]`, `[server]`, `[[server.tokens]]`, `[server.tls]`.
* `repos.toml` — именованные профили источников:
  `source = { path | url | ipns }` (legacy `ipfs` устарел), опционально
  `sources` для федерации, `token`, `trusted_keys`, `allow_unsigned`, `share`.

Полный справочник — [`docs/repo-config.md`](repo-config.md).

Repository root — **data-only** (`index.json`, `blobs/`, `packages/`,
`refs/`, `.lock`). `config.toml` внутри root **не создаётся**; legacy —
через `repo migrate-config`.

Флаги:

| Флаг | Где | Что |
|---|---|---|
| `--config PATH`, `-c PATH` | `serve`, `sign`, `pull`, `publish-index`, `export-oci`, `token *`, `server init`, `migrate-config`, `init` | Путь к `repo-server.toml` (alias: `--server-config`) |
| `--profile NAME` | `pull`, `push`, `run`, `install` | Профиль из `repos.toml` |
| `--client-config PATH` | `client init`, `client ls` | Путь к `repos.toml` |
| `--root PATH` | локальные команды | Переопределяет `[repo].root` |

Новые команды:

| Команда | Что делает |
|---|---|
| `repo token gen NAME [--config PATH] [--write-file PATH] [--mode OCTAL]` | Сгенерировать, записать sha256 в server config |
| `repo token ls [--config PATH]` | Список (sha256-префиксы) |
| `repo token check NAME (--value \| --file \| stdin) [--config PATH]` | Exit 0/1 |
| `repo token rm NAME [--config PATH]` | Удалить |
| `repo client init --profile N (--source-path P \| --source-url U \| --source-ipns NAME) [--token-env VAR] [--token-file P] [--default]` | Создать профиль (ipns можно комбинировать с url для fallback) |
| `repo client ls [--json]` | Список профилей |
| `repo server init --root PATH [--config PATH]` | Создать server config |
| `repo migrate-config <root> [--config PATH]` | Legacy → `repo-server.toml` |


## Раскладка

```
<root>/
├── index.json              # кэш каталога (BTreeMap → детерминированный JSON)
├── index/.keep             # forward-compat для шардирования (v2)
├── blobs/sha256/<ab>/<…>   # content-addressed SIF'ы (immutable)
├── packages/<name>/<ver>/
│   ├── meta.json           # все поля org.appspec.* + computed
│   ├── spec.appspec        # полный .appspec (для воспроизводимости)
│   └── sha256              # sha256 SIF для быстрой проверки
├── refs/<name>.toml        # latest / stable / произвольные теги
└── .lock                   # flock на write-операции
```

`meta.json` и `index.json` содержат `kind = "sif" | "bundle"` (0.6.1;
старые записи без поля считаются `sif`). У bundle-пакета в каталоге
дополнительно лежит `manifest.json` с закреплёнными `name:version-release`
и хешами, а в meta/index заполнены `bundle_sha256`, `manifest_sha256` и
`manifest_ipfs_cid`.

Корень по умолчанию: `$APPSPEC_REPO` → `$XDG_DATA_HOME/appspec/repo` → `$HOME/.local/share/appspec/repo`.

## Команды

### Инициализация

```sh
appspec repo init [PATH] [--name NAME] [--description TEXT] [--token NAME]
```

`--token NAME` генерирует 32-байтный токен, печатает его **один раз**
в stdout (`token NAME: <hex>`) и сохраняет `sha256:` от него в `config.toml`.
Повторный `init` с тем же именем — no-op, с другим — ошибка.

### Локальные операции

| Команда | Что делает |
|---|---|
| `repo add <SIF\|app.appspec\|bundle.appspec>… [--arch A] [--force] [--release-suffix N] [--pin-ipfs] [--no-build]` | Добавить SIF, app spec или bundle |
| `repo add-bundle <bundle.appspec> --version V [--release R] [--epoch N]` | Явный alias для bundle |
| `repo ls [PKG] [--json]` | Список пакетов / версий |
| `repo show PKG:VER [--json] [--spec] [--sif PATH]` | Метаданные / спек / копия SIF |
| `repo reindex` | Пересобрать index.json из packages/ (идемпотентно) |
| `repo check [--deep]` | Проверить целостность (sha256 blob'ов, spec) |
| `repo gc [--dry-run] [--keep N]` | Удалить unreferenced blob'ы |
| `search [Q] [--license L] [--arch A] [--vendor V] [--requires P] [--installed] [--show-installed] [--root REPO]…` | Поиск по локальным/удалённым/федеративным источникам (`repo search` — deprecated alias) |
| `repo pin [--dht]` | Пиннить блобы в IPFS и заполнить отсутствующие `ipfs_cid` |
| `repo share PKG:VER` | Сделать локальный пакет доступным через kubo/IPFS (pin + provide) |
| `repo resolve NAME [--trace] [--timeout-secs N]` | Резолв IPNS-имени в index CID (отладка) |
| `repo ipfs {id,gc,keygen,export-car,import-car,gateway}` | Встроенный offline IPFS backend и read-only gateway |

`repo add` идемпотентен по ключу `(name, version, release, epoch, arch)`.
`--release-suffix N` даёт `release = "<original>.N"` (например `1.2`).

`repo add app.appspec` читает app-спек, находит его SIF (`[runtime].sif_file`
или `<name>.sif`), при необходимости пересобирает (`appspec build --force`)
и добавляет SIF как обычно. `--no-build` запрещает сборку: отсутствующий SIF
даёт ошибку, устаревший используется с warning.

~~~sh
appspec repo add vscodium.appspec
appspec repo add vscodium.appspec --no-build --force
~~~

Bundle-спек (`[bundle]`) определяется автоматически. Версия берётся из
`[bundle] version` (или `--version`); `release` по умолчанию `1`.
Источники base/components могут быть repo-ref (`foo`, `foo:1.0`,
`foo:1.0-1`), `cid` или локальный `spec = "./foo.appspec"`. Для локального
spec недостающий пакет автоматически публикуется (`repo add foo.appspec`:
сборка/поиск SIF → add → reindex), после чего bundle добавляется;
`--no-deps` отключает это, `--no-build` запрещает сборку. Локальные
`sif`/`manifest` не публикуются. Локальный файл расширения пинится в IPFS
и сохраняется как `cid`. В пакет пишутся `spec.appspec`, `manifest.json` и
`meta.json` с `kind = "bundle"`, `bundle_sha256`, `manifest_sha256` и
`manifest_ipfs_cid`.

~~~sh
appspec repo add vscodium-bundle.appspec --version 1.0
appspec repo add-bundle vscodium-bundle.appspec --version 1.0 --release 2
~~~

### Подписи

```sh
# Создать ключ и подписать (если ключа нет — сгенерируется)
appspec repo sign [--key PATH]
# → signed: <root>/index.json
# → pubkey: ed25519:<hex>

# Проверить
appspec repo verify --pubkey <(appspec repo sign --key X --root R | grep pubkey)
# или через config.toml: [signing].pubkey = "ed25519:<hex>"
```

Подпись — **ed25519** над **JCS-канонизацией** `index.json` без поля `signature`
(RFC 8785, минимум — только String/u64/BTreeMap/Vec/null/bool).

Ключи:
- приватный: `$APPSPEC_SIGNING_KEY` → `$XDG_CONFIG_HOME/appspec/signing.key` → `$HOME/.config/appspec/signing.key`, режим 0600;
- allowlist: `$XDG_CONFIG_HOME/appspec/trusted-keys.toml` → `$HOME/.config/appspec/trusted-keys.toml`:

```toml
[[keys]]
name   = "release-2026"
pubkey = "ed25519:<hex>"
```

### HTTP-сервер и публикация

```sh
# Сервер (read + push)
appspec repo serve --root <root> --listen 127.0.0.1:8080

# Клиент: push
APPSPEC_REPO_TOKEN=... appspec repo push --to http://host:8080 pkg.sif
# или
appspec repo push --to http://host:8080 --token-file ~/.token pkg.sif

# Клиент: pull
appspec repo pull pkg:1.0.0-1 --from http://host:8080 --trusted-key <pubkey.txt>
appspec repo pull pkg:1.0.0-1 --from /path/to/other/repo
appspec repo pull pkg:1.0.0-1 --via ipfs
appspec repo pull pkg:1.0.0-1 --from ipfs://<index-cid>
```

**Fail-closed (§10.2 ТЗ):** если в allowlist есть хоть один ключ, `pull --from URL`
**требует** валидную подпись `index.json`. `--allow-unsigned` — единственный
способ обойти (с warning'ом).

HTTP-клиент repo (`pull`/`push`/read-команды) работает с `http://`
(для `https://` — reverse proxy nginx/caddy). Сервер `repo serve` умеет
TLS через `[server.tls]` (`cert`/`key`, rustls) и печатает схему `https://`.

### IPFS

```sh
appspec repo add --pin-ipfs pkg.sif            # пинит blob, пишет ipfs_cid
appspec repo publish-index --pin              # → CID в stdout и <root>/ipfs-index.cid
appspec repo pull pkg:1.0.0-1 --via ipfs      # из локального индекса
appspec repo pull pkg:1.0.0-1 --from ipfs://<index-cid>   # федерация
```

### Overlay-сети: Yggdrasil / Mycelium

Клиент принимает overlay-схемы в `--from`, `--repo`/`--root` (read/show/
verify), профилях `source.url` и `$APPSPEC_REPO`:

```sh
appspec repo ls   --repo ygg://[200:abcd::1]:8844/repo
appspec repo pull foo:1.0-1 --from mycelium://[4xx:abcd::1]:8844/repo
appspec repo push --to ygg://[200:abcd::1]:8844 /path/foo.sif
```

- `ygg://[ipv6][:port]/path` (алиас `yggdrasil://`) и
  `mycelium://[ipv6][:port]/path` — это обычный HTTP по маршрутизируемому
  IPv6; схема нормализуется в `http://[ipv6]:port/path`, подпись/`trusted_keys`
  проверяются так же, как для HTTP.
- Сервер может слушать overlay-IPv6 напрямую:
  ```sh
  appspec repo serve --root /srv/repo --listen 'ygg://[200:abcd::1]:8844'
  appspec repo serve --root /srv/repo --listen '[200:abcd::1]:8844'
  ```
  Вывод: `listening on http://[200:abcd::1]:8844 (ygg://...)`.
- `onion://` и `i2p://` пока возвращают явную ошибку о необходимости
  SOCKS5/HTTP proxy (proxy в профилях и Tor/I2P transport — следующий этап).
- IPv6 в HTTP-клиентах поддерживается в скобочной форме (`[::1]`).

### OCI export

```sh
appspec repo export-oci --registry ghcr.io/user --dry-run appspec-index
appspec repo export-oci --registry ghcr.io/user appspec-index
```

Требует `oras` в `PATH` (`--dry-run` — не требует). Схема:

- `<registry>/<target>:latest` — artifact manifest, `artifactType = application/vnd.appspec.index.v1+json`, blob — index.json
- `<registry>/<name>:<ver>` — artifact manifest, `artifactType = application/vnd.appspec.sif.v1+json`, blob — SIF
- bundle-версии — `application/vnd.appspec.bundle.v1+json`; один JSON-блоб
  (`schema`, `kind`, `spec`, `manifest`), чтобы sha256 spec/manifest
  оставались проверяемыми. `repo pull --from oci://...` восстанавливает
  bundle и рекурсивно тянет зависимости.

### Установка пакета из репозитория

```sh
appspec install vscodium-dev
appspec install vscodium --from ipns://k51...
appspec install git:2.47.2-1 --root /srv/appspec-repo
```

Без локального `.appspec` команда резолвит пакет (local + remote, самая
новая версия), при необходимости делает pull и:

- SIF-пакет ставит через обычный install (SIF, setup, launcher, desktop);
- bundle собирает launcher и кладёт его в `$XDG_BIN_HOME`/`~/.local/bin`
  (или `/usr/local/bin` для `--global`).

Флаги источника: `--from`, `--profile`, `--root`, `--trusted-key`,
`--allow-unsigned`. `--custom` требует локальный спек.

Удаление установленного пакета:

```sh
appspec uninstall vscodium-dev
appspec uninstall vscodium --global
```

Bundle удаляет установленный launcher; SIF — все файлы из install-manifest
(SIF, setup, launcher, desktop/icons) и state. Для старых установок есть
fallback по `<bin-dir>/<name>` и install-manifest. Путь к локальному
`.appspec` работает как раньше.

## Спека: `[dependencies]` и `[build].base_digest`

### `[dependencies]` (E7)

```toml
[dependencies]
requires  = ["gstreamer >= 1.22", "qt6-base"]
provides  = ["music-player"]
conflicts = ["strawberry-nightly"]
```

Правила:
- `requires` — `name [op ver]`, операторы `=`, `>=`, `<=`, `>`, `<`, без запятых;
- `provides`/`conflicts`/`replaces` — голые имена пакетов, без операторов.

Лейблы `org.appspec.dependencies.*` пишутся **только если непусто**
(обратная совместимость). `repo add` читает их как JSON-массивы.

### `[build].base_digest` (E7)

```toml
[build]
base        = "debian:trixie"
base_digest = "sha256:<64 lowercase hex>"
```

`appspec build` подменяет `base` на `<repo>@<digest>` (тег отбрасывается).
В Dockerfile — `FROM debian@sha256:…`. В `meta.json` — поле `base_digest`.

## Bundle: repo-ref `spec` и `bundle.lock`

```toml
[bundle]
name = "vscodium-dev"
base = { spec = "vscodium:1.135.06055" }

[[components]]
name    = "git"
spec    = "git:2.47.2"
provide = "git"
```

`spec = "name[:ver]"` — универсальный источник (0.6.0). Для repo-ref
резолвится через локальный `index.json` (или `$APPSPEC_REPO`) по тем же
правилам, что `appspec run`: `latest`, max release для `name:ver`, точный
ключ для `name:ver-rel`. Старая форма `repo = "name:ver"` — deprecated
alias.

`appspec bundle lock` создаёт `bundle.lock.toml`:

```toml
[bundle]
name      = "vscodium-dev"
locked_at = "2026-11-01T00:00:00Z"

[base]
repo        = "vscodium:1.135.06055"
sif_sha256  = "0123ab…"
spec_sha256 = "a1b2c3…"

[[components]]
name        = "git"
repo        = "git:2.47.2-1"   # канонический name:version-release
sif_sha256  = "74df01f…"
spec_sha256 = "a1b2c3…"
```

`appspec build` при наличии lock'а сверяет `sif_sha256`; при дрейфе — warning,
но идёт по свежему индексу. `--locked` превращает дрейф в ошибку.

## HTTP API

| Метод | Путь | Ответ |
|---|---|---|
| GET | `/healthz` | `{"status":"ok"}` |
| GET | `/index.json` | index.json |
| GET | `/blobs/sha256/<ab>/<…>` | SIF (octet-stream) |
| GET | `/packages/<name>/<v>/meta.json` | meta.json |
| GET | `/packages/<name>/<v>/spec.appspec` | spec |
| GET | `/refs/<name>.toml` | refs |
| POST | `/api/v1/push` | push (Bearer-token) |

Все ошибки — `{"error": "<kind>", "reason": "..."}`.

## Переменные окружения

| Переменная | Значение |
|---|---|
| `APPSPEC_REPO` | Path \| URL \| profile name. Порядок: `--profile` → `--root`/`--to`/`--from` → `$APPSPEC_REPO` → `default` |
| `APPSPEC_REPO_TOKEN` | **Только токен** для `push`. Не destination. |
| `APPSPEC_REPO_SERVER_CONFIG` | Путь к `repo-server.toml` (после `--config`) |
| `APPSPEC_REPO_CLIENT_CONFIG` | Путь к `repos.toml` |
| `APPSPEC_SIGNING_KEY` | Приватный ключ (после `[signing].key`) |
| `APPSPEC_IPNS_GATEWAY` / `APPSPEC_IPFS_GATEWAY` | Упорядоченный список HTTP IPNS/IPFS-gateway через запятую |
| `APPSPEC_IPNS_TIMEOUT`, `APPSPEC_IPNS_CACHE_TTL`, `APPSPEC_IPNS_NEGATIVE_TTL`, `APPSPEC_IPNS_CACHE_DIR` | Таймаут резолва и параметры кэша IPNS |
| `APPSPEC_IPFS_BACKEND`, `APPSPEC_IPFS_STORE`, `APPSPEC_IPFS_NETWORK`, `APPSPEC_IPFS_PEERS`, `APPSPEC_IPFS_SHARE` | Встроенный IPFS backend, HTTP-пиры и клиентский seed |
| `XDG_CONFIG_HOME` | discovery `repo-server.toml` / `repos.toml` |
| `XDG_DATA_HOME` | fallback `default_root()` |
| `APPSPEC_APPTAINER`, `APPSPEC_IPFS`, `APPSPEC_ORAS` | Переопределение/моки бинарей |
## Ограничения v1

- Repo HTTP-клиент (`--from`, `repo ls/show/verify`, push) — только `http://`
  (плюс overlay-схемы `ygg://`/`mycelium://`, которые сводятся к HTTP по IPv6);
  для HTTPS/Tor/I2P используйте reverse proxy. `onion://`/`i2p://` требуют
  proxy и пока не реализованы.
- Chunked/keep-alive/HTTP2 не поддерживаются.
- Multi-arch: `name:ver-release` без `--arch` при коллизии — ошибка
  `ambiguous` (в v2 — `versions[ver][arch]`).
- Resumable upload — не в v1. `pull --spec-only` через IPFS/OCI работает с 0.6.22 (спек восстанавливается из лейблов SIF, нужен `apptainer`).

## Тесты

Тесты запускаются командами `cargo test --release` (core) и
`cargo test --release --locked -p appspec-mcp` (MCP). Покрытие репозитория:

- `tests/repo_e1.rs`, `tests/e3.rs`–`tests/e10.rs` — init/add/ls/show/
  reindex/check/gc/search, bundles/lock, HTTP server/client/push, ed25519/JCS,
  IPFS/OCI-моки, TLS `repo serve`;
- `tests/ipns.rs`, `tests/ipfs_embedded.rs`, `tests/repo_directory.rs`,
  `tests/repo_federation.rs`, `tests/repo_pin.rs`, `tests/repo_share.rs` —
  IPNS-кэш/gateway, встроенный blockstore и HTTP-пиры, directory CID,
  федерация индексов, pin и клиентский seed;
- `tests/site_*.rs`, `tests/scheme_install.rs` — витрина и `appspec://CID`.

End-to-end: `scripts/smoke-e2e.sh`.
## IPNS

IPNS — mutable-имя репозитория. В отличие от `ipfs://<cid>` (immutable),
`ipns://<name>` резолвится в текущий index CID, что позволяет публиковать
обновления `index.json` без смены URL.

### Server config

```toml
[ipfs]
backend   = "external"              # external (kubo CLI) | embedded (offline)
pin       = true
ipns_key  = "appspec-corp"          # имя в `ipfs key list` / ключ embedded
ipns_name = "k51qzi5uqu5d..."       # кеш, обновляется при publish
# store   = "/var/lib/appspec/ipfs" # каталог данных embedded backend
```

- `backend` — `external` (по умолчанию, `ipfs` CLI) или `embedded`
  (встроенный offline blockstore, см. ниже);
- `store` — каталог встроенного backend; по умолчанию
  `$APPSPEC_IPFS_STORE` → `$XDG_DATA_HOME/appspec/ipfs` →
  `$HOME/.local/share/appspec/ipfs`;
- `ipns_key` — имя ключа в локальном `ipfs` keystore (для external) или
  ключ в `<store>/keys/` (для embedded). Для external создать ключ:
  ```sh
  ipfs key gen appspec-corp
  ```
  Для embedded ключ создаётся автоматически при первом `publish --ipns`
  (или явно `appspec repo ipfs keygen appspec-corp`);
- `ipns_name` — производное от pubkey ключа. Кешируется в config для
  отображения; источник истины — DHT (external) или локальные подписанные
  записи `<store>/ipns.json` (embedded).
- `ipns_lifetime` — срок жизни IPNS-записи в kubo (`ipfs name publish
  --lifetime`), default `8760h` (1 год; env `APPSPEC_IPNS_LIFETIME`), чтобы
  запись не истекала через сутки без republish. Для публичных gateway
  нужен `backend = "external"` (kubo): embedded-запись локальная и DHT её
  не видит.

IPNS-ключ и signing-ключ по умолчанию **независимы**:

- IPNS = «я контролирую это имя сейчас» (mutable);
- Signing = «я выпустил этот index» (immutable).

Опционально можно связать их: `ipfs key import appspec-corp signing.key`.

### Публикация

```sh
appspec repo publish --ipns                   # publish + ipfs name publish
appspec repo publish --no-ipns                # publish без IPNS
appspec repo publish                          # IPNS, если ipns_key задан
appspec repo publish-index --ipns             # алиас, работает так же
```

`--ipns` без `[ipfs].ipns_key` — ошибка с подсказкой про `ipfs key gen`.

Вывод:

```
bafkrei...                          (index CID, stdout)
published: k51... (index bafkrei...) (IPNS name, stderr)
```

### Резолв

```sh
appspec repo resolve k51qzi5uqu5d...      # → index CID (только чтение)
appspec repo resolve k51... --timeout-secs 60
```

### Использование в pull

Через `--from`:

```sh
appspec repo pull pkg:1.0.0-1 --from ipns://k51... --trusted-key pub.txt
```

Через профиль (fallback chain `ipns → url`):

```toml
[[repos]]
name   = "corp"
source = { ipns = "k51qzi5uqu5d...", url = "http://repo.corp:8080" }
trusted_keys = ["file:~/.config/appspec/trusted-keys.toml"]
```

```sh
appspec repo pull pkg:1.0.0-1 --profile corp
```

При недоступности IPNS (timeout, daemon down) — падение в HTTP.
При недоступности обоих — агрегированная ошибка с двумя причинами.

### Latency

- `ipfs name publish` на локальном узле — секунды;
- `ipfs name resolve` с чужой машины — 1–3 минуты на первом резолве
  (DHT walk), потом кеш;
- `resolve --timeout-secs 30` по умолчанию; `pull` идёт с hard-timeout
  30 s и падает в fallback.

### Fail-closed

Подпись index проверяется независимо от транспорта. `trusted_keys`
в профиле работает и для `ipns://`, и для `http://`.

### Миграция: ipfs_cid в meta.json

С 0.4.4 `ipfs_cid` пишется в `meta.json` **всегда** (не только с
`--pin-ipfs`). Для legacy-пакетов:

```sh
appspec repo reindex --backfill-cid
```

Заполняет `ipfs_cid` из `sif_sha256` для старых записей.

### Ограничение CIDv1/raw

`cid_v1_from_sha256` даёт CIDv1/raw/sha2-256. Это совпадает с `ipfs add`
для файлов ≤ 256 KB (один блок). Для больших SIF `ipfs add` возвращает
dag-pb root, чей CID не выводится из sha256. `--pin-ipfs` на таком
файле упадёт с «CID mismatch» — защита от молчаливой поломки
`pull --via ipfs`.

### IPFS-публикация: end-to-end

`publish --ipns` публикует **index.json** в IPFS и привязывает к IPNS-имени.
Блобы SIF — отдельные IPFS-объекты, адресуемые по `ipfs_cid` из индекса.
Чтобы они были **доступны в сети**, их нужно **запинить**.

~~~sh
# Publisher
appspec repo init /srv/repo --config ~/.config/appspec/repo-server.toml
appspec repo add --pin-ipfs foo.sif
appspec repo add --pin-ipfs bar.sif
appspec repo sign
appspec repo publish --ipns
~~~

### IPFS-публикация: конфигурация и consumer

~~~toml
[ipfs]
ipns_key = "appspec-corp"
~~~

`pull --from ipns://<name>`, read-команды (`ls`, `search`, `verify`, `show`)
и `repo resolve` используют цепочку:

1. кэш resolved CID (`APPSPEC_IPNS_CACHE_TTL`, по умолчанию 60с; `0` отключает
   кэш вместе с negative cache);
2. активный backend: локальный `ipfs name resolve` / `ipfs cat` (external)
   или встроенный blockstore/IPNS-записи (embedded); таймаут
   `APPSPEC_IPNS_TIMEOUT`, по умолчанию 30с; negative cache
   `APPSPEC_IPNS_NEGATIVE_TTL`, 10с;
3. HTTP IPNS/ipfs gateways из `APPSPEC_IPNS_GATEWAY` (список через запятую):
   `/api/v0/name/resolve?arg=<name>` (POST/GET), затем `/ipfs/<cid>/index.json`
   (directory CID) или `/ipfs/<cid>` (raw index CID), а также
   `/ipns/<name>/index.json` / `/ipns/<name>`;
4. проверка подписи индекса, затем `ipfs_cid` → SIF/манифест, проверка
   `sif_sha256` и запись в локальный репозиторий (`--root`).

`appspec repo resolve --trace <name>` печатает в stderr источник CID
(`cache`, `local ipfs`, `gateway …`) и ошибки неудачных попыток; `--timeout-secs`
переопределяет таймаут. Каталог кэша: `APPSPEC_IPNS_CACHE_DIR` или
`$XDG_CACHE_HOME/appspec/ipns`.

**Read-команды** (`ls`, `search`, `verify`, `show`) поддерживают `--root
ipns://NAME` и `--root ipfs://CID`. Поддерживаются оба вида IPFS-источника:

- **directory CID** (репозиторий опубликован деревом): индекс читается из
  `<cid>/index.json`; `show` берёт настоящий `packages/<pkg>/<ver>/meta.json`
  и `spec.appspec` из дерева, `--sif` при отсутствии `ipfs_cid` — блоб из
  `blobs/sha256/<ab>/<rest>`. Для IPNS, указывающего на directory CID,
  файлы читаются из `<resolved-cid>/<path>`, а при прямом gateway fallback —
  из `/ipns/<name>/<path>`;
- **raw index CID**: индекс читается из `<cid>`, `show` синтезирует метаданные
  из `index.json`, а `--spec`/`--sif` используют `ipfs_cid` версии (`--spec`
  для SIF извлекает спеку из SIF-лейблов, для bundle читает сам bundle-blob).

Если дерево не содержит `meta.json`/`spec.appspec` (или источник — raw index
CID), `show` откатывается на синтез метаданных из индекса и SIF-label/bundle
spec. Если при этом нужен `--spec`/`--sif`, а `ipfs_cid` нет — сначала
`appspec repo pin` / публикация с `--pin-all`.

### Встроенный IPFS (offline)

Встроенный backend работает без `ipfs` binary и без запущенного kubo:

```toml
# repo-server.toml
[ipfs]
backend  = "embedded"
store    = "/var/lib/appspec/ipfs"   # необязательно
ipns_key = "appspec-corp"            # ключ создаётся автоматически
# Опционально: сетевой доступ к allowlist HTTP(S)-пирам (по умолчанию offline)
# network = "http"
# peers   = ["http://127.0.0.1:8844"]
```

Переопределение через env: `APPSPEC_IPFS_BACKEND=embedded`,
`APPSPEC_IPFS_STORE=/path`, `APPSPEC_IPFS_NETWORK=http`,
`APPSPEC_IPFS_PEERS=http://peer1,https://peer2` (нужно для read-команд
`ls`/`search`/`show` и `repo resolve` без `--root`/`--config`).

```sh
appspec repo pin --root /srv/repo
appspec repo publish --ipns --pin-all --config repo-server.toml
appspec repo resolve --config repo-server.toml k51...
appspec repo pull pkg:1.0.0-1 --from ipns://k51... --root /srv/sink
```

- Blockstore: CIDv1 raw/sha2-256 для файлов ≤ 256 KiB и dag-pb UnixFS
  (chunker 256 KiB, raw-leaves, balanced) для больших файлов.
- `repo pin` / `publish --pin-all` добавляют блобы и индекс в blockstore и
  пишут `ipfs_cid`; `repo ipfs gc` удаляет только недостижимые из pinned
  CID блоки.
- IPNS: ed25519-ключи в `<store>/keys/<name>.key` (0600), подписанные
  локальные записи в `<store>/ipns.json`; `name resolve` работает по
  `k51…`-имени или по имени ключа.
- По умолчанию backend **offline**: не использует DHT/Bitswap; неизвестный
  блок или IPNS-имя — ошибка `not found locally`. Gateway fallback
  (`APPSPEC_IPNS_GATEWAY`) по-прежнему работает как резерв для read-команд.
- **Opt-in HTTP-пиры (allowlist):** при `network = "http"` и непустом
  `peers` недостающие блоки загружаются с перечисленных пиров
  (`/ipfs/<cid>`) с обязательной проверкой sha256 по CID, а неизвестные
  IPNS-имена резолвятся через `/api/v0/name/resolve`; полученные блоки
  кэшируются в `<store>/blocks`. Пиры из allowlist обходятся по порядку;
  без `network = "http"` и `peers` сеть не используется. `peers` без
  `network = "http"` и `network = "http"` без `peers` — ошибка валидации.
- Отдельный каталог `<store>` и отсутствие публичного HTTP API по умолчанию.

Служебные команды:

| Команда | Что делает |
|---|---|
| `repo ipfs id [--config PATH]` | состояние backend/blockstore |
| `repo ipfs gc [--dry-run]` | GC blockstore (pinned сохраняются) |
| `repo ipfs keygen NAME` | сгенерировать/показать IPNS-ключ и его `k51…` |
| `repo ipfs export-car FILE [--cid CID]…` | экспорт pinned (или всех) блоков в CARv1 |
| `repo ipfs import-car FILE [--no-pin-roots]` | импорт CARv1 и пиннинг roots |
| `repo ipfs gateway [--listen ADDR \| --unix PATH]` | read-only HTTP gateway (loopback/Unix only) |

Read-only gateway:

```sh
appspec repo ipfs gateway --listen 127.0.0.1:8844 --config repo-server.toml
appspec repo ipfs gateway --unix /run/appspec-ipfs.sock --config repo-server.toml
# клиент без локального ipfs:
APPSPEC_IPNS_GATEWAY=http://127.0.0.1:8844 appspec repo ls --repo ipns://k51...
```

- TCP только loopback (`127.0.0.1`, `::1`, `localhost`); `0.0.0.0`, `::` и
  любые внешние адреса отклоняются. Для Unix-сокета права `0600`.
- Только чтение: `GET /ipfs/<cid>`, `GET /ipns/<name>` и
  `/ipns/<name>/index.json`, `GET|POST /api/v0/name/resolve?arg=<name>`
  (`{"Path":"/ipfs/<cid>"}`). Остальные методы/пути — `404`/`405`.
- Формат путей совместим с gateway fallback клиента `appspec`.

Миграция external → embedded через CAR:

```sh
ipfs dag export <root-index-cid> > repo.car   # из kubo
appspec repo ipfs import-car repo.car --config embedded-server.toml
# либо экспорт из appspec embedded и импорт в другой store
appspec repo ipfs export-car repo.car --config old-server.toml
```

## Федерация источников

Read-команды принимают несколько `--repo`/`--root` (и профиль с
`[[repos.sources]]`):

```sh
appspec repo ls     --repo /srv/repo --repo ipns://k51...
appspec search foo  --repo http://a:8080 --repo ipns://k51...
appspec show foo:1.0-1 --repo /srv/repo --repo http://b:8080 --json
appspec repo verify --repo /srv/repo --repo http://b:8080 --pubkey pub.txt
```

Слияние:

- пакеты и версии объединяются по имени / `version-release`;
- одинаковый artifact sha256 — дедупликация, в JSON у версии появляется
  `sources: [...]`;
- одинаковый `version-release` с разным sha256 — **побеждает первый
  источник** по порядку, в stderr warning, в JSON — `conflicts: [...]`;
  с `--strict` это ошибка;
- ошибка одного источника — warning и продолжение, если остальные
  загрузились; если не загрузился ни один — агрегированная ошибка;
- `--json` для `ls`/`search` в multi-source режиме добавляет `sources` и
  `conflicts`; одиночный источник сохраняет прежний формат;
- `show` выбирает версию из первого источника, где она есть, и читает
  `--spec`/`--sif` именно из него;
- `verify` проверяет каждый источник отдельно и падает, если хотя бы один
  не прошёл;
- `--trace` печатает в stderr статус каждого источника и выбранный источник
  для `show`.

### Клиентский seed полученных из IPFS блоков/индексов (share on/off)

Важно разделять роли:

- **Клиент** только получает пакеты из настроенных источников репозиториев.
  Он не может публиковать что-либо в чужой репозиторий (`index.json`,
  `meta.json`, пакеты). С разрешения пользователя клиент может **раздавать
  уже полученное** — как `ipfs pin <cid>`/seed в торренте: закрепить в своём
  kubo и анонсировать provider-записи для полученных блоков, индексов
  репозитория и метаданных.
- **Администратор репозитория** — только он публикует/изменяет содержимое
  репозитория (`repo add`, `repo publish --ipns --pin-all`, HTTP `push` с
  токеном). Клиентский share не пишет в `<repo>` и не меняет `index.json`.

Переключатель — клиентский `repos.toml` (не `repo-server.toml`):
```toml
# repos.toml
schema = 1
share = "on"      # on / true / off / false / ask  (default off)
# share = true    # TOML bool тоже принимается
```
- `on` / `true`: **автоматический seed** всего полученного из сети:
  root index/directory CID, метаданные/артефакты пакета (SIF, bundle,
  manifest, зависимости bundle), а также blob-ы, полученные в `show --sif`/
  `show --spec`.
- `off` / `false`: выключено (по умолчанию).
- `ask`: на TTY спросить `[y/N]` (default `N`); non-TTY — не шарить.
- `APPSPEC_IPFS_SHARE=on|off|true|false|ask` переопределяет `repos.toml`.
- Явные CLI-флаги `--share-ipfs` (alias `--share`) = on, `--no-share-ipfs` =
  off переопределяют env и конфиг (`pull`, `run`, `install`):
  ```sh
  appspec repo pull demo:1.0-1 --from ipns://k51... --share-ipfs
  appspec run demo --from ipns://k51... --share-ipfs
  appspec install demo --from ipns://k51... --share-ipfs
  appspec repo share demo:1.0-1 --root /srv/repo   # клиентский кэш, не публикация
  ```
- Приоритет: CLI-флаг → `APPSPEC_IPFS_SHARE` → `repos.toml::share` → `off`.

Где срабатывает seed:
- read-команды (`repo ls`/`search`/`show`/`verify`) по `ipfs://`/`ipns://`:
  полученный index/directory CID (и blob при `show --sif/--spec`)
  закрепляется и анонсируется (`seeded: ...`);
- `repo pull`/`run`/`install` из `ipfs://`/`ipns://`: root index/directory CID
  + артефакты пакета и repo-зависимости bundle (`shared: ...`).

Что делает seed (для активного backend, обычно external kubo):
1. для root CID: `ipfs pin add <index/directory-cid>` (или pin полученного
   блока) и `ipfs routing provide <cid>`;
2. для SIF/bundle/manifest артефактов пакета (и repo-зависимостей bundle):
   проверяет/добавляет файл в локальный IPFS с пином
   `ipfs add --pin=true --raw-leaves --cid-version=1 <file>` или `ipfs pin add`;
3. сверяет CID с `meta.json` (`ipfs_cid` / `manifest_ipfs_cid`) — при
   расхождении отказывается анонсировать другой объект (и ничего не
   анонсирует до успешного пиннинга всех артефактов);
4. анонсирует provider-записи `ipfs routing provide <cid>` для всех
   закреплённых CID (ошибка provide — warning, пиннинг остаётся; kubo также
   периодически переобъявляет pinned-блоки).

Вывод в stderr:
```
shared: demo:1.0-1 via IPFS from ipns://k51... (2 artifact(s), pinned 2, provided 2)
  index bafkrei…
  sif bafkrei… (/srv/repo/blobs/sha256/…)
seeded: repository content from ipfs://bafkrei... (1 CID(s), pinned 1, provided 1)
  block bafkrei...
```
- Для `embedded` backend анонс DHT не выполняется: блоки пинятся локально,
  а доступность соседям зависит от `repo ipfs gateway`/HTTP peers; выводится
  warning.
- Без разрешения (share on/флаг/env/ответ `y`) клиентские операции в IPFS
  ничего не добавляют и не анонсируют; в репозиторий они не пишут никогда.

### IPFS-публикация: `repo pin`

Если пакеты добавлены без `--pin-ipfs`, блобы не запинены и `pull --from
ipns://` упадёт на timeout. `repo pin`:

- для `ipfs_cid = None` + существующего блоба: `ipfs add --pin` (raw / dag-pb),
  пишет CID в `meta.json`;
- для `ipfs_cid = Some(cid)`: `ipfs pin add <cid>` (skip если уже pinned);
- `reindex` → `ipfs_cid` появляется в `index.json`.

~~~sh
appspec repo pin --dry-run       # что будет сделано
appspec repo pin                 # добавить + запинить + reindex
appspec repo sign                # подписать новый index
appspec repo publish --ipns      # опубликовать
~~~

`publish --ipns` печатает warnings, если в индексе есть версии без `ipfs_cid`
или с `ipfs_cid`, но не запиненные.

## `appspec run <package>` — Index as source of truth

`index.json` описывает всё, что нужно клиенту: `sif_sha256`, `sif_size`,
`ipfs_cid` для каждой версии. Клиент читает индекс **один раз**, дальше
работает по CID'ам без обращения к серверу.

### Синтаксис

```sh
appspec run foo                       # latest, max release
appspec run foo:latest                # то же
appspec run foo:2.2.0                 # версия 2.2.0, max release среди 2.2.0-N
appspec run foo:2.2.0-1               # точно 2.2.0 release=1
```

Файл (не пакет): `appspec run ./foo.appspec`, `/abs/foo.appspec`,
`foo.appspec`.

Порядок `run`:

1. установленный launcher (`~/.local/bin/<name>` / install manifest) —
   запускается сразу, без обращения к индексам;
2. локальный index → самая новая локальная версия;
3. remote-источники.

`--refresh` игнорирует установленный launcher и заново резолвит из
репозитория. То же делают `--from`/`--profile`/`--root` и exact-ref
(`foo:1.0-1`).

При резолве из индексов `run` сравнивает локальный index и все
настроенные remote-источники и берёт **самую новую** версию. Это важно,
когда локальный кэш содержит старую версию пакета.

Если версия имеет `kind = "bundle"`, `run` подтягивает bundle (spec +
manifest + зависимости), заменяет источники на канонические
`name:version-release` из `manifest.json`, собирает launcher локально и
запускает его. `--dry-run` останавливается после сборки launcher'а.

Для локального `.appspec` доступен `--build`: перед запуском пересобрать
SIF, если он отсутствует или `.appspec`/`Dockerfile` новее SIF. Для
bundle этот флаг не нужен — `bundle build` сам обновляет локальные SIF.

### Флаги

| Флаг | Что |
|---|---|
| `--from URL\|PATH\|ipns://…` | источник (index + blob) |
| `--profile NAME` | профиль из `repos.toml` |
| `--root PATH` | локальный репозиторий (sink + cache) |
| `--trusted-key PATH` | ed25519 pubkey для подписи индекса |
| `--allow-unsigned` | принять неподписанный индекс |
| `--build` | для локального `.appspec`: пересобрать устаревший/отсутствующий SIF |
| `--dry-run` | pull + launcher, без запуска |

### Резолюция версии

- `foo` / `foo:latest` — max `(version, release, epoch)` по `sort_key`;
- `foo:2.2.0` — filter `version == "2.2.0"`, max release;
- `foo:2.2.0-1` — точный ключ `2.2.0-1`.

### Источник

Порядок: **local cache** → `--from` / `--profile` / `$APPSPEC_REPO` /
`default` профиль. Первый успешный — используется для pull.

Blob кешируется в `blobs/sha256/<ab>/<…>`, spec — в
`packages/<name>/<ver_key>/spec.appspec`. Launcher — в
`~/.cache/appspec/run/run.<name>.<ver>.sh`.

### Publish, IPNS and pinning

`appspec repo publish --ipns`:

1. собирает/подписывает `index.json` (если нужно);
2. делает `ipfs add --pin index.json` — **сам индекс всегда pinned**,
   иначе `ipfs repo gc` удалит блок, на который указывает IPNS;
3. `ipfs name publish` обновляет IPNS.

Пиннинг **пакетных блобов** с 0.5.2 — opt-in:

- `appspec repo publish --ipns --pin-all` — эквивалент
  `repo pin && repo publish --ipns`: пинит все SIF/bundle/manifest-блобы,
  пересобирает индекс и только потом публикует его;
- без `--pin-all` публикуется только индекс, блобы должны быть запинены
  заранее (`repo add --pin-ipfs` или `repo pin`);
- `repo publish-index --pin` — явно запинить индекс без IPNS.

После `publish --ipns --pin-all` можно безопасно запускать `ipfs repo gc`:
индекс и пакетные блобы остаются pinned.

После публикации любой клиент:

```sh
appspec run foo:2.2.0 \
    --from ipns://k51… \
    --trusted-key pub.txt
```

## Поиск пакетов

```sh
appspec search demo
appspec search demo:11.0     # все релизы 11.0
appspec search demo:11       # все 11.x
appspec search demo:11.0-1   # точный ключ
```

`demo` сначала ищет точное имя пакета, иначе — подстроку в имени/описании.
`repo search` оставлен как deprecated alias.

Показать уже установленные пакеты (user + global) и их scope/версию:

```sh
appspec search --installed
appspec search --installed --json
appspec search demo --show-installed
```

- `--installed` оставляет только пакеты, установленные в user
  (`$XDG_DATA_HOME/appspec/installed`, `~/.local/share/appspec/installed`)
  или global (`/var/lib/appspec/installed`);
- `--show-installed` не фильтрует выдачу, а добавляет строки
  `installed: user|global <version> (<kind>) -> <launcher>`;
- в JSON при этих флагах появляется массив `installed` с полями
  `name`, `scope`, `kind`, `version`, `launcher`, `installed_at`.
  Учитываются и старые установки по `<state>/manifest.json`.
