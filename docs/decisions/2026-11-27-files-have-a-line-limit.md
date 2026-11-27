# Files have a line limit

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21c25-8a98-743f-a246-81b176c8d531

## Context

Every feature slice appended to the module it touched and nothing pushed back: `crates/store/src/events.rs`
reached 2425 lines, `frontend/src/page/calendar/update.ts` 1568, half a dozen more passed 800. Agents and
reviewers read whole files, so a big file costs every change that touches it, mostly in parts that change
nothing. Slices built in parallel collided in the same file even when their features had nothing to do with
each other.

## Options

- **A guideline in AGENTS.md**: costs nothing, and is what we had in spirit; files grew anyway, because the
  next slice always has a reason to add "just one more" function.
- **A warning**: noticed by nobody running unattended.
- **A hard limit in `just check`**: a failing gate forces the split at the moment the file outgrows it,
  while the author still knows the seams. A number is arbitrary at its edge, and now and then forces a
  split a little earlier than taste would.

## Decision

A hard limit, checked by `scripts/max-lines` in `just check`, for every Rust and TypeScript file git
tracks or would track, generated files (`frontend/src/generated`, `src-tauri/gen`) left out:

- source files at most **600** lines;
- test files (Rust `tests.rs` or anything under a `tests/` folder, TypeScript `*.test.ts`) at most **1000**:
  tables and fixtures make tests longer without making them harder to read.

Rust unit tests live in a sibling file, `foo.rs` declaring `#[cfg(test)] mod tests;` in `foo/tests.rs`, so
they count as tests, not source.

How to split: by concern, never by line count. A submodule per feature or phase (`store/src/events/read.rs`
and `write.rs`, `ics/src/import/cycle.rs`), the parent keeping the shared items and re-exporting what
callers already used, so no caller changes. Tests go beside the code they test; a test file that outgrows
1000 lines becomes a `tests/` folder with shared helpers in `mod.rs` and one file per topic.

## Consequences

Files stay readable in one sitting, and parallel slices mostly land in different files. The cost is more
files and a few `pub(super)` items that used to be private. If a file has a real reason to be one long
unit (a single table, a generated-looking parser), that is a new decision, not a quiet exception in the
script.
