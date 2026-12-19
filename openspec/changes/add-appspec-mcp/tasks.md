# Tasks — add appspec-mcp

Формат: `- [ ] <номер> <задача> — <ID требований / AC>`.
Ворота `Gate N` закрываются только при зелёных тестах.

Текущий статус: **T0–T6 и T7.1–T7.4 реализованы**, 97 тестов,
`clippy -D warnings` и `fmt --check` зелёные. Остались T7.1c, T7.2b,
T7.3b и T7.5. Релизные артефакты `appspec-mcp` (glibc и static musl)
публикуются с 0.6.42.

---

## T0 — Каркас и контракт (1–2 дня) — DONE

- [x] 0.1 Зафиксировать ADR-001 (CLI-адаптер → `appspec-core`) — `CF-6`, `QA-1`
- [x] 0.2 Создать crate `appspec-mcp` (rmcp/axum/tokio/serde/toml/schemars/reqwest) — `TR-1`
- [x] 0.3 `Config`: discovery, validation, env-префикс, `config check` — `CF-1..CF-6`
- [x] 0.4 Каркас tool registry с JSON Schema и аннотациями — `QA-2`
- [x] 0.5 Smoke: stdio `initialize` + `tools/list` — `TR-1`, `AC-2`

### Gate 0 — PASSED
Конфиг валидируется; stdio initialize зелёный; ADR-001 принят.

---

## T1 — Read-only tools и ресурсы (2–3 дня) — DONE

- [x] 1.1 `AppspecBackend` + `CliBackend` + `MockAppspecBackend` — `BT-1`
- [x] 1.2 Использовать существующий `--json` (`ps`, `cache ls`, `repo ls/show/search`),
      структурировать `repo check` через exit-код + stderr, `--json` в appspec
      не добавлялся — `BT-6`, `BT-7`, `RT-1`
      _Замечание: `bundle ls --json` в appspec игнорируется; `bundle_inspect`
      реализован чтением TOML, поэтому не зависит от этого дефекта._
- [x] 1.3 tools diagnostics/spec/ps/cache/bundle_inspect — `ST-1..ST-5`, `BT-1`, `BT-5..BT-7`
- [x] 1.4 tools repo_ls/show/search/check/verify/index_info — `RT-1`, `RT-2`, `RT-6..RT-9`
- [x] 1.5 ресурсы config/health/specs/skills/templates/docs/repo/index + templates — `SK-2`
- [x] 1.6 Фикстуры из `appspec-specs/` + golden outputs — `QA-1`

### Gate 1 — PASSED
Read-инструменты зелёные на mock и реальных TOML-фикстурах; exit-коды проверены.

---

## T2 — Ollama и промпты (2–3 дня) — DONE

- [x] 2.1 `OllamaClient`: `/api/tags`, `/api/generate`, `/api/chat` — `OL-1..OL-4`
- [x] 2.2 `plan_build`, `explain_build`, `spec_suggest` — `OL-2`, `OL-5`
- [x] 2.3 Встроенные промпты: author/bundle/publish/troubleshoot/agent — `SK-2`
- [x] 2.4 Тесты mock-Ollama: json/timeout/unavailable/malformed — `OL-3`, `QA-1`

### Gate 2 — PASSED
Сервер работает без Ollama; LLM-инструменты корректно ошибаются; AC-6.

---

## T3 — Write tools и политики (2–3 дня) — DONE (jobs deferred)

- [x] 3.1 `Policy`: write/confirm/roots/allowlist/audit — `SE-1..SE-6`
- [x] 3.2 tools: build_plan/run, build_clean, bundle_build, run_start/stop,
      install/uninstall, cache_clean — `BT-2..BT-4`
- [x] 3.3 tools: repo_add/sign/pull/publish/gc/pin/reindex/resolve/export_oci,
      dry-run и idempotency-план — `RT-3`, `RT-4`, `RT-7`, `RT-10`
- [x] 3.4 Синхронные операции с таймаутом; фоновые job’ы и `appspec://job/{id}`
      отложены до T7 — `BT-3`
- [x] 3.5 Тесты гейтов и путей — `SE-1`, `SE-2`, `AC-7`, `AC-8`
- [x] 3.6 Аудит write-команд в CLI-бэкенде (`audit_writes`, redact argv) — `SE-6`

### Gate 3 — PASSED
Ни один write-инструмент не запускается без гейтов; аудит пишется.

---

## T4 — Скиллы (2–3 дня) — DONE

- [x] 4.1 Загрузчик `SKILL.md` + `skill.toml`, реестр — `SK-1`, `SK-4`
- [x] 4.2 `skills/list|get|run`, ресурсы — `SK-2`, `SK-5`
- [x] 4.3 Пример скилла `spec-author` и встроенные промпты — `SK-1`
- [x] 4.4 Workflow-executor (read-only последовательность шагов, `max_steps`) — `SK-6`
- [x] 4.5 Тест пересечения `allowed-tools` — `SK-3`, `AC-9`

