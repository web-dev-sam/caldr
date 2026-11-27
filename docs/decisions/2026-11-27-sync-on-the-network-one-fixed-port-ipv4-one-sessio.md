# Sync on the network: one fixed port, IPv4, one session per device

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21d8a-9462-7748-8e7c-26085934ce54

## Context

The sync design leaves sockets to the app. A paired device keeps the addresses the other said in
hello and in the QR code, for networks where multicast is blocked; those are only good while the
port stays the same. Two devices that find each other at once both dial. Android drops multicast
without a `MulticastLock`, and from Android 17 (caldr targets SDK 37) blocks the local network
until the person grants `ACCESS_LOCAL_NETWORK`.

## Options

- **Any free port each start**, discovery carrying it: every saved address is stale after a
  restart, so the fallback never works. **Fixed port 47100** (chosen, unassigned by IANA), any free
  port only when another program holds it (logged; discovery and the next hello carry the new one).
- **A port for pairing and one for sessions**: two listeners, two firewall rules on macOS. One port
  answers both; the first frame says which.
- **IPv6 as well**: link-local addresses need the interface named to dial, and every home network
  has IPv4. IPv4 only (chosen), listener and discovery alike.
- **Two sessions with one device resolved by "newest wins"**: in a race both sides drop the other's
  newest and loop. **A rule both sides compute alone** (chosen): the same direction replaces the old
  one (whoever dialed again lost it); else the one the lower key dialed stays unless the running one
  is older than 10 s (a race ends within seconds, a device dialing a settled session has lost it).
- **Dial every few seconds forever**: wasteful for a device that is away. Backoff from 1 s doubling
  to 60 s, reset after a session that ran 30 s; discovery finding the device dials at once.
- **Detect dead links in the protocol (pings)**: a protocol change on both sides. TCP keepalive
  (30 s idle, 10 s probes, 3 probes) plus `TCP_USER_TIMEOUT` 60 s on Linux and Android end a
  half-open link within about a minute.

## Decision

As chosen above. Incoming connections are also capped at 2 per address before hello, beside the
engine's 8 in all, and one that sends nothing has 2 s for its first frame, so one device cannot keep
a phone out for long. The per-address cap counts addresses, not devices: one machine holding many
addresses on the LAN gets 2 on each, up to the engine's 8; only the 2 s limit bounds that. Addresses
anyone can announce (mDNS, hello, a QR code) are dialed only if usable on a LAN (no loopback,
unspecified, multicast, broadcast or link-local, no port 0), at most the hello's limit, and a dial
to several keeps the first that completes the handshake, not the first that accepts TCP. Discovery
keeps at most 64 unpaired devices, and refused connections are logged once a minute per address.
The Android permission is asked when the pairing page calls `ensure_local_network_permission`, and
at start once a device is paired.

## Consequences

Measured on this desktop, loopback, debug build, two app stacks with their own folders: pairing by
code 123 ms, an event made on one merged on the other in 2.2 ms (median of 20), a restart of one
reconnected by its saved address 45 ms after it opened and converged 5.3 ms later. With real mDNS
on this machine's LAN, finding the device showing a code and pairing took 0.9 s. Revisit IPv6 when a
network without IPv4 shows up, and the port if 47100 meets another program in practice.
