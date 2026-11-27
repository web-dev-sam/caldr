# Import upserts by UID, export everything as a zip

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21ba7-2e9e-74fb-8743-91dde854c7d5

## Context

The owner moves from Google Calendar and will import Google's export more than once while both run
side by side; the interview rule is that a re-import must not duplicate (record `ics-mapping`). Each
imported event needs a home (a type), a way to be found again, and a rule for what an import may
overwrite. Export has to go back into Google, which imports one `.ics` per calendar. The webview
should not gain file permissions, and Android's picker answers `content://` URIs.

## Options

- **Re-import adds everything again**: simplest, duplicates on every import. Refused by the rule.
- **Re-import replaces the matched event whole**: also loses what was set in caldr only (coordinates
  found by place search, its type, overrides made in caldr) and rewrites every field, so two devices'
  edits would no longer merge field by field.
- **Upsert, field by field** (chosen).
- Export everything as **one combined `.ics`**: one file, but Google would put every type into one
  calendar and the types would be lost; **a zip of one `.ics` per type** matches Google's own export.
- Dialogs **from the webview** (dialog/fs JS APIs) need `dialog:` and `fs:` permissions for the
  webview; **from Rust** they need none.

## Decision

An imported event keeps its `UID` under its own `ics_uid` key; events made in caldr export as
`<id>@caldr` and are found by that id. Each import also stores `ics_seen`, a fingerprint (FNV-1a) of
the fields the file set, `UID` excluded. A match whose fingerprint is unchanged is left alone, so edits
made in caldr (a split series included) survive re-imports of events Google did not change. A match
the file changed gets only the fields that differ, each on its own path: a place with the same label
is the same place (coordinates stay), the type and the completable flag stay caldr's, and overrides
in the file are merged into the event's (fields set by the file win; overrides only caldr has stay).
A moved series start goes through the same series edit as in the editor, so check-offs and overrides
move along. A `UID` met in an earlier calendar of the same import is imported there only.

An event deleted in caldr stays deleted while its delete is in the document (30 days, for Undo and
sync), and the report says so: whoever deleted it meant it. After the purge the `UID` is gone and a
later import brings it back; keeping tombstones for every imported event forever was not worth that.

A calendar becomes the type of the same name (compared without case); when none, the type most of its
already imported events live in (the owner renamed it in caldr); else a new type in the least-used
colour. A calendar without `X-WR-CALNAME` is named after its file. A zip none of whose calendars can
be read is refused with the first reason; otherwise the readable ones import and the others are
listed. The import saves when the document's heads differ from the last saved ones, so a retry after
a failed save still saves; nothing is written when nothing changed.

Export of one type is a `.ics`; everything is a zip with one `.ics` per type. The picker and save
dialog are opened from Rust and the fs plugin reads and writes what they answer, so the webview holds
no file permissions; a file dropped on the desktop window is passed to the page by Rust as a path.

## Consequences

Importing the same export any number of times adds and changes nothing; changes made in Google arrive
as updates. An edit made in caldr to an imported event is overwritten only when Google changed that
event since the last import and the field differs; a series split in caldr then gets its old end back,
so its later part shows twice until one is deleted. Revisit if the owner keeps editing imported events
in both apps (then: a last-imported copy per event, and only fields Google changed are written).
