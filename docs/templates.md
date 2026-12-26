# Шаблоны

## Порядок поиска

1. APPSPEC_TEMPLATE_PATH (colon-separated)
2. build.template_dir из спека
3. workspace/templates/ — только под cargo test и APPSPEC_DEV=1
4. exe_dir/templates/ — рядом с установленным бинарём
5. spec_dir/templates/ и spec_dir/
6. XDG_CONFIG_HOME/appspec/templates/
7. XDG_DATA_DIRS/appspec/templates/
8. Вкомпилированный include_str! — fallback

Для конфигов — тот же порядок, плюс /etc/appspec/ после XDG_CONFIG_HOME.

## Варианты имён

Для Dockerfile с template = deb шаблон ищется как:

- deb.j2
- Dockerfile.deb.j2

Для launcher-шаблона с runtime.template = default:

- default.j2
- run.default.sh.j2
- run.NAME.sh.j2

где NAME — имя пакета из package.name.

## Встроенные шаблоны Dockerfile

| Имя | Стек | Назначение |
|-----|------|------------|
| deb | Debian + magicpak + apt-satisfy | Скачивание .deb |
| tar | Debian + magicpak | Скачивание tar / tgz |
| apt | Debian + magicpak | Только apt-пакеты |
| generic | Debian + magicpak | Пустой каркас |
| rpm | RPM + magicpak | ROSA/ALT/Fedora |
| alpine | Alpine + apk --root | Языковые тулчейны (Go/Rust/Python) |
| alpine-slim | Alpine + magicpak | CLI-утилиты, минимум |
| full | Debian, без magicpak | Полный rootfs (совместимость) |
| full-xz | Debian, без magicpak | Full rootfs с `tar -xf` (gzip/xz/bzip2) |
| deb-ldd | Debian + ldd | Qt/GTK GUI с ldd-сборкой |
| rpm-ldd | RPM + ldd | ROSA/ALT/Fedora GUI |
| qt-static | Linux + Qt static | Статическая Qt-сборка |
| appimage | AppImage + ldd | AppImage-приложения (Qt/libpython/полный ldd) |
| appimage-light | AppImage + targeted ldd | Компактные AppImage-браузеры (ladybird/librewolf) |
| electron | Debian + slim runtime | Electron/Chromium GUI без full rootfs |
| static | Alpine, без magicpak | Статический бинарник и busybox и startscript |
| scratch | Alpine, без magicpak | Статический бинарник без всего |

## Как выбрать

Языковой тулчейн (Go, Rust, Python) — шаблон alpine. apk --root поставит
всё, magicpak бесполезен для больших stdlib.

Статический бинарник (uv musl, minikube) — шаблон scratch для чистого CLI,
static если нужен apptainer shell для отладки или instance start.

Динамический ELF (nasm, git, angie, jq) — шаблон alpine-slim. magicpak
подберёт нужные .so.

GUI с dlopen-плагинами (strawberry) — шаблон deb. magicpak --dynamic под
Xvfb. Крупные `.tar.xz` (Zen Browser, Tor Browser) — `full-xz`; тяжёлые
AppImage-браузеры (Ladybird, LibreWolf) — `appimage-light`, который не делает
полный второй ldd-проход по всем `.so`.

Electron/Chromium GUI (opencode-desktop, VSCodium) — шаблон electron.
Он ставит фиксированный runtime-набор (GTK, NSS, GBM, ALSA, XCB,
xkbcommon, D-Bus, шрифты) и копирует только файлы приложения из `.deb`,
без полного rootfs. `full` остаётся аварийным вариантом для нестандартных
Electron-сборок, которым нужны отсутствующие в наборе библиотеки.

### Шаблон electron

Минимальный спек:

~~~toml
[build]
base     = "debian:bookworm"
template = "electron"

[build.source]
type = "deb"
url  = "https://example.invalid/app_%{version}_amd64.deb"

[build.collect]
binary   = "/opt/App/app"
includes = ["/opt/App"]       # app.asar, locales, icudtl.dat и т.п.

