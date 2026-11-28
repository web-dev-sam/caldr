//! Devices for the sync tests: each a store and a `device.json` in its own folder, an engine over them,
//! and connections over in-memory streams.

#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers: each test file uses a different part, and a failure is a test failure"
)]

pub mod copies;

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use caldr_core::{
    DayRange, EventId, EventInput, EventPatch, TimeZoneName, TypeId, TypeName, WhenInput, Zones,
};
use caldr_store::{Device, Store};
use caldr_sync::{
    Engine, FrameWrite, Identity, Join, PAIRING_LIFETIME, PairingWindow, PublicKey, StreamReader,
    StreamWriter, SyncError, stream,
};
use jiff::Timestamp;
use jiff::civil::date;
use jiff::tz::TimeZone;
use tempfile::TempDir;
use tokio::io::{DuplexStream, ReadHalf, WriteHalf, duplex};
use tokio::task::JoinHandle;

pub type Reader = StreamReader<ReadHalf<DuplexStream>>;
pub type Writer = StreamWriter<WriteHalf<DuplexStream>>;

pub struct TestZones;

impl Zones for TestZones {
    fn get(&self, name: &TimeZoneName) -> Option<TimeZone> {
        (name.as_str() == "UTC").then_some(TimeZone::UTC)
    }
}

/// One device: its folder, store, device state and engine.
pub struct Peer {
    pub engine: Engine,
    pub store: Arc<Mutex<Store>>,
    pub device: Arc<Mutex<Device>>,
    name: String,
    folder: TempDir,
}

impl Peer {
    pub fn new(name: &str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let device = Device::open(folder.path().join("device.json"));
        let store = Store::open(
            folder.path().join("caldr.automerge"),
            TestZones,
            Timestamp::UNIX_EPOCH,
        )
        .unwrap();
        let store = Arc::new(Mutex::new(store));
        let device = Arc::new(Mutex::new(device));
        let engine = engine(&store, &device, name);
        Self {
            engine,
            store,
            device,
            name: name.to_owned(),
            folder,
        }
    }

    pub fn folder(&self) -> &std::path::Path {
        self.folder.path()
    }

    pub fn key(&self) -> PublicKey {
        self.engine.identity().public_key()
    }

    pub fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap()
    }

    /// Changes the document as a command would: then tells the engine, so sessions push.
    pub fn change<T>(&self, work: impl FnOnce(&mut Store) -> T) -> T {
        let done = work(&mut self.store());
        self.engine.local_change();
        done
    }

    pub fn add_type(&self, name: &str) -> TypeId {
        self.change(|store| store.add_type(TypeName::parse(name).unwrap()).unwrap().id)
    }

    /// An event on 2026-11-`day` at 09:00 UTC for 30 minutes.
    pub fn add_event(&self, type_id: TypeId, title: &str, day: i8) -> EventId {
        let new = EventInput {
            type_id: Some(type_id),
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
        .check(&TestZones)
        .unwrap();
        self.change(|store| store.add_event(new).unwrap().id)
    }

    pub fn edit(&self, id: EventId, patch: EventPatch) {
        let change = patch.check(&TestZones).unwrap();
        self.change(|store| store.update_event(id, change).unwrap());
    }

    pub fn retitle(&self, id: EventId, title: &str) {
        self.edit(
            id,
            EventPatch {
                title: Some(title.to_owned()),
                ..EventPatch::default()
            },
        );
    }

    /// Every occurrence in November 2026 as (title, type name, description), sorted.
    pub fn calendar(&self) -> Vec<(String, String, String)> {
        let store = self.store();
        let types = store.list_types().unwrap();
        let range = DayRange {
            first: date(2026, 11, 1),
            days: 30,
        };
        let mut found: Vec<_> = store
            .occurrences(range, &TimeZone::UTC, Timestamp::UNIX_EPOCH)
            .unwrap()
            .into_iter()
            .map(|found| {
                let kind = types.iter().find(|kind| kind.id == found.type_id).unwrap();
                (
                    found.title.as_str().to_owned(),
                    kind.name.as_str().to_owned(),
                    found.description,
                )
            })
            .collect();
        found.sort();
        found
    }

    pub fn type_names(&self) -> Vec<String> {
        let types = self.store().list_types().unwrap();
        types
            .into_iter()
            .map(|kind| kind.name.as_str().to_owned())
            .collect()
    }

    pub fn paired_names(&self) -> Vec<String> {
        let paired = self.device.lock().unwrap().paired_devices();
        paired.into_iter().map(|device| device.name).collect()
    }

    /// Pairs with `other` by hand, as if a pairing had happened, without adopting anything; then
    /// starts the engine again, as the app would, since the engine alone pairs.
    pub fn trust(&mut self, other: &Self) {
        self.device
            .lock()
            .unwrap()
            .remember_paired(caldr_store::PairedDevice {
                key: other.key().0,
                name: "trusted by hand".to_owned(),
                addresses: Vec::new(),
            })
            .unwrap();
        self.engine = engine(&self.store, &self.device, &self.name);
    }
}

fn engine(store: &Arc<Mutex<Store>>, device: &Arc<Mutex<Device>>, name: &str) -> Engine {
    let identity = Identity::load_or_create(&mut device.lock().unwrap()).unwrap();
    let engine = Engine::new(Arc::clone(store), Arc::clone(device), identity, name);
    engine.set_addresses(vec![format!("{name}.local:47100")]);
    engine
}

