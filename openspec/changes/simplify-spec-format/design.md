# Design — `[devices]`, макросы и семантическое раскрытие `.appspec`

## Пайплайн раскрытия

```
TOML spec
  │
  ├─ 1. parse toml::Value
  ├─ 2. macros::expand_all()          (строковые + list-valued макросы)
  ├─ 3. devices::expand()             ([devices] → Runtime/Install поля)
  ├─ 4. defaults/normalize (Spec)
  ├─ 5. validate() и qualify_base_image()
  └─ 6. render Dockerfile/launcher (шаблоны получают effective Spec)
```

Слой расширения (`devices`/`macros`) живёт на стороне `appspec`; шаблоны
Dockerfile/лаунчеров получают уже канонические `binds`, `optional_binds`,
`env_passthrough`, `setup`, `xauthority_auto`, `pulse_auto`. Это сохраняет
единое поведение для `run.sh.j2`, `run-cli.sh.j2`, `launcher.sh.j2`,
`run.android.sh.j2` и не размазывает знание о GPU/audio/X11 по шаблонам.

## Секция `[devices]`

Пример целевого спека:

```toml
[devices]
video   = true
audio   = true
virtual = true
x11     = true
```

Предлагаемая таблица раскрытия (базовый набор; финальный список — open
decision):

| Ключ | Генерируемые `optional_binds` | Env / auto | Setup / прочее |
|---|---|---|---|
| `x11 = true` | `/tmp/.X11-unix:/tmp/.X11-unix`, XAUTHORITY (через `xauthority_auto`) | `DISPLAY`, `XAUTHORITY` | проброс XAUTHORITY, если включён auto |
| `video = true` | `/dev/dri:/dev/dri` (опционально GPU-узлы) | — | — |
| `audio = true` | `/dev/snd:/dev/snd`, `$XDG_RUNTIME_DIR/pulse/native:/tmp/pulse-native` | `XDG_RUNTIME_DIR`, `PULSE_SERVER` | `pulse_auto = true` (если не задан явно), setup `XDG_RUNTIME_DIR` |
| `virtual = true` | `/dev/kvm:/dev/kvm`, `/dev/net/tun:/dev/net/tun`, `/dev/vhost-net:/dev/vhost-net` (набор уточняется) | — | при необходимости `create_dirs`/проверки |
| `dbus = true` (предлагается) | `$XDG_RUNTIME_DIR/bus:$XDG_RUNTIME_DIR/bus` | `DBUS_SESSION_BUS_ADDRESS`, `XDG_RUNTIME_DIR` | setup: `XDG_RUNTIME_DIR` + fallback `dbus-daemon --session` |
| `shm = true` (предлагается) | `/dev/shm:/dev/shm` | — | setup: writable `/dev/shm`, `/tmp`, `/var/tmp` (1777), `TMPDIR` |
| `wayland = true` (предлагается) | `$XDG_RUNTIME_DIR/wayland-*`/`$WAYLAND_DISPLAY` (shell-проверка) | `WAYLAND_DISPLAY`, `XDG_RUNTIME_DIR` | — |
| `fuse = true` (предлагается) | `/dev/fuse:/dev/fuse` | — | — |
| `usb = true` (предлагается) | `/dev/bus/usb:/dev/bus/usb` | — | — |
| `input = true` (предлагается) | `/dev/input:/dev/input` | — | — |
| `fonts = true` (предлагается) | `/usr/share/fonts`, `/usr/local/share/fonts`, `$HOME/.fonts`, `$HOME/.local/share/fonts` (ro) | — | опционально `fc-cache` |

Правила:

- Все генерируемые device-пути по умолчанию проверяются на существование
  (как `optional_binds`/обычные `binds` в текущем лаунчере), чтобы
  отсутствие `/dev/dri` или `/dev/kvm` не ломало запуск.
- Ключи `[devices]` — булевы (`true`/`false`); неизвестный ключ или
  неверный тип — ошибка валидации с путём к спеку.
- `false` — явное отключение генерации; отсутствие ключа — не добавлять
  ничего.
