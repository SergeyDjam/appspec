<!-- MCP is now part of the appspec repository: appspec/mcp/. -->

# appspec-mcp

MCP-сервер над [`appspec`](../README.md) 0.6.43: типизированные инструменты, единый
конфиг, Ollama-советники, скиллы/навыки и опциональный агентский режим.

Статус: **T0–T6 и T7.1–T7.4 реализованы** (97 тестов, `clippy -D warnings`
зелёный). Остались T7.1c (write-операции на lib API), T7.2b (MCP Tasks),
T7.3b (метрики/tracing) и T7.5 (локализация промптов).

## Возможности

- **Два транспорта:** stdio (по умолчанию) и Streamable HTTP `POST /mcp`
  с Bearer-токеном и публичным `GET /health`.
- **Единый конфиг** `appspec-mcp.toml`: discovery `--config` /
  `APPSPEC_MCP_CONFIG` → XDG → `/etc` → defaults; приоритет
  CLI > `APPSPEC_MCP__…` > TOML > defaults.
- **Typed lib mode:** `[appspec].backend = "lib"` — `spec_parse`/`spec_validate`
  используют библиотеку `appspec` (точный parity с `load_spec`), остальные
  операции остаются на CLI-адаптере.
- **49 инструментов:** диагностика, спеки, сборка/бандлы/запуск, repo,
  установка, Ollama, скиллы, агент, фоновые job’ы.
- **Ollama по ролям:** `planner`, `explainer`, `coder` — советники
  (`/api/generate`); `agent` — единственный, кто использует `/api/chat` + tools.
  Сервер полностью работает без Ollama.
- **Скиллы:** `SKILL.md` с OpenCode-совместимым frontmatter + опциональный
  `skill.toml`; resource `appspec://skills[/{id}]`, tools `skill_list/get/run`.
- **Агентский режим:** цикл `/api/chat` + tools, лимиты, подтверждения
  (`agent_approve`), состояние в `state_dir`, аудит `audit.jsonl`.
- **Безопасность:** `enable_write = false`, `confirm` для write/destructive,
  песочница путей, только `appspec` как внешняя команда, redact секретов.
- **Аудит:** write-команды (`build`, `repo add`, `install`, …) и агентские
  tool-calls пишутся в JSONL с маскированием секретов.
- **`--check-config`:** печатает санитизированный конфиг и выходит.

## Сборка и тесты

Из корня workspace (`appspec/`):

```sh
cargo build --release --workspace   # appspec + appspec-mcp
cargo test -p appspec-mcp
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
```

В GitHub Releases публикуются `appspec-mcp-<ver>-linux-<arch>.tar.gz`
(glibc: x86_64, aarch64, riscv64) и
`appspec-mcp-<ver>-linux-musl-<arch>.tar.gz` (статический musl из Alpine:
x86_64, aarch64) вместе с `README.md` и `config.example.toml`.

## Запуск

```sh
# через CLI-обёртку appspec
appspec mcp --config ./mcp.toml

# напрямую
APPSPEC_MCP_CONFIG=/etc/appspec/mcp.toml ./target/release/appspec-mcp

# HTTP + stdio
./target/release/appspec-mcp --config ./mcp.toml \
  --transport stdio --transport http --http-host 127.0.0.1 --http-port 8300

# Проверить конфиг и выйти (без секретов)
./target/release/appspec-mcp --config ./mcp.toml --check-config
```

Проверка HTTP:

```sh
curl -s http://127.0.0.1:8300/health
# {"status":"ok","name":"appspec-mcp","version":"0.1.0"}
```

## Конфигурация

Полный шаблон — [`config.example.toml`](config.example.toml).
Ключевые секции: `[mcp]`, `[appspec]`, `[repo]`, `[ollama]`, `[agent]`,
`[skills]`, `[jobs]`, `[policy]`. Секреты задаются только индирекцией:
`bearer_token = { source = "env", value = "APPSPEC_MCP_TOKEN" }`
(`plain`/`env`/`file`). `appspec_config_check` никогда не возвращает значения.

`repo-server.toml` и `repos.toml` не дублируются: сервер использует штатный
discovery `appspec repo` (`APPSPEC_REPO`, `APPSPEC_REPO_CLIENT_CONFIG` и т.д.).

## Инструменты

| Группа | Инструменты |
|---|---|
| Диагностика | `appspec_health`, `appspec_config_check` |
| Спеки | `spec_list`, `spec_get`, `spec_parse`, `spec_validate`, `spec_render` |
| Сборка/запуск | `build_plan`, `build_run`, `build_clean`, `bundle_inspect`, `bundle_plan`, `bundle_build`, `run_plan`, `run_start`, `run_stop`, `ps_list`, `cache_list`, `cache_clean`, `install_plan`, `install_apply`, `uninstall`, `job_status` |
| Repo | `repo_ls`, `repo_show`, `repo_search`, `repo_check`, `repo_verify`, `repo_index_info`, `repo_add`, `repo_sign`, `repo_pull`, `repo_publish`, `repo_gc`, `repo_pin`, `repo_reindex`, `repo_resolve`, `repo_export_oci` |
| Ollama | `ollama_models`, `plan_build`, `explain_build`, `spec_suggest` |
| Скиллы | `skill_list`, `skill_get`, `skill_run` |
| Агент | `agent_run`, `agent_status`, `agent_approve`, `agent_cancel` |

