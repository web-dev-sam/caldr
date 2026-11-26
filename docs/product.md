# What caldr should be

The owner's view, for anyone deciding something a task does not spell out. Code rules live in
`AGENTS.md`; this page is about who the app is for and how it should feel.

## Who it is for

Technical people first: people who live on a keyboard, on a desktop and on an Android phone. A normal
person must still understand every screen on first sight, without a manual.

## How it should feel

- **Minimal.** A screen does one job. Every control earns its place; when in doubt, leave it out. No
  setting for something that has a right answer.
- **Obvious first.** The plain path, a visible button or a form with labelled fields, always exists and
  speaks plain words: "Couldn't save the calendar", not "IPC error". Nothing is a riddle.
- **Elegant shortcuts on top.** Keyboard shortcuts for frequent actions, one command palette, a URL for
  every screen. No natural-language parsing: a typed line goes into the title, and times are set with
  the pointer or the panel's fields. Shortcuts speed up the plain path; they never replace it.
- **Not designed down.** Assume a competent user: compact layouts, dense information where it helps, no
  oversized controls, no tutorials, no confirmation dialog for something that can be undone; offer undo
  instead. Semantic roles and labels stay: keyboard use and the tests depend on them.
- **Instant.** Local actions feel immediate; no spinner for work that takes milliseconds. A slow path is
  measured and fixed, not hidden.
- **The same app on a phone.** Every screen works on a narrow touch screen; shortcuts are a desktop
  bonus, never the only way.

## How the code should age

Six months from now, someone adds a page or a feature without touching the others, and reads a file
without needing its history. The rules in `AGENTS.md` protect that. Where they do not settle a question:
boring over clever, delete before adding, one way to do each thing, and a claim about speed comes with
a number.

## Deciding without the owner

When a task leaves a choice open, take what a technical user finds fastest and a newcomer can still
find, with the fewest controls, reversible over irreversible. If someone could reasonably have chosen
differently, record it with `just decision`.
