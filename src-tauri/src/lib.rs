//! Tauri shell: opens the calendar document in the app's data folder and answers the frontend's
//! commands. Domain rules live in `caldr-core`, the file in `caldr-store`.

#[cfg(feature = "bindings")]
mod bindings;
mod commands;
mod error;
mod places;
#[cfg(desktop)]
mod theme;
mod zones;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use caldr_store::Store;
use tauri::Manager;

#[cfg(feature = "bindings")]
pub use bindings::export_bindings;

const DOCUMENT_FILE: &str = "caldr.automerge";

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
    let result = tauri::Builder::default()
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .invoke_handler(commands.invoke_handler())
        .setup(|app| {
            #[cfg(desktop)]
            theme::follow_system(app)?;
            let folder = app.path().app_data_dir()?;
            std::fs::create_dir_all(&folder)?;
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
        .run(tauri::generate_context!());
    if let Err(error) = result {
        eprintln!("caldr stopped: {error}");
        std::process::exit(1);
    }
}
