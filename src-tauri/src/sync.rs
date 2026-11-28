//! Sync in the app: while caldr runs (window open, in the tray, or a phone's app open) it listens on
//! the LAN, advertises itself, and keeps a session with every paired device it can reach. Every local
//! change is pushed (see [`crate::Shared::change`]); every merge reschedules the reminders and tells
//! the frontend to refetch.
//!
//! Events for the frontend: [`CALENDAR_CHANGED`] (no payload) after the document changed through
//! sync, joining included: refetch types and the visible range; [`SYNC_STATUS`] with a
//! [`SyncStatus`] whenever it changes; [`BACKUPS_CHANGED`] (no payload) when a copy of a backup
//! was kept here.

#[cfg(target_os = "android")]
mod android;
mod discovery;
mod links;
mod net;
mod node;
mod status;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use caldr_backup::Step;
use caldr_sync::{Engine, Identity, Invitation, PAIRING_LIFETIME, PairingCode, SyncEvent};
use jiff::Timestamp;
use qrcode::QrCode;
use qrcode::render::svg;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::{RecvError, TryRecvError};

use crate::Shared;
use crate::backup::Backups;
use crate::commands::on_worker;
use crate::error::{AppError, SyncFailure};
use crate::settings::DeviceState;

#[cfg(target_os = "android")]
pub(crate) use android::plugin;
pub(crate) use node::{Config, Node, shown_name};
pub(crate) use status::{PairingOffer, SyncStatus};

/// The document changed through sync: refetch what is shown.
pub(crate) const CALENDAR_CHANGED: &str = "calendar-changed";
/// Sync's status changed; the payload is the new [`SyncStatus`].
pub(crate) const SYNC_STATUS: &str = "sync-status";
/// A copy of the backup device's backup was kept here: the backups page asks for its status again.
pub(crate) const BACKUPS_CHANGED: &str = "backups-changed";

/// Sync, or why it is off: `device.json` does not read, so this device's keys are not known.
pub(crate) struct SyncState(Result<Node, String>);

impl SyncState {
    fn node(&self) -> Result<Node, AppError> {
        self.0
            .clone()
            .map_err(|message| SyncFailure::Off { message }.into())
    }
}

/// Starts sync for the open document; the answer is what the commands use.
pub(crate) fn start(
    app: &AppHandle,
    shared: &Shared,
    device: &DeviceState,
    backups: &Backups,
) -> SyncState {
    let (identity, name) = {
        let mut device = device.lock();
        match Identity::load_or_create(&mut device) {
            Ok(identity) => (identity, device.name()),
            Err(error) => {
                eprintln!("caldr sync is off: {error}");
                return SyncState(Err(error.to_string()));
            }
        }
    };
    let name = name.unwrap_or_else(default_name);
    let engine = Engine::new(shared.store(), device.shared(), identity, name.clone());
    // The backup device's snapshot, right before a pairing changes the calendar.
    let snapshots = backups.clone();
    engine.before_pairing(move |store| snapshots.snapshot(store, Step::Pairing));
    // Copies of the backups: sent from the backup device, kept here when this device keeps them.
    engine.keep_copies_in(Arc::new(backups.clone()));
    shared.attach_sync(engine.clone());
    let node = Node::new(engine.clone(), device.shared(), Config::app(), name);
    tauri::async_runtime::spawn(node.clone().run());
    let tell = app.clone();
    let noted = backups.clone();
    tauri::async_runtime::spawn(follow_merges(
        engine.subscribe(),
        shared.clone(),
        move || {
            if let Err(error) = tell.emit(CALENDAR_CHANGED, ()) {
                eprintln!("caldr sync: couldn't tell the window: {error}");
            }
            // A paired device may have made this one the backup device.
            noted.note_folder_soon();
        },
    ));
    tauri::async_runtime::spawn(forward_status(app.clone(), node.clone()));
    tauri::async_runtime::spawn(forward_copies(engine.subscribe(), app.clone()));
    #[cfg(target_os = "android")]
    android::start(app, &node);
    SyncState(Ok(node))
}

/// Follows the app's life: back in the foreground (a phone's activity resumed), every paired device
/// is dialed at once; on quitting, the last syncs not written yet are.
pub(crate) fn on_run_event(app: &AppHandle, event: &RunEvent) {
    let resumed = crate::back_in_foreground(event);
    if !resumed && !matches!(event, RunEvent::Exit) {
        return;
    }
    let Some(Ok(node)) = app.try_state::<SyncState>().map(|sync| sync.0.clone()) else {
        return;
    };
    if resumed {
        tauri::async_runtime::spawn(async move { node.resumed() });
    } else {
        node.flush_last_synced();
    }
}