- Низкоуровневые поля остаются доступны и комбинируются с `[devices]`.

## Правила merge и приоритета

1. Пользовательский `setup` сохраняется; сгенерированные setup-фрагменты
   добавляются **до** пользовательского (чтобы пользователь мог
   переопределить переменные/поведение), разделяются переводами строк и
   не дублируются.
2. `binds`/`optional_binds`/`env_passthrough` объединяются с
   дедупликацией по точной строке; порядок детерминирован: сначала
   сгенерированные (в порядке таблицы устройств), затем явные поля.
   Явный `!force`-bind сохраняется как есть; конфликтующие destination
   (два разных source в один target) не молча перезаписываются —
   предупреждение или ошибка (open decision).
3. Скалярные auto-флаги (`xauthority_auto`, `pulse_auto`): если поле
   задано явно в TOML — оно выигрывает; devices задаёт его только когда
   поле отсутствует. Для отслеживания применяется presence-map из
   исходного TOML (до десериализации).
4. `create_dirs`/`state_dirs`: devices добавляет необходимые каталоги
   (например, для `shm`/`dbus` при необходимости) с дедупликацией;
   явные значения сохраняются.
5. Макросы раскрываются раньше devices; порядок `[devices]` не влияет на
   результат — итог сортируется/нормализуется детерминированно.

## RPM-style макросы

### Существующий механизм
`src/macros.rs` уже умеет:
- встроенные `%{name}`, `%{version}`, `%{bin}`, `%{base}`, `%{arch}`,
  `%{_prefix}`, `%{_bindir}`, `%{_sbindir}`, `%{_libdir}` и др.;
- пользовательские `[macros]` со ссылками друг на друга и лимитом 16
  проходов;
- `%{?name}`, `%{name:default}`, `%%`.

### Расширения
1. **Path/device макросы** (строковые):
   - `%{_dev_dri}`, `%{_dev_snd}`, `%{_dev_kvm}`, `%{_dev_tun}`,
     `%{_dev_fuse}`, `%{_dev_shm}`;
   - `%{_x11_socket}`, `%{_x11_display}`, `%{_runtime_dir}`,
     `%{_pulse_socket}`, `%{_dbus_socket}`;
   - `%{_config_home}`, `%{_log_dir}`, `%{_state_home}` (с учётом
     `$CONFIG_DIR`/`runtime.vars` — правила подстановки уточняются).
2. **Setup-фрагменты** (строковые, многострочные):
   - `%{_setup_xdg}` — `XDG_RUNTIME_DIR` + `mkdir -p`/`chmod 700`;
   - `%{_setup_dbus_session}` — fallback `dbus-daemon --session`;
   - `%{_setup_electron}` — writable `/dev/shm`, `TMPDIR`,
     `ELECTRON_DISABLE_SANDBOX`;
   - `%{_setup_home}` — `HOME=/config/home`, `.config/.local/share/.cache`.
   Имплементация может генерировать их из общего Rust-кода/шаблона,
   чтобы не дублировать строки в каждом примере.
3. **List-valued макросы** (ключевое сокращение повторяющихся массивов):
   ```toml
   [macros]
   gui_packages = ["dbus", "dbus-x11", "fonts-dejavu-core"]
   gui_env = ["DISPLAY", "XAUTHORITY", "DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR"]

   [build.apt]
   extra = ["%{gui_packages}", "libgtk-3-0"]

   [runtime]
   env_passthrough = ["TERM", "%{gui_env}"]
   ```
   Правила:
   - строковый макрос в строке раскрывается как сейчас;
   - если значение целиком равно `%{name}` и макрос — массив, он
     раскрывается в элементы массива (flatten одного уровня);
   - вложенные массивы/циклы/неверные типы — ошибка с именем макроса;
   - `[macros]` допускает значения-строки и массивы строк; таблицы
     (structure) — open decision/phase 2.
4. **Опциональные distro-aware группы** (open decision):
   `%{group:gtk3}`/`%{group:dbus}` или `[build.features]` — маппинг
   абстрактного имени в пакеты конкретного дистрибутива. В первой
   итерации достаточно пользовательских list-макросов; группы можно
   добавить после стабилизации синтаксиса.

