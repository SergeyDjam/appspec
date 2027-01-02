# OpenSpec — appspec-mcp and appspec-site

This directory contains the spec-driven contract for the `appspec-mcp` change.

- `config.yaml` — rules for writing specs, tasks and design notes.
- `project.md` — project context and technical constraints.
- `changes/add-appspec-mcp/` — MCP change:
  - `proposal.md` — ТЗ (why, goals, non-goals, impact, acceptance criteria);
  - `design.md` — ADRs and architecture;
  - `tasks.md` — phases T0–T7 with requirement IDs and gates;
  - `specs/<capability>/spec.md` — 11 capability specs with
    GIVEN/WHEN/THEN scenarios.
- `changes/add-appspec-storefront/` — static storefront (`appspec site`) change:
  - `proposal.md`, `design.md`, `tasks.md` T0–T13;
  - `specs/<capability>/spec.md` — 9 capability specs.
- `changes/add-ipfs-p2p-node/` — backlog: pure-Rust IPFS/IPNS P2P node
  (libp2p, Bitswap, Kademlia/DHT, standard IPNS records):
  - `proposal.md` — ТЗ и acceptance criteria;
  - `design.md` — архитектура и решения;
  - `tasks.md` — план фаз T0–T7.
- `changes/unify-build-templates/` — план рефакторинга встроенных
  Dockerfile-шаблонов (единый `Dockerfile.j2` + декларативные Rust-профили):
  - `proposal.md` — цели, non-goals, совместимость и acceptance criteria;
  - `design.md` — оси профилей, макросы, приоритет поиска и миграция;
  - `tasks.md` — фазы T0–T6 и гейты;
  - `specs/build-templates/spec.md` — требования TPL-1…TPL-7 со сценариями.
- `changes/simplify-spec-format/` — план рефакторинга `.appspec`:
  `[devices]` (`x11`/`audio`/`video`/`virtual`/...), расширенные
  RPM-style макросы (включая list-valued) и миграция примеров:
  - `proposal.md` — цели, non-goals, требования DEV-*/MAC-* и AC;
  - `design.md` — таблица раскрытия `[devices]`, merge/приоритеты,
    макросы, SIF-labels и миграция;
  - `tasks.md` — фазы T0–T5 и гейты;
  - `specs/devices/spec.md`, `specs/spec-macros/spec.md` — требования со
    сценариями.
- `changes/self-contained-sif/` — план самодостаточного и
  самоисполняемого SIF (embedded launcher, spec, SIF-шаблон и manifest):
  - `proposal.md` — цели, ограничения Apptainer runscript, требования
    SIF-1…SIF-7 и AC;
  - `design.md` — layout `/.appspec/`, injection в сборку, split
    container/host launcher, безопасность и совместимость;
  - `tasks.md` — фазы T0–T5 и гейты;
  - `specs/self-contained-sif/spec.md` — требования со сценариями.
- `changes/add-deb-rpm-packages/` — релизные `.deb`/`.rpm` пакеты:
  - `proposal.md` — цели, non-goals и AC;
  - `design.md` — job `packages` в `ci.yml`, workflow `appspec-packages.yml`,
    скрипты упаковки, содержимое пакетов, smoke-тесты и checksums;
  - `tasks.md` — задачи T0–T4;
  - `specs/linux-packages/spec.md` — требования PKG-1…PKG-5 со сценариями.
- `changes/release-ci-sif/` — релизный SIF в `ci.yml`:
  - `proposal.md`, `design.md`, `tasks.md` — tag-only job `sif`, artifact
    `appspec-sif`, проверка и публикация в `release`;
  - `specs/release-ci-artifacts/spec.md` — требования RCI-1…RCI-2.
- `changes/add-desktop-storefront/` — desktop-витрина (оконное приложение с
  той же витриной `appspec site`, pure Rust без WebView/WebKitGTK):
  - `proposal.md` — ТЗ: цели, non-goals, impact, AC и открытые решения;
  - `design.md` — opt-in pure-Rust GUI, общий слой `appspec::site`,
    навигация, `appspec://`, кэш/рантайм, безопасность и тесты;
  - `tasks.md` — фазы T0–T5;
  - `specs/desktop-storefront/spec.md` — требования DSK-1…DSK-9 со
    сценариями.

Full human-readable MCP plan:
`/config/legacy/home/.opencode/plan/appspec-mcp-plan.md`.

Workflow: implement against the specs, keep `tools/list` schemas as a pinned
contract, close each `Gate N` only when its tests are green, then archive the
change into `openspec/specs/` when all acceptance criteria pass.
