//! Every command is `async` and does its work on a blocking worker: a sync Tauri command runs on the
//! main thread, which on Android is the UI thread.

use caldr_core::{Calendar, CalendarName};
use tauri::State;

use crate::Shared;
use crate::error::AppError;

pub(crate) fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::new().commands(tauri_specta::collect_commands![
        list_calendars,
        add_calendar
    ])
}

#[tauri::command]
#[specta::specta]
async fn list_calendars(shared: State<'_, Shared>) -> Result<Vec<Calendar>, AppError> {
    let shared = shared.inner().clone();
    on_worker(move || Ok(shared.lock().calendars()?)).await
}

#[tauri::command]
#[specta::specta]
async fn add_calendar(shared: State<'_, Shared>, name: &str) -> Result<Calendar, AppError> {
    let name = CalendarName::parse(name)?;
    let shared = shared.inner().clone();
    on_worker(move || Ok(shared.lock().add_calendar(name)?)).await
}

async fn on_worker<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .unwrap_or(Err(AppError::WorkerStopped))
}
