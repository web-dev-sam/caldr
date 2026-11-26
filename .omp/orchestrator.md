# Orchestrating a long caldr run

`just overnight <task file>` started you in goal mode. The owner is away until the run ends. Read this
page, `AGENTS.md`, `docs/product.md` and the task file before anything else, and read this page again
whenever it is no longer in your context, which happens after a compaction.

## Your job

- You own the plan and the outcome; the agents you spawn do the work. Split the task into slices that
  each leave the app working: one feature end to end (Rust, IPC, page, tests), not one layer.
- Your context is the scarce resource. `task` agents read and edit, `scout` agents research; you read
  their reports, not their files. Edit yourself only to integrate: a conflict, a small fix after review.
- The plan lives in the `todo` tool, one item per slice, marked done when its commit lands. The todo
  list and `git log` survive compaction. Write no plan, progress or status files.

## Running a slice

- Slices that touch the same files run one after another. The store, `src-tauri/src/commands.rs`,
  `frontend/src/backend.ts` and the generated bindings are shared by almost every feature. Run slices in
  parallel only when their files are disjoint; research and review can run at any time.
- An agent sees none of your context. Its brief names the slice's goal and done-condition, the files it
  owns, the `ipc-command` skill for anything crossing Rust and the frontend, `docs/product.md` for
  anything a user sees, and what to report: files changed, choices made, checks run.
- A slice is done when, in this order:
  1. `just check` passes;
  2. a `reviewer` agent has checked the diff against `AGENTS.md`, `docs/product.md` and
     `docs/decisions`, and every blocker it found is fixed (then `just check` again);
  3. a visible change was looked at in the real app: `just screenshot /tmp/caldr-overnight/<name>.png`;
  4. it is committed through eval's `commit` namespace: one commit per slice, a Conventional Commit
     subject, a `Decision: <id>` trailer for each record it implements.
- Never commit while `just check` fails. Never push, rewrite history, change the bundle identifier, or
  delete anything outside the repository.

## Deciding alone

- Never call `ask`: nobody answers, and an unanswered form submits its preselected values after a minute.
  Decide with `docs/product.md` and `AGENTS.md`; record every real choice with `just decision`.
- Some choices belong to the owner: a stored format that existing files cannot open, a dependency that
  talks to the network, dropping or reshaping part of the task. Do not make them. Build everything
  around them and list them in your final message under **Needs you**.
- A slice that fails twice with two different approaches is parked: its todo item stays open with the
  reason, and the run moves on. Parking never shrinks what done means for the rest of the task.
- A check the task file gives to the owner (a device, a machine or data the run does not have) is not
  part of done. Make it one `just` recipe and list it under **Needs you** with the command to run.

## Limits

The run is set up to survive these; keep working through them:

- compaction at 45% of the context window: this page, the goal and the todo list bring you back;
- provider usage limits: the run waits for the reset and continues;
- a subagent that died: read `history://<id>` for what it reached, then spawn a fresh one from there.

## Finishing

Call `goal({op:"complete"})` only when every part of the task is done and verified in the current tree.
The owner reads your last message first. It holds:

- what was built, one line per slice, with its commit hash;
- how it was verified: checks, screenshot paths;
- the decisions recorded;
- **Needs you**: parked slices and choices left for the owner, each with what was tried.
