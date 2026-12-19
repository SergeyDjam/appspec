## ADDED Requirements

### Requirement: IC-1 — Fallback-иконки theSVG (opt-in)

Движок MUST выбирать иконку в порядке: иконка репозитория `icon.*` →
встроенная иконка известного проекта (`assets/package-icons/`) → theSVG
(`https://thesvg.org`, репозиторий `glincker/thesvg`) → детерминированная
монограмма. Провайдер theSVG MUST включаться флагом `--thesvg` или
`[icons].thesvg = true` и MUST NOT включаться по умолчанию (локальные сборки
не ходят в сеть); встроенные иконки работают без сети.

#### Scenario: пакет без иконки

- **GIVEN** сборка с `--thesvg` и пакет `vscodium` без `icon.*`
- **WHEN** выполняется сборка
- **THEN** используется `public/icons/vscodium/default.svg` из theSVG
- **AND** в выходе есть `assets/icons/vscodium.svg`

#### Scenario: иконка репозитория приоритетнее

- **GIVEN** у пакета есть `icon.svg` в репозитории и включён `--thesvg`
- **WHEN** выполняется сборка
- **THEN** используется иконка репозитория
- **AND** theSVG для этого пакета не запрашивается

#### Scenario: встроенная иконка без сети

- **GIVEN** пакет `ghidra` без `icon.*` и сборка без `--thesvg`
- **WHEN** выполняется сборка
- **THEN** используется встроенная `assets/package-icons/ghidra.png`
- **AND** в `assets/icons/ATTRIBUTION.txt` есть источник и лицензия

### Requirement: IC-2 — Маппинг имён

Провайдер MUST разрешать имя пакета по манифесту theSVG: точный `slug`,
`aliases`, затем нормализация (нижний регистр, `_` → `-`, отбрасывание
суффиксов `-desktop`, `-cli`, `-dev`, `-minimal`, `-carrier`, `-libvirt` и
др.) и явные алиасы (`docker-compose` → `docker`, `kubectl` → `kubernetes`,
`vlc-minimal` → `vlc-media-player`). Если иконка не найдена, движок MUST
сгенерировать детерминированную монограмму `<name>.svg` (первая буква,
фиксированный цвет), а не пустой placeholder.

#### Scenario: алиасы

- **GIVEN** пакеты `docker-compose`, `kubectl`, `opencode-desktop`, `vlc-minimal`
- **WHEN** выполняется сборка с `--thesvg`
- **THEN** используются иконки `docker`, `kubernetes`, `opencode`, `vlc-media-player`

#### Scenario: неизвестный пакет

- **GIVEN** пакет, которого нет ни в репозитории, ни в built-in, ни в theSVG
- **WHEN** выполняется сборка
- **THEN** создаётся `assets/icons/<name>.svg` — монограмма с первой буквой
- **AND** сборка не падает

### Requirement: IC-3 — Валидация и локальность

Загруженный файл MUST быть SVG (есть `<svg>`/`</svg>`), MUST NOT содержать
`<script`, MUST быть не больше 256 KiB. В выходе иконки MUST быть локальными
(`assets/icons/`), без внешних CDN-ссылок в HTML.

#### Scenario: вредоносный SVG

- **GIVEN** по URL пришёл `<svg><script>…</script></svg>`
- **WHEN** выполняется сборка
- **THEN** файл отклоняется
- **AND** используется монограмма пакета

### Requirement: IC-4 — Кэш и детерминизм

Манифест и иконки MUST кэшироваться по `ref` (`[icons].ref`, по умолчанию
закреплённый тег) в `[icons].cache`/`$XDG_CACHE_HOME/appspec-site`. Повторная
сборка MUST использовать кэш и MUST работать без сети; `--check` MUST
проходить при неизменном кэше.

#### Scenario: повторная сборка без сети

- **GIVEN** первая сборка с `--thesvg` прогрела кэш
- **WHEN** сеть недоступна и выполняется повторная сборка
- **THEN** иконки берутся из кэша
- **AND** выход совпадает с первой сборкой

### Requirement: IC-5 — Атрибуция

Если использована хотя бы одна иконка theSVG или встроенная иконка, выход
MUST содержать `assets/icons/ATTRIBUTION.txt` со ссылками на источники и
лицензиями (для theSVG — `ref` и указание, что бренд-логотипы принадлежат
их владельцам; код theSVG — MIT).

#### Scenario: файл атрибуции

- **GIVEN** сборка с `--thesvg`, где найдена хотя бы одна иконка
- **WHEN** проверяется выход
- **THEN** существует `assets/icons/ATTRIBUTION.txt`
- **AND** в нём есть `https://thesvg.org` и `thesvg@4.1.2` (ref)
