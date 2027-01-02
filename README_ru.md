[English](README.md) | [Русский](README_ru.md)

# appspec

Сборка Apptainer SIF из декларативного спека (TOML). Dockerfile и launcher
генерируются через minijinja-шаблоны. Для составных окружений есть
подсистема bundles — base SIF + компоненты + расширения. Для публикации,
поиска и распространения SIF — подсистема `appspec repo` (локальный
репозиторий, HTTP-сервер, IPFS, OCI export, ed25519-подписи).

## Возможности

- **Один спек — все артефакты.** Dockerfile, run-скрипт, SIF, .desktop,
  launcher — генерируются из `*.appspec`.
- **Встроенные шаблоны сборки:** deb, tar, apt, generic, rpm, alpine,
  alpine-slim, electron, full, full-xz, deb-ldd, rpm-ldd, qt-static,
  appimage, appimage-light, static, scratch.
- **Три движка сборки:** buildah (rootless, OCI-native), podman, docker.
- **Composable bundles:** base SIF + компоненты (chroot/instance/both) +
  расширения из файла / URL / IPFS / Open VSX / **локального репозитория**.
- **RPM-style макросы:** name, version, bin, optional, default.
- **Зависимости и воспроизводимость:** `[dependencies]` с requires/provides/
  conflicts/replaces, `[build].base_digest` для пина base-образа.
- **Локальный репозиторий SIF (`appspec repo`):** content-addressed blobs,
  RPM-style метаданные, поиск, sign/verify (ed25519), HTTP-сервер,
  push/pull, IPFS pin/pull, OCI export через `oras`.
- **Пользовательские шаблоны:** поиск в местах с предсказуемым приоритетом.
- **Shell-completions:** bash, zsh, fish, elvish, powershell.
- **Витрина (`appspec site`):** статический каталог с RSS/Atom, i18n,
  иконками theSVG, обновлением рантайма, упорядоченным fallback
  IPFS/IPNS-gateway и действиями «Старт»/«Установить» (`appspec://CID`,
  `appspec://CID?=install`).
- **Desktop-витрина (`appspec site desktop`):** opt-in окно на чистом Rust
  (`--features desktop`, `eframe`/`egui`, без WebKitGTK/WebView/GTK/Qt) над
  той же моделью витрины, источниками, обновлением, i18n и `appspec://`.
- **MCP-сервер (`appspec-mcp`):** workspace-член за `appspec mcp`,
  stdio/Streamable HTTP, конфиг и skills.
- **IPFS/IPNS и федерация:** внешний kubo или встроенный offline-backend
  (`repo ipfs ...`, CARv1 import/export, loopback gateway), IPv4/IPv6/IPNS
  gateway'и, подписанный `index.json`, источники URL/IPFS/IPNS/OCI и
  федеративные read-команды через повторяемый `--repo` / `sources` профиля.
- **Поиск и жизненный цикл пакетов:** `appspec search` (фильтры,
  `--installed`), `appspec run <package>` с pull/кэшем/установленным
  launcher'ом, `appspec install` и `appspec uninstall` с user/global scope
  и `.desktop`.
- **Релизные SIF-артефакты:** релизный CI собирает на тегах версий
  `appspec-<version>.sif`, `appspec-mcp-<version>.sif` и
  `appspec-site-<version>.sif` через `appspec build` в rootless buildah +
  apptainer; ручной workflow `.github/workflows/appspec-sif.yml` остаётся для
  сборки по запросу.
- **Linux-пакеты:** релизный CI собирает `.deb` для Debian и `.el7.x86_64.rpm`
  для CentOS 7 со статическими musl-бинарниками, документацией и контрольными
  суммами и прикладывает их к GitHub Releases; ручной workflow
  `.github/workflows/appspec-packages.yml` остаётся для сборки по запросу.

## Установка

```sh
git clone <repo> appspec
cd appspec
cargo build --release
install -m755 target/release/appspec ~/.local/bin/
```

Зависимости времени выполнения:

| Компонент | Когда нужен |
|-----------|-------------|
| apptainer | всегда (сборка SIF, inspect labels) |
| buildah / podman / docker | хотя бы один (для build) |
| ipfs | опционально (`repo --pin-ipfs`, `pull --via ipfs`) |
| oras | опционально (`repo export-oci`, `pull --from oci://`) |
| curl или wget | bundle-расширения по URL |
| unzip | распаковка `.vsix` / `.zip` / `.oxt` в bundle |
| tar | распаковка `.tar.gz` / `.tgz` в bundle |
| zip | только для `cargo test` (генерация тестовых `.vsix`) |
| uidmap, fuse-overlayfs, slirp4netns | опционально: rootless-настройка buildah |

### Релизные артефакты

В GitHub Releases публикуются готовые tar.gz, Linux-пакеты и `.sha256`:

