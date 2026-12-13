## ADDED Requirements

### Requirement: RS-1 — Локальный источник

Движок MUST читать `index.json`, `packages/<name>/<ver_key>/meta.json`, иконку,
`spec.appspec` и `manifest.json` из каталога, переданного через `--root` или
`[source].root`.

#### Scenario: полный локальный репозиторий

- **GIVEN** репозиторий с `index.json` и `packages/foo/1.0-1/meta.json`
- **WHEN** выполняется `appspec site build --root repo`
- **THEN** движок строит модель пакета `foo`
- **AND** не записывает ни одного файла в `repo`

#### Scenario: отсутствует meta.json

- **GIVEN** версия есть в индексе, но `meta.json` отсутствует
- **WHEN** выполняется сборка
- **THEN** страница строится из `index.json`
- **AND** отчёт содержит предупреждение `meta_missing`

### Requirement: RS-2 — HTTP-источник

Движок MUST читать те же данные по HTTP из `--from`/`[source].url` с таймаутами
и MUST сообщать понятную ошибку при недоступности источника.

#### Scenario: удалённый индекс

- **GIVEN** HTTP-сервер, отдающий `/index.json` и `/packages/...`
- **WHEN** выполняется `appspec site build --from http://127.0.0.1:PORT`
- **THEN** выход совпадает со сборкой из того же репозитория локально

### Requirement: RS-3 — Fail-closed проверка подписи

При заданном `--trusted-key` движок MUST проверять подпись `index.json` и MUST
завершаться с кодом 1 при несоответствии, не изменяя выходной каталог.

#### Scenario: неверная подпись

- **GIVEN** индекс с подписью, не соответствующей ключу
- **WHEN** выполняется `appspec site build --from URL --trusted-key pub.txt`
- **THEN** код возврата 1
- **AND** `--out` не содержит новых файлов

#### Scenario: неподписанный индекс без allow-unsigned

- **GIVEN** индекс без подписи и задан `--trusted-key`
- **WHEN** выполняется сборка
- **THEN** сборка отклонена
- **AND** `--allow-unsigned` — единственный способ обойти проверку

### Requirement: RS-4 — Выбор latest

Latest-версия MUST выбираться по `(version, release, epoch)` компаратором
`ver_key`, а не порядком ключей в JSON.

#### Scenario: числовая версия

- **GIVEN** версии `1.9-1` и `1.10-1`
- **WHEN** выполняется сборка
- **THEN** `1.10-1` помечена как latest

#### Scenario: release и epoch

- **GIVEN** `1.0-1` (epoch 0) и `1.0-2` (epoch 1)
- **WHEN** выполняется сборка
- **THEN** latest — `1.0-2` (epoch важнее release)

### Requirement: RS-5 — Неполные данные

Пакет без `meta.json` SHOULD получить страницу из индекса с warning; при
`--strict` это MUST быть ошибкой.

#### Scenario: strict режим

- **GIVEN** пакет без `meta.json` и флаг `--strict`
- **WHEN** выполняется сборка
- **THEN** код возврата 1 и сообщение содержит имя пакета

### Requirement: RS-6 — Режим index-only

Для источника без per-package meta движок MUST поддерживать `--index-only`.

#### Scenario: IPFS-источник

- **GIVEN** источник, где доступен только `index.json`
- **WHEN** выполняется `appspec site build --index-only`
- **THEN** страницы генерируются без длинного описания
- **AND** отчёт содержит `meta_missing` для каждого пакета

### Requirement: RS-7 — Неизменяемость фактов

Значения `version`, `release`, `epoch`, `arch`, `kind`, хешей, размеров,
`built_at` и `ipfs_cid` MUST приходить только из репозитория.

#### Scenario: попытка подменить версию в каталоге

- **GIVEN** `catalog/foo/catalog.toml` содержит `version = "9.9"`
- **WHEN** выполняется сборка
- **THEN** сборка завершается ошибкой валидации
- **AND** на странице остаётся версия из индекса

### Requirement: RS-8 — IPNS-источник

Движок MUST принимать `ipns://<name>` (и bare IPNS name) и разрешать его через
настраиваемый HTTP-gateway: `https://<gateway>/ipns/<name>/…`. Gateway MUST
задаваться в `[source].ipns_gateway`/`--ipns-gateway`; при сборке допускается
`--index-only`, если per-package meta недоступны.

#### Scenario: сборка из IPNS через gateway

- **GIVEN** `--source ipns://k51… --ipns-gateway https://ipfs.io`
- **WHEN** выполняется `appspec site build --index-only`
- **THEN** движок читает `https://ipfs.io/ipns/k51…/index.json`
- **AND** отчёт содержит `meta_missing` для пакетов без meta

#### Scenario: невалидный IPNS без gateway по умолчанию

- **GIVEN** пустой `[source].ipns` и `kind = "ipns"`
- **WHEN** выполняется сборка
- **THEN** код возврата 1 и сообщение о необходимости источника IPNS

#### Scenario: IPNS указывает на файл index.json

- **GIVEN** IPNS-значение — raw-CID файла `index.json`, а не каталога
- **WHEN** `<base>/index.json` отвечает 404
- **THEN** движок запрашивает `<base>` без дочернего пути
- **AND** сборка завершается успешно
