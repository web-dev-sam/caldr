# Hidden calendars, a simpler Backups page, weekly repeats

Written 2026-11-29 from the owner's list. Ready: every item is the owner's.

## Items

1. **Hide a calendar:** each calendar gets a visibility toggle, easy to reach (in the calendar list), that
   hides its events from the views. Owner: hiding applies to **this device only**, and a hidden
   calendar's **reminders still fire**.
2. **Backups page simpler:** it is dense; make it simple, the way Devices and Import and export now are.
3. **Weekly repeat on chosen weekdays, plainly:** "every week on Mo and Tu" is possible today only through
   Every → 1 → week, or a Pattern that is hard to read when the series doesn't start on a Monday. Make it
   an obvious choice.
4. **The hold animation a bit faster** (opening a day in the week, a week in the month).

## Status

Finished 2026-11-29 overnight; each slice reviewed, its blockers fixed, `just check-head` green after
each commit.

|Item|Commit|
|---|---|
|1 hide a calendar (this device; reminders still fire), 4 hold fill 300 ms|`728d26d`|
|3 Weekly repeat choice|`69608e6`|
|2 Backups page: one status line, one action, short rows|`5787471`|
|Sync checks follow the new Devices page and the phone's tap to create|`eda3cb6`|
|A finger's tap that opens a draft no longer presses the sheet control under it|`90ac1f6`|
|The phone driver's `type` and `key PASTE` wait for a focused field|`90ac1f6`, `e3be5b3`|

Checks: `just sync-check`, `just sync-emulator-check`, `just copies-check` pass. The last full
`just android-test` was 32/33; its one failure (`backup-folder-survives-uninstall`, a paste sent before
the field had focus) passed twice on rerun, the driver now waits for the focus, and it passed again.

Left open: editing an event into a hidden calendar makes it vanish on save (the panel's calendar picker
doesn't mark hidden calendars); on a 360 dp phone the five Repeat choices fit one row by font metrics
only (the emulator is 411 dp); once, an emulator run's "Calendar" back link opened a Thu 26 day view,
not reproduced, no code path found.
