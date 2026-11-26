//! Every command is `async` and does its work on a blocking worker: a sync Tauri command runs on the
//! main thread, which on Android is the UI thread.

use caldr_core::{Color, Type, TypeId, TypeName};
use caldr_store::TypeChange;
use tauri::State;

use crate::Shared;
use crate::error::AppError;

pub(crate) fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::new().commands(tauri_specta::collect_commands![
        list_types,
        add_type,
        update_type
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

async fn on_worker<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .unwrap_or(Err(AppError::WorkerStopped))
}
