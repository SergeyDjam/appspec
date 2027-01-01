# Design — self-contained / self-executable SIF

## Ключевой ограничитель Apptainer

`%runscript` / `/.singularity.d/runscript` исполняется **внутри
контейнера** после того, как Apptainer уже создал namespace и применил
bind-mount'ы. Поэтому:

- **container-side launcher** может выполнить `runtime.setup`,
  `runtime.entry`/`runtime.command`, проброс аргументов, env и
  внутриконтейнерные проверки — этого достаточно для self-executable SIF
  в CLI/portable-режиме;
- **host-orchestration** (явные `binds`/`optional_binds`, device-узлы вне
  default mounts, `apptainer instance start/exec`, cleanup/stop) из
  runscript напрямую недоступна: bind-аргументы должны быть переданы
  host-side `apptainer` до старта контейнера.

План учитывает это явно: SIF несёт **оба** представления launcher'а;
прямой запуск использует container-side, полный host-режим — embedded
host launcher (через `appspec run ./package.sif`/extract или, при
подтверждённой возможности Apptainer, эквивалентный portable-профиль).
Финальный выбор — open decision №1; фаза T0 содержит experiment на
реальном Apptainer, чтобы зафиксировать поведение executable SIF и
runscript до реализации.

## Payload layout

Все пути внутри SIF, права и checksums:

```
/.appspec/
├── manifest.json          # schema, package, version, mode, files[], capabilities
├── SHA256SUMS             # sha256sum-формат для всех payload-файлов
├── spec.appspec           # исходный (или канонический expanded) спек
├── template.j2            # исходный Jinja-шаблон SIF (если доступен)
├── Dockerfile             # rendered Dockerfile, использованный для сборки
├── profile.json           # template id/profile/options/engine/version
├── launcher-host.sh       # полный host-side launcher (как run.sh/launcher.sh)
└── launcher-container.sh  # container-side launcher для runscript
```

- `SHA256SUMS` — стандартный вывод `sha256sum` (относительные пути от
  `/.appspec/`, сортировка по имени, LF), охватывающий все payload-файлы,
  включая `manifest.json` (сам `SHA256SUMS` в себя не входит).
  Проверка из контейнера:
  ```sh
  cd /.appspec && sha256sum -c SHA256SUMS
  ```
  Hash самого `SHA256SUMS` фиксируется в метке
  `org.appspec.embedded.checksums_sha256` (не в manifest — это исключает
  циклическую зависимость хешей), чтобы целостность можно было проверить
  и через `apptainer inspect --labels`.
- `manifest.json`:
  ```json
  {
    "schema": 1,
    "package": "demo",
    "version": "1.0.0",
    "mode": "cli",
    "entry": "/usr/local/bin/demo",
    "template": "static",
    "template_version": "appspec 0.6.50",
    "checksums_file": "SHA256SUMS",
    "files": {"spec":"...sha256...", "template":"...", "launcher_host":"...", "launcher_container":"...", "...":"..."},
    "capabilities": ["runscript", "embedded-spec", "embedded-template"]
  }
  ```
  `files` MUST совпадать с `SHA256SUMS` (SHA256SUMS дополнительно содержит
  hash `manifest.json`); при расхождении payload считается повреждённым.
- Копии в rootfs — основной источник для офлайн-доступа; метки
  `org.appspec.embedded.*` содержат **короткие** ссылки/checksums/пути
  (без дублирования больших base64), включая `checksums_sha256`, чтобы
  `apptainer inspect` и старые инструменты видели факт наличия payload.
- Путь `/.appspec/` не пересекается с `/usr`, `/etc` и пользовательскими
  файлами; для scratch-rootfs он создаётся на этапе сборки (см. injection).

## Сборочный пайплайн и инъекция payload

1. `cmd_gen_app` генерирует Dockerfile, host launcher, container launcher,
   payload-каталог `.appspec/` в build context (spec_dir) и manifest
   (checksums считаются до сборки).
2. В Dockerfile injected блок (после финального `FROM`, по аналогии с
   `inject_labels`):
   - `COPY .appspec/.appspec /...` или
     `COPY .appspec /.appspec` в финальный stage -> rootfs;
   - для rootfs на `/bundle` (scratch-коллекторы) payload кладётся в
     `/bundle/.appspec` в collector stage, чтобы попал в финальный
     scratch;
   - `chmod`: permission bits сохраняются из build context; для
     `launcher-container.sh`/`runscript` выставляется 0755 на хосте до
     сборки; при необходимости — `RUN chmod` в не-scratch stage.
3. Apptainer build получает startscript/runscript:
   - `/.singularity.d/runscript` → `exec /.appspec/launcher-container.sh "$@"`;
   - `/.singularity.d/startscript` (для `instance start`) → текущий
     idle/exec-контракт; при необходимости — вызов embedded launcher.
4. `chmod +x <name>.sif` после сборки; для платформ/Apptainer без
   executable SIF документируется `apptainer run ./package.sif`.
5. Fallback для custom/special шаблонов, где инъекция `COPY` неудобна:
   post-build patch через `apptainer build --sandbox`/repack (как
   `patch_startscript_via_sandbox`) или OCI-слой; для `--no-embed`
   payload не добавляется.

## Launcher split

### `launcher-container.sh` (для runscript, внутри SIF)
- получает `"$@"` от `apptainer run`/`./package.sif`;
- выполняет `runtime.setup` (если есть), затем `runtime.entry` или
  `runtime.command`, пробрасывает exit code;
- использует только контейнерные пути/env; при необходимости —
  `XDG_RUNTIME_DIR`, writable `/tmp`/`/dev/shm` (setup);
- не пытается вызвать host `apptainer` и не обещает host-binds.

