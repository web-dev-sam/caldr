# Decisions are records linked by commit trailers

- Status: accepted
- Date: 2026-11-26
- Trace: omp session 01a2190e-473e-754b-aed4-5cc4eff504a3

## Context

In yamt, asking an agent "why is this so?" and getting the full reasoning back was valuable. The way it got
there was not: one `docs/plan.md` decision table grew to 1.1 MB, its rows mixed reasons with full behavior
specs, and code comments cited row numbers (`plan §2 #187`, 239 times) that meant nothing once a row was
amended. Process documents took 734k added lines against 243k for code; 1,090 of 1,829 commits were
documentation.

Sequential numbers (`0001`) were tried first and failed the same day: four agents working in parallel
copies each created record `0008`. A trailer cannot be renumbered once its commit is merged.

## Options

- **One growing plan file (yamt)**: easy to append to; unbounded, specs and reasons tangled, ids in code rot.
- **No records, only git history and transcripts**: no upkeep; reasons scattered over sessions nobody can
  find by topic.
- **One short file per decision, linked from commits, pointing at the session that made it.**

## Decision

The third. `docs/decisions/<date>-<slug>.md`, at most a page, from `template.md`
(`just decision "Title"`); the file name without `.md` is the record's id. Date plus slug only collides
when two branches record the same title on the same day, and still sorts by age. A record says why, never what:
behavior lives in tests and types. Code never cites a record; the commits that carry a decision end with a
`Decision: <id>` trailer, so `just why path:line` walks blame → commit → record. `Trace:` names the omp
session whose transcript holds the full reasoning; the transcript stays in the local omp archive (owner's
choice over committing excerpts). A changed decision is a new record with `Supersedes: <id>`; the old record
only gets `Status: superseded by <id>`.

## Consequences

Any line can be asked about, and the answer chain ends in the original conversation. Traces are lost when
the omp archive is pruned or the work happened on another machine; the record itself must stand alone.
It needs the discipline of adding trailers, which agents are told in `AGENTS.md`.
