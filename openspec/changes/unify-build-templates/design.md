# Design — unified build templates

## Архитектура

```
[build].template / source.type
          │
          ▼
resolve_template_name() ── alias normalisation
          │
          ├─ explicit template_file ──────────────► render file (как раньше)
          ├─ custom search dirs (<name>.j2) ──────► render file (как раньше)
          └─ TemplateRegistry::profile(name) ─────► templates/Dockerfile.j2
                                                        │
                                                        ▼
                                             Dockerfile.<pkg>.j2 output
```

### Оси (ортогональные измерения)

| Ось | Значения | Примеры профилей |
|---|---|---|
| `source` | `none`, `deb`, `rpm`, `tar`, `binary`, `appimage`, `repo` | `deb`, `tar`, `alpine-slim`, `electron` |
| `pkg_manager` | `debian_apt`, `alpine_apk`, `rpm_auto` | `deb`, `alpine`, `rpm` |
| `collector` | `magicpak`, `ldd`, `apk_root`, `copy`, `full_rootfs`, `electron_slim` | `deb`/`alpine-slim` → magicpak; `deb-ldd`/`qt-static`/`appimage*` → ldd; `alpine` → apk_root; `static`/`scratch` → copy; `full*` → full_rootfs; `electron` → electron_slim |
| `final_stage` | `scratch_rootfs` (`/bundle`), `full_rootfs`, `runtime_base` | `scratch`/`static`/`ldd`/`magicpak`; `full*`; `electron` |
| `extras` | `ca_certs`, `busybox` (`none`/`symlinks`/`copy`), `startscript`, `sysusers`, `includes`, `magicpak_timeout`, `target_args`, `ldd_paths`, ... | `scratch` без busybox/startscript; `static` с busybox/startscript; `deb-ldd` с sysusers |

### `TemplateProfile` (Rust)

Ориентировочная модель в `src/template_profiles.rs`:

```rust
pub struct TemplateProfile {
    pub id: &'static str,
    pub aliases: &'static [&'static str],
    pub source: SourceStrategy,
    pub pkg_manager: PackageManager,
    pub collector: Collector,
    pub final_stage: FinalStage,
    pub extras: TemplateExtras,
}
```

- `TemplateRegistry` — статический массив/`OnceLock<HashMap>` профилей и
  функция `resolve(name) -> Option<&TemplateProfile>`.
- Профили не содержат shell-кода: только декларативные параметры
  (списки пакетов, пути ldd, режим busybox, флаги). Jinja-макросы в
  `templates/Dockerfile.j2` отвечают за генерацию shell-команд.
- Алиасы нормализуются до поиска: `tgz`/`targz` → `tar`, `ldd` →
  `deb-ldd`, `qt` → `qt-static`, `appimage-slim` → `appimage-light`,
  `electron-deb` → `electron`. Текущее поведение по умолчанию
  (`template` не задан → `source.type` → `generic`) сохраняется.

### Единый Jinja-шаблон

`templates/Dockerfile.j2` состоит из макросов:

1. `stage_builder_source()` — скачивание/распаковка источника по
   `profile.source` и установка `build.tools` + `build.apt.extra` в
   зависимости от `pkg_manager` (Debian apt, Alpine apk, RPM
   dnf/urpmi/apt-get).
2. `stage_collector()` — выбор одной из стратегий:
   - `magicpak`: установка magicpak, Xvfb/coreutils, сбор include-списка,
     dynamic-проход с fallback, busybox, startscript;
   - `ldd`: `bundle-copy.sh`, список ELF-таргетов (binary + Qt/GStreamer/
     GTK/GIO и т.п. из `profile.ldd_paths`), `ldd`-проход, патч ELF
     interpreter, системные файлы, fallback-поиск бинарника;
   - `apk_root`: `apk --root /bundle`, чистка apk-tools, passwd/group/CA/
     includes, busybox, startscript;
   - `copy`: минимальный rootfs (CA, binary, includes, опционально
     busybox/startscript) — `static`/`scratch`;
   - `full_rootfs`: только builder + startscript, финал копирует `/`;
   - `electron_slim`: staging приложения + runtime слой Debian.
