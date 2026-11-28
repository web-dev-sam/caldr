# Backup copies travel in parts over the sync session, checked on both sides

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a22384-4950-75f4-a87c-be6391750525

## Context

The owner decided devices may keep copies of the backup device's backups, carried as a new kind of
message over the existing Noise session, a phone keeping them in a folder it was granted. A backup
is the whole calendar locked with age: kilobytes today, up to `MAX_BACKUP_SIZE` (65 MiB) by the
store's bound. A session's messages are cut into 64 KiB frames and may be 16 MiB at most; a
calendar change must still arrive within 2 s while a copy is on its way. A paired device is not
trusted to be well formed (sync design), and a device holding a stolen key can name itself the
backup device. `caldr-sync` does not depend on `caldr-backup` (its age crates stay out of sync's
builds), yet the backup folder's rules (strict names, the age header, rotation, written whole)
live in `caldr-backup` once.

## Options

- **A copy as one message**: simplest, but a large copy is over the 16 MiB message limit and, sent
  at once, holds every calendar change behind it for as long as it takes.
- **A second connection or stream for files**: no head-of-line blocking, but a second handshake,
  listener rule and session lifetime for one feature.
- **`caldr-sync` depending on `caldr-backup`**: the checks in one crate, but sync would build age
  and its hundred crates, which the backup crate exists to keep apart.
- **Parts within the session, the writer putting sync messages first; sync checks who sends,
  the folder checks what arrives** (chosen).

## Decision

Three message kinds: what a device holds (`keeping`, the names of its backups), sent at the start of
a session and whenever it changes; a part of a copy (name, whole length, offset, at most 63 KiB),
one frame each; and how much of a copy arrived (or that it is refused and need not come). The
session's writer sends a part only when no sync message waits, and at most four parts ahead of
what the other device said it took, so a change waits behind a few frames at most. Parts that
wait 30 s on the other device to say it took them drop that copy for the session, logged; sync
and the session go on. The backup device sends, oldest first, its newest 14 backups the other
lacks, and each new one; never a snapshot. The folder is listed, read and written on tasks of
their own, never by the session's reader or writer, so calendar sync never waits on it; the
receiver acks a copy's last part once it is written, and the backup device sends the next copy
only after that ack. A copy whole while the one before is still being written is refused at once,
never waited for. A write slower than the 30 s stall counts as stalled: the backup device drops
the copy for that connection, and sends it again on the next one if the other device does not
hold it. A folder that fails to list counts as offering nothing until the backups change here,
so what the other device says cannot make it list again; failures on the sending side share the
same budget of told events as refusals.

The receiving side refuses, logs and goes on: a copy not from the device the calendar names as
backup device (asked again once the copy is whole), while this device keeps none, beyond 28 per
connection plus one per hour it lasts (a long-running desktop session still takes the daily
backup), or declared larger than `MAX_BACKUP_SIZE` (before any of it is held). It tells 16
refusals per connection, reasons cut to 200 bytes, then one saying the rest are not told, then
nothing: a device sending only bad messages cannot flood the log or the events. It keeps no stall
timer: a copy may sit half received until the connection ends, holding at most `MAX_BACKUP_SIZE`,
accepted because only the backup device can begin one. The folder then refuses a name that is not
a backup's (the same parser rotation uses), a file that is not an age file, a name the folder
already has, ignoring case (never written over: a case-insensitive file system would replace the
file, and Android would keep it as "… (1).age", never rotated; a write Android names otherwise
than asked is removed and fails; on the desktop the new file gets its name by a hard link, which
the file system refuses for a name it already has, whatever its case and Unicode rules), and a
copy older than all 14 kept, which rotation would delete at once. Sync reaches the folder through
a `Copies` trait the app implements over its backup folder; sync's tests use the real folder as a
dev-dependency.

Keeping copies is a setting in `device.json` (each device decides; a phone keeps them once its
folder is chosen) and goes into the backup folder, where copies and the device's own backups rotate
together, so a device that takes over as backup device keeps the copies in its 14.

## Consequences

- A paired device that names itself backup device can still push the real copies out by rotation,
  at most 28 per connection and one an hour after; it can reconnect for 28 more, so the bound is
  on each connection, not on the device. The calendar's history shows who changed the backup
  device.
- A backup made in the same minute as a copy the other device holds under that name is not sent
  (names are unique only per minute); it needs a backup removed by hand to happen.
- The page asks for its status again each time a copy is kept here, while it is shown, so
  "Last copy" follows the copies as they land.
