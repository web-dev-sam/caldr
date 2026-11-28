# The emulator pairs from the QR link handed over as a scan

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a22049-e64b-7094-8fc1-e37e233d3ec1

## Context

`just sync-emulator-check` has to pair the desktop debug app (on a virtual display) with the `caldr`
emulator, unattended and repeatably, through what M5 committed: the desktop shows a code and a QR
code, the phone scans it with the barcode-scanner plugin and joins. The emulator's camera could in
principle see the QR code as a poster in its virtual scene (`-camera-back virtualscene
-virtualscene-poster wall=<png>`). Against it:

- the poster is fixed when the emulator boots, while every QR code holds a fresh secret that lasts
  five minutes, so each run would restart the emulator between showing the code and scanning it;
- the scene's camera has to be turned to the wall by hand (the extended controls), which a headless
  emulator has no way to do from a script;
- the plugin uses Play services' unbundled ML Kit barcode model
  (`play-services-mlkit-barcode-scanning`), downloaded on first use.

The APK's frontend is a production build, so a hook in the page (`import.meta.env.DEV`) never runs.

## Options

- **The camera and the poster**: the truest route, but the restart, the framing and the download
  make it slow and flaky at best; not tried.
- **Typing the code**: needs mDNS to find the desktop, and mDNS does not cross the emulator's NAT.
- **The QR code's link handed over as the scan's result** (chosen): the desktop's debug build logs
  the link its QR code is drawn from; the debug APK's start intent takes it as a `scan` extra, read by
  the debug-only Kotlin `DevPlugin`; Rust then does what follows a scan: asks for the local network
  permission, then joins as `join_by_invitation` does (the same function).

## Decision

Hand the link over. Everything after the camera runs as on a phone: Android 17's permission prompt,
dialing the desktop at the QR code's addresses through the NAT, the one session that then carries
both directions. The camera, the barcode plugin and the page's own scan messages are not exercised
by it; scanning a real QR code with a real camera stays the owner's check on the phone.

The local network refusal also moved into Rust while proving the prompt: the permission command
now refuses with `SyncFailure::NoLocalNetwork` and the page shows that, instead of writing its own
sentence.

## Consequences

- No emulator restarts, no network download; the check takes about a minute after the builds.
- A regression in the page's scan path (the camera permission, the scanner's answer) is not caught
  by the emulator; the steps tests `local-network-asked` and `-refused` cover the page up to the
  camera's question.
- Worth revisiting if the emulator gains a scriptable camera feed (an image injected as the camera
  frame) or the scanner a bundled model.