Write/destructive инструменты требуют `enable_write = true` и `confirm = true`;
`dry_run=true` — план без записи. Ошибки возвращаются как `isError=true` с
кодом (`APPSPEC_*`, `OLLAMA_*`, `SKILL_*`, `AGENT_*`).

## Скиллы

```
~/.config/appspec/mcp/skills/
  spec-author/
    SKILL.md
    skill.toml   # опционально: allowed_tools, inputs, kind
```

`SKILL.md`:

```markdown
---
name: appspec-spec-author
description: Create or edit a .appspec
allowed-tools: spec_*, build_plan
requires-confirm: false
ollama-role: coder
---

# appspec spec author
...
```

v1 выполняет prompt-скиллы на стороне MCP-клиента (`skill_run` возвращает
инструкцию). Workflow-скиллы (`kind = "workflow"`) требуют
`[skills].allow_workflow_skills = true` и выполняют последовательность
read-only шагов через общий dispatcher (write-шаги отклоняются). Скиллы также
экспортируются как MCP-prompts `skill-<id>`.

## Агентский режим

```toml
[agent]
enabled = true
model = "qwen2.5:7b"
max_rounds = 12
timeout_sec = 300
repeat_limit = 2
allow_write = false
require_confirm = true
allowed_tools = ["appspec_health", "spec_*", "build_plan"]
state_dir = "~/.local/state/appspec-mcp/agents"
audit_file = "~/.local/state/appspec-mcp/audit.jsonl"
```

Фоновые сборки: `build_run`/`bundle_build` с `background = true` возвращают
`job_id` сразу; состояние читается через `job_status` и `appspec://job/{id}`.

`agent_run` синхронно проходит цикл и возвращает состояние. Write-шаг при
`require_confirm = true` переводит прогон в `awaiting_confirmation`;
`agent_approve` выполняет действие и продолжает цикл. Состояние доступно через
`agent_status` и `appspec://agent/{id}`. Агент не может повысить права:
`enable_write`, `allow_write`, `confirm`, `allowed_roots` и `allowed_tools`
проверяются на каждом вызове.

## Подключение в OpenCode

```jsonc
{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "appspec": {
        "type": "local",
        "command": ["appspec", "mcp"],
        "environment": { "APPSPEC_MCP_CONFIG": "/etc/appspec/mcp.toml" }
      },
      "appspec-remote": {
        "type": "remote",
        "url": "http://127.0.0.1:8300/mcp",
        "oauth": false,
        "headers": { "Authorization": "Bearer {env:APPSPEC_MCP_TOKEN}" }
      }
    }
  }
}
```

## Документация

- [`docs/configuration.md`](docs/configuration.md) — все ключи и приоритеты.
- [`docs/tools.md`](docs/tools.md) — 49 инструментов, ресурсы, промпты, коды.
- [`docs/skills.md`](docs/skills.md) — `SKILL.md`/`skill.toml`, режимы.
- [`docs/agent.md`](docs/agent.md) — агентский цикл, подтверждения, аудит.
- [`docs/opencode.md`](docs/opencode.md) — подключение к OpenCode.
- [`skills/appspec/SKILL.md`](skills/appspec/SKILL.md) — готовый навык.

## Docker и systemd

```sh
docker build -t appspec-mcp .
docker run --rm -p 8300:8300 \
  -v "$PWD/config.toml:/etc/appspec/mcp.toml:ro" \
  appspec-mcp
```

В контейнере укажите `http_host = "0.0.0.0"` и `transports = ["http"]`.
Для реальных сборок смонтируйте `appspec`, apptainer, build engine и каталоги
спеков.

systemd: [`packaging/appspec-mcp.service`](packaging/appspec-mcp.service).
CI: [`.github/workflows/ci.yml`](.github/workflows/ci.yml).

## Архитектура

```
src/
  main.rs       CLI, запуск транспортов
  config.rs     discovery, env/CLI overrides, validation, sanitization
  backend.rs    AppspecBackend: CliBackend + MockBackend, timeout runner
  policy.rs     write/confirm/path/allowlist gates
  server.rs     rmcp tools/resources/prompts, dispatcher
  spec_tools.rs parsing, macros, validation, temp dir
  lib_backend.rs typed appspec library wrappers (backend=lib)
  skills.rs     SKILL.md/skill.toml registry + workflow steps
  ollama.rs     /api/tags, /api/generate, /api/chat
  agent.rs      state, events, approvals, audit
  jobs.rs       background build/bundle jobs
  transport.rs  stdio + Streamable HTTP
```

`appspec` остаётся единственным исполнителем сборок и repo-операций. Бэкенд
спрятан за трейтом, поэтому v2 сможет перейти на `appspec-core` (`LibBackend`)
без изменения инструментов (ADR-001).

## Ограничения v1

- Сборки/публикации синхронные, ограничены таймаутом; фоновые `job_id` — T7.
- Workflow-скиллы не исполняются (только prompt-режим).
- TLS не терминируется сервером (reverse proxy), как в `appspec repo` v1.
- `spec_parse/spec_validate` повторяют основные проверки appspec, но полная
  parity с `load_spec` появится с `appspec-core`.
