# Рефакторинг `.appspec`: `[devices]`, RPM-style макросы и декларативные пресеты

> **Статус:** запланировано, код ещё не менялся.
> Старые `.appspec` и все существующие низкоуровневые поля сохраняют
> совместимость; новые `[devices]`/макросы — opt-in.

## Why

Сейчас `.appspec` — это «чистый TOML», который в реальных спеках
перегружен повторяющейся низкоуровневой механикой:

- монтирования устройств и хостовых сервисов вручную:
  `/tmp/.X11-unix`, `/dev/dri`, `/dev/snd`, `/dev/kvm`, `/dev/net/tun`,
  `/dev/fuse`, `/dev/shm`, `$XDG_RUNTIME_DIR/pulse/native`,
  `$XDG_RUNTIME_DIR/bus`, `/usr/share/fonts` и т.п.;
- одинаковые `env_passthrough` (`DISPLAY`, `XAUTHORITY`,
  `DBUS_SESSION_BUS_ADDRESS`, `XDG_RUNTIME_DIR`, `TERM`), `xauthority_auto`,
  `pulse_auto`, `create_dirs`, `state_dirs` и десятки строк `setup`
  (`HOME`, `XDG_RUNTIME_DIR`, запуск `dbus-daemon`, `fc-cache`,
  writable `/dev/shm` для Chromium, `TMPDIR`, `LANG`/`LC_ALL`);
- повторяющиеся списки пакетов и фрагментов для GUI/Electron/Qt/D-Bus/
  X11/аудио, которые копируются из спека в спек;
- как следствие — спеки сложно читать и сопровождать, легко забыть
  `/dev/dri`/`DBUS_SESSION_BUS_ADDRESS` или допустить дрейф между
  приложениями, а правки требуют синхронного изменения десятков файлов.

Нужен более высокоуровневый слой описания: пользователь указывает
**намерения** (какие возможности нужны), а `appspec` (макросы/шаблоны)
превращает их в конкретные `binds`/`optional_binds`/`env_passthrough`/
`setup`/`create_dirs`/auto-флаги. При этом низкоуровневый вариант остаётся
доступным как escape hatch.

## Goals

1. **Секция `[devices]` как декларативные возможности.** Вместо ручных
   точек монтирования:
   ```toml
   [devices]
   video = true      # движок/GPU
   audio = true      # звук + PulseAudio/PipeWire
   virtual = true    # KVM/TUN/vhost
   x11 = true        # X11 socket + DISPLAY/XAUTHORITY
   ```
   Обрабатывается единым слоем расширения (Rust + шаблоны/макросы) и
   генерирует все необходимые bind/optional-bind, env, setup-фрагменты
   и auto-флаги.
2. **Максимально вынести повторяющиеся паттерны в RPM-style макросы:**
   - расширить существующий макродвижок `%{...}` списковыми/фрагментными
     макросами (макрос может раскрываться не только в строку, но и в
     элементы массива — списки пакетов, binds, env);
   - добавить встроенные макросы для частых путей/устройств и типовых
     setup-фрагментов (`XDG_RUNTIME_DIR`, D-Bus session, X11, audio,
     writable `/dev/shm`, кеш шрифтов и т.п.);
   - сохранить синтаксис `%{name}`, `%{?name}`, `%{name:default}`, `%%`
     и пользовательскую секцию `[macros]`.
3. **Сократить реальные спеки** (`examples/*.appspec`, `appspec.appspec`)
   за счёт `[devices]`, пресетов/макросов и удаления дублирующихся
   `binds`/`env`/`setup`-блоков — без потери поведения и без обязательной
   миграции старых спеков.
4. **Единый и предсказуемый слой раскрытия:** TOML → макросы → семантические
   секции (`[devices]`) → каноническая модель `Spec` → генерация
   Dockerfile/launcher. Ошибки и конфликты видны на этапе `appspec gen`.
5. **Обратная и прямая совместимость:**
   - старые specs с `binds`/`optional_binds`/`env_passthrough`/`setup`
     работают как раньше (рендер без изменений для baseline);
   - новые specs с `[devices]`/макросами могут быть прочитаны/восстановлены
     из SIF-лейблов с сохранением семантики;
   - низкоуровневые поля остаются доступны для нестандартных случаев и
     перекрывают/дополняют генерацию по явным правилам.

## Non-goals

- Замена TOML на другой формат или введение исполняемого DSL.
- Автоматическое определение возможностей по бинарнику/Dockerfile.
- Полная замена всех низкоуровневых полей: `binds`, `optional_binds`,
  `env_passthrough`, `setup`, `create_dirs` остаются для escape hatch.
- Управление хостовыми политиками безопасности (AppArmor/SELinux/
  namespaces/сеть) за пределами генерации аргументов Apptainer.
- Изменение поведения `bundle`-секций (кроме наследования раскрытых
  devices/macro-фрагментов, если применимо).

## What changes

- **Новая секция `[devices]`** в TOML-спеке (boolean-возможности; набор
  ключей и таблица раскрытия — в `design.md` и `specs/devices/spec.md`).
- **Расширение макродвижка** (`src/macros.rs` + новый модуль раскрытия):
  - строковые built-in macro: пути устройств/рантайма и типовые
    setup-фрагменты;
  - list-valued macros в `[macros]` и встроенные группы для массивов
    (`packages`, `env`, `binds`, ...);
  - строгая валидация неизвестных ключей/неверных типов и защита от
    циклов (как сейчас, до 16 проходов).