### Gate 4 — PASSED
Скиллы видны клиенту, валидируются и не расширяют права.

---

## T5 — Агентский режим (3–5 дней) — DONE

- [x] 5.1 Секция `[agent]` + валидация модели/лимитов — `AG-1`
- [x] 5.2 Сборка tools из реестра (фильтр `allowed_tools`) + `/api/chat` loop — `AG-2`, `AG-3`
- [x] 5.3 `agent_run/status/approve/cancel` + `appspec://agent/{id}` — `AG-6`, `AG-7`
- [x] 5.4 Лимиты, loop detection, timeout, аудит, redact — `AG-5`, `AG-8`, `AG-9`
- [x] 5.5 Тесты mock-Ollama: multi-round, write denial, confirm, cancel, repeat limit — `AG-4`, `AC-10`, `AC-11`

### Gate 5 — PASSED
Агент останавливается всеми лимитами; write требует подтверждения.

---

## T6 — HTTP, документация, CI — DONE

- [x] 6.1 Streamable HTTP + Bearer + `/health` + `/` 404 — `HT-1..HT-5`, `AC-5`
- [x] 6.2 `README.md`, `config.example.toml` — `QA-4`
- [x] 6.2b `docs/configuration.md`, `docs/tools.md`, `docs/skills.md`,
      `docs/agent.md`, `docs/opencode.md` — `QA-4`
- [x] 6.3 OpenCode-скилл `appspec`, примеры `mcp.servers` (stdio/remote) — `AC-12`
- [x] 6.4 CI: fmt/clippy/test/contract/smoke; Dockerfile + systemd unit — `QA-3`, `AC-1`, `AC-13`
      _CI-workflow и packaging добавлены; docker/systemd smoke требует
      наличия apptainer/engine и вынесен в отдельный стенд._
- [x] 6.5 `cargo build --release` и smoke против реального `appspec` — `AC-1`
      _Проверено: health 0.6.35, spec_validate(strawberry)=valid,
      build_plan + spec_render(dry_run) на реальном CLI._
- [x] 6.6 Релизные артефакты `appspec-mcp` (glibc + static musl на Alpine) — `QA-3`
      _Добавлено в 0.6.42: `scripts/package-release.sh`, артефакты
      `appspec-mcp-<ver>-linux-<arch>` и `...-linux-musl-<arch>`._

---

## T7 — Опционально (2–4 дня)

- [x] 7.1a `appspec/src/lib.rs` (публичный API: parse/load spec, cache, modules) — ADR-001
- [x] 7.1b `[appspec].backend = "lib"` для `spec_parse`/`spec_validate` — ADR-001
- [ ] 7.1c Перевести write-операции на библиотечный API (сейчас CLI) — ADR-001
- [x] 7.2a Фоновые job’ы: `background=true` → `job_id`, `job_status`,
      `appspec://job/{id}` — `BT-3`
- [ ] 7.2b MCP Tasks extension вместо ручного polling — `BT-3`
- [x] 7.3 Workflow-скиллы (read-only шаги) — `SK-6`
- [ ] 7.3b Метрики/tracing MCP-вызовов — `QA-4`
- [x] 7.4 Динамические MCP prompts `skill-<id>` из `SKILL.md` — `SK-2`
- [ ] 7.5 Локализация промптов ru/en

---

## Matrix requirements → verification

| ID | Test / evidence |
|---|---|
| `TR-1..TR-5` | `tests/stdio.rs`, `tests/http.rs` |
| `CF-1..CF-6` | `tests/config.rs` (Sources, Precedence, BadKey, SecretRedaction) |
| `ST-1..ST-5` | `tests/tools.rs` на TOML-фикстурах |
| `BT-1..BT-7` | `tests/tools.rs`, `tests/write_tools.rs`, mock backend, exit-code fixture |
| `RT-1..RT-9` | `tests/tools.rs`, `tests/write_tools.rs`, fail-closed fixtures |
| `SK-1..SK-6` | `tests/skills.rs`, temp skill dirs, duplicates, oversized |
| `OL-1..OL-5` | `tests/ollama.rs`, mock `/api/tags|generate|chat` |
| `HT-1..HT-5` | `tests/http.rs`: initialize, tools/list, tools/call, 401/404/health |
| `AG-1..AG-9` | `tests/agent.rs`, mock tool_calls, limits, approval, audit |
| `SE-1..SE-6` | `tests/write_tools.rs`, `tests/audit.rs`, path sandbox, redaction unit tests |
| `QA-1..QA-5` | `cargo test`, `clippy`, `fmt`; contract test — T6 |
| T7.1 | `appspec cargo test --lib` (82), `cargo test --bin appspec` (80), `tests/lib_backend.rs` |
