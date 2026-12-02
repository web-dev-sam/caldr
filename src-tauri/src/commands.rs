//! Every command is `async` and does its work on a blocking worker: a sync Tauri command runs on the
//! main thread, which on Android is the UI thread.

use caldr_backup::Step;
use caldr_core::{
    ActiveHours, Color, DefaultReminderInput, Draft, EndInput, Event, EventId, EventInput,
    EventPatch, FoundOccurrence, GridView, MoveStep, OccurrenceKey, Place, Repeat, Scope, TimeGrid,
    TimeZoneName, Type, TypeId, TypeName, WhenInput, parse_start, preview_starts,
};
use caldr_store::TypeChange;
use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Weekday};
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

use crate::Shared;
use crate::backup::Backups;
use crate::error::AppError;
use crate::places::{self, Maps, Photon, PlaceSuggestions};
use crate::settings::DeviceState;
use crate::zones::{self, SystemZones};

/// The first day of the week; a setting later.
pub(crate) const WEEK_START: Weekday = Weekday::Monday;

pub(crate) fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::new().commands(tauri_specta::collect_commands![
        list_types,
        add_type,
        update_type,
        move_type,
        type_event_count,
        delete_type,
        restore_type,
        now_and_zone,
        occurrences,
        active_hours,
        set_active_hours,
        find_occurrence,
        add_event,
        update_event,
        delete_event,
        restore_event,
        complete_occurrence,
        uncomplete_occurrence,
        edit_occurrence,
        delete_occurrence,
        restore_occurrence,
        preview_repeat,
        search_places,
        open_place,
        open_link,
        crate::weather::grid_weather,
        crate::weather::search_weather_places,
        crate::settings::settings,
        crate::settings::set_close_to_tray,
        crate::settings::set_start_at_login,
        crate::settings::set_maps,
        crate::settings::set_weather_place,
        crate::settings::set_precipitation,
        crate::settings::hidden_types,
        crate::settings::set_type_hidden,
        crate::transfer::choose_import_file,
        crate::transfer::import_file,
        crate::transfer::export_to,
        crate::sync::sync_status,
        crate::sync::start_pairing,
        crate::sync::stop_pairing,
        crate::sync::join_by_code,
        crate::sync::join_by_invitation,
        crate::sync::unpair,
        crate::sync::rename_device,
        crate::sync::ensure_local_network_permission,
        crate::haptic::tick_haptic,
        crate::backup::commands::backup_status,
        crate::backup::commands::make_backup_key,
        crate::backup::commands::confirm_backup_key_saved,
        crate::backup::commands::use_new_backup_key,
        crate::backup::commands::keep_backup_device,
        crate::backup::commands::set_backup_device,
        crate::backup::commands::choose_backup_folder,
        crate::backup::commands::set_keep_copies,
        crate::backup::commands::save_backup_key,
        crate::backup::restore::choose_backup_file,
        crate::backup::restore::read_key_file,
        crate::backup::restore::open_backup,
        crate::backup::restore::restore_backup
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
    on_worker(move || shared.change(|store| Ok(store.add_type(name)?))).await
}

/// Renames, recolours and/or sets the default reminder of one type; a field sent as `null` stays as
/// it is (`defaultReminder: { kind: "none" }` removes the default).
#[tauri::command]
#[specta::specta]
async fn update_type(
    shared: State<'_, Shared>,
    id: TypeId,
    name: Option<&str>,
    color: Option<Color>,
    default_reminder: Option<DefaultReminderInput>,
) -> Result<Type, AppError> {
    let change = TypeChange {
        name: name.map(TypeName::parse).transpose()?,
        color,
        default_reminder: default_reminder
            .map(DefaultReminderInput::check)
            .transpose()?,
    };
    let shared = shared.inner().clone();
    on_worker(move || shared.change(|store| Ok(store.update_type(id, change)?))).await
}

/// Moves type `id` one step up or down the list; the first type shown is where new events go.
#[tauri::command]
#[specta::specta]
async fn move_type(shared: State<'_, Shared>, id: TypeId, step: MoveStep) -> Result<(), AppError> {
    let shared = shared.inner().clone();
    on_worker(move || shared.change(|store| Ok(store.move_type(id, step)?))).await
}

/// How many events type `id` holds: what deleting it would take along, for the question before.
#[tauri::command]
#[specta::specta]
async fn type_event_count(shared: State<'_, Shared>, id: TypeId) -> Result<u32, AppError> {
    let shared = shared.inner().clone();
    on_worker(move || Ok(shared.lock().type_event_count(id)?)).await
}

/// Deletes type `id` with its events, undoably (`restore_type`); the last type is refused.
#[tauri::command]
#[specta::specta]
async fn delete_type(
    shared: State<'_, Shared>,
    backups: State<'_, Backups>,
    id: TypeId,
) -> Result<(), AppError> {
    let shared = shared.inner().clone();
    let backups = backups.inner().clone();
    on_worker(move || {
        shared.change(|store| {
            store.may_delete_type(id)?;
            backups.snapshot(store, Step::DeletingAType);
            Ok(store.delete_type(id, Timestamp::now())?)
        })
    })
    .await
}

#[tauri::command]
#[specta::specta]
async fn restore_type(shared: State<'_, Shared>, id: TypeId) -> Result<(), AppError> {
    let shared = shared.inner().clone();
    on_worker(move || shared.change(|store| Ok(store.restore_type(id)?))).await
}

/// The time on the home zone's clock, and that zone: where new events are set.
#[derive(Clone, Debug, Serialize, specta::Type)]
pub(crate) struct Clock {
    now: DateTime,
    zone: TimeZoneName,
}

/// The clock and the home zone, which is the system's zone for now. The system's zone is read afresh
/// (jiff keeps it five minutes): the page asks every minute, so a new zone shows within one even where
/// nothing announces it (the desktop; Android announces it, see `zones`).
#[tauri::command]
#[specta::specta]
async fn now_and_zone() -> Result<Clock, AppError> {
    on_worker(|| {
        jiff::tz::reset_system_time_zone_cache();
        Ok(clock())
    })
    .await
}

/// The time now on the home zone's clock, and that zone.
pub(crate) fn clock() -> Clock {
    let (zone, home) = zones::home();
    Clock {
        now: Timestamp::now().to_zoned(home).datetime(),
        zone,
    }
}

/// The day, week or month view around `date`, on the home zone's clock, without the calendars this
/// device hides. With `draft`, the new event in the panel is laid out among the events as if it were
/// saved (`TimeGrid::draft`).
#[tauri::command]
#[specta::specta]
async fn occurrences(
    shared: State<'_, Shared>,
    device: State<'_, DeviceState>,
    view: GridView,
    date: Date,
    draft: Option<WhenInput>,
) -> Result<TimeGrid, AppError> {
    let shared = shared.inner().clone();
    let device = device.inner().clone();
    on_worker(move || {
        let draft = draft.map(|when| when.check(&SystemZones)).transpose()?;
        let (_, home) = zones::home();
        let range = view.range(date, WEEK_START);
        let (occurrences, active_hours) = {
            let store = shared.lock();
            (
                store.occurrences(range, &home, Timestamp::now())?,
                store.active_hours()?,
            )
        };
        let draft = draft
            .as_ref()
            .and_then(|when| Draft::new(when, &SystemZones, &home));
        let device = device.lock();
        Ok(TimeGrid::lay_out(
            view,
            date,
            range,
            occurrences,
            device.hidden_types(),
            draft,
            active_hours,
        ))
    })
    .await
}

/// The person's active hours, synced with the calendar: 08:00 to 21:00 until changed.
#[tauri::command]
#[specta::specta]
async fn active_hours(shared: State<'_, Shared>) -> Result<ActiveHours, AppError> {
    let shared = shared.inner().clone();
    on_worker(move || Ok(shared.lock().active_hours()?)).await
}

/// Sets the active hours from `start` and `end` as typed (`HH:MM`), and answers them as kept.
#[tauri::command]
#[specta::specta]
async fn set_active_hours(
    shared: State<'_, Shared>,
    start: &str,
    end: &str,
) -> Result<ActiveHours, AppError> {
    let hours = ActiveHours::parse(start, end)?;
    let shared = shared.inner().clone();
    on_worker(move || {
        shared.change(|store| {
            store.set_active_hours(hours)?;
            Ok(store.active_hours()?)
        })
    })
    .await
}

/// Adds an event. Its calendar, if this device hides it, is shown again: a new event never vanishes
/// as it is saved.
#[tauri::command]
#[specta::specta]
async fn add_event(
    shared: State<'_, Shared>,
    device: State<'_, DeviceState>,
    event: EventInput,
) -> Result<Event, AppError> {
    let shared = shared.inner().clone();
    let device = device.inner().clone();
    on_worker(move || {
        let new = event.check(&SystemZones)?;
        let added = shared.change(|store| Ok(store.add_event(new)?))?;
        // NOTE: the event is saved either way; a calendar left hidden only keeps it out of view.
        if let Err(error) = device.lock().set_type_hidden(added.type_id, false) {
            eprintln!("caldr: couldn't show the new event's calendar again: {error}");
        }
        Ok(added)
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
        shared.change(|store| Ok(store.update_event(id, change)?))
    })
    .await
}

#[tauri::command]
#[specta::specta]
async fn delete_event(shared: State<'_, Shared>, id: EventId) -> Result<(), AppError> {
    let shared = shared.inner().clone();
    on_worker(move || shared.change(|store| Ok(store.delete_event(id, Timestamp::now())?))).await
}

#[tauri::command]
#[specta::specta]
async fn restore_event(shared: State<'_, Shared>, id: EventId) -> Result<(), AppError> {
    let shared = shared.inner().clone();
    on_worker(move || shared.change(|store| Ok(store.restore_event(id)?))).await
}

/// Checks off one occurrence of a completable event, `key` naming it as the occurrence says.
#[tauri::command]
#[specta::specta]
async fn complete_occurrence(
    shared: State<'_, Shared>,
    id: EventId,
    key: OccurrenceKey,
) -> Result<(), AppError> {
    let shared = shared.inner().clone();
    on_worker(move || {
        let (_, home) = zones::home();
        shared.change(|store| Ok(store.complete_occurrence(id, key, Timestamp::now(), &home)?))
    })
    .await
}

#[tauri::command]
#[specta::specta]
async fn uncomplete_occurrence(
    shared: State<'_, Shared>,
    id: EventId,
    key: OccurrenceKey,
) -> Result<(), AppError> {
    let shared = shared.inner().clone();
    on_worker(move || shared.change(|store| Ok(store.uncomplete_occurrence(id, key)?))).await
}

/// What became of the occurrence `key` of event `id` on any day, when it went from the days shown:
/// where it shows now, deleted, or gone.
#[tauri::command]
#[specta::specta]
async fn find_occurrence(
    shared: State<'_, Shared>,
    id: EventId,
    key: OccurrenceKey,
) -> Result<FoundOccurrence, AppError> {
    let shared = shared.inner().clone();
    on_worker(move || {
        let (_, home) = zones::home();
        Ok(shared
            .lock()
            .find_occurrence(id, key, &home, Timestamp::now())?)
    })
    .await
}

/// Changes one occurrence of a series, it and the ones after it, or all of them; `patch` as for
/// `update_event`, its `when` being where this occurrence goes.
#[tauri::command]
#[specta::specta]
async fn edit_occurrence(
    shared: State<'_, Shared>,
    id: EventId,
    key: OccurrenceKey,
    scope: Scope,
    patch: EventPatch,
) -> Result<(), AppError> {
    let shared = shared.inner().clone();
    on_worker(move || {
        let change = patch.check(&SystemZones)?;
        let (_, home) = zones::home();
        shared.change(|store| Ok(store.edit_occurrence(id, key, scope, change, &home)?))
    })
    .await
}

/// Skips one occurrence of a series, ends the series before it, or deletes the whole event. Undo:
/// `restore_occurrence`, `update_event` with the occurrence's `repeatEnd` as `end`, or
/// `restore_event`.
#[tauri::command]
#[specta::specta]
async fn delete_occurrence(
    shared: State<'_, Shared>,
    id: EventId,
    key: OccurrenceKey,
    scope: Scope,
) -> Result<(), AppError> {
    let shared = shared.inner().clone();
    on_worker(move || {
        let (_, home) = zones::home();
        shared
            .change(|store| Ok(store.delete_occurrence(id, key, scope, Timestamp::now(), &home)?))
    })
    .await
}

/// Undoes skipping one occurrence.
#[tauri::command]
#[specta::specta]
async fn restore_occurrence(
    shared: State<'_, Shared>,
    id: EventId,
    key: OccurrenceKey,
) -> Result<(), AppError> {
    let shared = shared.inner().clone();
    on_worker(move || shared.change(|store| Ok(store.restore_occurrence(id, key)?))).await
}

/// The repeat editor's preview: the next starts, from `from` (or the first) on, of a series beginning
/// on `first_date` at `first_time` as typed, or Rust's refusal of them, the repeat or its end.
#[tauri::command]
#[specta::specta]
async fn preview_repeat(
    repeat: Repeat,
    end: EndInput,
    first_date: String,
    first_time: String,
    from: Option<DateTime>,
    last_completion: Option<Date>,
) -> Result<Vec<DateTime>, AppError> {
    on_worker(move || {
        let first = parse_start(&first_date, &first_time)?;
        let end = end.check()?;
        let from = from.unwrap_or(first);
        Ok(preview_starts(&repeat, end, first, from, last_completion)?)
    })
    .await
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

/// Shows `place` in the maps this device's settings choose: the system's (the maps app on Android and
/// macOS, OpenStreetMap in the browser elsewhere) or Google Maps.
#[tauri::command]
#[specta::specta]
async fn open_place(
    app: AppHandle,
    device: State<'_, DeviceState>,
    place: Place,
) -> Result<(), AppError> {
    let device = device.inner().clone();
    on_worker(move || {
        let url = Maps::chosen(device.lock().settings().maps).url(&place);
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

pub(crate) async fn on_worker<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .unwrap_or(Err(AppError::WorkerStopped))
}

#[cfg(test)]
mod tests;