[runtime]
mode  = "instance"
entry = 'exec /opt/App/app --no-sandbox --disable-dev-shm-usage "$@"'
~~~

Что делает шаблон:

1. `builder` распаковывает `.deb` в `/stage` целиком (`dpkg-deb -x`),
   поэтому ресурсы Electron не нужно перечислять в `includes`. Для
   `tar`/`binary` копируются `extract_to`/`dest`, `binary` и `includes`.
2. В финальный слой ставится только runtime-набор Debian и зависимости
   `.deb` через `apt-get satisfy`; `wget`, `dpkg-dev`, `binutils` и
   apt-кэш в образ не попадают.
3. `includes` копируются рекурсивно с сохранением структуры; `/stage`
   копируется в `/`, а не весь builder rootfs.
4. Создаются writable `/tmp`, `/var/tmp`, `/dev/shm` (1777), install
   startscript и `ENV TMPDIR=/tmp`, `ELECTRON_DISABLE_SANDBOX=1`.

Chromium в контейнере требует `--no-sandbox` (нет SUID-песочницы) и
`--disable-dev-shm-usage` (маленький `/dev/shm`). Эти флаги задаются в
`[runtime].entry` и `[build.scratch].cmd`, а не шаблоном.

Если приложение использует дополнительные `dlopen`-библиотеки, добавьте
их пакеты в `[build.apt].extra`: шаблон поставит их в финальный слой.

Подробный разбор Electron-проблем (SIGTRAP, D-Bus, `/dev/shm`, старый
launcher) — [`docs/electron.md`](electron.md).

## Требование к static и scratch

static и scratch требуют статический бинарник. Проверить:

~~~
file $(which uv)
~~~

Ожидается: ELF 64-bit LSB pie executable, static-pie linked.

Если бинарник динамический (musl-linked, но с .so-зависимостями) —
static и scratch тоже сработают, но только если все .so уже в базовом
слое. Обычно это не так, поэтому используй alpine-slim.

## Пользовательские шаблоны

Положи .j2 рядом со спеком:

~~~
project/
  myapp.appspec
  templates/
    Dockerfile.myapp.j2
~~~

В спеке:

~~~
[build]
template     = "myapp"
template_dir = "templates"
~~~

Глобально:

~~~
mkdir -p ~/.config/appspec/templates
cp my-custom.j2 ~/.config/appspec/templates/Dockerfile.foo.j2
~~~

Тогда template = foo подхватится в любом проекте.

## Контекст шаблона

Все переменные передаются через context! minijinja.

| Переменная | Описание |
|------------|----------|
| pkg | Секция package целиком |
| build | Секция build целиком |
| runtime | Секция runtime целиком |
| source_url | Раскрытый URL из build.source.url |
| binary | build.collect.binary или default |
| cmd | build.scratch.cmd или список с одним бинарём |
| workdir | build.scratch.workdir или слеш |
| magicpak_version | Версия magicpak |
| busybox_url | URL busybox |
| collect_timeout | Таймаут magicpak в секундах |

## Фильтры

| Фильтр | Описание |
|--------|----------|
| sh_quote | Shell-экранирование одинарными кавычками |
| json_array | JSON-массив строк для CMD |
| docker_env | Экранирование ENV K=V: пробелы через обратный слеш |

Примеры:

~~~
RUN echo {{ "hello world" | sh_quote }}
CMD {{ cmd | json_array }}
ENV GIT_SSH_COMMAND={{ "ssh -o X=Y" | docker_env }}
~~~

Что получится:

~~~
RUN echo 'hello world'
CMD ["/usr/bin/foo", "--bar"]
ENV GIT_SSH_COMMAND=ssh\ -o\ X=Y
~~~

## Отладка

Посмотреть, какой шаблон выбран:

~~~
APPSPEC_DEV=1 appspec gen foo.appspec
~~~

В stderr будет виден origin шаблона: либо путь к файлу, либо метка
builtin.

Проверить, что пользовательский шаблон подхватился, а не встроенный:

~~~
APPSPEC_DEV=1 appspec gen foo.appspec 2>&1 | grep -i template
~~~
