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

One command per picture, seconds each when nothing changed (it rebuilds the debug app only when a source
changed). Never write your own seeder or input script; extend `just seed` or `scripts/drive` instead.

    just shot [--dark] <png> [scenario | data folder] [route] [steps | steps file]

- Scenario, seeded into a fresh folder (default `empty`; `just seed <scenario> <folder>` alone writes one):
  - `empty`: nothing, the first start.
  - `week`: this week (Mon to Sun): overlaps, all-day and multi-day, a timed event across midnight,
    places, descriptions with links, a weekday Standup series. Same layout any day.
  - `series`: the four M2 repeats (every 5 days, Mon + Thu until March, `YYN` cycle, 3 days after
    watering), checked off in the past, some missed.
  - `busy`: 50 events over this week and the next (`just nav-timing` uses it).
  - `import`: the synthetic Google export imported.
  - `reminder`: one event a few minutes ahead with a reminder (`just reminder-check`).
  An existing folder is used as is; the app saves into it, so a second shot continues where one ended.
- Route: `/week/2026-11-23`, `/day/…`, `/month/2026-11`, `/import`, `/settings` (default `/`, today's
  week). Debug builds only read it (`CALDR_DEV_ROUTE`).
- Steps (`scripts/drive`, XTEST on the 1200x800 screen), inline with `;` or a file, one per line: `key
  <keysym>` (`n`, `Delete`, `Escape`, `ctrl+z`), `type <text>`, `click <x> <y>`, `move <x> <y>`, `drag <x1>
  <y1> <x2> <y2>`, `wait <ms>`, `shot <png>` (an extra picture on the way). The first step waits until the
  window has painted; every `shot` waits until the screen is still.
- `--dark` for the dark theme; light otherwise (the desktop's own GTK settings never leak in).

Find coordinates by taking a plain shot first and reading them off the PNG. Prefer the keyboard where
there is a path (N new event, M/W/D views, arrows, Delete on a focused event, Escape). In the `week`
scenario at `/` (stable any day):

- panel on an event: `just shot /tmp/x.png week / 'click 360 520'` (Design review, Mon 14:00);
- panel with a draft: `just shot /tmp/x.png week / 'key n; type Haircut'`;
- series prompt: `just shot /tmp/x.png week / 'click 360 252; key Escape; key Delete'` (Standup, Mon);
- undo toast: `just shot /tmp/x.png week / 'click 360 520; click 1147 697'` (the panel's Delete);
- month, dark: `just shot --dark /tmp/x.png series / 'key m'`.

Look at every PNG you take, and fix what looks wrong.

Frontend pages: run the `audit-program` skill on the page folder; fix every BLOCKER, list the rest.

## Report (final message, compact)

Files changed, choices made (one line each), record ids, checks run with results, screenshot paths,
anything left undone or doubtful. No code dumps.
