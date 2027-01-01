## ADDED Requirements

### Requirement: SIF-1 — Embedded payload и SHA256SUMS в SIF

Собранный SIF MUST содержать встроенный payload с исходным/каноническим
спеком, сгенерированными launcher'ами, шаблоном сборки SIF,
manifest.json и отдельным `SHA256SUMS` в предсказуемом пути
(`/.appspec/`). `manifest.json` MUST содержать schema, имя/версию
пакета, режим runtime, список файлов с sha256, `checksums_file` и
capabilities. `SHA256SUMS` MUST быть в формате `sha256sum` (относительные
пути от `/.appspec/`, детерминированный порядок) и покрывать все
payload-файлы, включая `manifest.json` (исключая сам `SHA256SUMS`);
hash `SHA256SUMS` MUST фиксироваться в метке
`org.appspec.embedded.checksums_sha256`. `apptainer exec ./package.sif
cat /.appspec/manifest.json` MUST возвращать валидный JSON, а
`(cd /.appspec && sha256sum -c SHA256SUMS)` — успешно проверять файлы.

#### Scenario: просмотр payload и проверка sha256 из SIF

- **GIVEN** SIF, собранный с включённым embedding
- **WHEN** выполняется
  `apptainer exec ./package.sif sh -c 'cd /.appspec && sha256sum -c SHA256SUMS'`
- **THEN** команда завершается с кодом 0 и `OK` для каждого файла
- **AND** `apptainer exec ./package.sif cat /.appspec/manifest.json` выводит
  валидный JSON schema=1 с package/version/files/checksums_file/capabilities
- **AND** `manifest.files` совпадает с `SHA256SUMS`, а метка
  `checksums_sha256` — с hash `SHA256SUMS`
- **AND** `apptainer exec ./package.sif test -f /.appspec/spec.appspec` и
  аналогичные проверки для launcher/template/Dockerfile/profile успешны

#### Scenario: метки и checksums

- **GIVEN** собранный SIF
- **WHEN** выполняется `apptainer inspect --labels ./package.sif`
- **THEN** присутствуют `org.appspec.embedded.*` метки с путями/checksums/
  `checksums_sha256`/версией payload
- **AND** checksums совпадают с файлами и `SHA256SUMS` внутри SIF

### Requirement: SIF-2 — Самоисполняемый SIF

`/.singularity.d/runscript` (и/или эквивалентный runscript SIF) MUST
запускать встроенный container-side launcher, выполняющий `runtime.setup`
(если задан) и `runtime.entry`/`runtime.command` с переданными `"$@"`.
Для пакетов, не требующих host-orchestration, `exec ./package.sif` (на
Apptainer с поддержкой executable SIF) или `apptainer run ./package.sif`
MUST запускать пакет без `appspec` и возвращать его exit code.

#### Scenario: прямой запуск CLI-пакета

- **GIVEN** пакет с `runtime.mode = "cli"`, `command = "/usr/bin/tool"` и
  аргументами `--version`
- **WHEN** выполняется `exec ./package.sif --version` (или
  `apptainer run ./package.sif --version`)
- **THEN** запускается `/usr/bin/tool --version` внутри SIF
- **AND** exit code приложения возвращается вызывающему

#### Scenario: setup и аргументы

- **GIVEN** пакет с непустым `runtime.setup` и переданными `"$@"`
- **WHEN** выполняется `./package.sif arg1 arg2`
- **THEN** setup выполняется до entry/command
- **AND** `arg1 arg2` доступны приложению как `$1 $2`

### Requirement: SIF-3 — Host-orchestration и встроенный host launcher

Полный host-side launcher (binds, devices, instance lifecycle,
cleanup/stop) MUST сохраняться и встраиваться в SIF. `appspec run
./package.sif` (или `appspec extract-launcher ./package.sif`) MUST
использовать embedded spec/launcher без отдельного `package.appspec`.
Прямой `exec ./package.sif` для спеков с явными host-binds/devices/
instance MUST либо работать через документированный portable-профиль с
эквивалентным поведением, либо выдавать понятную диагностику с указанием
host-команды; молчаливая потеря binds/device MUST NOT происходить.

#### Scenario: запуск GUI-пакета с devices

- **GIVEN** спек с `[devices] x11/audio/video = true` и
  `runtime.mode = "instance"`
- **WHEN** выполняется `appspec run ./package.sif` без `.appspec`
- **THEN** используется встроенный host launcher с теми же bind/env/setup
  и instance-семантикой, что и раньше
- **AND** `.appspec` рядом с SIF отсутствует