| Артефакт | Содержимое |
|----------|------------|
| `appspec-<ver>-linux-<arch>.tar.gz` | `appspec` (glibc), README, docs |
| `appspec-mcp-<ver>-linux-<arch>.tar.gz` | `appspec-mcp`, README, пример конфига |
| `appspec-<ver>-linux-musl-<arch>.tar.gz` | статический `appspec` (Alpine/musl) |
| `appspec-mcp-<ver>-linux-musl-<arch>.tar.gz` | статический `appspec-mcp` (Alpine/musl) |
| `appspec-desktop-<ver>-linux-x86_64.tar.gz` | desktop-`appspec` (`--features desktop`), переименован в `appspec-desktop`, README/docs |
| `appspec-<ver>.sif` (релизный CI) | SIF со статическим musl-`appspec`, сборка в rootless buildah + apptainer |
| `appspec-mcp-<ver>.sif` (релизный CI) | SIF с `appspec-mcp` из `examples/appspec-mcp.appspec` |
| `appspec-site-<ver>.sif` (релизный CI) | SIF с `appspec site` + nginx из `examples/appspec-site.appspec` |
| `appspec-desktop-<ver>.sif` (релизный CI) | SIF с `appspec-desktop` + GUI-библиотеками из `examples/appspec-desktop.appspec` |
| `appspec_<ver>_amd64.deb` (релизный CI) | Debian-пакет (статические musl-`appspec`/`appspec-mcp`, docs, completions) |
| `appspec-<ver>-1.el7.x86_64.rpm` (релизный CI) | RPM-пакет для CentOS 7 (статические musl-`appspec`/`appspec-mcp`, docs) |

Glibc-сборки собираются для `x86_64`, `aarch64`, `riscv64`; статические
musl-сборки — в Alpine для `x86_64` и `aarch64`; desktop-tarball собирается
для `x86_64` с `--features desktop`. SIF-артефакты (`appspec`, `appspec-mcp`,
`appspec-site`, `appspec-desktop`) собираются tag-only job'ом `sif` в
`ci.yml` по спекам `appspec.appspec` и `examples/`, а `.deb`/`.rpm` — job'ом
`packages`; все они прикладываются к GitHub Releases. Ручные workflow
`.github/workflows/appspec-sif.yml` и `.github/workflows/appspec-packages.yml`
могут собрать их по запросу (см. [`docs/engines.md`](docs/engines.md)).

### Bash completion

```sh
# для текущего пользователя
mkdir -p ~/.local/share/bash-completion/completions
appspec completions bash > ~/.local/share/bash-completion/completions/appspec

# или системно
sudo appspec completions bash > /etc/bash_completion.d/appspec
```

Аналогично для `zsh`, `fish`, `elvish`, `powershell`:

```sh
appspec completions zsh  > ~/.zsh/completions/_appspec
appspec completions fish > ~/.config/fish/completions/appspec.fish
```

## Быстрый старт

Одиночное приложение:

```sh
appspec gen    examples/strawberry.appspec
appspec build  examples/strawberry.appspec
appspec run    examples/strawberry.appspec
appspec stop   examples/strawberry.appspec
appspec all    examples/strawberry.appspec
appspec clean  examples/strawberry.appspec
```

Аргументы после `--` передаются запускаемому приложению:

```sh
appspec run ./appspec-cli.appspec -- --version
appspec run ./appspec-cli.appspec -- ps
appspec run appspec-cli -- gen ./arti.appspec
```

Bundle:

```sh
appspec bundle check examples/vscodium-bundle.appspec
appspec bundle lock  examples/vscodium-bundle.appspec
appspec build examples/vscodium-bundle.appspec
appspec run          examples/vscodium-bundle.appspec
```

`appspec build` — единая точка входа: тип (`[package]` или `[bundle]`)
определяется по файлу. Старый `appspec bundle build` остаётся алиасом.

Bundle с расширениями (`.vsix` для VSCodium, `.oxt` для LibreOffice):

```sh
# VSCodium: расширения распаковываются в каталоги, install не нужен
appspec build examples/vscodium-bundle.appspec

# LibreOffice: .oxt копируется в mount_dir, install через unopkg
# (локальный .oxt положить в examples/extensions/ — см. README там же)
appspec build -f examples/libreoffice.appspec
appspec build examples/libreoffice-bundle.appspec
appspec run          examples/libreoffice-bundle.appspec
```

Репозиторий SIF:

```sh
appspec repo init
appspec repo add examples/strawberry.sif
appspec repo ls
appspec repo show strawberry:1.2.31-1
appspec repo search player

# подписать и проверить
appspec repo sign
appspec repo verify --pubkey ~/.config/appspec/signing.key.pub

# HTTP-сервер + publish
appspec repo serve --listen 127.0.0.1:8080 &
APPSPEC_REPO_TOKEN=... appspec repo push --to http://127.0.0.1:8080 pkg.sif
appspec repo pull pkg:1.0.0-1 --from http://127.0.0.1:8080 --trusted-key pub.txt

# IPFS
appspec repo add --pin-ipfs pkg.sif
appspec repo publish-index --pin
appspec repo pull pkg:1.0.0-1 --via ipfs

# OCI
appspec repo export-oci --registry ghcr.io/user appspec-index
appspec repo pull pkg:1.0.0-1 --from oci://ghcr.io/user/appspec-index:latest
```

