# Foldkit on Effect for the frontend

- Status: accepted
- Date: 2026-11-26
- Trace: omp session 01a2190e-473e-754b-aed4-5cc4eff504a3

## Context

The first scaffold used Vue. yamt's Vue frontend reached 132k lines (77k of them tests), with a
hand-written fake backend (4.3k lines plus 6.5k lines testing the fake) so the UI could be tested without
Rust. The owner chose Effect and Foldkit for caldr.

## Options

- **Vue**: familiar from yamt; component-local state and effects, so UI tests need a fake backend.
- **Foldkit (Elm architecture on Effect)**: one Schema-typed Model, Messages, a pure `update`; side effects
  are Commands returned as data.

## Decision

Foldkit. Because Commands are data, `story` and `scene` tests resolve a Command with the Message it would
produce: no fake backend exists or is needed. The Tauri boundary is tested once, in `backend.test.ts`,
with Tauri's `mockIPC`.

## Consequences

Foldkit is beta (0.170) and moves fast; it requires Effect `~4.1`, and every Effect package moves together.
`frontend/FOLDKIT.md` belongs to Foldkit and is replaced whole on upgrade; project notes go in
`frontend/AGENTS.md`. Model fields must be Schemas, which is why the IPC types are generated as Effect
Schemas (2026-11-26-generated-ipc-contract).