/// The two ends of an in-memory connection.
pub fn connection() -> ((Reader, Writer), (Reader, Writer)) {
    let (one, other) = duplex(64 * 1024);
    let (one_read, one_write) = tokio::io::split(one);
    let (other_read, other_write) = tokio::io::split(other);
    (stream(one_read, one_write), stream(other_read, other_write))
}

/// Two running sessions; aborting them closes the connection.
pub struct Running(pub Vec<JoinHandle<Result<(), SyncError>>>);

impl Running {
    pub async fn stop(self) {
        for task in &self.0 {
            task.abort();
        }
        for task in self.0 {
            let _ = task.await;
        }
    }

    /// How each session ended, waiting at most a few seconds for them to.
    pub async fn ended(self) -> Vec<Result<(), SyncError>> {
        let mut ended = Vec::new();
        for task in self.0 {
            let result = tokio::time::timeout(Duration::from_secs(5), task)
                .await
                .expect("the session ends");
            ended.push(result.unwrap());
        }
        ended
    }
}

/// A writer that stops before its `at`-th frame: it says so, then waits to be let go.
pub struct Gate {
    inner: Writer,
    written: usize,
    at: usize,
    reached: Option<tokio::sync::oneshot::Sender<()>>,
    release: Option<tokio::sync::oneshot::Receiver<()>>,
}

impl Gate {
    pub fn new(
        inner: Writer,
        at: usize,
    ) -> (
        Self,
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (reached, on_reach) = tokio::sync::oneshot::channel();
        let (let_go, release) = tokio::sync::oneshot::channel();
        let gate = Self {
            inner,
            written: 0,
            at,
            reached: Some(reached),
            release: Some(release),
        };
        (gate, on_reach, let_go)
    }
}

impl FrameWrite for Gate {
    async fn write_frame(&mut self, frame: &[u8]) -> std::io::Result<()> {
        self.written += 1;
        if self.written == self.at {
            if let Some(reached) = self.reached.take() {
                let _ = reached.send(());
            }
            if let Some(release) = self.release.take() {
                let _ = release.await;
            }
        }
        self.inner.write_frame(frame).await
    }
}

/// `joining` pairs with `showing` by the code `showing` shows; both sessions then run.
pub async fn pair(showing: &Peer, joining: &Peer) -> Running {
    let window = PairingWindow::open(PAIRING_LIFETIME).unwrap();
    let code = window.code();
    pair_with(showing, joining, &window, Join::Code(code))
        .await
        .unwrap()
}

/// Pairs as `join` says; the session tasks run on success. The showing side's session runs as soon
/// as it is accepted, as the app runs it: the joining side receives the document from it.
pub async fn pair_with(
    showing: &Peer,
    joining: &Peer,
    window: &PairingWindow,
    join: Join,
) -> Result<Running, (SyncError, SyncError)> {
    let ((show_read, show_write), (join_read, join_write)) = connection();
    let engine = showing.engine.clone();
    let window = window.clone();
    let shown = tokio::spawn(async move {
        engine
            .accept(show_read, show_write, Some(&window))
            .await?
            .run()
            .await
    });
    match joining.engine.join(join_read, join_write, join).await {
        Ok(joined) => Ok(Running(vec![shown, tokio::spawn(joined.run())])),
        Err(joining) => {
            let showing = shown.await.unwrap().err().unwrap_or(SyncError::Closed);
            Err((showing, joining))
        }
    }
}

/// `calling` opens a session with the paired `answering`; both run.
pub async fn connect(calling: &Peer, answering: &Peer) -> Running {
    try_connect(calling, answering).await.unwrap()
}

pub async fn try_connect(
    calling: &Peer,
    answering: &Peer,
) -> Result<Running, (SyncError, SyncError)> {
    let ((call_read, call_write), (answer_read, answer_write)) = connection();
    let (called, answered) = tokio::join!(
        calling
            .engine
            .connect(call_read, call_write, answering.key()),
        answering.engine.accept(answer_read, answer_write, None),
    );
    match (called, answered) {
        (Ok(called), Ok(answered)) => Ok(Running(vec![
            tokio::spawn(called.run()),
            tokio::spawn(answered.run()),
        ])),
        (called, answered) => Err((
            called.err().unwrap_or(SyncError::Closed),
            answered.err().unwrap_or(SyncError::Closed),
        )),
    }
}

/// How long [`converged`] waits: devices that deadlock never converge, while a debug build on a
/// busy machine is only slow (two devices writing a dozen 100 kB events at each other converge in
/// about 7 s here idle, and took over 20 s with every core busy twice over).
const CONVERGE_WITHIN: Duration = Duration::from_secs(120);

/// Waits until every device holds the same document, and returns its November.
pub async fn converged(peers: &[&Peer]) -> Vec<(String, String, String)> {
    let waiting = async {
        loop {
            let heads: Vec<_> = peers.iter().map(|peer| peer.store().heads()).collect();
            if heads.windows(2).all(|pair| pair[0] == pair[1]) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(CONVERGE_WITHIN, waiting)
        .await
        .expect("the devices converge");
    let calendar = peers[0].calendar();
    for peer in &peers[1..] {
        assert_eq!(peer.calendar(), calendar);
    }
    calendar
}

pub fn row(title: &str, kind: &str) -> (String, String, String) {
    (title.to_owned(), kind.to_owned(), String::new())
}
