# caldr

A local-first calendar for desktop and Android. Types and events live in an Automerge document on each
device; devices will sync with each other over the local network, without a server.

## Develop

Needs Rust (pinned in `rust-toolchain.toml`), `cargo-tauri` 2, Node 22+, pnpm and `just`.

```sh
pnpm --dir frontend install
just foldkit-source  # Foldkit source and skills for agents, pinned to the installed version
just dev            # desktop window with hot reload
just check          # the gate: Rust, Android compile, bindings, frontend
```

Android: run `scripts/android-setup.sh` once (JDK 17, SDK, NDK from `.env`), then `just android-dev` or
`just apk`.

## Layout

`crates/core` (rules, no I/O) → `crates/store` (the document on disk) → `src-tauri` (commands) →
`frontend` (Foldkit). The frontend's IPC types are generated from Rust: `just bindings`.

## Why

Decisions are short records in `docs/decisions`, linked from commits by `Decision: <id>` trailers.
`just why <path>:<line>` finds the ones behind a line.
