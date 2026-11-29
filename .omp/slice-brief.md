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
  (one page, why over what), report its id (`just record-ids` keeps ids out of code and comments).
- Never the word "task" in user-facing text. Errors in plain words: "Couldn't save the event".
- Defaults: week starts Monday, 24-hour clock, new events last 20 minutes, drag snaps to 10 minutes.
- Type colours come from the closed palette; pages use `var(--type-<name>)` / `var(--type-<name>-strong)`.
- Work statically. After your last edit run `just check` once; fix and rerun until green (`just fmt`
  formats, `just bindings` after a Rust type crossing IPC changes).

## What reviews kept finding (check before you report)

- Every action has a touch path and a keyboard path; Escape and focus land somewhere sensible after a
  panel, prompt or toast closes.
- A late answer is checked with `LatestRequest.isLatest` before it lands (hand-written counters: oxlint).
- Stored shapes change additively: older files open, fields a newer build wrote survive.
- Rust's dev-only code (env hooks, timing listeners) sits behind `#[cfg(debug_assertions)]`; the
  frontend's is checked by `just release-clean`.
- Enforced by `just check`, listed in `AGENTS.md`: input constraints, record ids, line limits.

## Looking at the real app

One command per picture, seconds each when nothing changed (it rebuilds the debug app only when a source
changed). Never write your own seeder or input script; extend `just seed` or `scripts/drive` instead.

    just shot [--dark] <png> [scenario | data folder] [route] [steps | steps file]

- Scenario, seeded into a fresh folder (default `empty`; `just seed <scenario> <folder>` alone writes one):
  - `empty`: nothing, the first start.
  - `week`: this week (Mon to Sun): overlaps, all-day and multi-day, a timed event across midnight,
    places, descriptions with links, a weekday Standup series; three cafés the week before, places
    "Ca" finds offline. Same layout any day.
  - `series`: the four M2 repeats (every 5 days, Mon + Thu until March, `YYN` cycle, 3 days after
    watering), checked off in the past, some missed.
  - `busy`: 50 events over this week and the next (`just nav-timing` uses it).
  - `import`: the synthetic Google export imported.
  - `reminder`: one event a few minutes ahead with a reminder (`just reminder-check`).
  - `reminder-later`: the same five to six minutes ahead (`just emulator-reboot-check`).
  - `keeping-copies`: `week` on a device keeping copies of Desk's backups, the newest two hours old
    (desktop only: at `/backups`, the copies row on with a copy present).
  An existing folder is used as is; the app saves into it, so a second shot continues where one ended.
- Route: `/week/2026-11-23`, `/day/…`, `/month/2026-11`, `/import`, `/settings` (default `/`, today's
  week). Debug builds only read it (`CALDR_DEV_ROUTE`).
- Steps (`scripts/drive`, XTEST on the 1200x800 screen), inline with `;` or a file, one per line: `key
  <keysym>` (`n`, `Delete`, `Escape`, `ctrl+z`), `type <text>`, `click <x> <y>`, `move <x> <y>`, `drag <x1>
  <y1> <x2> <y2>`, `wheel <x> <y> <up|down> [shift]` (one mouse wheel notch), `wait <ms>`, `shot <png>`
  (an extra picture on the way). The first step waits until the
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

On the phone, the same through the `caldr` emulator (`just emulator` starts it; `just android-shot` does too):

    just android-shot [--dark] <png> [scenario | data folder] [route] [steps | steps file]

- Scenario and data folder as above, seeded on the emulator's zone (Europe/Amsterdam); the debug APK
  (x86_64, rebuilt only when a source changed) is installed fresh each time. A data folder gets back what
  the app saved.
