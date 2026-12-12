# Конфигурация `appspec-mcp`

Один TOML-файл. Читается **один раз** при старте; `--version` и `--help`
работают без него.

## Discovery

1. `--config PATH` (или `APPSPEC_MCP_CONFIG`);
2. `$XDG_CONFIG_HOME/appspec/mcp.toml` (обычно `~/.config/appspec/mcp.toml`);
3. `/etc/appspec/mcp.toml`;
4. встроенные defaults.

Если путь задан явно, но файла нет — ошибка старта. Если файла нет нигде —
используются defaults (с предупреждением в лог).

## Приоритет значений

```
CLI > APPSPEC_MCP__… (env) > TOML > defaults
```

Env-вложенность задаётся `__`:

```sh
APPSPEC_MCP__MCP__HTTP_PORT=8400
APPSPEC_MCP__MCP__TRANSPORTS=stdio,http
APPSPEC_MCP__POLICY__ENABLE_WRITE=true
APPSPEC_MCP__OLLAMA__ENABLED=true
APPSPEC_MCP__AGENT__MODEL=qwen2.5:7b
```

Значения парсятся как bool (`true`/`false`), integer, float, список через
запятую или строка. Неизвестный ключ или неверный тип — ошибка старта с
путём файла.

## Секреты

Только индирекция:

```toml
[mcp]
bearer_token = { source = "env", value = "APPSPEC_MCP_TOKEN" }
# source = "plain" | "env" | "file"
```

`appspec_config_check` и `appspec://config` возвращают только
`{ source, configured }`, без значения.

## `[mcp]`

| Ключ | Default | Описание |
|---|---|---|
| `name` | `appspec-mcp` | имя сервера |
| `transports` | `["stdio"]` | `stdio` и/или `http`; пустой список — ошибка |
| `http_host` | `127.0.0.1` | адрес HTTP |
| `http_port` | `8300` | порт HTTP |
| `http_path` | `/mcp` | путь Streamable HTTP |
| `bearer_token` | — | `SecretSpec` для `Authorization: Bearer` |
| `allowed_origins` | `[]` | CORS allowlist (задел) |
| `request_timeout_secs` | `300` | таймаут запроса |
| `max_response_bytes` | `1048576` | лимит текста инструмента |
| `log_level` | `info` | `trace…error` |
| `log_format` | `text` | `text`/`json` (stderr) |
| `redact` | `token,password,secret,api_key` | ключи для маскирования |

`GET /health` всегда публичный, `GET /` → 404.

## `[appspec]`

| Ключ | Default | Описание |
|---|---|---|
| `binary` | `appspec` | имя/путь бинаря appspec |
| `backend` | `cli` | `cli` (адаптер) или `lib` (`spec_parse`/`spec_validate` через библиотеку `appspec`) |
| `cwd` | — | рабочий каталог для `appspec` |
| `allowed_roots` | `[]` | каталоги спеков (пустой = любые) |
| `engine` | `auto` | `auto`/`buildah`/`podman`/`docker` |
| `build_timeout_secs` | `3600` | таймаут build/bundle_build |
| `run_timeout_secs` | `600` | таймаут run |
| `default_dry_run` | `true` | `spec_render` по умолчанию |
| `extra_env` | `{}` | дополнительные env для appspec |

`engine = "auto"` повторяет логику appspec: buildah → podman → docker.

## `[repo]`

MCP **не дублирует** `repo-server.toml`/`repos.toml`; пути используются для
штатного discovery appspec.

| Ключ | Default | Описание |
|---|---|---|
| `server_config` | — | путь к `repo-server.toml` |
| `client_config` | — | путь к `repos.toml` |
| `default_profile` | — | профиль по умолчанию |
| `allowed_roots` | `[]` | локальные repo-root |
| `trusted_keys` | `[]` | pubkey для проверки подписи |
| `allow_unsigned` | `false` | принять неподписанный индекс |
| `http_timeout_secs` | `30` | таймаут HTTP-источника |

Профиль/URL/путь передаются в `repo_ls`/`repo_show`/… через аргументы
`profile`/`from`; `$APPSPEC_REPO` и `$APPSPEC_REPO_CLIENT_CONFIG`
подставляются автоматически.

