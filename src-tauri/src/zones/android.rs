//! Android's side of the home zone: the time-zone APEX's database, and the zone changing while caldr
//! runs (a trip, or Settings), which caldr's Kotlin `ZonePlugin` hears from the system's broadcast.
//! The page hears it as `zone-changed` with the new clock and lays the calendar out on it at once;
//! the reminders follow too.

use std::sync::LazyLock;

use jiff::tz::TimeZoneDatabase;
use tauri::ipc::Channel;
use tauri::plugin::{PluginHandle, TauriPlugin};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::Shared;
use crate::commands::clock;

/// Where Android 10 and later keep the database system updates replace.
const APEX_TZDATA: &str = "/apex/com.android.tzdata/etc/tz/tzdata";

/// What the page hears when the zone changed: the clock on the new zone.
const ZONE_CHANGED: &str = "zone-changed";

/// The APEX's database, opened once; `None` when it does not open or holds no zones.
static APEX: LazyLock<Option<TimeZoneDatabase>> = LazyLock::new(|| {
    TimeZoneDatabase::from_concatenated_path(APEX_TZDATA)
        .ok()
        .filter(|db| db.available().next().is_some())
});

pub(super) fn apex() -> Option<&'static TimeZoneDatabase> {
    APEX.as_ref()
}

pub(crate) fn plugin() -> TauriPlugin<Wry> {
    tauri::plugin::Builder::new("caldr-zone")
        .setup(|app, api| {
            let handle = api.register_android_plugin("com.webry.caldr", "ZonePlugin")?;
            // Registering waits on Kotlin: not on the main thread setup runs on.
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || listen(&app, &handle));
            Ok(())
        })
        .build()
}

/// From now on, each zone change reaches the page and the reminders.
fn listen(app: &AppHandle, plugin: &PluginHandle<Wry>) {
    #[derive(serde::Serialize)]
    struct RegisterListener {
        event: &'static str,
        handler: Channel,
    }
    let app = app.clone();
    // Kotlin calls this on the main thread: the work goes to a blocking worker.
    let handler = Channel::new(move |_| {
        let app = app.clone();
        tauri::async_runtime::spawn_blocking(move || changed(&app));
        Ok(())
    });
    let registered = plugin.run_mobile_plugin::<()>(
        "registerListener",
        RegisterListener {
            event: "zoneChanged",
            handler,
        },
    );
    if let Err(error) = registered {
        eprintln!("caldr: couldn't follow the phone's time zone: {error}");
    }
}

fn changed(app: &AppHandle) {
    jiff::tz::reset_system_time_zone_cache();
    if let Some(shared) = app.try_state::<Shared>() {
        shared.rezoned();
    }
    if let Err(error) = app.emit(ZONE_CHANGED, clock()) {
        eprintln!("caldr: couldn't tell the page the zone changed: {error}");
    }
}