- Route as above, through the start intent's `route` extra (debug APKs only). `/` opens today's week.
- Steps (`scripts/android-drive`, 1080x2400 pixels, the PNG's own): `tap <x> <y>` or `tap <text>` (the
  middle of what shows the text: a label or an aria-label), `longpress <x> <y> | <text>`, `swipe <x1> <y1>
  <x2> <y2> [ms]`, `reveal <text>` (slow drags until what shows the text is on screen with nothing of the
  page over it: before tapping a control a sheet may hold under its bar), `drag <x1> <y1> <x2> <y2>` (a
  long press, then moved), `type <text>` (ASCII, into the text field with focus, waiting up to 10 s
  for one to take it), `key BACK`
  (`ENTER`, `TAB`, `DEL`), `wait <ms>`, `shot <png>`, `expect <text>` (shown on screen),
  `expect-announced <text>` (a screen reader's line drawn nowhere, e.g. the `sr-only` status),
  `expect-no <text>` and `expect-clear <text>` (nothing of the page drawn over it, e.g. a field under a
  sticky bar) (in the accessibility tree `uiautomator dump` gives, up to 10 s), `expect-tick` (one
  haptic tick no earlier `expect-tick` counted, in `dumpsys vibrator_manager`), `zone <IANA name>` (the
  phone's zone changed while caldr runs; the first zone comes back after the steps), `expect-permission
  POST_NOTIFICATIONS granted | refused` (from `dumpsys package`), `push <file>` / `push <name>.zip
  <file>...` (a repository file, or a zip of several, into the phone's Download folder for the system's
  file picker; what the steps pushed or saved there is deleted after them), `expect-opened <word>...` (an
  activity caldr started in another app, e.g. the maps app for a `geo:` link, has an intent with those
  words, as `dumpsys activity activities` writes it: `dat=geo:… cmp=<package>/…`; that app is then
  stopped, so caldr is in front again), `expect-file <path>` (a file in shared storage, `*` in its
  name, e.g. `Documents/caldr dev/caldr-*.age`), `delete <path>` (a file or folder in Documents or
  Download), `uninstall`, `install` (the same APK again, from scratch), `start [route]` (caldr
  stopped and started at the route), `night yes | no` (the phone's night mode switched while caldr
  runs; the first mode comes back after the steps), `expect-bars light | dark` (caldr's window asks for
  the status and navigation bars of a light page, dark icons, or a dark one, light icons, as `dumpsys
  window windows` writes it, up to 10 s); what the steps leave in `Documents/caldr dev`, the debug
  backup folder, is deleted after them. Every `shot` waits until
  the screen is still (a blinking caret counts as still). The on-screen keyboard often does not show in
  a shot, though it is up: the page's layout above it shows where it is.
- `--dark`: the system's night mode.

Prefer `tap <text>`: it survives layout changes. Coordinates come off a plain shot's PNG (on a day route
without all-day events, 07:00 sits at y 373 and an hour is 136 px; all-day rows push the grid down).
Keys reach the page only once it has focus, so use the touch path:

- panel on an event: `just android-shot /tmp/x.png week / 'tap Design review'`;
- draft: `just android-shot /tmp/x.png week / 'tap New event; type Haircut'`;
- a draft by a tap on free space: `just android-shot /tmp/x.png week / 'tap Day; tap 600 1799'` (17:00:
  a day reached from the week keeps the week's scroll, 07:00 at y 428); a hold opens a day instead
  (`longpress <x> <y>` in the week); Back closes a draft: `... 'tap New event; key BACK; key BACK'` (the
  first closes the keyboard);
- month, dark: `just android-shot --dark /tmp/x.png series / 'tap Month'`.

A steps file with `expect` is a test: `just android-test` runs every `scripts/android-tests/*.steps` from a
fresh install, `# scenario: week`, `# route: /…` and `# dark` comment lines on top choosing its start;
`# ask-notifications` leaves the notifications permission ungranted, so caldr asks as on a person's phone
(the steps answer: `tap Allow`). `expect` and `tap <text>` reach system dialogs and the file picker
(DocumentsUI: `tap Show roots; tap Downloads; tap <file>`, `tap SAVE`) too. A test must hold on any
day: `week` and `busy` are seeded into the week of Monday 2026-11-23 for steps files (`# week:
<Monday>` changes it), so start a week test at `# route: /day/2026-11-23`, never at `/` (today);
`CALDR_ANDROID_TEST_DAY=2026-12-09 just android-test` rehearses the suite on another day. `just
android-shot` still seeds this week; `CALDR_SEED_WEEK=2026-11-23` before it replays a steps file.

Look at every PNG you take, and fix what looks wrong.

Frontend pages: run the `audit-program` skill on the page folder; fix every BLOCKER, list the rest.

## Report (final message, compact)

Files changed, choices made (one line each), record ids, checks run with results, screenshot paths,
anything left undone or doubtful. No code dumps.