Справочник по repo — [`docs/repo.md`](docs/repo.md).

## Команды

| Команда | Описание |
|---------|----------|
| `gen SPEC` | Сгенерировать Dockerfile и run-скрипт |
| `build SPEC [-f]` | gen + image build + SIF |
| `run SPEC\|PKG [--from SRC] [--refresh] [--build]` | Запустить локальный spec/bundle или пакет из репозитория (pull/кэш/установленный launcher); принимает `appspec://CID[?=install]` |
| `stop SPEC` | Остановить instance от `persist = true` (пакет или bundle) |
| `all SPEC [-f]` | build + run |
| `ps [--json] [--processes]` | Показать instance'ы и host-процессы |
| `cache ls [--kind K] [--sort S] [--paths] [--json]` | Показать кеш |
| `cache clean [--kind K] [--older-than D] [--name N] [--min-size S] [--dry-run] [--force]` | Очистить кеш |
| `clean SPEC` | Удалить Dockerfile, launcher, SIF, tar, кэш |
| `search [Q] [--license L] [--arch A] [--vendor V] [--requires P] [--installed] [--show-installed] [--root REPO]` | Поиск пакетов в локальном/удалённом/федеративном репозитории |
| `install SPEC\|PKG [--from SRC] [--user\|--global\|--custom]` | Установить SIF/bundle из локального спека или пакета репозитория |
| `uninstall SPEC\|PKG [--user\|--global]` | Удалить установленные файлы/launcher |
| `ipfs-publish SPEC` | Опубликовать SIF в IPFS |
| `bundle {check,build,ls,add,remove,lock}` | Составные окружения |
| `repo {init,add,ls,show,reindex,check,gc,search,sign,verify,serve,push,pull,publish-index,pin,share,resolve,export-oci,ipfs,token,server,client,migrate-config}` | Локальный / удалённый репозиторий SIF и IPFS/IPNS-операции |
| `completions <SHELL>` | Сгенерировать bash/zsh/fish/elvish/powershell-completion |
| `mcp [ARGS]` | Запустить MCP-сервер (`appspec-mcp`) |
| `site {init,build,check}` | Сгенерировать/проверить статическую витрину пакетов |
| `scheme {install,uninstall,status}` | Зарегистрировать обработчик `appspec://CID` |

## Запущенные контейнеры и кеш

~~~sh
appspec ps                      # apptainer instance list
appspec ps --json               # то же в JSON
appspec ps --processes          # + host-процессы apptainer/singularity

appspec cache ls                # run + bundles + icons, с размерами
appspec cache ls --kind bundles --json
appspec cache ls --sort age --paths

appspec cache clean --dry-run
appspec cache clean --kind run
appspec cache clean --older-than 7d
appspec cache clean --name vscodium --dry-run
appspec cache clean --min-size 100M
appspec cache clean --force     # включая bundles при запущенных instance'ах
~~~

