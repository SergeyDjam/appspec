# Справочник инструментов

49 инструментов. Аннотации: `readOnlyHint` — безопасное чтение;
`destructiveHint` — изменяет состояние и требует `enable_write + confirm`.
`dry_run=true` — план без записи.

Все аргументы — JSON Schema (`tools/list`). Ошибки: `isError=true` и JSON с
полями `error` (код) и `reason`/`details`.

## Диагностика

| Инструмент | Аргументы | Что возвращает |
|---|---|---|
| `appspec_health` | — | `status` (`ok`/`degraded`), версия MCP/appspec, engine, apptainer, repo-профиль, флаги write/agent/skills, `ollama.status` |
| `appspec_config_check` | — | санитизированный конфиг без секретов |

## Спеки

| Инструмент | Аргументы | Гейт |
|---|---|---|
| `spec_list` | `root?`, `pattern?`, `limit?` | read |
| `spec_get` | `path` | read |
| `spec_parse` | `path?` \| `text?` | read |
| `spec_validate` | `path?` \| `text?` | read |
| `spec_render` | `path`, `dry_run?`, `confirm?` | write при `dry_run=false` |

`spec_validate` возвращает `{valid,kind,errors[],warnings[]}`; при ошибках —
`isError=true`, код `APPSPEC_BAD_REQUEST`. Поддерживаются проверки `[package]`,
`[bundle]`, `base_digest`, `[dependencies]`, компонентов и extensions.
При `[appspec].backend = "lib"` `[package]`-спеки парсятся/валидируются
библиотекой `appspec` (точный parity с `load_spec`); bundle-спеки — прежним
парсером. Поле `backend` в ответе показывает `lib` или `cli`.

`spec_render(dry_run=true)` копирует спек во временный каталог, запускает
`appspec gen` и возвращает diff-содержимое; исходный каталог не меняется.

## Сборка, бандлы, запуск, кэш

| Инструмент | Аргументы | Гейт |
|---|---|---|
| `build_plan` | `path` | read |
| `build_run` | `spec`, `force?`, `confirm?`, `background?` | write |
| `build_clean` | `spec`, `purge?`, `confirm?` | destructive |
| `bundle_inspect` | `path` | read |
| `bundle_plan` | `spec`, `locked?` | read |
| `bundle_build` | `spec`, `output?`, `locked?`, `confirm?`, `background?` | write |
| `run_plan` | `target`, `from?`, `profile?` | read |
| `run_start` | `target`, `from?`, `profile?`, `confirm?` | write |
| `run_stop` | `spec`, `confirm?` | destructive |
| `ps_list` | `processes?` | read |
| `cache_list` | `kind?`, `sort?`, `paths?` | read |
| `cache_clean` | `kind?`, `older_than?`, `name?`, `min_size?`, `dry_run?`, `force?`, `confirm?` | destructive (кроме dry_run) |
| `install_plan` | `spec`, `scope?`, `no_desktop?` | read |
| `install_apply` | `spec`, `scope?`, `no_desktop?`, `confirm?` | write |
| `uninstall` | `spec`, `scope?`, `confirm?` | destructive |
| `job_status` | `job_id` | read |

`build_plan` показывает engine, target SIF/launcher, mtime и
`needs_rebuild`. `run_plan` для имени пакета вызывает `appspec run --dry-run`,
для локального спека — `build_plan`.

## Репозиторий

| Инструмент | Аргументы | Гейт |
|---|---|---|
| `repo_ls` | `profile?`, `from?`, `limit?` | read |
| `repo_show` | `name`, `profile?`, `from?` | read |
| `repo_search` | `query`, `profile?`, `from?`, `limit?` | read |
| `repo_check` | `root?`, `deep?` | read |
| `repo_verify` | `pubkey?`, `root?` | read |
| `repo_index_info` | `profile?`, `from?`, `limit?` | read |
| `repo_add` | `path`, `version?`, `release?`, `pin_ipfs?`, `dry_run?`, `confirm?` | write (кроме dry_run) |
| `repo_sign` | `root?`, `confirm?` | write |
| `repo_pull` | `name`, `from?`, `profile?`, `root?`, `confirm?` | write |
| `repo_publish` | `root?`, `ipns?`, `pin_all?`, `confirm?` | write |
| `repo_gc` | `root?`, `dry_run?`, `confirm?` | destructive (кроме dry_run) |
| `repo_pin` | `root?`, `dry_run?`, `dht?`, `jobs?`, `timeout_sec?`, `confirm?` | write (кроме dry_run) |
| `repo_reindex` | `root?`, `backfill_cid?`, `confirm?` | write |
| `repo_resolve` | `name`, `timeout_secs?` | read |
| `repo_export_oci` | `target`, `registry?`, `dry_run?`, `root?`, `confirm?` | write (кроме dry_run) |

