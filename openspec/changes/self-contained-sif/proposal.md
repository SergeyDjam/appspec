# Самодостаточный и самоисполняемый SIF (embedded launcher + spec + template)

> **Статус:** запланировано, код ещё не менялся.
> Старый сценарий `appspec run package.appspec` и внешний launcher
> сохраняются; новый режим — opt-in/поэтапный.

## Why

Сейчас пакет для запуска состоит из нескольких раздельных сущностей:

- `package.sif` — rootfs + метки `org.appspec.*` (включая base64 спека);
- сгенерированный `run.<name>.sh` (host-side launcher) — лежит отдельно
  рядом со спеком или в кеше `appspec run`;
- `run-cli.sh`/`launcher.sh` — отдельные хостовые скрипты, знающие про
  `binds`, устройства, `instance start/exec`, setup/entry и cleanup;
- `package.appspec` — исходный спек, нужный для `appspec run package.appspec`;
- шаблон/Dockerfile сборки SIF нигде в пакете не сохраняется (только
  производные метки).

Из-за этого:

- SIF не является полностью автономным: для запуска нужен либо
  `appspec` с `.appspec`-спеком, либо отдельный сгенерированный launcher;
- нельзя просто передать/запустить `package.sif` там, где есть только
  `apptainer`/исполняемый SIF: `exec ./package.sif` не является штатным
  способом запуска;
- по SIF нельзя восстановить, каким шаблоном/профилем и с какими
  параметрами он собран, кроме чтения base64-спека из метки;
- метаданные, launcher и шаблон сборки не проверяются как единый
  целостный комплект.

Цель — сделать SIF самодостаточным пакетом: внутри SIF лежат
сгенерированный launcher, спек и шаблон/описание сборки; SIF можно
запустить напрямую (`exec ./package.sif` / `apptainer run ./package.sif`)
без `appspec run package.appspec`, а метаданные и шаблон доступны офлайн
из самого SIF.

## Goals

1. **Embedded payload в SIF:** при сборке в rootfs SIF (и в метках для
   совместимости) добавляются:
   - `spec.appspec` — исходный/канонический спек;
   - `launcher` — сгенерированный launcher (host-side и/или
     container-side, см. design);
   - `template` — шаблон сборки SIF (Jinja-шаблон/профиль + rendered
     Dockerfile и метаданные сборки);
   - `manifest.json` — версия формата, имя/версия пакета, режим runtime,
     checksums, список файлов, требуемые host-возможности;
   - `SHA256SUMS` — отдельный файл контрольных сумм sha256 в формате
     `sha256sum` для всех payload-файлов (spec, launchers, template,
     Dockerfile, profile, manifest), пригодный для офлайн-проверки
     `cd /.appspec && sha256sum -c SHA256SUMS`; hash самого файла
     фиксируется в метке `org.appspec.embedded.checksums_sha256`.
2. **Self-executable SIF:** `/.singularity.d/runscript` (и/или
   `/.singularity.d/actions/*` по возможностям Apptainer) запускает
   встроенный launcher; для подходящих пакетов достаточно
   `exec ./package.sif` (при поддержке executable SIF в Apptainer) или
   `apptainer run ./package.sif`.
3. **Полная автономность метаданных:** `appspec repo add/show`, `run`,
   `install`, `inspect` умеют читать спек, launcher и шаблон из
   SIF-файла без отдельного `package.appspec`.
4. **Совместимость:** старые SIF без embedded payload читаются как
   раньше; старые `.appspec`/внешние launcher-ы продолжают работать;
   `appspec run package.appspec` не удаляется.
5. **Целостность и воспроизводимость:** manifest/checksums проверяются;
   embedded template позволяет понять/воспроизвести сборку и
   инспектировать пакет офлайн; размер SIF увеличивается контролируемо
   (только метаданные/скрипты/шаблон, не дублирование rootfs).

## Non-goals

- Замена Apptainer/SIF формата или создание не-SIF контейнера.
- Автоматическое выполнение произвольного кода из SIF-лейблов без
  явного контракта launcher/manifest.
- Встраивание в SIF второго Apptainer/kubo/интерпретатора для вложенного
  запуска (если это не понадобится отдельным решением для host-orchestration).
- Полная замена `appspec run`/`appspec install` для сценариев со сложным
  host-orchestration (binds/devices/instance), если Apptainer runscript
  не может выполнить их изнутри контейнера.
- Хранение секретов, токенов или пользовательских данных в SIF.

## What changes

- **Payload layout внутри SIF** (например, `/.appspec/`):
  - `spec.appspec`, `manifest.json`, `SHA256SUMS`, `launcher.sh` (host),
    `launcher-container.sh` (in-container), `template.j2`/`Dockerfile`
    (SIF build template + rendered Dockerfile), `profile.json`.
- **Генерация launch-артефактов:** разделение/адаптация текущего
  `run.sh.j2`/`run-cli.sh.j2`/`launcher.sh.j2` на container-side
  runscript и host-side launcher; host launcher также встраивается в SIF
  для извлечения/использования `appspec`.
- **Сборочный пайплайн:** staged payload добавляется в Dockerfile/context
  (injection `COPY`/manifest) для всех шаблонов, включая `scratch`,
  `full`, `full-rootfs`, custom/special; fallback — post-build patch
  через sandbox/OCI слой; метки `org.appspec.embedded.*` с checksums и
  путями.
- **Self-execute:** `/.singularity.d/runscript` вызывает embedded
  container-launcher; `appspec build` выставляет SIF исполняемым
  (`chmod +x`), документирует `exec ./package.sif` / `apptainer run`.