### `launcher-host.sh` (встроенный host launcher)
- текущий `run.sh.j2`/`run-cli.sh.j2`/`launcher.sh.j2` (или их
  обобщение), включая binds/devices/instance start/exec/cleanup;
- используется `appspec run ./package.sif` (CLI читает SIF, достаёт/кеширует
  launcher или исполняет его с `SIF_FILE=./package.sif`), а также
  `appspec install ./package.sif`/`appspec extract-launcher`;
- для прямого host-bind-запуска в будущем можно добавить self-extracting
  wrapper или portable-профиль, но это отдельное решение (open decision).

### Host-integration режим
- Если спек требует host-binds/devices/instance и пользователь делает
  `exec ./package.sif`, container-side launcher:
  - либо использует **portable profile** (Apptainer default mounts:
    `/dev`, `/tmp`, `$HOME`) и сообщает, какие явные binds не применены;
  - либо завершается с диагностикой и подсказкой
    `appspec run ./package.sif`/extract (в зависимости от принятого
    open decision).
- В `manifest.json` фиксируется `capabilities`/`host_requirements`, чтобы
  это поведение было проверяемым.

## CLI и репозиторий

- Определение SIF по заголовку/`file` magic или по пути `*.sif`/`appspec://`.
- `appspec run ./package.sif`:
  - читает embedded `manifest.json`/spec/launcher (fallback — старые
    labels/внешний spec);
  - для CLI-режима может исполнить container launcher через `apptainer
    run`/embedded host launcher;
  - `--dry-run` показывает извлечённый manifest/template.
- `appspec install ./package.sif`: установка по embedded spec/launcher без
  `.appspec`.
- `appspec repo add ./package.sif`: метаданные уже в labels; embedded
  payload сохраняется в blob как часть SIF; `repo show --spec` может
  отдать `/.appspec/spec.appspec` (или labels fallback).
- `appspec inspect ./package.sif` (новый/расширенный view): manifest,
  template/profile, checksums, capabilities.

## Целостность и безопасность

- Checksums проверяются двумя способами: `sha256sum -c SHA256SUMS` внутри
  SIF и сверка `manifest.files` + `org.appspec.embedded.checksums_sha256`
  (hash SHA256SUMS) при чтении payload (`run`/`install`/inspect).
  Несоответствие любого из них — ошибка `checksum mismatch` (или warning
  при `--allow-tampered` open decision).
- Payload не перезаписывает существующие пути rootfs: коллизии —
  ошибка сборки; `/.appspec` зарезервирован.
- Никаких секретов/токенов; launcher/manifest — данные из доверенной
  сборки, но при `repo pull`/`appspec://` доверие к SIF определяется
  подписью индекса/хешем blob'а, как и раньше.
- Ограничение размера: payload — только текст/скрипты/шаблон/manifest
  (плюс существующие labels), без дублирования SIF/бинарей; для больших
  шаблонов — checksums и/или сжатие (open decision).

## Совместимость

- Старые SIF: без `/.appspec`/`manifest.json`; `appspec` читает как
  раньше (labels spec + внешний launcher).
- Новые SIF: старые версии `appspec` видят прежние `org.appspec.*`
  labels; исполнение через старый `appspec run package.appspec` возможно,
  если спек совместим; `./package.sif` — новая возможность.
- `--no-embed`/`[build].embed_payload = false`: побайтово прежний SIF
  (важно для воспроизводимости/сравнения hashes).
- `sif_sha256` меняется при включённом embed — это ожидаемо, версия
  manifest/тесты фиксируют контракт.

## Тестирование

- Unit: manifest schema/checksums, генерация/сортировка `SHA256SUMS`,
  `sha256sum -c`, сверка manifest↔SHA256SUMS↔labels, injection в
  Dockerfile для scratch/full/rootfs/custom templates, `--no-embed`
  parity.
- Golden: `launcher-container.sh`/`runscript` для cli/instance; команды
  setup/entry/args/env.
- Integration (полный CI с apptainer/buildah): build fixture SIF →
  `apptainer inspect`, `apptainer run`, `exec ./package.sif` (если
  поддержано), `appspec run/install/repo add/show` без `.appspec`;
  проверка host-binds через embedded host launcher.
- Ошибки: отсутствующий/битый manifest, checksum mismatch, конфликт пути
  payload, неподдерживаемый schema.

## Риски

- **Apptainer runscript не может host-binds/instance** — главный риск;
  смягчение: явное разделение container/host launcher, portable profile,
  документированный fallback и T0-эксперимент.
- **Размер SIF** растёт на шаблон/Dockerfile/spec/launcher; контролировать
  лимитами и не дублировать в labels.
- **Хеши/воспроизводимость** меняются; `--no-embed` и фиксированный
  manifest/порядок сериализации.
- **Безопасность**: payload в SIF — код/данные; проверять checksums, не
  исполнять произвольные файлы, не доверять неподписанным SIF сильнее
  текущей модели.
- **Совместимость старых клиентов/репозиториев** — сохранять старые
  labels и read-fallback.

## Решения (ADR)

- **ADR-SIF-1:** payload хранится в rootfs (`/.appspec/`) + краткие
  метки/checksums; labels остаются fallback для старых клиентов.
- **ADR-SIF-2:** launcher делится на container-side (runscript) и
  host-side (полная оркестрация); не смешивать host `apptainer` вызовы в
  container launcher.
- **ADR-SIF-3:** embedding выполняется на этапе сборки через build
  context/Dockerfile injection; post-build sandbox patch — fallback для
  нестандартных шаблонов.
- **ADR-SIF-4:** старые SIF/CLI-контракты сохраняются; новый режим
  проверяется manifest schema=1 и может быть отключён.
