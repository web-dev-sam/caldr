//! Dev builds open at a start route given from outside, so the screenshot scripts show any page
//! without tapping their way there: `CALDR_DEV_ROUTE=/week/2026-11-23` on the desktop (`just shot`),
//! the start intent's `route` extra on Android (`am start … --es route /week/2026-11-23`, read by the
//! Kotlin `DevPlugin` of the debug APK alone; `just android-shot`). Also `/month/2026-11`, `/import`,
//! `/settings`. The app's asset protocol answers every address with `index.html`. On Android the
//! intent's `scan` extra also hands over what a QR code holds, as if the camera had read it
//! (`just sync-emulator-check`, see `crate::sync::join_scanned`).

use tauri::{Runtime, Url, Webview};

/// Navigates `webview`, showing `base`, to `route`, an address inside the app.
fn open<R: Runtime>(webview: &Webview<R>, base: &Url, route: &str) {
    let opened = base
        .join(route)
        .map_err(tauri::Error::InvalidUrl)
        .and_then(|url| {
            // `tauri://` is not a special scheme, so `Url::origin` never compares equal: compare the parts.
            if (url.scheme(), url.host_str(), url.port())
                != (base.scheme(), base.host_str(), base.port())
            {
                eprintln!("caldr: {route} is not an address in the app");
                return Ok(());
            }
            webview.navigate(url)
        });
    if let Err(error) = opened {
        eprintln!("caldr: couldn't open {route}: {error}");
    }
}

/// The desktop: the window opens at `CALDR_DEV_ROUTE` instead of `/`.
#[cfg(desktop)]
pub fn open_from_env(app: &tauri::App) {
    use tauri::Manager;
    let Ok(route) = std::env::var("CALDR_DEV_ROUTE") else {
        return;
    };
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    match window.url() {
        Ok(base) => open(window.as_ref(), &base, &route),
        Err(error) => eprintln!("caldr: couldn't open {route}: {error}"),
    }
}

/// Android: once the first page has loaded (the WebView has no address before), asks `DevPlugin` for
/// the start intent's `route` and `scan` extras, opens the route and joins the scanned device.
/// Kotlin answers on the UI thread, so the question waits on a blocking thread.
#[cfg(target_os = "android")]
pub fn plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    use std::sync::atomic::{AtomicBool, Ordering};

    use tauri::plugin::PluginHandle;
    use tauri::webview::PageLoadEvent;
    use tauri::{Manager, Wry};

    struct DevPlugin {
        kotlin: PluginHandle<Wry>,
        asked: AtomicBool,
    }

    #[derive(serde::Deserialize)]
    struct Answer {
        route: Option<String>,
        scan: Option<String>,
    }

    tauri::plugin::Builder::new("caldr-dev")
        .setup(|app, api| {
            let kotlin = api.register_android_plugin("com.webry.caldr", "DevPlugin")?;
            app.manage(DevPlugin {
                kotlin,
                asked: AtomicBool::new(false),
            });
            Ok(())
        })
        .on_page_load(|webview, payload| {
            if payload.event() != PageLoadEvent::Finished {
                return;
            }
            // Only the first page: the route's own load finishes here too.
            match webview.try_state::<DevPlugin>() {
                Some(plugin) if !plugin.asked.swap(true, Ordering::Relaxed) => {}
                _ => return,
            }
            let (webview, base) = (webview.clone(), payload.url().clone());
            tauri::async_runtime::spawn_blocking(move || {
                let Some(plugin) = webview.try_state::<DevPlugin>() else {
                    return;
                };
                match plugin.kotlin.run_mobile_plugin::<Answer>("startExtras", ()) {
                    Ok(Answer { route, scan }) => {
                        if let Some(route) = route {
                            open(&webview, &base, &route);
                        }
                        if let Some(uri) = scan {
                            let app = webview.app_handle().clone();
                            tauri::async_runtime::spawn(crate::sync::join_scanned(app, uri));
                        }
                    }
                    Err(error) => eprintln!("caldr: couldn't read the start extras: {error}"),
                }
            });
        })
        .build()
}