### Валидация и диагностика
- Неизвестный `%{macro}` без `?`/default остаётся видимым (как сейчас) —
  для опечаток; при `--strict`/валидации spec можно ошибку (open decision).
- Ошибка раскрытия содержит имя макроса/секции, тип значения и путь к
  спеку; цикл — `macros: слишком глубокая вложенность`.
- `devices::expand` даёт ошибки вида
  `spec.appspec: [devices].vido: unknown device key (known: audio, dbus, ...)`.

## Совместимость и представление в SIF

- Старые поля и старые спеки без новых секций: байт-в-байт прежний
  рендер (golden/parity-тесты).
- Для новых спеков при сборке SIF:
  - `org.appspec.spec.content.base64` должен позволять восстановить
    работоспособный spec. Варианты (open decision):
    1. хранить raw spec + `org.appspec.spec.expanded.base64` (канонический
       TOML без `[devices]`, с раскрытыми `runtime.*` полями) — старые
       клиенты читают raw, новые — expanded;
    2. поднять `org.appspec.spec.format = 2` и требовать поддержку
       devices.
  Рекомендация: вариант 1 (raw для provenance + expanded для
  совместимости) с явным тестом round-trip.
- `appspec repo add`/`show`/`run`/`install` используют текущий раскрытый
  spec; макросы `appspec` версии ниже 0.7 не ломаются на старых SIF.

## Миграция примеров

1. Классифицировать `examples/*.appspec`:
   - CLI (без devices) — только макросы путей/пакетов, если полезно;
   - GUI/X11/audio/video: `strawberry`, `opencode-desktop`, `vscodium`,
     `megasync`, `libreoffice`, `openshot*`, `vlc-minimal`, `ghidra`,
     `virt-manager`, `android-emulator`;
   - virtual/fuse: `wireguard`, `virt-manager`, `virt-stack`,
     `buildah`, `apptainer`;
   - Electron: `opencode-desktop`, `vscodium`;
   - special: `web`, `uv`, `opencode-pty`, `ipfs`, `git` и др.
2. Для каждого приложения заменить ручные списки на `[devices]` и
   `%{...}`-макросы, сохранив app-specific `binds`/`setup` (например,
   `$MUSIC_DIR`, `LIBVIRT_DEFAULT_URI`, `gstreamer`/Qt includes,
   `openbox`, `codium` path search).
3. Проверять: `appspec gen` для each spec → нормализованный diff
   launcher/Dockerfile; существующие тесты; smoke-build там, где доступно.

## Риски

- Скрытая магия: `[devices]` должен быть прозрачным — `appspec gen`
  показывает effective `binds`/env/setup, документация содержит таблицу.
- Разные дистрибутивы/пути: список devices должен быть независим от
  дистрибутива; GPU-узлы/wayland-сокеты могут отличаться — использовать
  optional/проверяемые пути и escape hatch.
- Безопасность: devices НЕ должны автоматически ослаблять изоляцию
  (никаких `--privileged`, записи в `/etc` и т.п.); только явно
  документированные bind/env/setup.
- Совместимость старых клиентов/SIF: продумать expanded labels (см. выше).
- Конфликты merge: дублирующиеся bind/environment должны быть явно
  разрешены (dedup/ошибка), без неявной перезаписи.

## ADR

- **ADR-SPEC-1:** декларативные `[devices]` раскрываются в Rust-слое до
  `Spec`/шаблонов, а не в каждом лаунчере отдельно.
- **ADR-SPEC-2:** низкоуровневые поля остаются и имеют приоритет для
  скалярных флагов; генерация additive и дедуплицируется.
- **ADR-SPEC-3:** макросы расширяются до devices; list-valued макросы —
  расширение существующего `%{...}`-синтаксиса, а не новый язык.
- **ADR-SPEC-4:** старые спеки не требуют миграции; примеры мигрируются
  постепенно с parity-проверками.
