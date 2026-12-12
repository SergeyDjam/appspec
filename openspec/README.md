# OpenSpec — appspec-mcp

This directory contains the spec-driven contract for the `appspec-mcp` change.

- `config.yaml` — rules for writing specs, tasks and design notes.
- `project.md` — project context and technical constraints.
- `changes/add-appspec-mcp/` — the active change:
  - `proposal.md` — ТЗ (why, goals, non-goals, impact, acceptance criteria);
  - `design.md` — ADRs and architecture;
  - `tasks.md` — phases T0–T7 with requirement IDs and gates;
  - `specs/<capability>/spec.md` — 11 capability specs with
    GIVEN/WHEN/THEN scenarios.

Full human-readable plan:
`/config/legacy/home/.opencode/plan/appspec-mcp-plan.md`.

Workflow: implement against the specs, keep `tools/list` schemas as a pinned
contract, close each `Gate N` only when its tests are green, then archive the
change into `openspec/specs/` when all acceptance criteria pass.
