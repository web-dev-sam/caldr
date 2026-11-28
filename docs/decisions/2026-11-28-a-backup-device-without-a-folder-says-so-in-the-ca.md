# A backup device without a folder says so in the calendar

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a222d5-e0aa-751a-9a0d-fe66bfffe161

## Context

Until a phone picks a backup folder (encrypted backups, slice 3) it makes no backups, yet any device
can choose it as the backup device. The desktop's backups page then said "Backing up on Pixel 8"
while nothing was backed up anywhere. Only the phone knows it has no folder; the other devices
need to learn it to say so plainly.

## Options

- **The device's kind in the pairing entry** (phone or computer, sent while pairing): needs a pairing
  protocol change and says "phone", not "can't back up": a phone with a folder (slice 3) backs up.
- **A per-device map in the calendar** (each device's capabilities by id): general, but a map of
  entries nobody else reads yet, for one fact about one device.
- **Wait for slice 3**: the desktop keeps telling a comforting untruth until then.
- **One root string naming the backup device that has no folder** (chosen).

## Decision

`backup_device_without_folder` is a string at the calendar's root, synced like the backup device.
The backup device writes its own id there when it has no folder, and clears it (`""`) once it has
one or is no longer the backup device; it checks as caldr opens, hourly, back in the foreground,
after a key or device is chosen, and after a paired device's changes. Only a change is written. A
status marks a backup device named there as unable to back up, and the pages say none are made.

## Consequences

- Slice 3's folder picker clears the note through the same check, with no new field.
- The note lags until the phone runs its check: a phone chosen while caldr is closed on it shows as
  able until it next opens.
- Two backup devices in a row without a folder each overwrite the note; only the current one matters.
