//! The tick a finger feels when a long press takes hold on the grid and as a drag steps by 10 minutes.
//! On Android it is the activity's own haptic feedback (caldr's Kotlin `HapticPlugin`), which follows
//! the phone's touch feedback setting and, unlike the page's `navigator.vibrate`, needs no tap on the
//! page first. Elsewhere it does nothing.

use tauri::AppHandle;

use crate::commands::on_worker;
use crate::error::AppError;

/// One haptic tick; nothing where there is no haptic feedback.
#[tauri::command]
#[specta::specta]
pub(crate) async fn tick_haptic(app: AppHandle) -> Result<(), AppError> {
    on_worker(move || {
        tick(&app);
        Ok(())
    })
    .await
}

#[cfg(not(target_os = "android"))]
fn tick(_: &AppHandle) {}

#[cfg(target_os = "android")]
pub(crate) use android::plugin;

#[cfg(target_os = "android")]
use android::tick;

#[cfg(target_os = "android")]
mod android {
    use tauri::plugin::{PluginHandle, TauriPlugin};
    use tauri::{AppHandle, Manager, Wry};

    struct HapticPlugin(PluginHandle<Wry>);

    pub(crate) fn plugin() -> TauriPlugin<Wry> {
        tauri::plugin::Builder::new("caldr-haptic")
            .setup(|app, api| {
                let handle = api.register_android_plugin("com.webry.caldr", "HapticPlugin")?;
                app.manage(HapticPlugin(handle));
                Ok(())
            })
            .build()
    }

    /// Waits on Kotlin, so on a blocking thread. A tick that does not come is not worth an error.
    pub(super) fn tick(app: &AppHandle) {
        let Some(plugin) = app.try_state::<HapticPlugin>() else {
            return;
        };
        if let Err(error) = plugin.0.run_mobile_plugin::<()>("tick", ()) {
            eprintln!("caldr: couldn't tick: {error}");
        }
    }
}