/// What a device calls itself until the person names it: the computer's name; a phone's comes from
/// Android once its plugin answers.
pub(crate) fn default_name() -> String {
    #[cfg(desktop)]
    {
        let host = gethostname::gethostname();
        let host = caldr_sync::clean_name(&host.to_string_lossy());
        let host = host.trim_end_matches(".local");
        if !host.is_empty() {
            return host.to_owned();
        }
    }
    "caldr".to_owned()
}

/// Reschedules reminders and calls `tell` after each merge sync reports in `events`; merges
/// arriving together are told once.
async fn follow_merges(
    mut events: broadcast::Receiver<SyncEvent>,
    shared: Shared,
    tell: impl Fn(),
) {
    loop {
        match events.recv().await {
            Ok(
                SyncEvent::InSync { .. }
                | SyncEvent::CopyKept { .. }
                | SyncEvent::CopyRefused { .. }
                | SyncEvent::CopyFailed { .. },
            ) => continue,
            Ok(SyncEvent::Merged { .. }) | Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => return,
        }
        while !matches!(
            events.try_recv(),
            Err(TryRecvError::Empty | TryRecvError::Closed)
        ) {}
        shared.merged();
        tell();
    }
}

/// Tells the window each time a copy of a backup was kept here.
async fn forward_copies(mut events: broadcast::Receiver<SyncEvent>, app: AppHandle) {
    loop {
        match events.recv().await {
            Ok(SyncEvent::CopyKept { .. }) | Err(RecvError::Lagged(_)) => {
                if let Err(error) = app.emit(BACKUPS_CHANGED, ()) {
                    eprintln!("caldr sync: couldn't tell the window: {error}");
                }
            }
            Ok(_) => {}
            Err(RecvError::Closed) => return,
        }
    }
}

async fn forward_status(app: AppHandle, node: Node) {
    let mut changes = node.status_changes();
    while changes.changed().await.is_ok() {
        let node = node.clone();
        let Ok(status) = on_worker(move || Ok(node.status())).await else {
            continue;
        };
        if let Err(error) = app.emit(SYNC_STATUS, status) {
            eprintln!("caldr sync: couldn't tell the window: {error}");
        }
    }
}

/// The paired devices, whether each is connected and when it last synced, this device's name, and
/// whether it is pairing.
#[tauri::command]
#[specta::specta]
pub(crate) async fn sync_status(sync: State<'_, SyncState>) -> Result<SyncStatus, AppError> {
    let node = sync.node()?;
    on_worker(move || Ok(node.status())).await
}

/// Opens a pairing window for five minutes, closing one already open: the code to type on another
/// computer and the QR code for a phone. The first device to pair closes it.
#[tauri::command]
#[specta::specta]
pub(crate) async fn start_pairing(sync: State<'_, SyncState>) -> Result<PairingOffer, AppError> {
    let node = sync.node()?;
    let (code, invitation) = node.start_pairing().await?;
    // Dev only, desktop only (a phone's stderr goes to logcat): `just sync-check` reads the shown
    // code here to type it on the other instance, `just sync-emulator-check` what the QR code holds
    // to hand it to the emulator as scanned.
    #[cfg(all(debug_assertions, desktop))]
    eprintln!("caldr sync (dev): showing the pairing code {code}");
    let closes_at = Timestamp::now()
        .checked_add(jiff::SignedDuration::try_from(PAIRING_LIFETIME).unwrap_or_default())
        .unwrap_or(Timestamp::MAX);
    let offer = on_worker(move || offer(code, &invitation, closes_at)).await?;
    #[cfg(all(debug_assertions, desktop))]
    eprintln!("caldr sync (dev): the QR code holds {}", offer.uri);
    Ok(offer)
}

