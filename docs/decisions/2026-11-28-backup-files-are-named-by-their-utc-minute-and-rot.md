# Backup files are named by their UTC minute and rotated by name

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a221c8-9d5d-730e-bb04-af2ef8735c5d

## Context

The owner decided on `caldr-<date>.age` plus the backup device's name, 14 backups and 3 snapshots
kept apart in one folder, and a backup when caldr opens and the last is over 24 hours old. That needs
the last backup's time to the hour, and snapshots before an import of several files can come within
a minute. Files get copied (to a phone in slice 4, by hand to a cloud folder), which changes their
modification times; a phone's folder is reached through Android's storage framework.

## Options

- **The file's modification time or a note in `device.json`**: short names, but a copy or a restore
  of the folder changes the time, and a note goes stale when the person deletes files.
- **A subfolder for snapshots**: apart by place, but one more folder to grant and walk on a phone.
- **The time in the name**: chosen.

## Decision

`caldr-2026-11-28-0915Z-<device>.age` for a backup, `caldr-before-<step>-2026-11-28-0915Z-<device>.age`
for a snapshot (`import`, `pairing`, `deleting-a-type`), in UTC to the minute (`Z` says so) so it
reads the same wherever the person travels; a second file in the same minute gets `-2`. Rotation
reads the kind and time from the names, regardless of the device named, so a renamed or replaced
backup device still rotates the folder to 14 and 3. Only names exactly as caldr writes them count,
and only files that start as age files do: a copy the person made (`… (copy).age`, a sync tool's
conflict copy) is never deleted. A backup dated ahead of the clock (more than five minutes) does
not count as the last one, and rotation never deletes the file it just wrote, so a wrong clock
once cannot stop the backups.

Around it: making a key makes this device the backup device when none is chosen, and starting from
a backup makes the device that started the backup device, so a key never leaves the calendar
without backups; a snapshot is taken right before the step changes the calendar, so a refused
delete or a failed pairing does not push out a useful one; a snapshot that fails is logged and the
step goes on (deleting a type is undoable, an import only adds); a running caldr checks hourly, and
on a phone as caldr comes back to the foreground, whether a backup is due; a debug build's
default folder is `Documents/caldr dev`, so its rotation never deletes the installed caldr's
backups.

## Consequences

The 24-hour check and the rotation need nothing but a folder listing, which slice 3's folder grant
gives too. Times in names are UTC, an hour or two off the clock on the wall.
