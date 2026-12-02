//! This device's own settings, kept in `device.json` beside the document and never synced: the
//! settings page's, and the calendars the calendar's views hide.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use caldr_core::{MapsChoice, Place, PrecipitationShown, TypeId};
use caldr_store::{Device, DeviceSettings};
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::commands::on_worker;
use crate::error::AppError;
use crate::places::Maps;

/// This device's state, shared by the commands and the desktop's window handling.
#[derive(Clone)]
pub(crate) struct DeviceState(Arc<Mutex<Device>>);

impl DeviceState {
    pub(crate) fn new(device: Device) -> Self {
        Self(Arc::new(Mutex::new(device)))
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Device> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The lock itself, for sync's engine, which keeps the paired devices in the same file.
    pub(crate) fn shared(&self) -> Arc<Mutex<Device>> {
        Arc::clone(&self.0)
    }
}

/// What the settings page shows. `desktop` is false on a phone, which has no tray and no login.
/// `system_maps` is what the system choice of `maps` opens on this platform, for the page to name it.
/// `weather_place` is where the weather is forecast for events whose place has no coordinates.
#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Settings {
    close_to_tray: bool,
    start_at_login: bool,
    maps: MapsChoice,
    system_maps: Maps,
    desktop: bool,
    weather_place: Option<Place>,
    precipitation: PrecipitationShown,
}

impl From<DeviceSettings> for Settings {
    fn from(settings: DeviceSettings) -> Self {
        Self {
            close_to_tray: settings.close_to_tray,
            start_at_login: settings.start_at_login,
            maps: settings.maps,
            system_maps: Maps::SYSTEM,
            desktop: cfg!(desktop),
            weather_place: settings.weather_place,
            precipitation: settings.precipitation,
        }
    }
}

/// This device's settings, as `device.json` holds them (its defaults when it is missing or unreadable).
#[tauri::command]
#[specta::specta]
pub(crate) async fn settings(device: State<'_, DeviceState>) -> Result<Settings, AppError> {
    let device = device.inner().clone();
    on_worker(move || Ok(device.lock().settings().into())).await
}

/// Whether closing the window keeps caldr running in the tray (desktop). Answers every setting: a
/// file mended since caldr started is read again first, so another setting may have changed too.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_close_to_tray(
    device: State<'_, DeviceState>,
    on: bool,
) -> Result<Settings, AppError> {
    let device = device.inner().clone();
    on_worker(move || {
        let mut device = device.lock();
        device.set_close_to_tray(on)?;
        Ok(device.settings().into())
    })
    .await
}

/// Where "Open in maps" shows a place. Answers every setting.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_maps(
    device: State<'_, DeviceState>,
    maps: MapsChoice,
) -> Result<Settings, AppError> {
    let device = device.inner().clone();
    on_worker(move || {
        let mut device = device.lock();
        device.set_maps(maps)?;
        Ok(device.settings().into())
    })
    .await
}

/// Sets the place the weather is forecast for when an event's own place has no coordinates, or
/// clears it (`None`); a place without coordinates is refused. Answers every setting.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_weather_place(
    device: State<'_, DeviceState>,
    place: Option<Place>,
) -> Result<Settings, AppError> {
    if place.as_ref().is_some_and(|place| place.lat_lon.is_none()) {
        return Err(AppError::PlaceWithoutCoordinates);
    }
    let device = device.inner().clone();
    on_worker(move || {
        let mut device = device.lock();
        device.set_weather_place(place.as_ref())?;
        Ok(device.settings().into())
    })
    .await
}

/// Whether the event panel shows the chance of precipitation or how much falls. Answers every
/// setting.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_precipitation(
    device: State<'_, DeviceState>,
    shown: PrecipitationShown,
) -> Result<Settings, AppError> {
    let device = device.inner().clone();
    on_worker(move || {
        let mut device = device.lock();
        device.set_precipitation(shown)?;
        Ok(device.settings().into())
    })
    .await
}

/// The calendars this device hides from its views (none while `device.json` is unreadable).
#[tauri::command]
#[specta::specta]
pub(crate) async fn hidden_types(device: State<'_, DeviceState>) -> Result<Vec<TypeId>, AppError> {
    let device = device.inner().clone();
    on_worker(move || Ok(device.lock().hidden_types().to_vec())).await
}

/// Hides calendar `id` from this device's views, or shows it again; its reminders fire either way.
/// Answers every hidden calendar.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_type_hidden(
    device: State<'_, DeviceState>,
    id: TypeId,
    hidden: bool,
) -> Result<Vec<TypeId>, AppError> {
    let device = device.inner().clone();
    on_worker(move || {
        let mut device = device.lock();
        device.set_type_hidden(id, hidden)?;
        Ok(device.hidden_types().to_vec())
    })
    .await
}

/// Registers or removes caldr as a program the system starts at login, then keeps the choice; if it
/// cannot be kept, the system's registration is put back as it was. Answers every setting.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_start_at_login(
    app: AppHandle,
    device: State<'_, DeviceState>,
    on: bool,
) -> Result<Settings, AppError> {
    let device = device.inner().clone();
    on_worker(move || {
        let was = start_at_login(&app, on)?;
        let mut device = device.lock();
        if let Err(error) = device.set_start_at_login(on) {
            if let Err(undo) = start_at_login(&app, was) {
                eprintln!("caldr: couldn't undo the start at login change: {undo:?}");
            }
            return Err(error.into());
        }
        Ok(device.settings().into())
    })
    .await
}

/// Changes the system's registration and answers whether it was on before.
#[cfg(desktop)]
fn start_at_login(app: &AppHandle, on: bool) -> Result<bool, AppError> {
    use tauri_plugin_autostart::ManagerExt;

    let launcher = app.autolaunch();
    // Unknown, it was most likely the other way, or nobody would have asked.
    let was = launcher.is_enabled().unwrap_or(!on);
    let changed = if on {
        launcher.enable()
    } else {
        launcher.disable()
    };
    changed.map(|()| was).map_err(|error| {
        eprintln!("caldr: couldn't change start at login: {error}");
        AppError::CouldNotChangeStartAtLogin
    })
}

/// A phone starts nothing at login.
#[cfg(mobile)]
fn start_at_login(_: &AppHandle, _: bool) -> Result<bool, AppError> {
    Err(AppError::CouldNotChangeStartAtLogin)
}
