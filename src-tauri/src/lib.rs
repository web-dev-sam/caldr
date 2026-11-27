//! Tauri shell: opens the calendar document in the app's data folder and answers the frontend's
//! commands. Domain rules live in `caldr-core`, the file in `caldr-store`.

#[cfg(feature = "bindings")]
mod bindings;
mod commands;
#[cfg(desktop)]
mod desktop;
mod error;
mod places;
mod reminders;
mod settings;
#[cfg(desktop)]
mod theme;
mod transfer;
mod zones;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use caldr_store::{Device, Store};
use tauri::Manager;
use tokio::sync::Notify;

#[cfg(feature = "bindings")]
pub use bindings::export_bindings;

const DOCUMENT_FILE: &str = "caldr.automerge";
/// This device's own state, beside the document and never synced.
const DEVICE_FILE: &str = "device.json";

/// The open document, cloned into the blocking worker each command runs on.
#[derive(Clone)]
struct Shared {
    store: Arc<Mutex<Store>>,
    /// Wakes the reminders to recompute; see [`Shared::change`].
    changed: Arc<Notify>,
}

impl Shared {
    fn new(store: Store) -> Self {
        Self {
            store: Arc::new(Mutex::new(store)),
            changed: Arc::new(Notify::new()),
        }
    }

    /// The document, to read. A change goes through [`Shared::change`].
    fn lock(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the document, then wakes the reminders so they follow the change.
    fn change<T>(
        &self,
        work: impl FnOnce(&mut Store) -> Result<T, error::AppError>,
    ) -> Result<T, error::AppError> {
        let changed = work(&mut self.lock());
        if changed.is_ok() {
            self.changed.notify_one();
        }
        changed
    }

    /// What [`Shared::change`] notifies; a notice sent while nobody waits is kept for the next wait.
    fn changed(&self) -> Arc<Notify> {
        Arc::clone(&self.changed)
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
    let builder = builder.plugin(tauri_plugin_notification::init());
    // Import and export; the dialog plugin hands its paths to fs, so fs comes first.
    let builder = builder
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_dialog::init());
    // After the notification plugin: a second handle on its Kotlin class, for scheduling alarms.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(reminders::plugin());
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
            let device = settings::DeviceState::new(device);
            app.manage(device.clone());
            let mut store = Store::open(
                folder.join(DOCUMENT_FILE),
                zones::SystemZones,
                jiff::Timestamp::now(),
            )?;
            // A fresh document gets one type, so the first click on the grid makes an event.
            if let Err(error) = store.add_first_type() {
                eprintln!("caldr: {error}");
            }
            let shared = Shared::new(store);
            app.manage(shared.clone());
            // Its first pass reads the document just opened; later ones follow every change.
            reminders::start(app.handle(), shared, device);
            app.manage(places::Photon::new()?);
            #[cfg(all(desktop, debug_assertions))]
            {
                transfer::drop_from_env(app.handle());
                desktop::open_route_from_env(app);
            }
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
