# One Automerge document, saved whole

- Status: accepted
- Date: 2026-11-26
- Trace: omp session 01a2190e-473e-754b-aed4-5cc4eff504a3

## Context

caldr has no server: devices sync with each other on the local network, so two copies edited apart must
merge. The first scaffold already chose `automerge` and `autosurgeon` for that.

## Options

- **A document per calendar**: sync one calendar alone; more files and bookkeeping before it is needed.
- **One document for everything**: one file, one sync unit.
- **SQLite plus a hand-made merge**: fast queries; merging becomes our problem.

## Decision

One Automerge document, `caldr.automerge` in Tauri's app data folder. After every change it is saved
whole: written beside the file, synced, then renamed over it, so a crash never leaves half a file.

## Consequences

A save costs the whole document's size. When that shows up in measurements, switch to Automerge's
incremental saves (append changes, compact now and then). Sharing a single calendar with someone would
need the per-calendar split.