## `[ollama]`

| Ключ | Default | Описание |
|---|---|---|
| `enabled` | `false` | включить LLM-инструменты |
| `url` | `http://127.0.0.1:11434` | адрес Ollama |
| `verify_on_start` | `true` | проверять `/api/tags` |
| `models` | `{}` | роли `planner`/`explainer`/`coder` |
| `timeout_sec` | `60` | таймаут запроса |
| `max_tokens` | `4096` | `num_predict` |
| `temperature` | `0.2` | температура |
| `format` | `json` | формат для planner/explainer |

При `enabled = true` обязательны `planner`, `explainer`, `coder`.
`spec_suggest` использует `coder` без JSON-формата.

## `[agent]`

| Ключ | Default | Описание |
|---|---|---|
| `enabled` | `false` | opt-in агент |
| `model` | `qwen2.5:7b` | модель для `/api/chat` + tools |
| `supports_tools` | `true` | заявка на поддержку tools |
| `max_rounds` | `12` | лимит раундов |
| `timeout_sec` | `300` | общий таймаут |
| `max_tool_result_bytes` | `32768` | лимит результата |
| `repeat_limit` | `2` | одинаковый `(tool,args)` подряд |
| `allow_write` | `false` | разрешить write внутри агента |
| `allowed_tools` | read-only список | allowlist с `*` |
| `require_confirm` | `true` | write-шаг ждёт `agent_approve` |
| `state_dir` | `~/.local/state/appspec-mcp/agents` | состояние прогонов |
| `audit_file` | `~/.local/state/appspec-mcp/audit.jsonl` | аудит |
| `untrusted_input` | `delimit_and_warn` | `trust` запрещён |

Агент не может повысить права: `enable_write`, `allow_write`, `confirm`,
`allowed_roots` и `allowed_tools` проверяются на каждом вызове.

## `[skills]`

| Ключ | Default | Описание |
|---|---|---|
| `enabled` | `true` | загружать скиллы |
| `dirs` | XDG + `.appspec/skills` | каталоги скиллов |
| `expose_as_prompts` | `true` | (задел) |
| `expose_as_resources` | `true` | `appspec://skills` |
| `max_skill_bytes` | `262144` | лимит `SKILL.md` |
| `allow_workflow_skills` | `false` | v2 |
| `network_egress` | `false` | (задел) |

## `[jobs]`

| Ключ | Default | Описание |
|---|---|---|
| `enabled` | `true` | разрешить `background = true` |
| `state_dir` | `~/.local/state/appspec-mcp/jobs` | состояние заданий |

`build_run`/`bundle_build` с `background = true` возвращают `job_id` сразу;
`job_status` и `appspec://job/{id}` читают состояние. Состояние хранится на
диске; после рестарта «running» задание не возобновляется (только читается).

## `[policy]`

| Ключ | Default | Описание |
|---|---|---|
| `enable_write` | `false` | разрешить write/destructive |
| `destructive_require_confirm` | `true` | требовать `confirm=true` |
| `allowed_roots` | `[]` | песочница путей |
| `command_allowlist` | `["appspec"]` | единственная разрешённая команда |
| `audit_writes` | `true` | писать write-команды в `[agent].audit_file` |

`allowed_roots` из `[appspec]` и `[policy]` объединяются. Пустой список
разрешает любые пути (не рекомендуется).

Аудит write-команд (`build`, `clean`, `run`, `stop`, `install`, `uninstall`,
`bundle build/add/remove`, `repo add/sign/pull/publish/gc/reindex/export-oci`,
`cache clean`) пишется в `[agent].audit_file` в формате JSONL:

```json
{"ts":1796770000,"origin":"cli","binary":"appspec","argv":["build","foo.appspec"],
 "exit_code":0,"stdout_bytes":123,"stderr_bytes":0}
```

Секретные флаги (`--token`, `--password`, `--api-key`, `--value`) маскируются.

## Проверка конфига

```sh
appspec-mcp --config /etc/appspec/mcp.toml --check-config
```

Печатает санитизированный JSON (без секретов) и выходит. `--help` и
`--version` работают без конфига.
