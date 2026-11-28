# The backup device asks before using a backup key changed elsewhere

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a222d5-e0aa-751a-9a0d-fe66bfffe161

## Context

The backup key's public half and the backup device live in the synced calendar document, so any
paired device can replace them. A paired device that should not (stolen, or a bug) could swap in a
key whose private half it holds: every backup after that opens with its key, not the person's saved
words, and nobody notices until a restore fails. Slice 1's reviews raised it; the orchestrator
decided it for slice 2, and the owner may revisit.

## Options

- **Trust the document**: the backup device locks to whatever key the calendar holds. Nothing to
  answer, but a key changed elsewhere silently makes the saved words useless for new backups.
- **Only the backup device may make a key**: a phone could never make the first key, and the rule
  can't be enforced against a device writing the document anyway.
- **The backup device remembers the key it agreed to and asks before using another** (chosen).

## Decision

The backup device keeps, in its own `device.json` (never synced), the public key it last agreed to
back up to. A different key in the calendar stops its backups and snapshots, and the backups page
says "The backup key was changed on another device. Your saved key won't open new backups." with
"Use the new key" (agree to it; backups resume) and "Make a new key". A key made on the device
itself, and the first key a device with none remembered backs up to, are agreed to without asking:
there is nothing to compare them with. Likewise the device remembers when it was the backup device;
another device chosen elsewhere shows which device backs up now, with "Keep backups on …" or "Back
up on this device".

The reminder to save the words stays in the document (the public key the person said they saved),
so "I saved it" on one device is enough for all; a new key makes it differ, and the reminder returns.

## Consequences

- A key legitimately made on the phone stops the desktop's backups until someone taps "Use the new
  key" there: one tap, and the price of never backing up to a key nobody saved.
- Losing `device.json` forgets the agreed key; the next key is again taken without asking.
- The check lives in `caldr-backup` (`seal` takes the agreed key), so no caller can skip it.
