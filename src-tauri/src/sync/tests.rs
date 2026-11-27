//! Two app-side sync stacks on loopback, each with its own data folder: the store and `device.json`
//! as the app opens them, [`Shared`] telling sync of each change, and a [`Node`] listening on
//! 127.0.0.1 without discovery (pairing and reconnecting go by address, as where multicast is
//! blocked). `cargo test -p caldr-app sync -- --nocapture` prints the measurements.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use caldr_core::{DayRange, EventId, EventInput, EventPatch, TypeId, WhenInput};
use caldr_store::{Device, Store};
use caldr_sync::{Engine, Identity, Join, PairingCode, PublicKey, SyncError};
use jiff::Timestamp;
use jiff::civil::date;
use jiff::tz::TimeZone;
use tempfile::TempDir;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep};

use super::discovery::Found;
use super::net::{self, Connecting};
use super::{Config, Node, follow_merges, offer};
use crate::Shared;
use crate::error::{AppError, SyncFailure};
use crate::settings::DeviceState;
use crate::zones::SystemZones;

/// How long a test waits for something sync should do in milliseconds.
const PATIENCE: Duration = Duration::from_secs(10);

/// One running caldr, as far as sync goes.
struct App {
    shared: Shared,
    node: Node,
    run: JoinHandle<()>,
    /// How many times the window would have been told to refetch.
    told: Arc<AtomicUsize>,
    follow: JoinHandle<()>,
}

impl App {
    /// Opens the data folder as the app does and starts sync on loopback.
    fn open(folder: &Path, name: &str) -> Self {
        Self::start(folder, name, loopback(), true)
    }

    /// Opens the data folder as the app does, sync not running: edits made offline.
    fn offline(folder: &Path, name: &str) -> Self {
        Self::start(folder, name, loopback(), false)
    }

    fn start(folder: &Path, name: &str, config: Config, online: bool) -> Self {
        let device = DeviceState::new(Device::open(folder.join("device.json")));
        let mut store = Store::open(
            folder.join("caldr.automerge"),
            SystemZones,
            Timestamp::now(),
        )
        .unwrap();
        store.add_first_type().unwrap();
        let shared = Shared::new(store);
        let identity = Identity::load_or_create(&mut device.lock()).unwrap();
        let engine = Engine::new(shared.store(), device.shared(), identity, name);
        shared.attach_sync(engine.clone());
        let told = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&told);
        let follow = tokio::spawn(follow_merges(
            engine.subscribe(),
            shared.clone(),
            move || {
                counter.fetch_add(1, Ordering::SeqCst);
            },
        ));
        let node = Node::new(engine, device.shared(), config, name.to_owned());
        let run = if online {
            tokio::spawn(node.clone().run())
        } else {
            tokio::spawn(async {})
        };
        Self {
            shared,
            node,
            run,
            told,
            follow,
        }
    }

    /// Stops sync, as quitting the app does: every session ends.
    async fn quit(self) {
        self.follow.abort();
        self.run.abort();
        let _ = self.run.await;
    }

    fn key(&self) -> PublicKey {
        self.node.engine().identity().public_key()
    }

    fn first_type(&self) -> TypeId {
        self.shared.lock().list_types().unwrap()[0].id
    }

    /// Adds an event on 2026-11-`day` at 09:00 UTC, as the `add_event` command does.
    fn add_event(&self, title: &str, day: i8) -> EventId {
        let new = EventInput {
            type_id: Some(self.first_type()),
            title: title.to_owned(),
            when: WhenInput::Timed {
                date: date(2026, 11, day).to_string(),
                time: "09:00".to_owned(),
                zone: "UTC".to_owned(),
                duration: 30,
            },
            repeat: None,
            end: None,
            completable: None,
            location: String::new(),
            location_lat_lon: None,
            description: String::new(),
            reminder: None,
        }
        .check(&SystemZones)
        .unwrap();
        self.shared
            .change(|store| Ok(store.add_event(new)?))
            .unwrap()
            .id
    }

    fn edit(&self, id: EventId, patch: EventPatch) {
        let change = patch.check(&SystemZones).unwrap();
        self.shared
            .change(|store| Ok(store.update_event(id, change)?))
            .unwrap();
    }

    /// Every occurrence in November 2026 as (title, description), sorted.
    fn calendar(&self) -> Vec<(String, String)> {
        let range = DayRange {
            first: date(2026, 11, 1),
            days: 30,
        };
        let mut found: Vec<_> = self
            .shared
            .lock()
            .occurrences(range, &TimeZone::UTC, Timestamp::now())
            .unwrap()
            .into_iter()
            .map(|found| (found.title.as_str().to_owned(), found.description))
            .collect();
        found.sort();
        found
    }

    fn titles(&self) -> Vec<String> {
        self.calendar()
            .into_iter()
            .map(|(title, _)| title)
            .collect()
    }

    fn heads(&self) -> Vec<String> {
        let mut heads: Vec<String> = self
            .shared
            .lock()
            .heads()
            .iter()
            .map(ToString::to_string)
            .collect();
        heads.sort();
        heads
    }

    fn connected_to(&self, other: &Self) -> bool {
        let id = other.key().to_string();
        self.node
            .status()
            .devices
            .iter()
            .any(|device| device.id == id && device.connected)
    }

    /// Opens a pairing window: its code and the addresses the QR code would carry.
    async fn show_code(&self) -> (PairingCode, Vec<SocketAddr>) {
        let (code, invitation) = self.node.start_pairing().await.unwrap();
        (code, net::parse_addresses(&invitation.addresses).collect())
    }
}