fn offer(
    code: PairingCode,
    invitation: &Invitation,
    closes_at: Timestamp,
) -> Result<PairingOffer, AppError> {
    let uri = invitation.to_uri();
    let qr = QrCode::new(uri.as_bytes())
        .map_err(|error| {
            eprintln!("caldr sync: couldn't draw the QR code: {error}");
            AppError::WorkerStopped
        })?
        .render::<svg::Color<'_>>()
        .min_dimensions(240, 240)
        .dark_color(svg::Color("#000000"))
        .light_color(svg::Color("#ffffff"))
        .build();
    Ok(PairingOffer {
        code: code.to_string(),
        uri,
        qr,
        closes_at,
    })
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn stop_pairing(sync: State<'_, SyncState>) -> Result<SyncStatus, AppError> {
    let node = sync.node()?;
    on_worker(move || {
        node.stop_pairing();
        Ok(node.status())
    })
    .await
}

/// Pairs with the device on this network showing `code` (eight digits, spaces and dashes ignored)
/// and takes its calendar, this device's own types and events copied in; the frontend then hears
/// `calendar-changed`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn join_by_code(
    sync: State<'_, SyncState>,
    code: String,
) -> Result<SyncStatus, AppError> {
    let node = sync.node()?;
    let code = PairingCode::parse(&code)?;
    node.join_by_code(code).await?;
    on_worker(move || Ok(node.status())).await
}

/// As `join_by_code`, with what a phone scanned from the other device's QR code.
#[tauri::command]
#[specta::specta]
pub(crate) async fn join_by_invitation(
    sync: State<'_, SyncState>,
    uri: String,
) -> Result<SyncStatus, AppError> {
    join(sync.node()?, &uri).await
}

/// Joins the device whose QR code held `uri`: the command's work, and the debug APK's stand-in for
/// the camera.
async fn join(node: Node, uri: &str) -> Result<SyncStatus, AppError> {
    let invitation = Invitation::parse(uri.trim())?;
    node.join_by_invitation(invitation).await?;
    on_worker(move || Ok(node.status())).await
}

/// Debug APKs only: `uri` handed over as if the camera had scanned it (the start intent's `scan`
/// extra, from `just sync-emulator-check`, as the emulator's camera cannot read a QR code shown on
/// another screen). It takes a scan's way on: the local network permission asked, then joined as
/// `join_by_invitation` joins. The page hears the result as `sync-status` and `calendar-changed`.
#[cfg(all(target_os = "android", debug_assertions))]
pub(crate) async fn join_scanned(app: AppHandle, uri: String) {
    let joined = async {
        let node = app.state::<SyncState>().node()?;
        let asking = app.clone();
        on_worker(move || may_reach_network(&asking)).await?;
        join(node, &uri).await
    };
    match joined.await {
        Ok(_) => eprintln!("caldr sync (dev): joined the device of the scan handed over"),
        Err(error) => eprintln!("caldr sync (dev): couldn't join the scan handed over: {error:?}"),
    }
}

/// Unpairs the device with this `id` (from the status); a session with it ends.
#[tauri::command]
#[specta::specta]
pub(crate) async fn unpair(
    sync: State<'_, SyncState>,
    device: String,
) -> Result<SyncStatus, AppError> {
    let node = sync.node()?;
    node.unpair(&device).await?;
    on_worker(move || Ok(node.status())).await
}

/// Names this device for its paired devices.
#[tauri::command]
#[specta::specta]
pub(crate) async fn rename_device(
    sync: State<'_, SyncState>,
    name: String,
) -> Result<SyncStatus, AppError> {
    let node = sync.node()?;
    on_worker(move || {
        node.rename(&name)?;
        Ok(node.status())
    })
    .await
}

/// Asks for permission to reach devices on the local network if nobody decided yet (Android 17 and
/// later; call it before pairing), refusing with [`SyncFailure::NoLocalNetwork`] when caldr may not.
/// The desktop needs no permission.
#[tauri::command]
#[specta::specta]
pub(crate) async fn ensure_local_network_permission(app: AppHandle) -> Result<(), AppError> {
    on_worker(move || may_reach_network(&app)).await
}

fn may_reach_network(app: &AppHandle) -> Result<(), AppError> {
    if local_network(app) {
        Ok(())
    } else {
        Err(SyncFailure::NoLocalNetwork.into())
    }
}

#[cfg(target_os = "android")]
fn local_network(app: &AppHandle) -> bool {
    android::local_network(app)
}

#[cfg(not(target_os = "android"))]
fn local_network(_: &AppHandle) -> bool {
    true
}

/// Runs `work` on a blocking thread of the runtime the caller runs on.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, AppError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|_| AppError::WorkerStopped)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
