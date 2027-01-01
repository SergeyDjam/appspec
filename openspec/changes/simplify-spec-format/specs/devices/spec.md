## ADDED Requirements

### Requirement: DEV-1 — Секция `[devices]`

Спека MUST поддерживать секцию `[devices]` с boolean-ключами
возможностей (минимум `video`, `audio`, `virtual`, `x11`; расширяемый
набор — `dbus`, `shm`, `wayland`, `fuse`, `usb`, `input`, `fonts`).
Неизвестный ключ или неверный тип MUST давать ошибку валидации с путём
к спеку и списком допустимых ключей.

#### Scenario: декларативные устройства

- **GIVEN** спека содержит:
  ```toml
  [devices]
  video = true
  audio = true
  virtual = true
  x11 = true
  ```
- **WHEN** выполняется `appspec gen`
- **THEN** команда успешно генерирует Dockerfile/launcher
- **AND** effective `Spec` содержит необходимые `binds`/`optional_binds`,
  `env_passthrough`, auto-флаги и setup-фрагменты для всех четырёх
  возможностей

#### Scenario: неизвестный ключ

- **GIVEN** `[devices] vido = true`
- **WHEN** выполняется `appspec gen`
- **THEN** команда завершается ошибкой с сообщением про неизвестный ключ
  `vido`, путём к спеку и списком известных ключей

### Requirement: DEV-2 — Раскрытие возможностей

Каждый включённый ключ `[devices]` MUST раскрываться в конкретные
действия, эквивалентные текущим ручным паттернам:
- `x11 = true` — bind `/tmp/.X11-unix`, env `DISPLAY`/`XAUTHORITY`,
  auto-проброс XAUTHORITY;
- `video = true` — bind `/dev/dri` (опционально GPU-узлы);
- `audio = true` — bind `/dev/snd`, Pulse/PipeWire socket bind,
  `PULSE_SERVER`/`XDG_RUNTIME_DIR`, `pulse_auto` (если не задан явно);
- `virtual = true` — bind(ы) устройств виртуализации (`/dev/kvm`,
  `/dev/net/tun`, `/dev/vhost-net`; точный набор фиксируется в design);
- `dbus = true` — bind session bus socket, env
  `DBUS_SESSION_BUS_ADDRESS`/`XDG_RUNTIME_DIR` и setup fallback
  `dbus-daemon --session`;
- `shm = true` — bind `/dev/shm`, writable `/tmp`, `/dev/shm`,
  `/var/tmp` (1777) и `TMPDIR` в setup.

#### Scenario: эквивалентность ручному лаунчеру

- **GIVEN** эталонная спека со старыми ручными `binds`/`optional_binds`/
  `env_passthrough`/`setup` для X11 + audio + video
- **WHEN** она переписана на `[devices] x11/audio/video = true` без ручных
  списков
- **THEN** сгенерированный launcher содержит тот же набор Apptainer
  bind-аргументов, env-переменных и setup-действий
- **AND** golden-тест launcher подтверждает функциональную эквивалентность

#### Scenario: необязательные устройства отсутствуют

- **GIVEN** на хосте нет `/dev/dri` или `/dev/kvm`
- **WHEN** запускается launcher для `[devices] video/virtual = true`
- **THEN** отсутствующий путь пропускается (как текущие
  `optional_binds`), запуск не падает из-за него

### Requirement: DEV-3 — Совместимость и merge с низкоуровневыми полями

Новые `[devices]` MUST сочетаться со старыми полями `binds`,
`optional_binds`, `env_passthrough`, `xauthority_auto`, `pulse_auto`,
`setup`, `create_dirs`:
- генерация additive; `binds`/`env_passthrough` дедуплицируются;
- явно заданные скалярные `xauthority_auto`/`pulse_auto` имеют приоритет
  над сгенерированными значениями;
- пользовательский `setup` сохраняется и идёт после сгенерированных
  фрагментов;
- порядок результата детерминирован и не зависит от порядка ключей
  `[devices]`.

#### Scenario: старый спек без `[devices]`

- **GIVEN** любой существующий `examples/*.appspec` без `[devices]`
- **WHEN** выполняется `appspec gen` после рефакторинга
- **THEN** нормализованный/байтовый вывод совпадает с baseline

#### Scenario: комбинация devices и явных binds

- **GIVEN** `[devices] x11 = true` и явный `binds = ["$HOME/.fonts:...:ro"]`
- **WHEN** выполняется `appspec gen`
- **THEN** в launcher присутствуют X11 bind и пользовательский bind
- **AND** дубликаты не появляются

#### Scenario: явное отключение auto-флага

- **GIVEN** `[devices] x11 = true` и явно заданный `xauthority_auto = false`
- **WHEN** выполняется `appspec gen`
- **THEN** X11 bind/env генерируются, а auto-проброс XAUTHORITY отключён
  согласно явному полю

### Requirement: DEV-4 — Обратная совместимость рендера

Спеки без `[devices]` и новых макросов MUST рендериться без изменения
поведения; существующие тесты `appspec gen` и golden-снимки MUST
проходить. Поведение `run-cli`, `launcher` и `install` для старых
спеков MUST остаться прежним.

#### Scenario: baseline примеров

- **GIVEN** сохранённые нормализованные Dockerfile/launcher для всех
  существующих примеров
- **WHEN** запускается parity-тест после рефакторинга
- **THEN** все старые спеки проходят без расхождений

### Requirement: DEV-5 — Восстановление из SIF

Собранный из спека с `[devices]`/макросами SIF MUST сохранять
достаточно информации для `appspec repo add/show/run/install` и
восстановления effective runtime-поведения. Raw spec и/или expanded
представление MUST сохраняться обратносовместимо; старые SIF без
expanded-лейблов MUST читаться как раньше.

#### Scenario: round-trip devices-спека

- **GIVEN** спека с `[devices] video/audio/x11 = true`
- **WHEN** выполняются `appspec build`, `appspec repo add`,
  `apptainer inspect --labels` и `appspec run <package>`
- **THEN** runtime-поведение использует сгенерированные bind/env/setup
- **AND** старый SIF без новых лейблов продолжает читаться
