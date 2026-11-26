//! Every command is `async` and does its work on a blocking worker: a sync Tauri command runs on the
//! main thread, which on Android is the UI thread.

use caldr_core::{
    Color, Event, EventId, EventInput, EventPatch, GridView, TimeGrid, TimeZoneName, Type, TypeId,
    TypeName,
};
use caldr_store::TypeChange;
use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Weekday};
use serde::Serialize;
use tauri::State;

use crate::Shared;
use crate::error::AppError;
use crate::zones::{self, SystemZones};

/// The first day of the week; a setting later.
const WEEK_START: Weekday = Weekday::Monday;

pub(crate) fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::new().commands(tauri_specta::collect_commands![
        list_types,
        add_type,
        update_type,
        now_and_zone,
        occurrences,
        add_event,
        update_event,
        delete_event,
        restore_event
    ])
}

#[tauri::command]
#[specta::specta]
async fn list_types(shared: State<'_, Shared>) -> Result<Vec<Type>, AppError> {
    let shared = shared.inner().clone();
    on_worker(move || Ok(shared.lock().list_types()?)).await
}

#[tauri::command]
#[specta::specta]
async fn add_type(shared: State<'_, Shared>, name: &str) -> Result<Type, AppError> {
    let name = TypeName::parse(name)?;
    let shared = shared.inner().clone();
    on_worker(move || Ok(shared.lock().add_type(name)?)).await
}

/// Renames and/or recolours one type; a field sent as `null` stays as it is.
#[tauri::command]
#[specta::specta]
async fn update_type(
    shared: State<'_, Shared>,
    id: TypeId,
    name: Option<&str>,
    color: Option<Color>,
) -> Result<Type, AppError> {
    let change = TypeChange {
        name: name.map(TypeName::parse).transpose()?,
        color,
    };
    let shared = shared.inner().clone();
    on_worker(move || Ok(shared.lock().update_type(id, change)?)).await
}

/// The time on the home zone's clock, and that zone: where new events are set.
#[derive(Debug, Serialize, specta::Type)]
pub(crate) struct Clock {
    now: DateTime,
    zone: TimeZoneName,
}

/// The clock and the home zone, which is the system's zone for now.
#[tauri::command]
#[specta::specta]
async fn now_and_zone() -> Result<Clock, AppError> {
    on_worker(|| {
        let (zone, home) = zones::home();
        Ok(Clock {
            now: Timestamp::now().to_zoned(home).datetime(),
            zone,
        })
    })
    .await
}

/// The day, week or month view around `date`, on the home zone's clock.
#[tauri::command]
#[specta::specta]
async fn occurrences(
    shared: State<'_, Shared>,
    view: GridView,
    date: Date,
) -> Result<TimeGrid, AppError> {
    let shared = shared.inner().clone();
    on_worker(move || {
        let (_, home) = zones::home();
        let range = view.range(date, WEEK_START);
        let occurrences = shared.lock().occurrences(range, &home)?;
        Ok(TimeGrid::lay_out(view, date, range, occurrences))
    })
    .await
}

#[tauri::command]
#[specta::specta]
async fn add_event(shared: State<'_, Shared>, event: EventInput) -> Result<Event, AppError> {
    let shared = shared.inner().clone();
    on_worker(move || {
        let new = event.check(&SystemZones)?;
        Ok(shared.lock().add_event(new)?)
    })
    .await
}

/// Changes the fields `patch` carries; one sent as `null` stays as it is.
#[tauri::command]
#[specta::specta]
async fn update_event(
    shared: State<'_, Shared>,
    id: EventId,
    patch: EventPatch,
) -> Result<Event, AppError> {
    let shared = shared.inner().clone();
    on_worker(move || {
        let change = patch.check(&SystemZones)?;
        Ok(shared.lock().update_event(id, change)?)
    })
    .await
}

#[tauri::command]
#[specta::specta]
async fn delete_event(shared: State<'_, Shared>, id: EventId) -> Result<(), AppError> {
    let shared = shared.inner().clone();
    on_worker(move || Ok(shared.lock().delete_event(id, Timestamp::now())?)).await
}

#[tauri::command]
#[specta::specta]
async fn restore_event(shared: State<'_, Shared>, id: EventId) -> Result<(), AppError> {
    let shared = shared.inner().clone();
    on_worker(move || Ok(shared.lock().restore_event(id)?)).await
}

async fn on_worker<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .unwrap_or(Err(AppError::WorkerStopped))
}
