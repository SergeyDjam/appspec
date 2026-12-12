# Подключение к OpenCode

`appspec mcp` — обёртка из основного CLI; для неё нужен собранный
`appspec-mcp` (workspace): `cargo build --release --workspace`.

## Локальный stdio-сервер

```jsonc
// ~/.config/opencode/opencode.jsonc
{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "appspec": {
        "type": "local",
        "command": ["appspec", "mcp"],
        "environment": {
          "APPSPEC_MCP_CONFIG": "/etc/appspec/mcp.toml"
        }
      }
    }
  }
}
```

Конфиг MCP-сервера должен содержать `transports = ["stdio"]`.

## Удалённый Streamable HTTP

```jsonc
{
  "mcp": {
    "servers": {
      "appspec": {
        "type": "remote",
        "url": "http://127.0.0.1:8300/mcp",
        "oauth": false,
        "headers": {
          "Authorization": "Bearer {env:APPSPEC_MCP_TOKEN}"
        }
      }
    }
  }
}
```

В конфиге сервера:

```toml
[mcp]
transports = ["stdio", "http"]
http_host = "127.0.0.1"
http_port = 8300
bearer_token = { source = "env", value = "APPSPEC_MCP_TOKEN" }
```

Без токена уберите `headers` (и оставьте `"oauth": false`). Для доступа
извне loopback обязательно задайте Bearer-токен.

## Через CLI

```sh
# stdio
opencode mcp add appspec --global \
  --env APPSPEC_MCP_CONFIG=/etc/appspec/mcp.toml \
  -- appspec mcp

# HTTP
opencode mcp add appspec --global \
  --url http://127.0.0.1:8300/mcp \
  --header 'Authorization=Bearer {env:APPSPEC_MCP_TOKEN}'

opencode mcp list
```

## Code Mode

Если клиент использует Code Mode, инструменты доступны как
`tools.appspec.appspec_health(...)`, `tools.appspec.spec_validate(...)` и т.д.
Не вызывайте их без пространства имён.

## Скилл для OpenCode

Скопируйте/симлинкните пример:

```sh
mkdir -p ~/.config/opencode/skills/appspec
cp skills/appspec/SKILL.md ~/.config/opencode/skills/appspec/
```

После этого в интерфейсе появится навык `appspec` с готовыми правилами
(«сначала `appspec_health`», «не сканировать порты», «write только с
подтверждением»).

## Диагностика

| Симптом | Причина/решение |
|---|---|
| `Connection refused` | в `transports` нет `"http"` или другой порт |
| `401 Unauthorized` | неверный/отсутствующий Bearer |
| `GET /` → 404 | это нормально, веб-интерфейса нет |
| `/health` не отвечает | сервер не стартовал: смотрите stderr/журнал |
| `stdio` «висит» | клиент не прислал `initialize`; проверьте команду |
| `AGENT_DISABLED` | `[agent].enabled` или `[ollama].enabled` выключены |
| `APPSPEC_WRITE_DISABLED` | `[policy].enable_write=false` |
| `APPSPEC_PATH_NOT_ALLOWED` | добавьте каталог в `allowed_roots` |
| `OLLAMA_ERROR` | проверьте `[ollama].url` и `ollama_models` |

Проверка HTTP:

```sh
curl -s http://127.0.0.1:8300/health
# {"status":"ok","name":"appspec-mcp","version":"0.1.0"}
```
