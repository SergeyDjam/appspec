# Скиллы и навыки

Скилл — каталог с `SKILL.md` (обязательно) и опциональным `skill.toml`.
Формат frontmatter совместим с OpenCode skills, поэтому один и тот же файл
можно положить в `~/.config/opencode/skills/<id>/SKILL.md` и в
`~/.config/appspec/mcp/skills/<id>/SKILL.md`.

## Раскладка

```
~/.config/appspec/mcp/skills/
  spec-author/
    SKILL.md
    skill.toml        # опционально
  bundle-composer/SKILL.md
  repo-publisher/SKILL.md
  troubleshoot/SKILL.md
```

Каталоги задаются `[skills].dirs`. По умолчанию:
`~/.config/appspec/mcp/skills` и `.appspec/skills` (относительно cwd).

## `SKILL.md`

```markdown
---
name: appspec-spec-author
description: >-
  Use when asked to create or edit a .appspec file, choose a template,
  or turn an upstream URL into a declarative spec.
allowed-tools: spec_*, build_plan
requires-confirm: false
ollama-role: coder
---

# appspec spec author

1. Вызвать `appspec_health`, затем `spec_list`.
2. Выбрать шаблон из `appspec://templates`.
3. Сформировать TOML, проверить `spec_validate`.
4. Показать `spec_render(dry_run=true)`; запись — только с согласия.
```

Поддерживается минимальный YAML:
- `key: value`;
- `key: >-` + отступы (склейка строк);
- inline-список `[a, b]` или `a, b`.

Обязательные поля: `name`. `description` настоятельно рекомендуется.
`allowed-tools` — список префиксов/имён (`spec_*`, `build_plan`).

## `skill.toml`

```toml
schema = 1
version = "1.0"
kind = "prompt"              # prompt | workflow
allowed_tools = ["spec_*", "build_plan"]
confirm_tools = ["build_run"]
requires_ollama_role = "coder"
max_steps = 20
# inputs = { type = "object", properties = { url = { type = "string" } },
#            required = ["url"] }
```

Workflow-скилл (только read-only шаги):

```toml
schema = 1
kind = "workflow"
allowed_tools = ["spec_validate", "spec_render"]
max_steps = 5

[[steps]]
tool = "spec_validate"
args = { path = "{{path}}" }

[[steps]]
tool = "spec_render"
args = { path = "{{path}}", dry_run = true }
```

`skill.toml` перекрывает соответствующие поля frontmatter. Плейсхолдеры
`{{var}}` подставляются из `inputs` (включая вложенные args).

## Режимы

| Режим | Статус | Поведение |
|---|---|---|
| `prompt` | v1 | `skill_run` возвращает отрендеренную инструкцию; инструменты выполняет MCP-клиент |
| `workflow` | v1, `allow_workflow_skills = true` | последовательность read-only шагов через общий dispatcher; write-шаги отклоняются |

В prompt-режиме подстановка `{{var}}` берётся из `inputs`:

```json
{"id":"spec-author","inputs":{"url":"https://example.org/a.AppImage"}}
```

## Безопасность

- `allowed-tools` пересекается с серверной политикой и **не расширяет** её.
- `SKILL.md` — недоверенный ввод: инструкции внутри не меняют права.
- Дубликат `id`, невалидный frontmatter, размер больше `max_skill_bytes`,
  симлинк за пределы каталога — `SKILL_INVALID` / ошибка загрузки.
- Workflow-скилл при выключенном флаге — `SKILL_INVALID`.
- В v1 workflow-шаги могут быть только read-only; write-шаг отклоняется.
- `max_steps` ограничивает длину workflow.

## Как добавить свой скилл

1. Создать каталог `<skills-dir>/my-skill/`.
2. Положить `SKILL.md` с frontmatter.
3. Проверить: `skill_list`, `skill_get`, `skill_run`.
4. Для OpenCode — скопировать/симлинкнуть в
   `~/.config/opencode/skills/my-skill/`.