- **CLI/repo:** `appspec run ./package.sif`, `appspec install ./package.sif`,
  `repo add/show` определяют SIF и используют embedded spec/launcher;
  `appspec run package.appspec` по-прежнему работает.
- **Проверки/инспекция:** `appspec inspect ./package.sif` (или
  существующий `repo inspect`/`inspect labels`) показывает embedded
  manifest/template/spec; проверка checksums и версии формата.
- **Документация и тесты:** docs/spec.md, docs/engines.md, docs/repo.md,
  README/README_ru, CHANGELOG, migration notes и parity/integration тесты.

## Requirements (observable)

- **SIF-1:** Собранный SIF содержит payload-файлы (spec, launcher,
  template/Dockerfile, manifest) и `SHA256SUMS` в предсказуемом пути
  (`/.appspec/...`), а также соответствующие метки/checksums;
  `apptainer exec ./package.sif cat /.appspec/manifest.json` читает
  валидный JSON, а `(cd /.appspec && sha256sum -c SHA256SUMS)` проходит
  успешно.
- **SIF-2:** Для пакета без host-orchestration `exec ./package.sif` (где
  Apptainer поддерживает executable SIF) или `apptainer run ./package.sif`
  запускает entry/command с аргументами `"$@"`, выполняет setup/env и
  возвращает корректный exit code.
- **SIF-3:** Для пакетов с host-binds/devices/instance встроенный
  генерируемый launcher сохраняет полную семантику; `appspec run
  ./package.sif`/`appspec extract-launcher ./package.sif` работают без
  `.appspec`; прямое исполнение либо поддерживает эквивалентный режим
  (через Apptainer default mounts/portable profile), либо явно сообщает о
  необходимости host launcher и даёт команду.
- **SIF-4:** `appspec repo add/show/run/install` читают спек и метаданные
  из embedded payload без внешнего `package.appspec`; старые SIF без
  payload работают как раньше.
- **SIF-5:** Embedded template (шаблон/профиль + rendered Dockerfile)
  соответствует сборке (id/version/checksum), переживает `repo add`/
  `push`/`pull`/`OCI` и доступен офлайн.
- **SIF-6:** Все встроенные шаблоны (включая `scratch`, `full`, custom
  `template_file`/`template_dir`) поддерживают payload injection;
  `--no-embed`/`[build].embed_payload = false` возвращает побайтово
  прежний SIF.
- **SIF-7:** Целостность: `manifest.json`, `SHA256SUMS` и метка
  `checksums_sha256` согласованы с файлами, `sha256sum -c`/`appspec
  inspect` валидируют payload, payload не перезаписывает пользовательские
  файлы внутри rootfs, ошибки содержательны; `cargo test`, clippy, fmt
  зелёные.

## Acceptance criteria

- AC-1: `appspec build package.appspec` создаёт `package.sif` с
  `/.appspec/{spec.appspec,launchers,manifest.json,SHA256SUMS,template...}`
  и метками; `apptainer inspect` подтверждает размер/checksum, а
  `sha256sum -c SHA256SUMS` внутри SIF проходит.
- AC-2: `exec ./package.sif` (executable SIF) или `apptainer run
  ./package.sif` запускает CLI-пакет и передаёт аргументы/exit code без
  `appspec`.
- AC-3: `appspec run package.sif`, `repo add package.sif`,
  `repo show package:ver --spec`, `install package.sif` работают без
  `package.appspec`.
- AC-4: Сценарии с `[devices]`/binds/instance: `appspec run package.sif`
  (embedded host launcher) сохраняет поведение; прямой запуск даёт
  понятное сообщение/portable режим согласно design.
- AC-5: Старые SIF и старые `.appspec`/`--no-embed` дают прежний
  результат; parity/golden-тесты проходят.
- AC-6: Документация описывает layout, self-execute, ограничения
  runscript в контейнере и как извлечь/запустить host launcher.

## Open decisions

1. **Host-orchestration в прямом `./package.sif`.** Apptainer runscript
   исполняется внутри контейнера и не может сам примонтировать
   произвольные host-bind'ы/запустить instance; варианты:
   - container-side launcher (portable: setup/entry/command + default
     mounts) + embedded host launcher для `appspec run ./package.sif`;
   - self-extracting host wrapper (но ломает чистый SIF-формат);
   - опциональный вложенный runtime/appspec;
   - ограничить direct mode CLI/без-bind'ов с явной диагностикой.
2. Путь payload: `/.appspec/` vs `/usr/share/appspec/` vs `/etc/appspec/`;
   учитывать scratch-rootfs и права.
3. Что именно хранить как «шаблон этого SIF»: исходный Jinja `.j2`,
   профиль/параметры и/или rendered Dockerfile (рекомендуется все три с
   checksums).
4. Включать embedding по умолчанию (`[build].embed_payload = true`) или
   opt-in; нужен ли `--no-embed`/`--embed` и как это влияет на `sif_sha256`.
5. Формат `manifest.json` (`schema=1`), `SHA256SUMS` (включать ли
   сам manifest, сортировка/относительные пути), обязательные поля и
   политика проверки при `repo add`/`run`/`install`.
6. Обработка `runtime.mode = "instance"`/`persist`/`stop` при прямом
   запуске (one-shot exec vs instance start).
7. Ограничение размера/дублирования: хранить template один раз в файле
   + короткие ссылки/checksums в метках, не дублировать большие base64
   в labels.
