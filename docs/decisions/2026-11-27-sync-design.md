# Sync design

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21d27-87f3-74b5-a339-1315eb18c0fc
- Supersedes: 2026-11-26-lan-sync-stack

## Context

Devices sync on the LAN with no server, Android included. Two documents created apart cannot merge
(their `events` maps share a root key; a merge keeps one). A paired device can be lost or its key
stolen, so what a paired peer sends is not trusted to be well formed. Versions: snow 0.10.0, spake2
0.4.0 (not independently audited), automerge 0.12.0, tokio 1.54; mdns-sd 0.22 comes next slice.

## Options

- **TLS with pinned self-signed certificates**: certificates to make and pin, and no answer for a
  typed code. Noise pins raw keys, which is the model.
- **Noise KK for sessions**: the caller must name itself in clear before message 1. **IK** (chosen)
  carries the caller's key encrypted in message 1, so an unknown key is refused before any reply.
- **The typed code as a Noise PSK**: whoever plays the other side tests all 10⁸ codes offline.
  **SPAKE2 first** (chosen): one online guess per connection.
- **Merging documents at pairing**: loses one side's events. **Adopting** (chosen).
- **Persisting Automerge's sync state per peer**: one round trip saved, document state in
  `device.json`. Not persisted; a fresh state costs one Bloom filter.

## Decision

**Keys.** An X25519 pair per device in `device.json` (owner-only on Unix, also made so on opening;
left out of Android backups so a restored phone does not clone the identity: the rules live under
`src-tauri/gen/android` and must be restored if `tauri android init` regenerates it), with the
paired devices; never in the document. A `device.json` that does not read refuses sync. A stolen one
lets its holder pass as that device (read and change the calendar) until it is unpaired, which also
ends its running sessions; no past session decrypts (ephemeral keys). Secrets are not zeroed in
memory: whoever reads this process's memory can read the file.

**Handshakes.** Sessions `Noise_IK_25519_ChaChaPoly_BLAKE2s`, pairing `Noise_XXpsk3_…`; the first
frame (version, purpose) is the prologue. No rekeying: each connection has fresh ephemerals.

**Pairing.** The showing device opens a window: a 32-byte secret and an 8-digit code, 5 minutes. The
QR holds `caldr://pair?key=…&secret=…&addr=…`; the secret is the PSK and the scanner checks the key.
The code goes through SPAKE2; its first two digits are a nameplate discovery advertises, the other
six are secret, and 3 wrong codes close the code: 3 in 10⁶ per window. Wrong codes do not close the
QR, whose secret cannot be guessed. A pairing pairs only if the window is still open when its
handshake ends (one held open must not pair later), and the first to pair closes it. A typed code
goes only to the one device advertising its nameplate: when several do, joining is refused before
any is dialed, as each would get a guess.

**Adoption.** The joining device adopts; the showing device creates `types` and `events` first. Its
own types are copied in by id, or become a shown type alike in name (case aside), colour and default
reminder, so no reminder changes silently. Its untouched first type, in a document with no events
(the one import takes over), is left out: an empty device would otherwise add a second "Personal"
beside a recoloured one. Its events are copied by id; one the document already has
(by id or imported `UID`) gains the check-offs and changed occurrences it lacks. A device paired with
others refuses to join another group until it unpairs them: they would meet a document they never
held. The `events` map's id names the document; sessions check it under the store lock on every
message, so nothing crosses after a switch.

**Untrusted input.** Before Automerge sees a peer's message: Bloom filters are checked (one with no
bits divides by zero, release builds abort on panic), hash lists are short with no hash twice (one
asked for twice panics), columns per chunk are few, compressed data must inflate within a bound,
and bundles are refused (Automerge's sync never sends one, and inflates its columns unchecked), as
is an author on any change but an actor's first (Automerge asserts it is the first and panics).
After a merge, the root maps must be the same, types must list and touched events read; otherwise
the merge is undone (the saved file read again: at 10 000 events 230 ms against 720 ms rebuilding
from changes) before it is saved or passed on. Messages are at most 16 MiB, with 30 s at most
between two frames of one. Unauthenticated connections: 10 s per step to hello, 8 at once.

**Session.** 2-byte length frames up to 65 535 bytes; messages cut into Noise messages with a
more/last byte. A JSON hello, then Automerge sync until both hold the same, then a push on every local
change and merge (so a chain converges). Reading and writing run apart: when both sides push large
messages, each still reads, so neither waits on the other. A merge reindexes only what it touched,
saves, and is told.

**Delete against edit.** Soft delete wins: `deleted_at` and the edits are different keys, both stay,
and undo brings the event back edited. A purge (30 days) drops edits from a device offline longer.

**Discovery.** mDNS `_caldr._tcp`, TXT `pair=<nameplate>` while a window is open; the instance name
is half the public key, which tracks a device across networks, accepted for a LAN calendar. Where
multicast is blocked, the addresses from the QR and from every hello.

**Android in the background.** Open decision 1: sync while open plus WorkManager every 15 minutes
(a later slice). No foreground service.

**Saves stay whole.** Release, this desktop, one change per event and two edits each: 1 000 events
(26 kB) merge one edit in 2.1 ms with its save, a whole save 1.6 ms, open 35 ms; 10 000 (259 kB)
21 ms, 18 ms, 360 ms. Below a few thousand events a phone 4-5 times slower merges and saves in
about 10 ms; at 10 000 it nears 100 ms, on a blocking thread, never the UI's. Incremental saves
would add compaction and a second load path for a size few calendars reach.

## Consequences

The next slice adds TCP, mDNS and Tauri commands over `Engine`. Revisit saves when a phone measures
over 100 ms per merge, or the Bloom and inflate guards when automerge checks them itself.
