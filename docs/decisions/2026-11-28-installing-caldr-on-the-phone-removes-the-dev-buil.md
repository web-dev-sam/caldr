# Installing caldr on the phone removes the dev build

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a21ec9-6299-7318-a3c0-ff8682bd1fbd

## Context

`2026-11-27-dev-builds-run-under-their-own-app-id` lets the debug APK (`com.webry.caldr.dev`) sit beside
the installed caldr. On the owner's phone that left two apps both labelled "caldr" with the same icon
after `just install`: the dev build from an earlier `just android-dev` stayed next to the new one, and
nothing told them apart.

## Options

- **Leave both, label the dev build** only: the owner still has to remove a stale dev app by hand.
- **Uninstall caldr before installing**: deletes the everyday calendar on the phone; refused before.
- **`just install phone` removes the dev build, and the dev build is labelled "caldr dev"** (chosen).

## Decision

Installing for everyday use means the phone should hold caldr once. The dev build's calendar is its own
test data, never the installed one's, so removing it loses nothing the owner relies on. The label keeps
the two apart while developing, when both are installed on purpose.

## Consequences

- `just android-dev` and the phone checks reinstall the dev build when they need it, starting empty.
- The supersession is partial: dev builds still run under their own app id everywhere else.