3. `extras_*()` — общие блоки, которые сейчас копируются:
   `ca_certificates()`, `busybox_install(mode)`, `startscript()`,
   `copy_includes()`, `sysusers()`.
4. `stage_final()` — `scratch`/`full`/`base runtime` + общие
   `ENV`/`WORKDIR`/`CMD` + `build.scratch.env`.

`render_dockerfile` передаёт в контекст:
- прежние поля (`pkg`, `build`, `runtime`, `source_url`, `binary`, `cmd`,
  `workdir`, `magicpak_version`, `busybox_url`, `collect_timeout`);
- `profile` (id, оси и параметры) и/или удобные булевы флаги.

## Обратная совместимость и приоритет

1. `build.template_file` (абсолютный или относительный) — как раньше;
2. поиск в `template_dir`, `APPSPEC_TEMPLATE_PATH`, XDG-каталогах,
   `spec_dir/templates`, `spec_dir` по вариантам `<name>.j2`,
   `Dockerfile.<name>.j2`;
3. если файл не найден — `TemplateRegistry::profile(name)` →
   `templates/Dockerfile.j2`;
4. неизвестное имя → ошибка со списком известных вариантов (как сейчас).

Существующие пользовательские `Dockerfile.deb.j2`/`Dockerfile.alpine.j2`
в `template_dir` продолжают перекрывать встроенные профили. Встроенные
файлы после миграции удаляются; специальные app-specific шаблоны
(`android-x11`, `freecad`, `openttd`, `vibeprint`, `appspec`) остаются
файлами в `templates/` и находятся через обычный поиск (для
`template_dir = "../templates"` / `template_file`).

## Стратегия миграции

1. **Baseline:** зафиксировать рендер всех 17 встроенных вариантов на
   репрезентативных синтетических спеках (source/apt/extra/includes/
   target_args/startscript/busybox/scratch.env). Нормализовать сравнение:
   игнорировать комментарии и пустые строки, сравнивать команды и
   структуру стадий.
2. **Профили + единый шаблон:** реализовать реестр и макросы; переключать
   `render_dockerfile` на профиль, не удаляя старые файлы до зелёных
   тестов.
3. **Паритет по семействам:** сначала простые (`static`, `scratch`,
   `full`, `full-xz`, `apt`, `generic`, `tar`, `deb`, `rpm`), затем
   `alpine-slim`, `alpine`, `electron`, затем `deb-ldd`, `rpm-ldd`,
   `qt-static`, `appimage`, `appimage-light`.
4. **Удаление дублей:** удалить 17 встроенных `.j2` из `templates/`,
   оставить `Dockerfile.j2` и special-шаблоны; обновить `templates.rs`
   (`include_str!`) и документацию.
5. **Опционально:** оценить перевод special-шаблонов на профили/макросы
   без потери их специфики.

## Риски и меры

- **Регрессии поведения.** Golden/parity-тесты для каждого профиля + diff
  нормализованного вывода в CI; любые отличия фиксируются в
  `migration`-таблице.
- **Сложность Jinja.** Логика профилей остаётся в Rust; Jinja получает
  уже подготовленные флаги/списки; макросы небольшие и тестируются через
  `appspec gen`/snapshot-тесты.
- **Пользовательские override-шаблоны.** Порядок поиска сохраняется;
  тест с `template_dir` для `deb`/`alpine` обязателен.
- **File-шаблоны special.** Не входят в первый рефакторинг; их поиск и
  поведение не меняются.

## Решения (ADR)

- **ADR-TPL-1:** единый встроенный шаблон + Rust-профили вместо
  копирования `.j2` на вариант; альтернатива (Jinja `{% include %}`
  фрагменты) отклонена, т.к. оставляет множество файлов и требует
  синхронизации контекста.
- **ADR-TPL-2:** пользовательский поиск шаблонов остаётся выше встроенных
  профилей; backwards compatibility важнее сокращения кода.
- **ADR-TPL-3:** профили описывают оси декларативно в Rust, а не
  набором `if` в `.appspec`; `.appspec` не меняется.
- **ADR-TPL-4:** специальные app-specific шаблоны не форсируются в
  единый шаблон на первой итерации; допускается отдельная фаза.