- **Слой нормализации `Spec`** (Rust): `[devices]` + макросы + пресеты
  раскрываются в существующую модель `Runtime`/`Install`.
- **Шаблоны лаунчеров** потребляют уже раскрытые `binds`/`env`/`setup`
  (как сейчас) и/или общие Jinja-макросы; дублирующиеся `setup`-блоки
  уходят из примеров.
- **Сериализация/совместимость SIF-лейблов:** раскрытая семантика
  сохраняется для восстановления из SIF; старые SIF читаются как раньше.
- **Миграция примеров** `examples/*.appspec` и `appspec.appspec` на
  высокоуровневый стиль с golden/parity-проверкой.
- **Документация:** `docs/spec.md`, `docs/macros.md`, `docs/templates.md`,
  README/README_ru, `docs/roadmap.md`, CHANGELOG.

## Requirements (observable)

- **DEV-1:** `[devices]` принимает boolean-ключи (`video`, `audio`,
  `virtual`, `x11`, ...); неизвестный ключ/неверный тип даёт понятную
  ошибку с путём к спеку.
- **DEV-2:** `x11 = true` генерирует bind X11-сокета, `DISPLAY`/`XAUTHORITY`
  и auto-проброс XAUTHORITY; `audio = true` — `/dev/snd` + Pulse/PipeWire
  socket + `PULSE_SERVER`/`XDG_RUNTIME_DIR`; `video = true` — `/dev/dri`
  (и опциональные GPU-узлы, если поддержаны); `virtual = true` — KVM/TUN/
  vhost (и/или документированный набор); `dbus = true` — session bus socket,
  env и fallback-запуск `dbus-daemon` в setup.
- **DEV-3:** Явные низкоуровневые поля (`binds`, `optional_binds`,
  `env_passthrough`, `xauthority_auto`, `pulse_auto`, `setup`,
  `create_dirs`) сохраняются; merge детерминирован и дедуплицирует
  bind/env; явные скалярные флаги имеют приоритет над сгенерированными
  значениями.
- **DEV-4:** Спеки без `[devices]`/новых макросов рендерятся байт-в-байт
  как baseline (для существующих примеров/фикстур).
- **DEV-5:** Launcher, сгенерированный из `[devices]`-спека, передаёт
  Apptainer те же bind/env/setup-команды, что и эталонный ручной спек
  (проверяется golden-тестами launcher).
- **MAC-1:** Существующие `%{name}`, `%{?name}`, `%{name:default}`, `%%`
  и `[macros]` работают без изменений.
- **MAC-2:** Встроенные макросы путей/устройств (`%{_dev_dri}`,
  `%{_x11_socket}`, `%{_runtime_dir}`, ...), setup-фрагментов
  (`%{_setup_xdg}`, `%{_setup_dbus}`, ...) и distro-путей доступны и
  документированы.
- **MAC-3:** List-valued макросы раскрываются в массивах (списки пакетов,
  binds, env) без ручного дублирования; вложенность/циклы ограничены и
  дают ошибку.
- **MAC-4:** `appspec gen`/`build` раскрывают макросы и `[devices]` до
  генерации Dockerfile/launcher; `appspec gen` (или диагностический режим)
  показывает effective-значения для отладки.

## Acceptance criteria

- AC-1: Спека с `[devices] video/audio/virtual/x11` без ручных `binds`,
  `optional_binds`, `env_passthrough` и `setup` генерирует рабочий
  launcher с полным набором bind/env/setup; golden-тест подтверждает
  эквивалентность эталонному ручному варианту.
- AC-2: Все существующие `examples/*.appspec` и тестовые спеки без
  изменений проходят golden/parity-тесты рендера (baseline сохранён).
- AC-3: Мигрированные примеры (`opencode-desktop`, `vscodium`,
  `strawberry`, `libreoffice`, `virt-manager`, `buildah`, `apptainer` и др.)
  используют `[devices]` и/или макросы, сохраняют поведение и заметно
  сокращают объём TOML.
- AC-4: `cargo test --release`, `cargo test --release --locked -p appspec-mcp`,
  `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D
  warnings` зелёные.
- AC-5: Документация содержит таблицу раскрытия `[devices]`, список
  встроенных/пользовательских макросов, правила merge и пример миграции.

## Open decisions

1. Полный набор ключей `[devices]`: обязательно `video`, `audio`,
   `virtual`, `x11`; дополнительно рассмотреть `wayland`, `dbus`, `shm`,
   `fuse`, `usb`, `input`, `fonts`.
2. Точный состав `virtual`: только `/dev/kvm` + `/dev/net/tun` или также
   `/dev/vhost-net` + `/dev/fuse`; нужен ли отдельный `kvm`/`tun`/`fuse`.
3. Формат значений `[devices]`: только `bool` или также строки/таблицы
   (`audio = "pulse"`, `video = "force"`, `paths = [...]`).
4. Синтаксис list-valued макросов: `%{name}` в элементе массива vs
   отдельный маркер (`%{@name}`), и правила смешивания строк/списков.
5. Где хранить раскрытую спеку в SIF-лейблах: оставить raw + отдельный
   canonical/expanded label или перейти на `spec.format = 2` с
   каноническим TOML.
6. Нужны ли встроенные distro-aware package groups
   (`[build.features]`/`%{group:gtk3}`) в первой итерации или только
   пользовательские list-macros.
