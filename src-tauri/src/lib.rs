//! Tauri shell: opens the calendar document in the app's data folder and answers the frontend's
//! commands. Domain rules live in `caldr-core`, the file in `caldr-store`.

#[cfg(feature = "bindings")]
mod bindings;
mod commands;
#[cfg(desktop)]
mod desktop;
mod error;
mod places;
mod settings;
#[cfg(desktop)]
mod theme;
mod zones;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use caldr_store::{Device, Store};
use tauri::Manager;

#[cfg(feature = "bindings")]
pub use bindings::export_bindings;

const DOCUMENT_FILE: &str = "caldr.automerge";
/// This device's own state, beside the document and never synced.
const DEVICE_FILE: &str = "device.json";

/// The open document, cloned into the blocking worker each command runs on.
#[derive(Clone)]
struct Shared(Arc<Mutex<Store>>);

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Store> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let commands = commands::specta_builder();
    let builder = tauri::Builder::default();
    // First, so a second launch hands over to the running caldr before anything else starts: two
    // processes saving the same document would overwrite each other's changes.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
        desktop::show(app);
    }));
    let builder = builder.plugin(
        tauri_plugin_opener::Builder::new()
            .open_js_links_on_click(false)
            .build(),
    );
    // macOS registers a Launch Agent, the plugin's default.
    #[cfg(desktop)]
    let builder = builder
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .app_name("caldr")
                .arg(desktop::HIDDEN_ARG)
                .build(),
        )
        .on_window_event(desktop::on_window_event);
    let built = builder
        .invoke_handler(commands.invoke_handler())
        .setup(|app| {
            let folder = app.path().app_data_dir()?;
            std::fs::create_dir_all(&folder)?;
            let device = Device::open(folder.join(DEVICE_FILE));
            if let Some(refusal) = device.refusal() {
                eprintln!("caldr: {refusal}");
            }
            #[cfg(desktop)]
            {
                theme::follow_system(app);
                desktop::setup(app, device.settings().close_to_tray)?;
            }
            app.manage(settings::DeviceState::new(device));
            let store = Store::open(folder.join(DOCUMENT_FILE), zones::SystemZones)?;
            app.manage(Shared(Arc::new(Mutex::new(store))));
            app.manage(places::Photon::new()?);
            // Dev builds print the frontend's navigation timings (`nav-timing …`) to the terminal.
            #[cfg(debug_assertions)]
            tauri::Listener::listen_any(app, "nav-timing", |event| {
                println!("{}", event.payload().trim_matches('"'));
            });
            Ok(())
        })
        .build(tauri::generate_context!());
    match built {
        #[cfg(target_os = "macos")]
        Ok(app) => app.run(desktop::on_run_event),
        #[cfg(not(target_os = "macos"))]
        Ok(app) => app.run(|_, _| {}),
        Err(error) => {
            eprintln!("caldr stopped: {error}");
            std::process::exit(1);
        }
    }
}
