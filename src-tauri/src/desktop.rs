//! The desktop's tray and window: caldr keeps running in the tray when its window closes (while that
//! setting is on), so reminders can still fire, and it can start at login straight into the tray.
//!
//! Without a tray there is no way back to a hidden window, so the window is never hidden then: closing
//! it quits, and a start at login shows it. On Linux the tray is a D-Bus status notifier item (ksni); a
//! desktop with no tray host (GNOME without its app indicator extension, a bare X server) has none.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, DragDropEvent, Manager, Runtime, Window, WindowEvent};

use crate::settings::DeviceState;

/// What a start at login passes, so caldr starts in the tray with its window hidden.
pub const HIDDEN_ARG: &str = "--hidden";

const TRAY: &str = "main";
const SHOW: &str = "show";
const QUIT: &str = "quit";

/// Adds the tray icon where the system can show one, then shows the window unless caldr started at
/// login into a working tray that the window closes to.
pub fn setup(app: &App, close_to_tray: bool) -> tauri::Result<()> {
    let tray = add_tray(app);
    let hidden = tray && close_to_tray && std::env::args_os().any(|arg| arg == HIDDEN_ARG);
    if !hidden {
        for window in app.webview_windows().into_values() {
            window.show()?;
        }
    }
    Ok(())
}

/// Dev builds: `CALDR_DEV_ROUTE=/week/2026-11-23` (or `/month/2026-11`, `/import`, `/settings`) opens
/// the window at that address instead of `/`, so `just shot` shows any page without clicking its way
/// there. The app's asset protocol answers every address with `index.html`.
#[cfg(debug_assertions)]
pub fn open_route_from_env(app: &App) {
    let Ok(route) = std::env::var("CALDR_DEV_ROUTE") else {
        return;
    };
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let opened = window.url().and_then(|base| {
        let url = base.join(&route).map_err(tauri::Error::InvalidUrl)?;
        // `tauri://` is not a special scheme, so `Url::origin` never compares equal: compare the parts.
        if (url.scheme(), url.host_str(), url.port())
            != (base.scheme(), base.host_str(), base.port())
        {
            eprintln!("caldr: {route} is not an address in the app");
            return Ok(());
        }
        window.navigate(url)
    });
    if let Err(error) = opened {
        eprintln!("caldr: couldn't open {route}: {error}");
    }
}

/// Closing the window hides it to the tray while there is one and that setting is on; otherwise the
/// window closes and caldr quits. A calendar file dropped on it goes to the import page.
pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    let api = match event {
        WindowEvent::CloseRequested { api, .. } => api,
        WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
            return crate::transfer::dropped(window, paths);
        }
        _ => return,
    };
    let app = window.app_handle();
    let to_tray = app.tray_by_id(TRAY).is_some()
        && app
            .try_state::<DeviceState>()
            .is_some_and(|device| device.lock().settings().close_to_tray);
    if to_tray {
        api.prevent_close();
        if let Err(error) = window.hide() {
            eprintln!("caldr: couldn't hide the window: {error}");
        }
    }
}

/// macOS: clicking caldr in the Dock brings a hidden window back.
#[cfg(target_os = "macos")]
pub fn on_run_event<R: Runtime>(app: &AppHandle<R>, event: tauri::RunEvent) {
    if let tauri::RunEvent::Reopen { .. } = event {
        show(app);
    }
}

/// Whether the tray icon was added.
fn add_tray(app: &App) -> bool {
    let Some(icon) = app.default_window_icon().cloned() else {
        return false;
    };
    let menu = || {
        let show = MenuItem::with_id(app, SHOW, "Show caldr", true, None::<&str>)?;
        let quit = MenuItem::with_id(app, QUIT, "Quit", true, None::<&str>)?;
        Menu::with_items(app, &[&show, &quit])
    };
    let added = menu().and_then(|menu| {
        TrayIconBuilder::with_id(TRAY)
            .icon(icon)
            .tooltip("caldr")
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(|app, event| match event.id.as_ref() {
                SHOW => show(app),
                QUIT => app.exit(0),
                _ => {}
            })
            // Linux sends no clicks, only the menu.
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    show(tray.app_handle());
                }
            })
            .build(app)
    });
    match added {
        Ok(_) => true,
        Err(error) => {
            eprintln!("caldr: no tray here, so closing the window quits: {error}");
            false
        }
    }
}

/// Brings the window back: from the tray, the Dock, or a second launch of caldr.
pub fn show<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if let Err(error) = window
        .unminimize()
        .and_then(|()| window.show())
        .and_then(|()| window.set_focus())
    {
        eprintln!("caldr: couldn't show the window: {error}");
    }
}
