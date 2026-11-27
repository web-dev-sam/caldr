# The tray only where it can load

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21b52-68af-750c-ae11-cb5086d9f295

## Context

On desktop caldr keeps running after its window closes, so reminders can fire (decision
`2026-11-27-how-reminders-are-delivered`). The only way back to a hidden window is the tray, or launching
caldr again. Tauri's Linux tray (tray-icon with `libappindicator`) dlopens `libayatana-appindicator3.so.1`
or `libappindicator3.so.1` when first used and panics if neither loads; release builds abort on panic.
Distributions ship it as an optional package, and even when it loads, GNOME without its AppIndicator
extension draws no icon, so a hidden window has no way back.

## Options

- **Depend on the library** (package requirement): a missing package aborts caldr at start.
- **dlopen the library first, skip the tray if it fails**: one `unsafe` call and `libloading`; still hides
  the window on a desktop that loads the library but draws no tray.
- **tray-icon's `ksni` backend**: the tray is a D-Bus StatusNotifierItem, no C library; registering fails
  when no tray host (StatusNotifierWatcher) runs. Pulls `ksni` and its zbus stack, on Linux only.
- **No tray on Linux**: drops background reminders where most desktops could show them.

## Decision

`ksni` on Linux: caldr depends on tray-icon with that feature for Linux targets, and with both backends
enabled tray-icon picks ksni. It answers the question that matters, whether a tray host is there to show
the icon, instead of whether a library loads, and needs no `unsafe`. When the tray cannot be built the
window is never hidden: closing it quits, and a start at login (`--hidden`) shows it. Checked under xvfb
with a D-Bus session: no host gives no tray, the window shows and closing quits; with a minimal watcher the
item registers and closing hides the window.

Hiding on close is on by default where there is a tray, since reminders are the reason caldr stays
running; it remains a setting for a host that registers items but shows nothing. A second launch hands
over to the running caldr (`tauri-plugin-single-instance`), which shows its window, so two processes never
save the same document. Device settings live in `device.json`; one that does not read whole, or comes from
a newer layout, is refused and left untouched: caldr runs on the defaults and refuses changes until it
reads again.

## Consequences

No Linux setup aborts caldr for want of a tray, and tauri's libappindicator code is compiled but unused.
A tray host that starts after caldr is not noticed until the next start. Revisit if tauri exposes the
backend choice itself or tray-icon drops the libappindicator panic.
