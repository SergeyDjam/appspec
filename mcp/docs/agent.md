# Агентский режим

Серверный агент — **opt-in** надстройка над MCP-инструментами. Модель
Ollama вызывает те же инструменты, что и внешний клиент, но все вызовы
проходят общий `Policy` и аудит. Агент не может повысить свои права.

## Включение

```toml
[ollama]
enabled = true
url = "http://127.0.0.1:11434"
models = { planner = "qwen2.5:7b", explainer = "qwen2.5:7b",
           coder = "qwen2.5-coder:7b" }

[agent]
enabled = true
model = "qwen2.5:7b"          # должна поддерживать tools
max_rounds = 12
timeout_sec = 300
repeat_limit = 2
allow_write = false
require_confirm = true
allowed_tools = ["appspec_health", "spec_*", "build_plan", "repo_ls"]
state_dir = "~/.local/state/appspec-mcp/agents"
audit_file = "~/.local/state/appspec-mcp/audit.jsonl"
```

Требования: `[agent].enabled = true` **и** `[ollama].enabled = true`.
Иначе `agent_run` вернёт `AGENT_DISABLED`.

## Цикл

```
agent_run(goal)
  → system prompt + user goal
  → /api/chat {tools}
  ├─ tool_calls → Policy → dispatch → tool result → повтор
  ├─ write при require_confirm → awaiting_confirmation (пауза)
  └─ нет tool_calls → final_text, status=completed
```

Остановка: `max_rounds`, `timeout_sec`, `repeat_limit`, `agent_cancel`,
ошибка Ollama (`status=failed`).

## Подтверждения

Write/destructive шаг не выполняется сразу:

1. `agent_run` возвращает `status = "awaiting_confirmation"` и
   `pending = { action_id, tool, args }`.
2. Клиент вызывает `agent_approve(agent_id, action_id, confirm=true)` —
   действие выполняется, цикл продолжается.
3. `confirm=false` — прогон отменяется.

Вложенные подтверждения не поддерживаются: одновременно только одно
`pending`.

## Состояние и ресурсы

Состояние хранится в `state_dir/<agent_id>.json` (атомарная запись).
Доступ:

- `agent_status(agent_id)`;
- `appspec://agent/{id}`;
- `agent_cancel(agent_id)`.

История событий ограничена 500 записями.

## Аудит

Каждый tool call пишется в `audit_file` (JSONL):

```json
{"ts":1796770000,"agent_id":"agent-…","tool":"build_run",
 "args":{"spec":"…","token":"***"},"result_hash":"…","duration_ms":12}
```

Секреты маскируются по ключам (`token`, `password`, `secret`, `api_key`).

## Безопасность

| Угроза | Мера |
|---|---|
| Опасный инструмент | `allowed_tools` + `enable_write` + `allow_write` + `confirm` |
| Prompt injection из логов/спеки | `<untrusted>`-блок; права не меняются |
| Зацикливание | `repeat_limit`, `max_rounds` |
| Долгий прогон | `timeout_sec`, `agent_cancel` |
| Утечка секретов | redact в событиях и аудите |

Агент не получает shell: только инструменты `appspec_*`; `spec_render` с
`dry_run=false` считается write-шагом.

## Пример

```json
// 1
{"name":"agent_run","arguments":{"goal":"Проверь strawberry.appspec и предложи план сборки"}}

// 2 (если появился pending)
{"name":"agent_approve","arguments":{"agent_id":"agent-…","action_id":"act-…","confirm":true}}
```
