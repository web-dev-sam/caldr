//! Tauri shell: opens the calendar document in the app's data folder and answers the frontend's
//! commands. Domain rules live in `caldr-core`, the file in `caldr-store`.

mod backup;
#[cfg(feature = "bindings")]
mod bindings;
mod commands;
#[cfg(desktop)]
mod desktop;
#[cfg(debug_assertions)]
mod dev_route;
mod error;
mod haptic;
mod http;
mod places;
mod reminders;
mod settings;
mod sync;
#[cfg(desktop)]
mod theme;
mod transfer;
mod weather;
mod zones;

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use caldr_store::{Device, Store};
use caldr_sync::Engine;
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
    /// Sync, once started: told of every change, so each session pushes it.
    sync: Arc<OnceLock<Engine>>,
}

impl Shared {
    fn new(store: Store) -> Self {
        Self {
            store: Arc::new(Mutex::new(store)),
            changed: Arc::new(Notify::new()),
            sync: Arc::new(OnceLock::new()),
        }
    }

    /// The document, to read. A change goes through [`Shared::change`].
    fn lock(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The document's lock itself, for sync's engine, which locks it as the commands do.
    fn store(&self) -> Arc<Mutex<Store>> {
        Arc::clone(&self.store)
    }

    /// Changes the document, then wakes the reminders so they follow the change, and pushes it to
    /// the paired devices.
    fn change<T>(
        &self,
        work: impl FnOnce(&mut Store) -> Result<T, error::AppError>,
    ) -> Result<T, error::AppError> {
        let changed = work(&mut self.lock());
        if changed.is_ok() {
            self.changed.notify_one();
            if let Some(engine) = self.sync.get() {
                engine.local_change();
            }
        }
        changed
    }

    /// Sync merged a paired device's changes into the document: the reminders follow them.
    fn merged(&self) {
        self.changed.notify_one();
    }

    /// The home zone changed: the reminders follow it (an all-day event starts at the zone's
    /// midnight).
    #[cfg(target_os = "android")]
    fn rezoned(&self) {
        self.changed.notify_one();
    }

    /// From now on, every change is pushed through `engine`.
    fn attach_sync(&self, engine: Engine) {
        let _ = self.sync.set(engine);
    }

    /// What [`Shared::change`] notifies; a notice sent while nobody waits is kept for the next wait.
    fn changed(&self) -> Arc<Notify> {
        Arc::clone(&self.changed)
    }
}

/// Whether `event` is caldr coming back to the foreground: a phone's activity resumed (its window's
/// `Resumed`; the run event of that name is the event loop waking, at start too). A desktop window
/// never leaves that way.
#[cfg(mobile)]
fn back_in_foreground(event: &tauri::RunEvent) -> bool {
    matches!(
        event,
        tauri::RunEvent::WindowEvent {
            event: tauri::WindowEvent::Resumed,
            ..
        }
    )
}

#[cfg(not(mobile))]
fn back_in_foreground(_: &tauri::RunEvent) -> bool {
    false
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Every reqwest client needs a rustls crypto provider, and caldr builds reqwest without one.
    // Place search names ring itself; under `tauri android dev` Tauri builds a client of its own to
    // reach the dev server, which aborts at start without a process default. Already set is fine.
    let _ = rustls::crypto::ring::default_provider().install_default();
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
    // Sync's Kotlin side: the multicast lock discovery needs, the phone's name, the local network
    // permission.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(sync::plugin());
    // The zone changing while caldr runs, from the system's broadcast; the APEX's zone database.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(zones::plugin());
    // The haptic tick of the grid's gestures, from the activity's own haptic feedback.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(haptic::plugin());
    // The backup folder a phone picks once, through the system's folder picker, and its files.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(backup::plugin());
    // Debug builds: the start intent's `route` extra opens that page (`just android-shot`), its `scan`
    // extra joins the device whose QR code held it (`just sync-emulator-check`).
    #[cfg(all(target_os = "android", debug_assertions))]
    let builder = builder.plugin(dev_route::plugin());
    // A phone scans the other device's pairing QR code; the pairing page calls its JS API.
    #[cfg(mobile)]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());
    // macOS registers a Launch Agent, the plugin's default. A debug build's entry has a name of its
    // own, so turning start at login on there never replaces the installed caldr's.
    #[cfg(desktop)]
    let builder = builder
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .app_name(if cfg!(debug_assertions) {
                    "caldr dev"
                } else {
                    "caldr"
                })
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
            let backups = backup::Backups::new(app.handle(), shared.clone(), device.clone());
            // Before the reminders: it ties every change to sync's pushes.
            app.manage(sync::start(app.handle(), &shared, &device, &backups));
            // After sync, which makes this device's key: the calendar names the backup device by it.
            backups.start();
            app.manage(backups);
            // Its first pass reads the document just opened; later ones follow every change.
            reminders::start(app.handle(), shared, device);
            app.manage(places::Photon::new()?);
            app.manage(weather::Kept::new(weather::BrightSky::new()?));
            #[cfg(all(desktop, debug_assertions))]
            {
                transfer::drop_from_env(app.handle());
                dev_route::open_from_env(app);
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
        Ok(app) => app.run(|app, event| {
            sync::on_run_event(app, &event);
            backup::on_run_event(app, &event);
            #[cfg(target_os = "macos")]
            desktop::on_run_event(app, event);
        }),
        Err(error) => {
            eprintln!("caldr stopped: {error}");
            std::process::exit(1);
        }
    }
}
