# caldr

Local-first calendar for desktop and Android: Tauri 2, Rust, Foldkit on Effect. Devices sync over the local
network, with no server.

## Layout

| Path             | Holds                                                                  |
| ---------------- | ---------------------------------------------------------------------- |
| `crates/backup`  | Encrypted backups: the backup key, the backup folder, restoring.       |
| `crates/core`    | Values and rules. No I/O, clock, randomness or Tauri.                  |
| `crates/ics`     | `.ics` parse and write, Google export zips.                            |
| `crates/store`   | The Automerge document on disk.                                        |
| `crates/sync`    | LAN sync: device keys, pairing, Noise sessions, the sync protocol.     |
| `src-tauri`      | Commands only, each `async` with its work on a blocking worker.        |
| `frontend`       | The Foldkit app. Read `frontend/AGENTS.md` before touching it.         |
| `docs/decisions` | Why things are the way they are.                                       |
| `docs/product.md` | Who caldr is for and how it should feel. Read before deciding anything a user sees. |

## Commands

- `just check` is the gate. Run it once, after the last edit. Narrower: `just test`, `just web-test`,
  `just android-check`.
- `just bindings` after changing any Rust type that crosses IPC (`bindings-check` in the gate catches it).
- `just install [desktop | phone]` puts caldr for everyday use on this computer (`~/.local/bin/caldr`)
  and on the phone adb reaches, as `com.webry.caldr`. `just dev` and the debug APKs run as
  `com.webry.caldr.dev` beside it, with a calendar and pairing of their own.
- `just dev`, `just android-dev`, `just apk`, `just logcat`; `just reminder-check` proves a reminder fires on
  Linux with the window closed (stand-in tray and notification server, about two minutes); `just
  startup-time` prints the release APK's cold start on the connected phone or emulator (`ANDROID_SERIAL=emulator-5584`
  picks the emulator); `just nav-timing` and `just android-nav-timing` time switching weeks (desktop, emulator); `just
  phone-reminder-check` proves a reminder fires on the phone (or the emulator) with caldr swiped away and the
  screen off, from an exact alarm; `just emulator-reboot-check` proves it comes back after `adb reboot`.
- `just sync-check` proves sync with two debug apps here (pairing, live in under 2 s, offline edits merged);
  `just phone-sync-check` proves an event made on the phone reaches this computer's caldr within 2 s.
- The real app in any state, on a 1200x800 virtual display: `just shot [--dark] <png> [scenario | data
  folder] [route] [steps]` (seeded data, start route, `scripts/drive` input steps; no rebuild when nothing
  changed); `just seed <scenario> <folder>` writes a scenario alone (`empty`, `week`, `series`, `busy`,
  `import`, `reminder`, `reminder-later`, `backup-key-changed`, `keeping-copies`). How to reach each state: `.omp/slice-brief.md`, *Looking at the real app*.
- The phone: `just emulator` starts the `caldr` AVD headless (emulator-5584 only, never another device) in a
  known state, `just emulator-stop` stops it. `just android-shot [--dark] <png> [scenario | data folder]
  [route] [steps]` is `just shot` on it (1080x2400; `scripts/android-drive` steps: `tap`, `longpress`,
  `swipe`, `reveal`, `drag`, `type`, `key`, `wait`, `shot`, `expect`, `expect-announced`, `expect-no`,
  `expect-clear`, `expect-tick`, `zone`, `expect-permission`, `push`, `expect-opened`, `expect-file`,
  `delete`, `uninstall`, `install`, `start`, `night`, `expect-bars`). `just android-test`
  runs every steps file in `scripts/android-tests/` from a fresh install: the gate for phone behaviour,
  minutes, so not in `just check`. `just sync-emulator-check` pairs the desktop debug app with the
  emulator (the QR code's link handed over as scanned; debug APKs take a `scan` start extra) and times an
  event each way (under 2 s).
- `just overnight <task file>...` starts an unattended orchestrator on the task files in order
  (`.omp/orchestrator.md`).
- Once per clone and after a Foldkit upgrade: `just foldkit-source` (Foldkit's source and skills, pinned).
- A feature crossing Rust and the frontend: read the `ipc-command` skill (`.omp/skills/ipc-command`) first.

## Rules

The check in brackets fails `just check` when a rule is broken.

1. Everything compiles for Android: no subprocesses, nothing desktop-only outside `#[cfg(desktop)]`
   [clippy `disallowed-types`, `android-check`].
2. `caldr-core` does no I/O and reads no clock, randomness or environment (no `HashMap`/`HashSet`: their
   order is random per run); its direct dependencies are an allowlist [`crates/core/clippy.toml`,
   `arch-check`]. `caldr-store` never depends on Tauri [`arch-check`].
3. A store operation reads and writes only its own path, never the whole document; a file that does not
   load whole is refused and left untouched [store tests, review].
4. No sync Tauri commands: they run on the main thread, the UI thread on Android. No
   `#[specta(type = ...)]`: the generated schema must match what serde sends [`ipc-check`].
5. A rule lives once, in Rust. The frontend shows Rust's refusal and never re-validates: no `min`, `step`,
   `required`, patterns or length limits on inputs [oxlint `caldr/no-input-constraints`, review].
6. `frontend/src/generated` is never edited by hand; change the Rust type and run `just bindings`
   [`bindings-check`]. Only `frontend/src/backend/` imports it; pages import neither the root nor each
   other [oxlint `no-restricted-imports`].
7. A new crate only where dependencies differ, never one per feature [review].
8. Source files stay within 600 lines, test files (`tests.rs`, `tests/`, `*.test.ts`) within 1000; split by
   concern, a submodule per feature, tests beside the code they test [`max-lines`].
9. A late answer never overwrites a newer one: request numbers come from `frontend/src/domain/latestRequest.ts`
   [oxlint `caldr/no-hand-rolled-request-counter`, review].
10. Dev-only code (timing logs, test hooks) is absent from release builds; it sits behind
    `import.meta.env.DEV` or `#[cfg(debug_assertions)]` [`release-clean`: the nav-timing and `CALDR_DEV`
    markers in the frontend bundle; review otherwise].
11. No decision record id in code or comments [`record-ids`].
12. A rule worth keeping becomes a type, a lint or a check, not more prose here.

## Why is this so?

1. `just why <path>:<line>` (blame → commit → `Decision:` trailer → record), `just why <path>`,
   `just why <id or part of it>` (the record, what superseded it, the commits carrying it), `just why` (all).
2. The record should answer. For the full reasoning, open the session named in its `Trace:` with omp's
   archive: `archive.transcript("<session id>", budget=20000)`; `archive.search("<topic>")` finds others.
3. No trailer, no record: say so, and label anything rebuilt from `git log -p` as reconstruction.

## Recording a decision

When a change chooses between real alternatives that someone could later question:

1. `just decision "Short title"` creates `docs/decisions/<date>-<slug>.md` with this session as `Trace`.
   The file name without `.md` is the id.
2. Fill it: one page at most, why rather than what.
3. End every commit that implements it with the trailer line `Decision: <id>`.

Never cite record ids in code or comments [`record-ids`]. To change a decision, write a new record with
`- Supersedes: <id>` and set the old record's status to `superseded by <new id>`, nothing else.