С 0.6.35 `repo_publish --ipns`/`--pin-all` пиннят сам `index.json` (защита от
`ipfs repo gc`); `repo_pin` печатает прогресс в порядке пакетов.

`repo_check`/`repo_verify` возвращают структурированные `issues` из stderr и
маппят exit-код (2 — ошибки валидации, 1 — общая ошибка). Подпись
fail-closed при наличии `trusted_keys`.

## Ollama

| Инструмент | Аргументы | Что делает |
|---|---|---|
| `ollama_models` | — | `GET /api/tags` |
| `plan_build` | `spec`, `goal?` | `planner` → JSON-план (не исполняется) |
| `explain_build` | `log` | `explainer` → JSON-разбор ошибки |
| `spec_suggest` | `url`, `template?`, `hints?` | `coder` → черновик TOML (текст) |

При `enabled=false` — `OLLAMA_DISABLED`; при недоступном сервере —
`OLLAMA_ERROR`. Логи/спеки передаются как `<untrusted>`.

## Скиллы

| Инструмент | Аргументы | Что делает |
|---|---|---|
| `skill_list` | — | id/name/description/kind/allowed_tools |
| `skill_get` | `id` | политика + тело инструкции |
| `skill_run` | `id`, `inputs?` | prompt-режим: рендер инструкции (`{{var}}`) |

Workflow-скиллы при `allow_workflow_skills=false` отклоняются с
`SKILL_INVALID`.

## Агент

| Инструмент | Аргументы | Что делает |
|---|---|---|
| `agent_run` | `goal`, `max_rounds?` | запускает цикл `/api/chat` + tools |
| `agent_status` | `agent_id` | состояние, события, pending |
| `agent_approve` | `agent_id`, `action_id`, `confirm` | подтвердить/отклонить write-шаг |
| `agent_cancel` | `agent_id` | отменить прогон |

## Ресурсы

| URI | Содержимое |
|---|---|
| `appspec://config` | санитизированный конфиг |
| `appspec://health` | health-снапшот |
| `appspec://specs` | список `.appspec` |
| `appspec://skills` | индекс скиллов |
| `appspec://skills/{id}` | скилл |
| `appspec://templates` | `*.j2` |
| `appspec://docs` | `*.md` |
| `appspec://repo/index` | сводка индекса |
| `appspec://jobs` | список фоновых заданий |
| `appspec://job/{id}` | состояние задания |
| `appspec://agent/{id}` | состояние агентского прогона |

## Промпты

`appspec-author`, `appspec-bundle`, `appspec-publish`,
`appspec-troubleshoot`, `appspec-agent`.

## Коды ошибок

| Код | Причина |
|---|---|
| `APPSPEC_CONFIG` | ошибка конфига |
| `APPSPEC_BAD_REQUEST` | неверные аргументы/валидация |
| `APPSPEC_CLI` | ошибка `appspec` (exit != 0) |
| `APPSPEC_TIMEOUT` | превышен таймаут |
| `APPSPEC_WRITE_DISABLED` | `enable_write=false` |
| `APPSPEC_CONFIRM_REQUIRED` | нет `confirm=true` |
| `APPSPEC_PATH_NOT_ALLOWED` | путь вне `allowed_roots` |
| `APPSPEC_TOOL_NOT_ALLOWED` | инструмент вне allowlist |
| `APPSPEC_IO` / `APPSPEC_JSON` | I/O / JSON |
| `OLLAMA_DISABLED` / `OLLAMA_ERROR` | Ollama выключен/ошибка |
| `SKILL_NOT_FOUND` / `SKILL_INVALID` | скилл |
| `AGENT_DISABLED` / `AGENT_LIMIT` / `AGENT_CANCELLED` / `AGENT_AWAIT_CONFIRM` | агент |
