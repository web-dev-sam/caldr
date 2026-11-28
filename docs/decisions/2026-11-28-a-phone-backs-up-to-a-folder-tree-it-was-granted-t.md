# A phone backs up to a folder tree it was granted, through the storage framework

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a22333-aea3-764a-8243-e4abce8a6676

## Context

The owner decided a phone keeps backups in a folder the person picks once with the folder picker
(`ACTION_OPEN_DOCUMENT_TREE`), so they survive an uninstall. caldr's data folder goes with the app,
and Android 11+ lets an app list, rename and delete files in shared storage only in a tree it was
granted. The rules for the folder (strict names, the `age` header check, rotation at 14 and 3,
written whole) live in `caldr-backup` on `std::fs`. Measured on the emulator: a file created in the
granted tree belongs to the external storage provider, not to caldr, and stays after `adb
uninstall`; `device.json` is left out of Android's own backup, so a reinstalled caldr starts with
no folder at all.

## Options

- **Kotlin does the folder's work** (list, name, rotate): the rules would live twice, in Rust and
  in Kotlin, and drift.
- **A raw path to `Documents/caldr`**: scoped storage lets an app read and delete only files it
  made itself, and a reinstalled app is a stranger to its old files: rotation would stop.
- **Bytes as base64 through the plugin**: one bridge, but a calendar of a few megabytes doubled
  into JSON on the UI thread.
- **`caldr-backup`'s folder over a `Place` (list, read the start, write whole, remove), Kotlin
  doing only document calls, the bytes through a file descriptor** (chosen).

## Decision

`Folder` works over a `Place`: a directory on the desktop, the granted tree on Android. The
Kotlin `BackupFolderPlugin` opens the picker (at the folder chosen before while it is there, else
`Documents/caldr`, `caldr dev` for a debug build as on the desktop; made for the picker when
missing and removed again, if still empty, unless chosen), takes the grant persistably, and lists,
creates, opens, renames and deletes documents on a worker thread of its own (Tauri calls a plugin
on the UI thread), answering every call. Opening detaches a file descriptor Rust then owns, so
the bytes never cross the bridge. The tree's URI is the backup folder in `device.json`, so it is
not synced; the grant before is given back only once the new URI is kept.

The storage framework has no atomic replace, so a backup is written as `<name>.partial`, then
renamed (a rename that answers nothing fails); anything failing deletes the partial file. A crash
between leaves a `.partial` file, which no rule counts. Before each check caldr asks once whether
the grant is still held and the folder still there; if not, the folder is gone: nothing is backed
up, the calendar's note says this backup device has no folder, and the page says "Choose the
folder again". When the plugin does not answer, nothing is backed up and the note is left alone. A
reinstall has no folder at all and says "Choose a folder".

## Consequences

- Each check asks Kotlin a few times (milliseconds); a snapshot does that holding the store.
- A provider that cannot rename (not the phone's own storage) fails every write, plainly logged; a
  rename onto a name taken meanwhile gets the provider's ` (1)`, which no rule counts.
- Slice 4's copies can use the same `Place`.
