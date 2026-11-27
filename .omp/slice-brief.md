# Brief for a caldr slice agent

The orchestrator gives you this page first, then your slice: its goal, done-condition and the files you
own. caldr is a local-first calendar (Tauri 2, Rust, Foldkit on Effect). Nobody answers questions
during a run, so never call `ask`: decide with `docs/product.md` and `AGENTS.md`.

## Read first

- `AGENTS.md` (rules, checks), `docs/product.md` (anything a user sees), the sections of the task file
  your slice names.
- Crossing Rust and the frontend: `.omp/skills/ipc-command/SKILL.md`; copy the existing shape.
- Frontend: `frontend/AGENTS.md`, `frontend/FOLDKIT.md`, the `foldkit` skill, Effect's own docs in
  `frontend/node_modules/effect/AGENTS.md`, Foldkit's source in `frontend/repos/foldkit/`.
- The records in `docs/decisions/` that touch your slice.

## Rules

- Stay inside the files you own. Other agents may be editing elsewhere; a check failure confined to
  files you do not own is not yours: say so in the report, rerun once later, do not fix it.
- Never commit, push, stage or rewrite history; the orchestrator commits. Never change the bundle id.
- A real choice between alternatives someone could question: `just decision "Short title"`, fill it
  (one page, why over what), report its id. Never cite record ids in code or comments.
- Never the word "task" in user-facing text. Errors in plain words: "Couldn't save the event".
- Defaults: week starts Monday, 24-hour clock, new events last 20 minutes, drag snaps to 10 minutes.
- Type colours come from the closed palette; pages use `var(--type-<name>)` / `var(--type-<name>-strong)`.
- Work statically. After your last edit run `just check` once; fix and rerun until green (`just fmt`
  formats, `just bindings` after a Rust type crossing IPC changes).

## What reviews kept finding (check before you report)

- Every action has a touch path and a keyboard path; Escape and focus land somewhere sensible after a
  panel, prompt or toast closes.
- A late answer never overwrites a newer one: use the request helper in `frontend/src/domain/`.
- The frontend never re-validates Rust's rules: no `min`, `step`, `required` or patterns on inputs; text
  goes to Rust, Rust refuses in a sentence.
- Stored shapes change additively: older files open, fields a newer build wrote survive.
- Dev-only code (timing logs, test hooks) is absent from release builds, Rust and frontend.
- No file over the line limit (`just max-lines`); split by concern before it gets there.

## Looking at the real app

<!-- The screenshot tooling slice fills this section: seeding, starting at a route, driving input. -->
`just screenshot <png> [data folder]` runs the debug app on a virtual display. Look at every PNG you
take, and fix what looks wrong.

Frontend pages: run the `audit-program` skill on the page folder; fix every BLOCKER, list the rest.

## Report (final message, compact)

Files changed, choices made (one line each), record ids, checks run with results, screenshot paths,
anything left undone or doubtful. No code dumps.
