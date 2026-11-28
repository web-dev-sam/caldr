# Encrypted backups that survive an uninstall

Draft, 2026-11-28, from a conversation with the owner. **Not ready to run:** the open questions below are
still being decided with the owner. Do not start until this line is gone.

## What the owner wants

- A backup of the calendar that survives uninstalling caldr or losing a device.
- Backups are encrypted: without the key, a backup file cannot be read. A lost key loses the backups made
  with it for good; that is the price of privacy (owner). caldr then makes a new key for new backups.
- The key is shown as **24 words and as a file/copyable text** (both); the user keeps it where they
  like (password manager, cloud, paper). caldr reminds until the user taps **"I saved it"**.
- **One backup device** (the owner's "master") makes the backups: automatically **when caldr opens and
  the last backup is over 24 h old**, at most **14** kept (the 15th deletes the oldest).
- Other devices can **opt in to keep copies** of the backup device's backups (received over sync), so a
  dead backup device does not take the backups with it. They make no backups of their own.
- Snapshots before risky steps (import, pairing, deleting a type) are **kept separately** from the 14.

## Facts that shape it

- The calendar is one Automerge document, `caldr.automerge`; `device.json` holds the device's pairing
  key and never belongs in a backup.
- Desktop data: `~/.local/share/com.webry.caldr/`. Phone data: `/data/user/0/com.webry.caldr/`, deleted on
  uninstall; Android's own backup is off on the owner's phone.
- Files an app writes to shared storage (`Documents/`) stay after uninstall, but a reinstalled caldr can
  read them only through the system picker, and rotate them only in a folder the user granted with the
  folder picker.
- Sync already carries the calendar both ways over Noise sessions between paired devices; backup files
  would be a new kind of thing to carry.
- Automerge never forgets: merging an old copy into a newer one changes nothing. Bringing old events back
  means writing new changes (un-deleting, re-adding), which then sync like any edit.

## Decided

- Format: `age`, a published format with a pure-Rust crate that builds for Android; the plaintext is the
  whole `caldr.automerge`.
- Where: desktop `~/Documents/caldr/` (or a folder the user picks); a phone holding copies uses a folder
  the user picks once with the folder picker.
- File name: `caldr-<date>.age` (plus the backup device's name).
- Key: **a key pair that protects only the backups**. Devices hold the public half (it can only lock);
  the private half is shown once as 24 words and as a file, then caldr forgets it; restoring asks for it.
- The backup device is **the user's choice** in Settings (the owner will pick the desktop); another device
  takes over by being chosen there.
- Snapshots before risky steps: **the last 3**, encrypted alike, in the backup folder, apart from the 14.

## Open questions

1. Restore with sync running, proposed: "bring back what is missing" (un-delete and re-add from the
   backup, synced to every device) for everyday mistakes, and "start from this backup" on an empty
   install for disasters. Not yet confirmed by the owner.
2. How opt-in copies travel: as a new message kind over the existing sync session, and where a phone
   keeps them (the folder picker).

## Done when

To be written once the questions are settled.
