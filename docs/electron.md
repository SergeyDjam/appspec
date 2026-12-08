# Electron/Chromium в appspec

Сводка проблем из сессии «Check abf connection» и практика сборки
Electron-приложений (`opencode-desktop`, VSCodium, Joplin и т.п.).

## Почему Electron нельзя собирать как обычный GUI

1. **dlopen вместо ldd.** Chromium загружает NSS, GTK, GBM/DRM, ALSA,
   XCB, xkbcommon и другие библиотеки во время работы. `ldd` их не
   показывает, поэтому `deb-ldd`/`appimage` могут собраться, но упасть
   при старте с `SIGTRAP` или `cannot open shared object file`.
2. **Ресурсы рядом с бинарником.** `app.asar`, `locales`, `icudtl.dat`,
   `resources/`, `chrome-sandbox` не являются ELF-файлами и не попадают
   в ldd-сборку. Нужен рекурсивный include каталога приложения.
3. **`/dev/shm` и `/tmp`.** В контейнере `/dev/shm` часто мал или
   отсутствует. Chromium должен запускаться с `--disable-dev-shm-usage`,
   а `/tmp` и `/dev/shm` — быть writable (1777).
4. **SUID-песочница.** В Apptainer instance нет SUID-песочницы Chromium.
   Нужен `--no-sandbox` (и иногда `--disable-gpu-sandbox`).
5. **D-Bus.** Системного bus в контейнере нет; ошибки
   `Failed to connect to the bus` обычно не фатальны, но сессионный
   `dbus-daemon` нужен для трея, уведомлений и части Electron API.

## Симптомы и причины

| Симптом | Причина | Решение |
|---|---|---|
| `SIGTRAP` сразу после `instance started` | ldd-сборка без dlopen-библиотек; нет `app.asar`/`locales`; нет writable `/dev/shm` | `template = "electron"`, include каталога приложения, `--disable-dev-shm-usage`, writable `/dev/shm` |
| `cannot open shared object file: libnss3.so` / `libgbm.so` | runtime-пакеты не попали в образ | шаблон `electron` или добавить пакеты в `[build.apt].extra` |
| `Failed to connect to the bus: /run/dbus/system_bus_socket` | нет системного D-Bus | не фатально; поднять сессионный `dbus-daemon` в setup |
| Окно не появляется, процесс жив | нет `DISPLAY`/`XAUTHORITY` или X11-сокета | пробросить `/tmp/.X11-unix`, `DISPLAY`, `XAUTHORITY` |
| Пустые квадраты вместо текста | нет шрифтов/fontconfig | шаблон `electron` ставит `fonts-dejavu-core`; можно добавить свои шрифты |
| `ERR_FILE_NOT_FOUND` у extension host (VSCodium) | не скопирован `/usr/share/codium` или неполный payload | include `/usr/share/codium`; не выкидывать ресурсы из `.deb` |
| Запускается старый setup/entry | `appspec run` переиспользует старый `run.NAME.sh` | обновить appspec (0.6.31+); вручную `rm -f run.NAME.sh && appspec gen ...` |
| Запускается старый SIF после правки спека | `run` не собирал SIF | `appspec run --build NAME.appspec` (0.6.32+) |

## Шаблон `electron`

~~~toml
[build]
base     = "debian:bookworm"   # шаблон рассчитан на bookworm-имена пакетов
template = "electron"

[build.source]
type = "deb"
url  = "https://example.invalid/app_%{version}_amd64.deb"

[build.collect]
binary   = "/opt/App/app"
includes = ["/opt/App"]        # app.asar, locales, icudtl.dat, resources

[runtime]
mode  = "instance"
entry = 'exec /opt/App/app --no-sandbox --disable-dev-shm-usage "$@"'

setup = """
export HOME=/config/home
mkdir -p /dev/shm /tmp /var/tmp 2>/dev/null || true
chmod 1777 /dev/shm /tmp /var/tmp 2>/dev/null || true
export TMPDIR=/tmp
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/run/user/$(id -u 2>/dev/null || echo 1000)}"
mkdir -p "$XDG_RUNTIME_DIR" && chmod 700 "$XDG_RUNTIME_DIR" 2>/dev/null || true
export DBUS_SESSION_BUS_ADDRESS="unix:path=$HOME/.config/bus"
dbus-daemon --session --address="$DBUS_SESSION_BUS_ADDRESS" --fork 2>/dev/null || true
"""
~~~

Что делает шаблон:

- `builder` скачивает `.deb` и распаковывает **только payload** в `/stage`
  (`dpkg-deb -x`), поэтому ресурсы Electron не нужно перечислять вручную;
- финальный слой — тот же `build.base` + фиксированный runtime-набор
  Debian (GTK, NSS, GBM, ALSA, XCB, xkbcommon, D-Bus, шрифты) +
  `Depends`/`Pre-Depends` из `.deb` + `[build.apt].extra`;
- из builder копируется только `/stage` (приложение и includes), а не
  весь rootfs; `wget`, `dpkg-dev`, `binutils`, apt-кэш и docs удаляются;
- создаются writable `/tmp`, `/var/tmp`, `/dev/shm`, startscript для
  `apptainer instance start` и `TMPDIR=/tmp`.

Для `tar`/`binary` источников копируются `extract_to`/`dest`, `binary` и
`includes`; для «только apt» — `includes` и `[build.apt].extra`.

## Минимизация

- Не используйте `template = "full"` для Electron: он копирует весь rootfs
  builder (компиляторы, apt, docs).
- Не добавляйте в `includes` системные каталоги (`/usr/lib`, `/usr/bin`
  целиком): нужные библиотеки уже приходят из runtime-пакетов.
- `includes` — только каталог приложения и его ресурсы.
- Дополнительные dlopen-библиотеки добавляйте пакетами в
  `[build.apt].extra`, а не копированием файлов.
- `libgl1-mesa-dri` нужен только для программного OpenGL; при пробросе
  `/dev/dri` обычно достаточно `libgl1` + `libglx-mesa0`.

## Чек-лист перед запуском

~~~sh
# 1. Launcher соответствует текущему спеку
grep -nE 'disable-dev-shm-usage|TMPDIR=/tmp|/dev/shm' ./run.NAME.sh

# 2. В SIF есть ресурсы приложения
apptainer exec ./NAME.sif sh -c 'ls -l /opt/App/app /opt/App/resources'

# 3. Внутри есть runtime-библиотеки
apptainer exec ./NAME.sif sh -c 'ldd /opt/App/app | grep "not found" || true'

# 4. Запуск с диагностикой
apptainer exec ./NAME.sif /opt/App/app --no-sandbox --disable-dev-shm-usage --version
~~~
