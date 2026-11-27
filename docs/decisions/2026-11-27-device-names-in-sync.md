# Device names in sync

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21d8a-9462-7748-8e7c-26085934ce54

## Context

Each device says a name in hello, and the other lists it among its paired devices (at most 64
characters). The pairing page needs something a person recognises without typing anything first.

## Options

- **Ask for a name while pairing**: one more field on the one screen that should be quick.
- **The public key's device id**: unique, unreadable.
- **The system's name** (chosen): the computer's hostname (`.local` cut off on macOS); on a phone
  the name its owner gave it in Android's settings (`Settings.Global.DEVICE_NAME`), else the model.
  It follows the system until the person renames the device (`rename_device`), which is then kept in
  `device.json`; an empty name is refused.

## Decision

The system's name, renamable. A rename reaches paired devices with the next hello; a running
session keeps the old name until it reconnects.

## Consequences

No setting to fill before pairing. Two phones of the same model with default names look alike
until one is renamed.