Без `--older-than`/`--name`/`--min-size` команда `cache clean` удаляет
выбранные кеши целиком. С фильтрами удаляются только подходящие
top-level-записи (launcher'ы, bundle-каталоги, иконки).

Расположение кеша:

| Kind | Путь |
|------|------|
| run | `$XDG_CACHE_HOME/appspec/run` (fallback `$XDG_RUNTIME_DIR`, `/tmp`) |
| bundles | `$APPSPEC_BUNDLE_CACHE` или `$XDG_CACHE_HOME/appspec/bundles` |
| icons | `$XDG_CACHE_HOME/appspec/icons` |

`cache clean` не трогает persistent state bundle (`$XDG_DATA_HOME/appspec/bundles`).

## Витрина пакетов

`appspec site` собирает статическую витрину из метаданных `appspec repo`
(HTTP/IPNS-рантайм, i18n, иконки theSVG):

```sh
appspec site init  --source ./repo --out ./site --lang en,ru
appspec site build --config ./site/site.toml --out ./site/public --json
appspec site check --config ./site/site.toml --out ./site/public
```

Витрина также генерирует RSS/Atom (`--no-feeds` отключает).
`appspec scheme install` регистрирует обработчик `appspec://CID`, который
используют кнопки «Старт» и «Установить». «Старт» ведёт на `appspec://CID`
и запускает пакет напрямую; «Установить» — на `appspec://CID?=install`.
В ссылке только CID и действие: клиент ищет пакет по CID через свои
настройки репозиториев/источников и IPFS/gateway'ей, ставит в пользовательский
scope и запускает. Если у клиента нет локального IPFS, gateway'ей и подходящих
источников, он предупреждает, какие настройки нужны. У прошлых версий в
истории версий есть обе кнопки.

GitHub Pages деплоится при push job’ами `pages-build`/`pages` в `ci.yml`
и обновляется отдельным workflow `.github/workflows/pages.yml` каждые 6
часов (`schedule`) или вручную (`workflow_dispatch` с inputs `site_source`,
`ipns_gateway`, `runtime_proxy`). Переменная `APPSPEC_SITE_SOURCE` (путь,
`http(s)://`, `ipns://` или `ipfs://`) задаёт источник; Pages
переиспользует x86_64-бинарь `appspec` в `ci.yml`, а `pages.yml` собирает
`appspec` из исходников. `pages-check` проверяет fixture на pull request
без деплоя. Deploy-jobs публикуют только если `APPSPEC_SITE_SOURCE`
указывает на рабочие данные, и не загружают каталог с fixture-данными.
Для `ipns://`/`ipfs://` задайте `APPSPEC_IPNS_GATEWAY` (или
`--ipns-gateway`) — упорядоченный список raw gateway через запятую: первый
имеет приоритет, поэтому локальный gateway при необходимости ставится
первым. При недоступности или неверном ответе сборка/рантайм переходят к
следующему. Browser-only `*.ipns.inbrowser.link` не подходит для сборки —
он отдаёт 403 HTTP-клиентам.

См. [`docs/site.md`](docs/site.md) и
[`openspec/changes/add-appspec-storefront/`](openspec/changes/add-appspec-storefront/).

### Релизные SIF-артефакты

На тегах версий job `sif` в `.github/workflows/ci.yml` собирает три SIF в
rootless `buildah` + `apptainer`: `appspec-<version>.sif` из
`appspec.appspec`, `appspec-mcp-<version>.sif` из
`examples/appspec-mcp.appspec` и `appspec-site-<version>.sif` из
`examples/appspec-site.appspec`. Он загружает их с `.sha256`, а job `release`
прикладывает SIF к GitHub Release вместе с tar.gz и Linux-пакетами. Для
сборки по запросу остаётся отдельный ручной workflow
`.github/workflows/appspec-sif.yml` (`workflow_dispatch`, опциональные inputs
`ref`/`version`). Подробнее — [`docs/engines.md`](docs/engines.md).

## MCP-сервер

MCP-сервер живёт в [`mcp/`](mcp/README.md) как workspace-член и использует
библиотечный API `appspec`:

```sh
cargo build --release --workspace
appspec mcp --config ~/.config/appspec/mcp.toml
```

`appspec mcp` — тонкая обёртка: находит соседний `appspec-mcp` или бинарь в
`PATH`. Поддерживаются stdio (по умолчанию) и Streamable HTTP; подробности —
[`mcp/README.md`](mcp/README.md) и [`openspec/`](openspec/README.md).

## Спека `*.appspec`

TOML. Основные секции: `package`, `build`, `runtime`, `install`, `macros`,
`dependencies`. Секция `build.source.type` определяет способ установки:
`deb`, `rpm`, `tar`, `binary` или пустая строка (только apt/apk-пакеты).

Минимальный спек:

```toml
[package]
name    = "git"
version = "2.47.2"

[build]
base     = "alpine:3.21"
template = "alpine"

[build.apt]
extra = ["git", "openssh-client", "ca-certificates"]

[build.collect]
binary = "/usr/bin/git"

[build.scratch]
workdir = "/work"
cmd     = ["/usr/bin/git", "--version"]

[runtime]
mode    = "cli"
command = "/usr/bin/git"
```

### `[dependencies]` (E7)

```toml
[dependencies]
requires  = ["gstreamer >= 1.22", "qt6-base"]
provides  = ["music-player"]
conflicts = ["strawberry-nightly"]
```

Правила:
- `requires` — `name [op ver]`, операторы `=`, `>=`, `<=`, `>`, `<`, без запятых;
- `provides`/`conflicts`/`replaces` — голые имена пакетов.

Лейблы `org.appspec.dependencies.*` в SIF пишутся **только если непусто**
(обратная совместимость). `appspec repo add` читает их в `meta.json.requires`
/ `.provides` / `.conflicts`, а `repo search --requires P` фильтрует по
`provides`.

### `[build].base_digest` (E7)

```toml
[build]
base        = "debian:trixie"
base_digest = "sha256:<64 lowercase hex>"
```

`appspec build` подменяет `base` на `<repo>@<digest>` (тег отбрасывается).
Dockerfile получает `FROM debian@sha256:…`, что фиксирует base навсегда.

Полный справочник — в [`docs/spec.md`](docs/spec.md).

## Шаблоны

| Шаблон | Base | Размер SIF | Когда использовать |
|--------|------|------------|---------------------|
| deb | Debian | 250 МБ | .deb + magicpak |
| tar | Debian | 250 МБ | tar + magicpak |
| apt | Debian | 250 МБ | только apt-пакеты |
| generic | Debian | 250 МБ | пустой каркас |
| rpm | RPM-based | 250 МБ | .rpm + magicpak |
| alpine | Alpine | 30-150 МБ | apk --root (Go, Rust, Python) |
| alpine-slim | Alpine | 8-50 МБ | apk + magicpak (dynamic ELF) |
| electron | Debian | 150-350 МБ | Electron/Chromium GUI (минимальный runtime) |
| full | Debian | 400-800 МБ | fallback для нестандартных GUI |
| full-xz | Debian | 400-800 МБ | full rootfs с `tar -xf` (gzip/xz/bzip2) |
| deb-ldd | Debian | зависит | Qt/GTK GUI с добором через ldd |
| rpm-ldd | RPM-based | зависит | RPM GUI с добором через ldd |
| qt-static | Linux | зависит | статическая Qt-сборка |
| appimage | Debian | зависит | AppImage + ldd (Qt/libpython) |
| appimage-light | Debian | меньше | компактные AppImage-браузеры (ladybird/librewolf) |
| static | Alpine | 30 МБ | статический бинарник + busybox |
| scratch | Alpine | 30 МБ | статический бинарник, CLI-only |

Правило выбора — [`docs/templates.md`](docs/templates.md).
Electron-специфика — [`docs/electron.md`](docs/electron.md).

## Макросы

Раскрываются в `load_spec` до парсинга TOML. Работают и в полях, и в
многострочных `setup` и `entry`.

- `%{name}`, `%{version}`, `%{bin}` — из секции `package`.
- `%{_prefix}`, `%{_bindir}`, `%{_sbindir}`, `%{_libdir}` — дистрибутив-специфичные.
- `%{?optional}` — пусто, если не задан.
- `%{name:default}` — значение по умолчанию.
- `%%` — буквальный символ процента.
- Пользовательские — из секции `[macros]`.

См. [`docs/macros.md`](docs/macros.md).

## Bundles

Bundle — составное окружение из base SIF + компонентов + расширений.

```toml
[bundle]
name = "vscodium-dev"
base = { spec = "./vscodium.appspec" }

[[components]]
name    = "git"
spec    = "./git.appspec"
provide = "git"

[[extensions]]
name = "ms-azuretools.vscode-docker"
```

Компоненты бывают трёх режимов: `chroot`, `instance`, `both`.
Расширения — четырёх источников: file, cid, url, online (Open VSX).

`[[components]].bins` пробрасывает дополнительные бинари компонента в
base через `/opt/appspec/bin` (по умолчанию `/usr/bin/NAME` →
`/usr/local/bin/NAME`); `bins` требует `mode = "chroot"` или `"both"`.
Home наследуется из `[runtime]` base-спека: для `vscodium.appspec` это
`~/vscodium_config/home`, а не каталог кэша.

### Типы расширений

`[[extensions]].type` — `vsix` (default), `file`, `archive`, `auto`.
При `auto` тип определяется по суффиксу URL/файла (`.vsix` → vsix,
`.oxt`/`.deb`/`.rpm`/`.sh`/`.bin`/`.exe` → file, `.zip`/`.tar.gz`/`.tgz`/
`.tar.xz`/`.tar.bz2`/`.tar` → archive; для online без суффикса — vsix).

Поведение по типам:

| `type` | Что делает `appspec build` | Что монтируется | `[bundle.extensions].install` |
|--------|---------------------------|-----------------|-------------------------------|
| `vsix` | распаковывает `.vsix` в каталог `<publisher>.<name>-<version>/` в `$BUNDLE_DIR/extensions/` | `$BUNDLE_DIR/extensions/` → `mount_dir` | **не исполняется** (VSCodium сам подхватывает каталоги из `--extensions-dir`) |
| `file` | копирует файл как есть в `$BUNDLE_DIR/extensions/<basename>` | `$BUNDLE_DIR/extensions/` → `mount_dir` | **исполняется** через `yes yes \| …` (auto-accept EULA: `unopkg`, `.deb`-installers) |
| `archive` | распаковывает `.zip`/`.tar.gz` в каталог `<name>-archive/` | `$BUNDLE_DIR/extensions/` → `mount_dir` | **не исполняется** (пользователь сам решает, что делать с распакованным каталогом) |

`[bundle.extensions].mount_dir` — куда монтировать `$BUNDLE_DIR/extensions`
внутри base-инстанса. По умолчанию `/config/home/.vscodium/extensions` —
целевой `--extensions-dir` VSCodium. Для расширений LibreOffice
переопределяется на `/opt/extensions` (см. ниже).

`[bundle.extensions].install` — shell-команда, исполняется **только для
`type = "file"`**. Плейсхолдеры:

| Плейсхолдер | Значение |
|-------------|----------|
| `{file}` | путь внутри `mount_dir` (`<mount_dir>/<basename>`) |
| `{target}` | алиас `{file}` (совместимость со старыми спеками) |
| `{name}` | `ext.id` (для `type = "file"` — `ext.name`) |
| `{id}` | `ext.id` |
| `{version}` | версия (для `type = "file"` — `"1"`) |

#### Пример: VSCodium + `.vsix`

```toml
[bundle]
name = "vscodium-dev"
base = { spec = "./vscodium.appspec" }

[[extensions]]
name = "opentofu"
file = "./extensions/opentofu-0.6.3.vsix"
type = "vsix"

[[extensions]]
name = "ms-azuretools.vscode-docker"
```
- `mount_dir` не задаём — берётся default `/config/home/.vscodium/extensions`.
- `install` не нужен — `.vsix` распаковываются в каталоги, VSCodium их сам видит.

#### Пример: LibreOffice + `.oxt`

```toml
[bundle.extensions]
mount_dir = "/opt/extensions"
install   = "unopkg add --shared {file}"

[[extensions]]
name = "grammalecte"
file = "./extensions/Grammalecte-fr-v2.1.3.oxt"
type = "file"
```
- `mount_dir = "/opt/extensions"` — свой путь, чтобы не конфликтовать с VSCodium.
- `install` исполняется как `yes yes 2>/dev/null | unopkg add --shared /opt/extensions/Grammalecte-fr-v2.1.3.oxt` (EULA принимается автоматически).

#### Источники расширений

`[[extensions]]` содержит ровно один из `file` | `cid` | `url`, либо ни
одного (online через Open VSX, только для `type = "vsix"`).

- `file = "./path.vsix"` — локальный (относительно `bundle.appspec`).
- `url = "https://…"` — скачивается в `$BUNDLE_DIR/extensions/<basename>` при `appspec build`. Прямые URL у многих сайтов меняются при релизах — для воспроизводимости предпочтителен `file =`.
- `cid = "bafy…"` — IPFS, `ipfs get` в `$BUNDLE_DIR/extensions/<cid>.bin`.

Полный пример со всеми типами — `examples/libreoffice-bundle.appspec`.
Инструкция по подготовке локальных `.oxt`/`.vsix` — `examples/extensions/README.md`.

### `spec` (универсальный источник) и `bundle.lock`

```toml
[bundle]
name = "vscodium-dev"
base = { spec = "vscodium:1.135.06055" }

[[components]]
name    = "git"
spec    = "git:2.47.2"
provide = "git"
```

`spec = "name[:ver]"` разрешается через `index.json` (`$APPSPEC_REPO`) по
тем же правилам, что `appspec run`: без версии — `latest`, `git:2.47.2` —
максимальный release этой версии, `git:2.47.2-1` — точный ключ.
Значение без `/`, оканчивающееся на `.appspec`, сначала ищется локально,
затем как `name:latest`. Старая форма `repo = "name:ver"` — deprecated
alias, будет удалена в 0.7.0.

`appspec bundle lock` создаёт `bundle.lock.toml` с `sif_sha256` и `spec_sha256`
для base и каждого repo-ref компонента, сохраняя канонический
`name:version-release`. `appspec build` сверяет `sif_sha256`: при дрейфе —
warning, но идёт по свежему индексу.

Полное описание — [`docs/bundles.md`](docs/bundles.md).

## Репозиторий SIF (`appspec repo`)

Локальный репозиторий строится на метаданных, вкомпилированных в SIF при
`appspec build` (лейблы `org.appspec.*`). SIF — источник истины; репозиторий —
индекс поверх него.

### Конфигурация

Phase 1: **два независимых конфига**, оба вне repository root.

* **Server** (`repo-server.toml`) — один репозиторий: `[repo].root`,
  `[policy]`, `[signing]`, `[server]`, `[[server.tokens]]`, `[server.tls]`.
* **Client** (`repos.toml`) — именованные профили источников:
  `source = { path | url | ipns }` (legacy-поле `ipfs` устарело),
  опционально `sources` для федерации, `token`, `trusted_keys`,
  `allow_unsigned`, `share`.

Полный справочник — [`docs/repo-config.md`](docs/repo-config.md).

```sh
# Server: data-only root + внешний config
appspec repo init /srv/repo --config ~/.config/appspec/repo-server.toml
appspec repo server init --root /srv/repo      # если root уже есть
appspec repo migrate-config /srv/repo          # импорт legacy <root>/config.toml

# Client: профиль источника
appspec repo client init \
    --profile corp \
    --source-url http://repo.corp:8080 \
    --token-env APPSPEC_REPO_TOKEN \
    --default
appspec repo client ls
```

Repository root — **data-only** (`index.json`, `blobs/`, `packages/`, `refs/`,
`.lock`). `config.toml` внутри root не создаётся; legacy поддерживается с
warning'ом и `migrate-config`.

### Быстрый цикл

```sh
appspec repo init /srv/repo --config ~/.config/appspec/repo-server.toml
appspec repo add pkg.sif
appspec repo check [--deep]
appspec repo gc [--dry-run] [--keep N]
appspec search demo --root /srv/repo
appspec search --installed
```

### Токены (server-side)

```sh
# Сгенерировать, plaintext — один раз в stdout
appspec repo token gen ci

# Сразу в файл (для CI), восьмеричный mode как chmod
appspec repo token gen ci --write-file /run/secrets/ci --mode 0400

appspec repo token ls
appspec repo token check ci --file /run/secrets/ci    # exit 0/1
appspec repo token rm ci
```

`repo token gen` пишет **только sha256** в server config. Plaintext на диске
не появляется.

### Публикация

```sh
# 1. Сервер
appspec repo serve --listen 127.0.0.1:8844
# (если ~/.config/appspec/repo-server.toml существует, --root/--config не нужны)

# 2. Push (три варианта destination)
APPSPEC_REPO_TOKEN=… appspec repo push pkg.sif --to http://127.0.0.1:8844
APPSPEC_REPO=http://127.0.0.1:8844 APPSPEC_REPO_TOKEN=… appspec repo push pkg.sif
APPSPEC_REPO_TOKEN=… appspec repo push pkg.sif    # если есть default-профиль

# 3. Pull с проверкой подписи
appspec repo pull pkg:1.0.0-1 --profile corp --trusted-key pub.txt
```

**`$APPSPEC_REPO_TOKEN` — только токен**, не destination. Если задан только
он — `push` вернёт `no destination`.

**`--profile NAME`** — это профиль из `repos.toml`, не имя токена. Не путать
с `repo token gen NAME`.

**Fail-closed:** если в `~/.config/appspec/trusted-keys.toml` есть хотя бы
один ключ, `pull --from URL` требует валидную подпись `index.json`.

### Подписи (E5)

```sh
appspec repo sign                           # pubkey пишется в server config
appspec repo sign --config /etc/appspec/repo-server.toml
appspec repo verify --pubkey pub.txt
```

Схема: ed25519 над JCS-канонизацией (RFC 8785) `index.json` без поля
`signature`. Приватный ключ: `[signing].key` (server config) → `--key` →
`$APPSPEC_SIGNING_KEY` → `~/.config/appspec/signing.key`.

### IPFS/IPNS и OCI (E6/E8)

```sh
# внешний kubo или встроенный offline blockstore ([ipfs] backend)
appspec repo add --pin-ipfs pkg.sif
appspec repo publish-index --pin
appspec repo publish --ipns                # требует [ipfs].ipns_key
appspec repo resolve --trace k51...       # отладка IPNS-резолва
appspec repo pull pkg:1.0.0-1 --via ipfs
appspec repo pull pkg:1.0.0-1 --from ipns://k51...
appspec repo pull pkg:1.0.0-1 --from ipfs://<cid>   # raw или directory CID

# встроенный backend, CARv1 и read-only loopback gateway
appspec repo ipfs id
appspec repo ipfs keygen appspec-corp
appspec repo ipfs export-car repo.car
appspec repo ipfs gateway --listen 127.0.0.1:8844

# OCI
appspec repo export-oci --registry ghcr.io/user appspec-index
appspec repo pull pkg:1.0.0-1 --from oci://ghcr.io/user/appspec-index:latest
```

Порядок резолва IPNS/IPFS: кэш → активный backend (внешний kubo или
встроенный) → HTTP gateway'и из `APPSPEC_IPNS_GATEWAY` (упорядоченный
список, первый приоритетнее) → проверка подписи → blob по `ipfs_cid` с
проверкой sha256. Read-команды принимают несколько `--repo`/`--root` (или
`[[repos.sources]]` профиля) и сливают федеративные индексы.

