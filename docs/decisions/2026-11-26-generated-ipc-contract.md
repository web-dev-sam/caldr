# IPC contract generated from the Rust types

- Status: accepted
- Date: 2026-11-26
- Trace: omp session 01a2190e-473e-754b-aed4-5cc4eff504a3

## Context

In yamt each IPC type existed five times: the Rust struct, specta's TypeScript, a hand-written domain type
with valibot validation, a `Source` interface, and a fixture. Foldkit needs every Model field to be an
Effect Schema, so caldr needs Schemas of the Rust types too.

## Options

- **Hand-written Effect Schemas**: yamt's mistake again; they drift from Rust.
- **schemars → JSON Schema → codegen**: stable crates, but one more generator and translation step.
- **tauri-specta for the command functions plus specta-effect for the Schemas**, both rendered from the
  same specta type collection.

## Decision

The third. `just bindings` writes `frontend/src/generated/{bindings,schemas}.ts`; `just bindings-check`
fails when they are stale. Only `frontend/src/backend.ts` imports them: it decodes every answer once with
the generated Schema and turns the typed `AppError` into the sentence shown. Rules live in Rust only: the
frontend shows Rust's refusal instead of re-validating.

## Consequences

One edit to a Rust type reaches TypeScript types and runtime Schemas together. specta is a release
candidate and specta-effect is 0.0.1 (published 2026-11-24); both are pinned exactly, and if
specta-effect stalls, the JSON Schema route replaces it without touching the frontend's use of Schemas.
Decoding adds a regex check per string (specta-effect rejects lone surrogates).
