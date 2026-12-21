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

Full human-readable MCP plan:
`/config/legacy/home/.opencode/plan/appspec-mcp-plan.md`.

Workflow: implement against the specs, keep `tools/list` schemas as a pinned
contract, close each `Gate N` only when its tests are green, then archive the
change into `openspec/specs/` when all acceptance criteria pass.