### Discovery

* `repo-server.toml`: `--config`/`-c` → `$APPSPEC_REPO_SERVER_CONFIG` → XDG →
  `/etc` → legacy `<root>/config.toml` (warning).
* `repos.toml`: `--client-config` → `$APPSPEC_REPO_CLIENT_CONFIG` → XDG → `/etc`.

`repo serve` без флагов работает, если server config найден: `[repo].root`
из него и есть «текущий репозиторий».
## Переменные окружения

| Переменная | Значение |
|---|---|
| `APPSPEC_ENGINE` | docker / podman / buildah |
| `BUILDAH_ISOLATION` | oci (default) / chroot |
| `APPSPEC_DEV` | 1 — поиск шаблонов в workspace/templates/ |
| `APPSPEC_TEMPLATE_PATH` | Доп. каталоги шаблонов |
| `APPSPEC_CONFIG_PATH` | Доп. каталоги конфигов |
| `APPSPEC_BUNDLE_CACHE` | Каталог кэша bundles |
| `APPSPEC_BUNDLE_HOME` | Каталог state bundles |
| `APPSPEC_DISABLE_KVM` | 1 — не пробрасывать `/dev/kvm` в bundle (qemu пойдёт через TCG) |
| `APPSPEC_REPO` | Path \| URL \| profile name. Для локальных команд — путь; для read/pull/push — также URL или имя профиля |
| `APPSPEC_REPO_TOKEN` | **Только токен** для `repo push`. Не destination. |
| `APPSPEC_REPO_SERVER_CONFIG` | Путь к `repo-server.toml` (после `--config`) |
| `APPSPEC_REPO_CLIENT_CONFIG` | Путь к `repos.toml` |
| `APPSPEC_SIGNING_KEY` | Приватный ed25519-ключ (после `[signing].key`) |
| `APPSPEC_APPTAINER` | Бинарь `apptainer` (для моков) |
| `APPSPEC_IPFS` | Бинарь `ipfs` (для моков) |
| `APPSPEC_ORAS` | Бинарь `oras` (для моков) |
| `APPSPEC_IPNS_GATEWAY` | Упорядоченный список HTTP IPNS/IPFS-gateway через запятую (алиас `APPSPEC_IPFS_GATEWAY`) |
| `APPSPEC_IPNS_TIMEOUT` | Таймаут резолва IPNS в секундах (по умолчанию 30) |
| `APPSPEC_IPNS_CACHE_TTL` / `APPSPEC_IPNS_NEGATIVE_TTL` | TTL кэша resolved CID / negative cache |
| `APPSPEC_IPNS_CACHE_DIR` | Каталог кэша IPNS |
| `APPSPEC_IPNS_LIFETIME` | Время жизни IPNS-записи (по умолчанию `8760h`) |
| `APPSPEC_IPFS_BACKEND` | `external` (kubo) или `embedded` |
| `APPSPEC_IPFS_STORE` | Каталог blockstore встроенного backend |
| `APPSPEC_IPFS_NETWORK`, `APPSPEC_IPFS_PEERS` | Сеть embedded backend (`offline`/`http`) и allowlist HTTP-пиров |
| `APPSPEC_IPFS_SHARE` | Клиентский seed: `on`/`off`/`ask` |
| `APPSPEC_SITE_SOURCE`, `APPSPEC_IPNS_PROXY` | Источник витрины и прокси рантайма |
| `APPSPEC_NO_ICON_FALLBACK`, `APPSPEC_ICON_BASE_URL` | Отключить/переопределить fallback-иконки theSVG |
| `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_DATA_DIRS` | Стандартные XDG |
## Тесты