/// Sync on 127.0.0.1, any free port, no discovery.
fn loopback() -> Config {
    Config {
        host: Ipv4Addr::LOCALHOST,
        port: 0,
        discovery: false,
    }
}

/// Waits until `done` holds, polling every millisecond; answers how long it took.
async fn until(what: &str, mut done: impl FnMut() -> bool) -> Duration {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < PATIENCE, "{what} took over {PATIENCE:?}");
        sleep(Duration::from_millis(1)).await;
    }
    start.elapsed()
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

async fn paired() -> (TempDir, App, TempDir, App) {
    let (desk_folder, laptop_folder) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let desk = App::open(desk_folder.path(), "Desk");
    let laptop = App::open(laptop_folder.path(), "Laptop");
    let (code, at) = desk.show_code().await;
    let name = laptop.node.join_at(Join::Code(code), &at).await.unwrap();
    assert_eq!(name, "Desk");
    until("the session after pairing", || {
        desk.connected_to(&laptop) && laptop.connected_to(&desk)
    })
    .await;
    (desk_folder, desk, laptop_folder, laptop)
}

/// The laptop, while caldr is not running there, adds an event and describes `shared_event`.
async fn edit_offline(folder: &Path, shared_event: EventId) {
    let offline = App::offline(folder, "Laptop");
    offline.add_event("Made on the laptop offline", 14);
    offline.edit(
        shared_event,
        EventPatch {
            description: Some("Described on the laptop".to_owned()),
            ..EventPatch::default()
        },
    );
    offline.quit().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_apps_pair_by_code_sync_each_change_and_catch_up_after_the_link_is_cut() {
    let (desk_folder, laptop_folder) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let desk = App::open(desk_folder.path(), "Desk");
    let laptop = App::open(laptop_folder.path(), "Laptop");
    desk.add_event("On the desk before pairing", 2);
    laptop.add_event("On the laptop before pairing", 3);

    let (code, at) = desk.show_code().await;
    assert!(desk.node.status().pairing);
    let paired_at = Instant::now();
    laptop.node.join_at(Join::Code(code), &at).await.unwrap();
    until("the session after pairing", || {
        desk.connected_to(&laptop) && laptop.connected_to(&desk)
    })
    .await;
    println!(
        "sync-check: paired by code in {:.1} ms",
        ms(paired_at.elapsed())
    );
    assert!(!desk.node.status().pairing, "pairing closes the window");
    until("both hold the same document", || {
        desk.heads() == laptop.heads()
    })
    .await;
    assert_eq!(
        desk.titles(),
        ["On the desk before pairing", "On the laptop before pairing"]
    );
    assert_eq!(laptop.calendar(), desk.calendar());

    // Each change reaches the other device.
    let mut delays = Vec::new();
    for round in 0..20 {
        let title = format!("Made on the desk {round}");
        desk.add_event(&title, 10);
        delays.push(until("the merge", || laptop.titles().contains(&title)).await);
    }
    delays.sort();
    println!(
        "sync-check: an event made on A is merged on B in {:.1} ms (median of 20; first {:.1} ms, slowest {:.1} ms)",
        ms(delays[10]),
        ms(delays[0]),
        ms(delays[19])
    );
    until("a last sync noted", || {
        laptop.node.status().devices[0].last_synced_at.is_some()
    })
    .await;

    // The laptop quits; both edit, one event on both sides.
    let shared_event = desk.add_event("Edited on both", 12);
    until("the merge", || {
        laptop.titles().contains(&"Edited on both".to_owned())
    })
    .await;
    laptop.quit().await;
    until("the desk notices", || {
        !desk.node.status().devices[0].connected
    })
    .await;
    desk.add_event("Made on the desk offline", 13);
    desk.edit(
        shared_event,
        EventPatch {
            title: Some("Retitled on the desk".to_owned()),
            ..EventPatch::default()
        },
    );
    edit_offline(laptop_folder.path(), shared_event).await;

    // The laptop starts again elsewhere (another port) and dials the desk's address from hello.
    let restarted = Instant::now();
    let laptop = App::open(laptop_folder.path(), "Laptop");
    until("the reconnection", || {
        desk.connected_to(&laptop) && laptop.connected_to(&desk)
    })
    .await;
    let reconnect = restarted.elapsed();
    let converged = until("both hold the same document", || {
        desk.heads() == laptop.heads()
    })
    .await;
    println!(
        "sync-check: from restart to reconnected {:.1} ms, the same document {:.1} ms later",
        ms(reconnect),
        ms(converged)
    );
    assert_eq!(laptop.calendar(), desk.calendar());
    let calendar = desk.calendar();
    assert!(calendar.contains(&("Made on the desk offline".to_owned(), String::new())));
    assert!(calendar.contains(&("Made on the laptop offline".to_owned(), String::new())));
    assert!(calendar.contains(&(
        "Retitled on the desk".to_owned(),
        "Described on the laptop".to_owned()
    )));
    println!(
        "sync-check: after the cut both show the same {} occurrences",
        calendar.len()
    );
    desk.quit().await;
    laptop.quit().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_wrong_code_is_refused_and_a_scanned_invitation_pairs() {
    let (desk_folder, phone_folder) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let desk = App::open(desk_folder.path(), "Desk");
    let phone = App::open(phone_folder.path(), "Phone");
    let (code, at) = desk.show_code().await;
    let mut digits = code.to_string().replace(' ', "").into_bytes();
    digits[7] = b'0' + (digits[7] - b'0' + 1) % 10;
    let wrong = PairingCode::parse(std::str::from_utf8(&digits).unwrap()).unwrap();
    let refused = phone
        .node
        .join_at(Join::Code(wrong), &at)
        .await
        .unwrap_err();
    assert!(matches!(
        refused,
        AppError::Sync {
            reason: SyncFailure::CodeRefused
        }
    ));
    assert!(
        desk.node.status().pairing,
        "a wrong code leaves the window open"
    );

    let (_, invitation) = desk.node.start_pairing().await.unwrap();
    let uri = invitation.to_uri();
    let scanned = caldr_sync::Invitation::parse(&uri).unwrap();
    assert_eq!(
        phone.node.join_by_invitation(scanned).await.unwrap(),
        "Desk"
    );
    until("the session after pairing", || desk.connected_to(&phone)).await;

    let tablet_folder = tempfile::tempdir().unwrap();
    let joined_again = App::open(tablet_folder.path(), "Tablet");
    let (code, at) = desk.show_code().await;
    let unreachable = joined_again
        .node
        .join_at(Join::Code(code), &["127.0.0.1:1".parse().unwrap()])
        .await
        .unwrap_err();
    assert!(matches!(
        unreachable,
        AppError::Sync {
            reason: SyncFailure::Unreachable
        }
    ));
    let busy_elsewhere = phone.node.join_at(Join::Code(code), &at).await.unwrap_err();
    assert!(matches!(
        busy_elsewhere,
        AppError::Sync {
            reason: SyncFailure::AlreadyPaired
        }
    ));
    desk.quit().await;
    phone.quit().await;
    joined_again.quit().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unpairing_ends_the_session_and_a_new_name_reaches_the_other_device() {
    let (_desk_folder, desk, laptop_folder, laptop) = paired().await;
    assert_eq!(laptop.node.status().devices[0].name, "Desk");

    desk.node.rename("  \u{202E}Study\n ").unwrap();
    assert_eq!(desk.node.status().name, "Study");
    assert!(matches!(
        desk.node.rename(" "),
        Err(AppError::Sync {
            reason: SyncFailure::NameEmpty
        })
    ));
    assert!(matches!(
        desk.node.rename(&"x".repeat(65)),
        Err(AppError::Sync {
            reason: SyncFailure::NameTooLong { max: 64 }
        })
    ));
    // The next hello carries it: the laptop starts again and hears it.
    laptop.quit().await;
    let laptop = App::open(laptop_folder.path(), "Laptop");
    until("the laptop hears the new name", || {
        laptop.node.status().devices[0].name == "Study" && laptop.connected_to(&desk)
    })
    .await;

    let refused = desk.node.unpair("not a key").await.unwrap_err();
    assert!(matches!(
        refused,
        AppError::Sync {
            reason: SyncFailure::NoSuchDevice
        }
    ));
    laptop.node.unpair(&desk.key().to_string()).await.unwrap();
    assert_eq!(laptop.node.status().devices.len(), 0);
    until("the desk notices", || !desk.connected_to(&laptop)).await;
    // The desk still lists the laptop, and dials it, but the laptop refuses.
    sleep(Duration::from_millis(1500)).await;
    assert!(!desk.connected_to(&laptop));
    assert_eq!(desk.node.status().devices.len(), 1);
    desk.quit().await;
    laptop.quit().await;
}

/// Real mDNS on this machine's networks: pairing finds the device showing the code by its
/// nameplate. Ignored: it needs multicast on a network interface.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs multicast on a network interface"]
async fn two_apps_find_each_other_by_mdns() {
    let open = |folder: &Path, name: &str| {
        let config = Config {
            port: 0,
            ..Config::app()
        };
        App::start(folder, name, config, true)
    };
    let (desk_folder, laptop_folder) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let desk = open(desk_folder.path(), "Desk");
    let laptop = open(laptop_folder.path(), "Laptop");
    let (code, _) = desk.node.start_pairing().await.unwrap();
    let started = Instant::now();
    assert_eq!(laptop.node.join_by_code(code).await.unwrap(), "Desk");
    println!(
        "sync-check: paired by a code found over mDNS in {:.1} ms",
        ms(started.elapsed())
    );
    desk.add_event("Found over mDNS", 5);
    until("the merge", || {
        laptop.titles().contains(&"Found over mDNS".to_owned())
    })
    .await;
    laptop.quit().await;
    let laptop = open(laptop_folder.path(), "Laptop");
    let found = until("the reconnection", || laptop.connected_to(&desk)).await;
    println!(
        "sync-check: reconnected after a restart in {:.1} ms",
        ms(found)
    );
    desk.quit().await;
    laptop.quit().await;
}

#[tokio::test]
async fn a_taken_port_falls_back_to_a_free_one() {
    let taken = net::listen(Ipv4Addr::LOCALHOST, 0).await.unwrap();
    let port = taken.local_addr().unwrap().port();
    let other = net::listen(Ipv4Addr::LOCALHOST, port).await.unwrap();
    assert_ne!(other.local_addr().unwrap().port(), port);
}

#[tokio::test]
async fn connections_are_kept_alive_and_few_wait_per_address() {
    let listener = net::listen(Ipv4Addr::LOCALHOST, 0).await.unwrap();
    let address = listener.local_addr().unwrap();
    let stream = net::connect_any(&["127.0.0.1:1".parse().unwrap(), address])
        .await
        .unwrap();
    let probe = stream.peer_addr().unwrap();
    let socket = socket2::SockRef::from(&stream);
    assert!(!socket.keepalive().unwrap());
    let _halves = net::frames(stream);
    assert_eq!(probe, address);

    let connecting = Connecting::default();
    let ip = address.ip();
    let first = connecting.admit(ip).unwrap();
    let second = connecting.admit(ip).unwrap();
    assert!(connecting.admit(ip).is_none(), "a third waits");
    assert!(connecting.admit("127.0.0.2".parse().unwrap()).is_some());
    drop(first);
    assert!(connecting.admit(ip).is_some());
    drop(second);
}

#[tokio::test]
async fn a_tuned_connection_probes_an_idle_link() {
    let listener = net::listen(Ipv4Addr::LOCALHOST, 0).await.unwrap();
    let stream = tokio::net::TcpStream::connect(listener.local_addr().unwrap())
        .await
        .unwrap();
    let std_stream = stream.into_std().unwrap();
    let stream = tokio::net::TcpStream::from_std(std_stream.try_clone().unwrap()).unwrap();
    let _halves = net::frames(stream);
    let socket = socket2::SockRef::from(&std_stream);
    assert!(socket.keepalive().unwrap());
    assert_eq!(
        socket.tcp_keepalive_time().unwrap(),
        Duration::from_secs(30)
    );
    #[cfg(target_os = "linux")]
    assert_eq!(
        socket.tcp_user_timeout().unwrap(),
        Some(Duration::from_secs(60))
    );
}

#[test]
fn a_pairing_offer_shows_the_code_split_in_two_and_a_qr_code_of_the_invitation() {
    let window = caldr_sync::PairingWindow::open(Duration::from_secs(60)).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let identity =
        Identity::load_or_create(&mut Device::open(folder.path().join("device.json"))).unwrap();
    let invitation = window.invitation(&identity, vec!["192.168.1.20:47100".to_owned()]);
    let offer = offer(window.code(), &invitation, Timestamp::UNIX_EPOCH).unwrap();
    assert_eq!(offer.code.len(), 9);
    assert_eq!(offer.code.as_bytes()[4], b' ');
    assert!(offer.uri.starts_with("caldr://pair?key="));
    assert!(offer.uri.ends_with("&addr=192.168.1.20:47100"));
    assert!(offer.qr.starts_with("<?xml"));
    assert!(offer.qr.contains("<svg"));
}

#[test]
fn sync_errors_read_as_the_failures_the_pages_explain() {
    let kind = |error: SyncError| serde_json::to_value(AppError::from(error)).unwrap();
    assert_eq!(
        kind(SyncError::PairingRefused),
        serde_json::json!({ "kind": "sync", "reason": { "kind": "codeRefused" } })
    );
    assert_eq!(
        kind(SyncError::BadCode),
        serde_json::json!({ "kind": "sync", "reason": { "kind": "badCode" } })
    );
    assert_eq!(
        kind(SyncError::Closed)["reason"]["kind"],
        serde_json::json!("connectionFailed")
    );
    assert_eq!(
        kind(SyncError::Worker)["kind"],
        serde_json::json!("workerStopped")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_code_two_devices_advertise_goes_to_neither() {
    let folder = tempfile::tempdir().unwrap();
    let laptop = App::open(folder.path(), "Laptop");
    let listener = net::listen(Ipv4Addr::LOCALHOST, 0).await.unwrap();
    let showing = Found {
        addresses: vec![listener.local_addr().unwrap()],
        nameplate: Some("12".to_owned()),
    };
    laptop.node.discovered(&"a".repeat(32), showing.clone());
    laptop.node.discovered(&"b".repeat(32), showing);
    let code = PairingCode::parse("1234 5678").unwrap();
    let refused = laptop.node.join_by_code(code).await.unwrap_err();
    assert!(matches!(
        refused,
        AppError::Sync {
            reason: SyncFailure::SeveralShowing
        }
    ));
    let dialed = tokio::time::timeout(Duration::from_millis(300), listener.accept()).await;
    assert!(dialed.is_err(), "neither device was dialed");
    laptop.quit().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_merge_wakes_the_reminders_and_tells_the_window() {
    let (_desk_folder, desk, _laptop_folder, laptop) = paired().await;
    until("the join told", || laptop.told.load(Ordering::SeqCst) > 0).await;
    // What pairing left for the reminders, taken away.
    let _ = tokio::time::timeout(Duration::ZERO, laptop.shared.changed().notified()).await;
    let told = laptop.told.load(Ordering::SeqCst);
    desk.add_event("Wakes the reminders", 20);
    tokio::time::timeout(PATIENCE, laptop.shared.changed().notified())
        .await
        .expect("the merge wakes the reminders");
    until("the window told", || {
        laptop.told.load(Ordering::SeqCst) > told
    })
    .await;
    desk.quit().await;
    laptop.quit().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_qr_code_pairs_with_the_device_that_proves_its_key_not_the_first_that_answers() {
    let (desk_folder, phone_folder) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let desk = App::open(desk_folder.path(), "Desk");
    let phone = App::open(phone_folder.path(), "Phone");
    let impostor = net::listen(Ipv4Addr::LOCALHOST, 0).await.unwrap();
    let impostor_at = impostor.local_addr().unwrap().to_string();
    let hangs_up = tokio::spawn(async move {
        while let Ok((stream, _)) = impostor.accept().await {
            drop(stream);
        }
    });
    let (_, mut invitation) = desk.node.start_pairing().await.unwrap();
    invitation.addresses.insert(0, impostor_at);
    assert_eq!(
        phone.node.join_by_invitation(invitation).await.unwrap(),
        "Desk"
    );
    hangs_up.abort();
    desk.quit().await;
    phone.quit().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_connection_that_says_nothing_is_closed_within_two_seconds() {
    let folder = tempfile::tempdir().unwrap();
    let desk = App::open(folder.path(), "Desk");
    let (_, at) = desk.show_code().await;
    let mut silent = tokio::net::TcpStream::connect(at[0]).await.unwrap();
    let opened = Instant::now();
    let mut byte = [0; 1];
    let read = tokio::time::timeout(
        Duration::from_secs(5),
        tokio::io::AsyncReadExt::read(&mut silent, &mut byte),
    )
    .await
    .expect("closed before the engine's 10 s");
    assert_eq!(read.unwrap(), 0);
    assert!(opened.elapsed() < Duration::from_secs(3));
    desk.quit().await;
}

#[test]
fn addresses_anyone_can_announce_are_filtered_and_capped_before_dialing() {
    let told: Vec<SocketAddr> = [
        "192.168.1.20:47100",
        "192.168.1.20:47100",
        "127.0.0.1:47100",
        "0.0.0.0:47100",
        "224.0.0.251:5353",
        "255.255.255.255:47100",
        "169.254.1.1:47100",
        "[::1]:47100",
        "[fe80::1]:47100",
        "10.0.0.5:0",
        "10.0.0.5:47100",
    ]
    .iter()
    .map(|address| address.parse().unwrap())
    .collect();
    assert_eq!(
        net::dialable(told.clone(), false),
        [
            "192.168.1.20:47100".parse::<SocketAddr>().unwrap(),
            "10.0.0.5:47100".parse().unwrap()
        ]
    );
    assert_eq!(
        net::dialable(told, true),
        ["127.0.0.1:47100".parse::<SocketAddr>().unwrap()]
    );
    let many = (1..=20).map(|host| SocketAddr::from(([192, 168, 1, host], 47_100)));
    assert_eq!(net::dialable(many, false).len(), caldr_sync::MAX_ADDRESSES);
}
