# Theme follows the system

- Status: accepted
- Date: 2026-11-26
- Trace: omp session 01a219ac-537f-73d5-a30d-4e37e5f006d3
- Supersedes: 2026-11-26-dark-theme-and-lexend-deca-bundled

## Context

The daily-driver requirements ask for a theme that follows the system's light or dark setting; the
earlier record chose dark only. Event blocks are filled with their type's colour, so every type colour
needs a light and a dark shade. All three webviews report the system setting to CSS: WebKitGTK through
GTK (tao sets `gtk-application-prefer-dark-theme` from the desktop portal when the window has no
`theme`), macOS's WKWebView through the app's appearance, Android's WebView through the app's
`DayNight` theme. Before the page paints, the window and webview backgrounds show, and
`backgroundColor` in `tauri.conf.json` is one fixed colour; Tauri cannot set WKWebView's own
background on macOS, only the window's.

## Options

- **Dark only (keep)**: one theme to check, but a dark app on a light desktop and phone, against the
  requirements.
- **Class toggle on `<html>` set by script**: needed only for an in-app override, which is "later" in
  the roadmap; until then a script that can disagree with the media query.
- **`prefers-color-scheme` in CSS**: no script, follows a change at once, tokens chosen per scheme.
- **Window colour from the frontend** (`setBackgroundColor` from the page): runs only after the page has
  loaded, which is after the flash it should prevent, and needs extra capabilities.
- **Window colour from Rust**: set in `setup` before the first frame from the window's theme, again on
  `ThemeChanged`. Android reports no theme, so its webview is made transparent there and the activity's
  `DayNight` background shows instead.

## Decision

`prefers-color-scheme` selects the token set; the window theme stays unset. Rust paints the window with
the theme's background (desktop) or lets the activity's background through (Android), so a dark system
never sees a white frame and a light one never a dark frame. Lexend Deca stays bundled
(`@fontsource-variable/lexend-deca`): offline, one variable file. One accent colour (`--primary`);
type colours are `--type-<name>` fills and `--type-<name>-strong` shades for each scheme.

## Consequences

Every screen must be looked at in both schemes; colours in views come from tokens only, never Tailwind's
palette. The two background colours live in `styles.css` and in `src-tauri/src/theme.rs` and must change
together. On Linux without a desktop portal (bare X sessions, CI) the window colour falls back to light
while WebKitGTK may still read `GTK_THEME`. An in-app override would add a class on `<html>`, a setting,
and `set_theme` on the window.