```sh
cargo test --release                       # unit + интеграционные тесты core
cargo test --release --locked -p appspec-mcp  # MCP workspace-член
cargo test --release --bin appspec         # только unit-тесты bin-крейта
./scripts/smoke-e2e.sh                     # e2e (auto: full если возможно, иначе mock)
./scripts/smoke-e2e.sh --full              # требуются apptainer + build-engine
./scripts/smoke-e2e.sh --mock              # без внешних зависимостей
```

Покрытие включает:
- `tests/cli.rs`, `tests/*.rs` (repo e1/e3–e10, bundles, extensions) —
  CLI, репозиторий, подписи/TLS, bundles, IPFS/OCI-моки;
- `tests/ipns.rs`, `tests/ipfs_embedded.rs`, `tests/repo_pin.rs`,
  `tests/repo_share.rs`, `tests/repo_directory.rs`, `tests/repo_federation.rs`
  — IPNS resolve/кэш, встроенный blockstore/HTTP-пиры/gateway, CAR, share,
  directory CID и федерация индексов;
- `tests/site_*.rs`, `tests/scheme_install.rs` — сборка/рантайм витрины,
  fallback gateway'ей, i18n, ленты, `appspec://CID[?=install]`;
- unit-тесты в `src/bundle/loader.rs`, `src/bundle/model.rs`,
  `src/bundle/codegen.rs`, `src/site/*`, `src/main.rs` — bundles, шаблоны,
  конфиг, разбор URI и вспомогательная логика.

