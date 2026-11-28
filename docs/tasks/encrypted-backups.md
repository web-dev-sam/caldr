# Encrypted backups that survive an uninstall

Written 2026-11-28 from a conversation with the owner. Ready: the owner approved every decision below.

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
- Restore: **"Bring back what's missing"** for everyday mistakes (un-delete and re-add what the backup has
  and the calendar lacks, as new changes that sync to every device; events changed since keep their
  current version), and **"Start from this backup"** on an empty install after a disaster.
- Opt-in copies travel as a new kind of message over the existing sync session; a phone keeps them in a
  folder it was granted with the folder picker.

## Status

- Slice 1 done: `a65fb30` (two security reviews, blockers fixed; `just check`, `just check-head`,
  `just sync-check`). Records: `2026-11-28-backups-live-in-a-crate-of-their-own-on-age`,
  `2026-11-28-the-backup-key-is-shown-as-bip39-words-of-the-age`,
  `2026-11-28-backup-files-are-named-by-their-utc-minute-and-rot`.
- Slice 2 done: `1a9f525` (two reviews, blockers fixed; `just check`, `just check-head`, full
  `just android-test` 24/24 before the last review round, `backup-key-made-on-phone.steps` after it).
  The backup device asks before using a key changed elsewhere (orchestrator's call, owner may revisit).
  Records: `2026-11-28-the-backup-device-asks-before-using-a-backup-key-c`,
  `2026-11-28-a-backup-device-without-a-folder-says-so-in-the-ca`. Shots: `/tmp/bk/`.
- Slice 3 done: `9952ac9` (review without blockers, its notes applied; `just check`, `just check-head`,
  full `just android-test` 25/25). Record `2026-11-28-a-phone-backs-up-to-a-folder-tree-it-was-granted-t`.
  A reinstall forgets the folder with `device.json`, so it asks "Choose a folder…"; "Choose the folder
  again…" is for a folder that can no longer be reached. A provider that can't rename makes every write
  fail (logged, not shown). Shots: `/tmp/bf/shots/`.
- Open for the owner:
  - A changed or unsaved key shows only on the Backups page and the Settings row; backups stop quietly.
  - "Make a new key" replaces the key on every device with one tap.
  - Android Back during a restore leaves the page rather than stepping back.
  - The pairing snapshot on the device showing the code runs inside the other side's 10 s handshake; a
    hung backup folder could time pairing out.
- Slice 4 in progress, **uncommitted in the tree** (stopped mid-edit 2026-11-28 when the session ran out):
  wire kinds 3-5 in `crates/sync` (copies in ≤63 KiB parts, ≤4 unacknowledged), `crates/backup`
  `folder/copies.rs`, `keeps_copies` in `device.json`, `src-tauri/src/backup/copies.rs`, `set_keep_copies`,
  a Copies section on the Backups page, `scripts/copies-check` (`just copies-check`), record
  `2026-11-28-backup-copies-travel-in-parts-over-the-sync-sessio`. Before the stop: `just check`,
  `just sync-check` and one `just copies-check` passed (one earlier pairing flake, cause unknown).
  Edits after that point are unchecked. To finish: run `just check` first and fix what the interrupted
  edits broke; a timeout for a peer that never acknowledges; "Last copy" updating when a copy lands;
  plain wording for an unknown backup device; shared `components/switch.ts`, `Change.Saving` as one
  union, `missingFolderLine` and `domain/ago.ts` reused, a story test for the toggle; a phone proof (a
  phase in `sync-emulator-check`: the emulator keeps copies in a picked folder); `just shot --dark` and
  `just android-shot` of the copy state; `just copies-check` 3x; full `just android-test`; then a
  security review of the new wire messages before committing.

## Slices

Slices run one after another; each leaves the app working.

### 1. The key and the backups, in Rust

- The backup key pair: made on request, the public half stored in the calendar document (synced), the
  private half returned once as 24 words and as text for a file; never stored. Words or file restore it.
- The backup device: a choice stored in the calendar document (synced), naming one device.
- On the backup device: a backup when caldr opens and the last is over 24 h old; 14 kept, oldest deleted;
  a snapshot before import, pairing and deleting a type, 3 kept apart. Desktop folder `~/Documents/caldr/`
  (changeable). Files written whole (temp file, then rename), never half.
- Restore in both modes, given a file and the words or key file.
- Tests: encrypt and decrypt round trip; wrong key refused with a plain error; rotation at 14 and 3;
  "bring back what's missing" after a delete synced to a second store; "start from this backup" on an empty
  store. Records for the crate and words choices.

### 2. Settings: the key, the backup device, the backups

- Settings shows the backup state: no key yet / key made, not saved / backing up on <device>, last backup.
- Making the key shows the 24 words with Copy and Save as file, and "I saved it". Until then a quiet
  reminder stays.
- Choosing the backup device; changing the folder on the desktop.
- Restore: pick a file, enter the words or load the key file, see the backup's date and event count,
  choose the mode.
- Touch and keyboard paths; phone sheet; `just shot` and `just android-shot` light and dark.

### 3. Android: the backup folder

- On a phone chosen as backup device, or keeping copies: the folder picker once, the permission kept;
  writing and rotating through it; a reinstall asks again. Proven on the emulator with steps, including a
  backup surviving `adb uninstall` and restoring after a reinstall.

### 4. Copies on other devices

- A device can opt in to keep copies: the backup device sends each new backup over the sync session; the
  copy device stores it in its folder and rotates alike. Proven with `just sync-check` style two-app
  test and on the emulator.

## Done when

Every slice is committed with `just check` and `just android-test` green, its reviewer's blockers fixed,
screenshots looked at, and the **Status** above lists each commit.
