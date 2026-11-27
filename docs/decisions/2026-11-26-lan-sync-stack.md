# LAN sync stack

- Status: superseded by 2026-11-27-sync-design
- Date: 2026-11-26
- Trace: none (picked in the first scaffold, commit efb09f5, before records existed)

## Context

Sync is meant to run on the local network, found through DNS-based discovery. The first scaffold added
`mdns-sd` 0.21 (discovery), `snow` 0.10 (Noise protocol transport), `qrcode` 0.14 (pairing by QR code)
and `tokio` 1.53 (async networking), with no code using them yet. The reasons were not written down.

## Options

To be compared when sync is designed.

## Decision

None yet. The dependencies were removed from the manifests until a crate uses them; cargo warns about
unused workspace dependencies.

## Consequences

The sync design starts here: confirm or replace each piece, then mark this record accepted or superseded.