## Документация

- [`docs/spec.md`](docs/spec.md) — справочник по `*.appspec`.
- [`docs/templates.md`](docs/templates.md) — шаблоны, выбор, свои.
- [`docs/electron.md`](docs/electron.md) — Electron/Chromium: проблемы и шаблон.
- [`docs/site.md`](docs/site.md) — статическая витрина пакетов.
- [`docs/bundles.md`](docs/bundles.md) — составные окружения.
- [`docs/macros.md`](docs/macros.md) — макросы.
- [`docs/engines.md`](docs/engines.md) — buildah/podman/docker и сборка релизного SIF.
- [`docs/troubleshooting.md`](docs/troubleshooting.md) — типичные проблемы.
- [`docs/repo-config.md`](docs/repo-config.md) — справочник `repo-server.toml` / `repos.toml`.
- [`docs/repo.md`](docs/repo.md) — локальный/удалённый репозиторий SIF, IPFS/IPNS, федерация.
- [`docs/roadmap.md`](docs/roadmap.md) — текущий статус и оставшиеся задачи.

## IPNS (mutable-имя репозитория)

С 0.4.4 репозиторий можно адресовать по IPNS. Index по-прежнему
обычный IPFS-объект; IPNS даёт ему стабильное mutable-имя.

```sh
# Сервер: опубликовать index через IPNS (требует [ipfs].ipns_key)
appspec repo publish --ipns

# Клиент: резолв через IPNS, при медленном DHT — fallback на HTTP
appspec repo pull pkg:1.0.0-1 --from ipns://k51...
# Или через профиль (fallback chain: ipns -> url)
appspec repo pull pkg:1.0.0-1 --profile corp
```

Конфигурация (`[ipfs].ipns_key`, `source.ipns`), список gateway'ей
(`APPSPEC_IPNS_GATEWAY`), latency и fail-closed семантика — см.
[`docs/repo.md`](docs/repo.md) и [`docs/repo-config.md`](docs/repo-config.md).

## Лицензия

GPL-2.0-or-later. См. [LICENSE](LICENSE) для полного текста.
