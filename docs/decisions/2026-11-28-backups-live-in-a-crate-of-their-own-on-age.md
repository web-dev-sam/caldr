# Backups live in a crate of their own, on age

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a221c8-9d5d-730e-bb04-af2ef8735c5d

## Context

The owner chose the `age` format for encrypted backups: published, with a pure-Rust crate that builds
for Android. Backups need the store (the document's bytes, restoring into it) and, on top, encryption,
the words for the key and files in a folder. The `age` crate (0.12) brings about a hundred crates
with it (its localisation, HPKE, ML-KEM), all pure Rust; `just android-check` builds them. AGENTS.md
allows a new crate only where dependencies differ.

## Options

- **Everything in `caldr-store`**: one crate fewer, but the document's crate would carry encryption
  and its hundred crates into every build of sync and of the store's tests, and grow a second concern
  (files in a backup folder) beside the document.
- **Encryption in `src-tauri`**: no new crate, but the rotation, the words and the restore tests
  would need Tauri to run, and the shell is meant for commands only.
- **`caldr-backup` on top of `caldr-store`**: chosen.

## Decision

`crates/backup` (`caldr-backup`) holds the key, the folder (names, writing whole, rotation) and
the encrypt and decrypt steps; it depends on `caldr-store`, `age` (no default features, so no plugin
support, which starts programs), `bip39`, `bech32`, `getrandom` and `zeroize`. What is about the
document stays in the store: the backup key's public half and the backup device as root keys of
their own, "bring back what's missing" and "start from this backup" as store operations, so they
are tested against the document's rules (latest edit wins, a refused change leaves nothing behind)
without encryption. A backup's plaintext goes through the same chunk checks as a peer's sync
message before Automerge loads it: anyone with the synced public key can make a backup file. Those
checks moved from `caldr-sync` into the store, which both use.

## Consequences

The store stays free of cryptography (it gains `flate2` for the chunk checks, which sync no longer
needs); the app depends on one more crate, and `just arch-check` keeps `caldr-backup` free of Tauri.
If `age` grows heavier, the crate boundary is where a lighter implementation of the same format
would go.
