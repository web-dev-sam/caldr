//! Android's side of sync, in caldr's Kotlin `SyncPlugin`: it holds a `MulticastLock` while caldr is
//! in the foreground (Android drops multicast otherwise, and discovery with it), names the phone
//! as its owner set it, and asks for the local network permission Android 17 requires.

use serde::Deserialize;
use tauri::plugin::{PluginHandle, TauriPlugin};
use tauri::{AppHandle, Manager, Wry};

use super::Node;

struct SyncPlugin(PluginHandle<Wry>);

pub(crate) fn plugin() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::new("caldr-sync")
        .setup(|app, api| {
            let handle = api.register_android_plugin("com.webry.caldr", "SyncPlugin")?;
            app.manage(SyncPlugin(handle));
            Ok(())
        })
        .build()
}

/// Names the phone as Android does, and asks for the local network once this phone has paired
/// devices to reach; both wait on Kotlin, so on a blocking thread.
pub(super) fn start(app: &AppHandle, node: &Node) {
    let (app, node) = (app.clone(), node.clone());
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(name) = device_name(&app) {
            node.set_default_name(&name);
        }
        if !node.status().devices.is_empty() && !local_network(&app) {
            eprintln!("caldr sync: no permission to reach the local network");
        }
    });
}

fn device_name(app: &AppHandle) -> Option<String> {
    #[derive(Deserialize)]
    struct Answer {
        name: String,
    }
    let plugin = app.try_state::<SyncPlugin>()?;
    match plugin.0.run_mobile_plugin::<Answer>("deviceName", ()) {
        Ok(answer) => Some(
            answer
                .name
                .trim()
                .chars()
                .take(caldr_sync::MAX_NAME)
                .collect(),
        )
        .filter(|name: &String| !name.is_empty()),
        Err(error) => {
            eprintln!("caldr sync: couldn't read the phone's name: {error}");
            None
        }
    }
}

/// Asks for the local network permission unless decided, and answers whether it is granted.
pub(super) fn local_network(app: &AppHandle) -> bool {
    #[derive(Deserialize)]
    struct Answer {
        granted: bool,
    }
    let Some(plugin) = app.try_state::<SyncPlugin>() else {
        return false;
    };
    match plugin
        .0
        .run_mobile_plugin::<Answer>("ensureLocalNetwork", ())
    {
        Ok(answer) => answer.granted,
        Err(error) => {
            eprintln!("caldr sync: couldn't ask for the local network: {error}");
            false
        }
    }
}