#### Scenario: direct-run при host-binds

- **GIVEN** тот же SIF
- **WHEN** выполняется `exec ./package.sif`
- **THEN** либо применяется документированный portable-режим, либо
  выводится ошибка/предупреждение с перечнем неприменённых host-binds и
  командой запуска через host launcher
- **AND** no silent degradation

### Requirement: SIF-4 — Автономные метаданные и репозиторий

`appspec repo add`, `repo show`, `run`, `install` MUST читать spec,
manifest, template и launcher из встроенного payload SIF без внешнего
`package.appspec`. Старые SIF без payload MUST продолжать работать через
существующие labels/fallback.

#### Scenario: repo add/show из SIF

- **GIVEN** `package.sif` с embedded payload
- **WHEN** выполняются `appspec repo add package.sif` и
  `appspec repo show pkg:ver --spec`
- **THEN** пакет добавлен с прежними метаданными
- **AND** `--spec` возвращает спек из SIF (embedded spec или labels fallback)

#### Scenario: старый SIF

- **GIVEN** SIF, собранный до появления embedded payload
- **WHEN** выполняются `appspec repo add`/`run`/`install`
- **THEN** команды работают как раньше без ошибок schema

### Requirement: SIF-5 — Embedded шаблон и профиль сборки

В SIF MUST сохраняться шаблон/профиль, которым он собран (исходный
Jinja-шаблон, id/параметры профиля, rendered Dockerfile и version),
доступный офлайн и переживающий `repo add/push/pull`/OCI export.
`appspec inspect` (или расширенный inspect-вывод) MUST показывать
template/profile/checksums.

#### Scenario: офлайн-инспекция шаблона

- **GIVEN** собранный SIF
- **WHEN** выполняется `apptainer exec ./package.sif cat /.appspec/profile.json`
  или `appspec inspect ./package.sif`
- **THEN** видны template id, профиль/параметры, версия appspec и
  checksums, совпадающие с manifest

### Requirement: SIF-6 — Совместимость сборки и отключаемость

Embedding MUST поддерживаться всеми встроенными шаблонами (включая
`scratch`/`full`/rootfs-, а также custom `template_file`/`template_dir`)
через единый injection-механизм или fallback. Опция `--no-embed` /
`[build].embed_payload = false` MUST давать прежний SIF без payload
(побайтово/по parity-тестам). Старые `.appspec`, внешние launcher'ы и
`appspec run package.appspec` MUST продолжать работать.

#### Scenario: scratch и custom шаблоны

- **GIVEN** спеки с `template = "scratch"`, `template = "full"` и custom
  `template_file`
- **WHEN** выполняется `appspec build`
- **THEN** payload присутствует в SIF и читается через `apptainer exec`
- **AND** `--no-embed` собирает SIF без `/.appspec`/embedded-меток

### Requirement: SIF-7 — Безопасность, целостность и диагностика

Payload MUST проверяться по `SHA256SUMS`, manifest (`files`) и метке
`org.appspec.embedded.checksums_sha256`; повреждённый/неизвестный
manifest/SHA256SUMS MUST давать ошибку с понятным сообщением. Payload
MUST NOT перезаписывать
пользовательские файлы rootfs (коллизия — ошибка сборки), содержать
секреты или исполнять произвольные файлы вне контракта launcher.
`cargo test`, clippy и fmt MUST быть зелёными.

#### Scenario: повреждённый payload

- **GIVEN** SIF, у которого checksum `spec.appspec` не совпадает с
  `SHA256SUMS`/manifest
- **WHEN** выполняется `appspec run ./package.sif`, `appspec inspect` или
  `sha256sum -c SHA256SUMS` внутри SIF
- **THEN** проверка завершается ошибкой `checksum mismatch` с
  путём/файлом
- **AND** пакет не запускается

#### Scenario: расхождение manifest и SHA256SUMS

- **GIVEN** `manifest.json` или `SHA256SUMS` изменён так, что его sha256
  не совпадает с записью в `SHA256SUMS`/метке `checksums_sha256`
- **WHEN** выполняется `appspec inspect ./package.sif` или проверка payload
- **THEN** команда завершается ошибкой о несовпадении checksum
- **AND** сообщение указывает, что именно повреждено

#### Scenario: коллизия пути payload

- **GIVEN** пользовательский rootfs, уже содержащий `/.appspec/manifest.json`
- **WHEN** выполняется сборка с embedding
- **THEN** сборка завершается ошибкой о зарезервированном пути
- **AND** существующий файл не перезаписывается молча
