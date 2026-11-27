---
name: ipc-command
description: Adding or changing a caldr feature that crosses Rust and the frontend - a new Tauri command, a new field on a type the UI shows, a new failure the UI must explain. The order of the layers, the files, the checks. Read before touching src-tauri/src/commands.rs, crates/store or frontend/src/backend/.
---

# Adding an IPC command

The types slice (`list_types`, `add_type`, `update_type`) is the reference: every step below has a working
example in it. Copy its shape; do not invent a second one.

Work from the inside out. Each layer only knows the one below it.

## 1. Domain: `crates/core`

- A value with a rule gets a type whose only constructor checks the rule (`TypeName::parse`).
  Anything the UI shows or sends derives `Serialize` and `specta::Type`.
- A rule's refusal is an enum variant with the data the message needs (`NameError::TooLong { max }`),
  `#[serde(tag = "kind", rename_all = "camelCase")]`.
- Time, ids and randomness come in as arguments; clippy refuses `SystemTime::now`, `Uuid::new_v4` and I/O
  here. Unit-test every rule in the same file.
- Times are jiff types, which cross IPC as strings; nothing wider than 32 bits crosses as a number, and
  `#[specta(type = ...)]` is refused by `just ipc-check` (decision `times-and-wide-integers-across-ipc`).

## 2. Storage: `crates/store`

- One method per operation on `Store`, touching only its own path (decision
  `store-operations-touch-only-their-own-path`): read with `hydrate_prop` / `hydrate_path` and a struct of
  just the fields the operation needs; write with `reconcile_prop` on the one key it changes; then save.
  Never `hydrate` or `reconcile` the whole document. See `list_types`, `add_type` and `update_type`.
- Changing the stored shape: files written by older builds must still open, and fields a newer build
  wrote must survive this build's changes. A new field gets `#[autosurgeon(missing = "...")]` with a
  default. Test it by writing the old shape with plain Automerge calls and reading it back.
- A file that does not load whole is refused and left as it is. Never load "what still loads" and save
  over it.
- Test through a real file in a `tempfile::tempdir()`, reopening the store to prove persistence.

## 3. Command: `src-tauri/src/commands.rs`

- `async fn`, parse arguments into core types first, then `on_worker(move || ...)`. Sync commands fail
  `just ipc-check`.
- Register it in `specta_builder`'s `collect_commands!`.
- A new kind of failure is a new `AppError` variant in `src-tauri/src/error.rs` with a `From` impl.
- Run `just bindings`. Never edit `frontend/src/generated/*` by hand.

## 4. Boundary: `frontend/src/backend/`

- One export per command, in the module of its concern (`calendar.ts`, `sync.ts`; `index.ts` re-exports
  them): `call(GeneratedSchema, () => commands.x(...))`, and a re-export of each schema pages need
  (`export const Type = TypeSchema`). Nothing outside `src/backend/` imports `./generated` (lint).
- Every new `AppError` kind or core refusal gets its sentence in `describeFailure` (`call.ts`); the
  exhaustive `Match` refuses to compile until it does.
- Add a case to the module's `*.test.ts` with `mockIPC` when a new failure kind or answer shape appears.

## 5. Page: `frontend/src/page/<page>/`

- The feature belongs to one page folder (see `frontend/AGENTS.md`); a new screen is a new page folder
  plus a route. Never put a second page into an existing one.
- `message.ts`: Messages in pairs named after the Command, `SucceededX` / `FailedX { reason }`.
- `command.ts`: `Command.define`, its `execute` mapping the backend's Effect to those Messages.
- `model.ts`: state as tagged unions (`Adding`), never booleans. Do not re-check Rust's rules; show its
  refusal.
- `update.ts`: `init` and `update`. Order and other rules owned by Rust: ask Rust again (see
  `SucceededAddType` reloading the list) instead of re-implementing them in TypeScript.
- `view.ts`: `Submodel.defineView`.

## 6. Tests

- In the page folder: `story.test.ts` for the Message sequence, resolving Commands with Messages (no
  fake backend); `scene.test.ts` for what a person sees and does, by role and label.
- `src/scene.test.ts` only for flows that cross pages.

## 7. Finish

- `just check` once, after the last edit.
- Run Foldkit's `audit-program` skill on the page folder (`just foldkit-source` links it).
- Chose between real alternatives? `just decision "Title"`, then `Decision: <id>` trailers on the commits.
