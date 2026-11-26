# Layers: pure core, store, thin Tauri shell

- Status: accepted
- Date: 2026-11-26
- Trace: omp session 01a2190e-473e-754b-aed4-5cc4eff504a3

## Context

caldr must run on Android. What did not port in yamt: 15 crates split by feature with dependencies between
them; git and GitLab reached through `git`/`glab` subprocesses; a second window opened as a second
process; 28 sync Tauri commands, which Tauri runs on the main thread (the UI thread on Android), some of
them writing files.

## Options

- **Feature crates (yamt)**: each feature owns a crate; cross-feature dependencies follow.
- **Layer crates**: split where dependencies differ, not where features differ.
- **One crate**: simplest now; nothing stops domain code from reaching for I/O.

## Decision

Layer crates. `crates/core` holds values and rules with no I/O, clock, randomness or Tauri.
`crates/store` owns the file. `src-tauri` only maps commands to the crates; every command is `async` and
does its work on a blocking worker. A new crate appears only at a new dependency seam (the LAN sync
network code will be one). No `std::process`. Everything compiles for `aarch64-linux-android`, checked
by `just android-check` inside `just check`.

## Consequences

Domain rules are testable without Tauri or a disk. A command costs a thread hop, which is negligible next
to IPC. Features share crates, so a crate's modules, not its count, carry the feature split.
