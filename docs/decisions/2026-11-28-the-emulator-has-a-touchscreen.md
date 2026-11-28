# The emulator has a touchscreen

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a21f28-2a18-755a-920e-48471960f791

## Context

The `caldr` AVD runs headless (`-no-window`). Headless, emulator 37.3 gives the guest no touchscreen:
`getevent` lists only the power button and a keyboard, although the AVD says `hw.screen=multi-touch`.
`input tap` still works, because it injects events without a device. But the WebView reports
`pointer: none`, so caldr's `phone` variant (a coarse pointer, narrower than `sm`) never applied.
Every phone shot showed the narrow desktop layout: a `<select>` for the view and the day controls at
the top. A real phone has a touchscreen and gets the bottom bar.

## Options

- **Give the emulator a touchscreen**: `-qemu -device virtio_input_multi_touch_pci_1`, the device a
  windowed emulator adds itself. The guest's own `virtio_input_multi_touch_1.idc` makes it the
  display's touchscreen, and the WebView reports `pointer: coarse` as a phone's does.
- **Detect the phone without the pointer**, for example with `hover: none`: then the emulator would
  match without a device. But the variant would follow the harness rather than phones. A pointer of
  `none` is also what a TV or a keyboard-only device reports, and neither should get a touch layout.

## Decision

The emulator gets the touchscreen. The harness exists to show what a phone shows, so the emulator
changes and the app does not. `scripts/emulator` adds the device when it starts the AVD. It refuses to
go on with an emulator that has no touchscreen, such as one started by hand, so a shot never
silently shows the wrong layout.

## Consequences

- `scripts/android-tests/phone-layout.steps` taps Month and Week as buttons. It fails on an emulator
  without the device, because the `<select>` shows neither.
- An emulator already running without the device must be stopped once (`just emulator-stop`).
- If a later emulator adds the touchscreen headless by itself, the flag can go. The check stays.
