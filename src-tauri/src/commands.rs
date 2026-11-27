//! Every command is `async` and does its work on a blocking worker: a sync Tauri command runs on the
//! main thread, which on Android is the UI thread.

use caldr_core::{
    Color, Event, EventId, EventInput, EventPatch, GridView, Place, TimeGrid, TimeZoneName, Type,
    TypeId, TypeName,
};
use caldr_store::TypeChange;
use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Weekday};
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use crate::Shared;
use crate::error::AppError;
use crate::places::{self, Maps, Photon, PlaceSuggestions};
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
        restore_event,
        search_places,
        open_place,
        open_link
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

/// The location field's suggestions for `query`: past places, and from 3 characters on Photon's results
/// too. The frontend asks once typing has paused for 250 ms.
#[tauri::command]
#[specta::specta]
async fn search_places(
    shared: State<'_, Shared>,
    photon: State<'_, Photon>,
    query: String,
) -> Result<PlaceSuggestions, AppError> {
    let shared = shared.inner().clone();
    let past = on_worker(move || Ok(shared.lock().past_places()?)).await?;
    let lang = places::system_language();
    Ok(places::suggest(photon.inner(), &query, lang, &past).await)
}

/// Shows `place` in the system's maps: the maps app on Android and macOS, OpenStreetMap in the browser
/// elsewhere.
#[tauri::command]
#[specta::specta]
async fn open_place(app: AppHandle, place: Place) -> Result<(), AppError> {
    let url = Maps::SYSTEM.url(&place);
    on_worker(move || {
        app.opener().open_url(url, None::<&str>).map_err(|error| {
            eprintln!("caldr maps: {error}");
            AppError::CouldNotOpenMaps
        })
    })
    .await
}

/// Opens a link from a description in the browser or mail app: `http`, `https` and `mailto` only.
#[tauri::command]
#[specta::specta]
async fn open_link(app: AppHandle, url: String) -> Result<(), AppError> {
    let url = checked_link(&url).ok_or(AppError::NotALink)?;
    on_worker(move || {
        app.opener().open_url(url, None::<&str>).map_err(|error| {
            eprintln!("caldr link: {error}");
            AppError::CouldNotOpenLink
        })
    })
    .await
}

/// `text` as a link caldr opens, or `None` for anything but a web or email address: a description
/// comes from other devices and imports, and other schemes could start any app.
fn checked_link(text: &str) -> Option<String> {
    let url = reqwest::Url::parse(text.trim()).ok()?;
    matches!(url.scheme(), "http" | "https" | "mailto").then(|| url.into())
}

async fn on_worker<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .unwrap_or(Err(AppError::WorkerStopped))
}

#[cfg(test)]
mod tests {
    use super::checked_link;

    #[test]
    fn only_web_and_email_links_are_opened() {
        assert_eq!(
            checked_link(" https://example.org/a b ").as_deref(),
            Some("https://example.org/a%20b")
        );
        assert_eq!(
            checked_link("HTTP://Example.org").as_deref(),
            Some("http://example.org/")
        );
        assert_eq!(
            checked_link("mailto:ana@example.org").as_deref(),
            Some("mailto:ana@example.org")
        );
        for refused in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "tel:+31201234567",
            "example.org",
            "",
        ] {
            assert_eq!(checked_link(refused), None, "{refused}");
        }
    }
}
