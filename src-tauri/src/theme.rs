//! The window's own background, which shows before the page paints and while the window resizes:
//! it follows the system theme as the page does, so a dark desktop never sees a white frame. The
//! config creates the window hidden; it appears once painted. On Android the webview is transparent
//! (`tauri.android.conf.json`) and the activity's `DayNight` background shows through instead.

use tauri::window::Color;
use tauri::{App, Manager, Theme, WebviewWindow, WindowEvent};

/// `--background` in `frontend/src/styles.css`, light and dark: change them together.
const LIGHT: Color = Color(0xfb, 0xfb, 0xfc, 0xff);
const DARK: Color = Color(0x17, 0x17, 0x1a, 0xff);

/// Paints every window for the current theme and shows it, then repaints it on each theme change.
pub fn follow_system(app: &App) -> tauri::Result<()> {
    for window in app.webview_windows().into_values() {
        if let Err(error) = window.theme().and_then(|theme| paint(&window, theme)) {
            eprintln!("caldr: couldn't paint the window for the theme: {error}");
        }
        window.show()?;
        let painted = window.clone();
        window.on_window_event(move |event| {
            if let WindowEvent::ThemeChanged(theme) = event
                && let Err(error) = paint(&painted, *theme)
            {
                eprintln!("caldr: couldn't repaint the window for the new theme: {error}");
            }
        });
    }
    Ok(())
}

fn paint(window: &WebviewWindow, theme: Theme) -> tauri::Result<()> {
    let color = match theme {
        Theme::Dark => DARK,
        _ => LIGHT,
    };
    window.set_background_color(Some(color))
}

#[cfg(test)]
mod tests {
    use super::{Color, DARK, LIGHT};

    const STYLES: &str = include_str!("../../frontend/src/styles.css");

    fn hex(Color(r, g, b, _): Color) -> String {
        format!("--background: #{r:02x}{g:02x}{b:02x};")
    }

    #[test]
    fn window_colours_match_the_page_background() {
        for color in [LIGHT, DARK] {
            let line = hex(color);
            assert!(STYLES.contains(&line), "styles.css lacks `{line}`");
        }
    }
}
