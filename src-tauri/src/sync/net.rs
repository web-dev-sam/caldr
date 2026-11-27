//! The sockets under sync: one TCP port answers both sessions and pairing, connections are tuned so a
//! link to a device that left the network ends instead of hanging, and a device's addresses on the
//! LAN are what it tells the devices it meets.
//!
//! IPv4 only: every home network has it, and an IPv6 link-local address needs its interface named
//! before another device can dial it.

use std::collections::BTreeMap;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use caldr_sync::{FrameRead, MAX_ADDRESSES, Session, StreamReader, StreamWriter, SyncError};
use socket2::{SockRef, TcpKeepalive};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio::time::timeout;

use super::lock;

/// The port caldr listens on unless another program holds it: fixed, so the addresses a paired
/// device saved stay good from one start to the next. Unassigned by IANA.
pub(crate) const DEFAULT_PORT: u16 = 47_100;

/// How long dialing one address may take: on a LAN a device answers in milliseconds or not at all.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// Incoming connections from one address still before hello at a time: one device cannot take
/// every one of the engine's slots and keep the others out.
const CONNECTING_PER_ADDRESS: usize = 2;

/// How long an incoming connection may take to send its first frame: a device sends it the moment
/// it connects, so one that sends nothing gives its place back long before the engine's 10 s.
const FIRST_FRAME: Duration = Duration::from_secs(2);

/// An idle link is probed after this long, then every [`KEEPALIVE_INTERVAL`], and ends after
/// [`KEEPALIVE_PROBES`] unanswered probes: a device that left the network without closing is
/// noticed within a minute.
const KEEPALIVE_IDLE: Duration = Duration::from_secs(30);
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(10);
#[cfg(any(
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios"
))]
const KEEPALIVE_PROBES: u32 = 3;
/// Data unacknowledged this long ends the link (Linux and Android); keepalive covers only an
/// idle one.
#[cfg(any(target_os = "linux", target_os = "android"))]
const UNACKNOWLEDGED: Duration = Duration::from_secs(60);

/// The reading half of a connection; an incoming one must send its first frame within
/// [`FIRST_FRAME`].
pub(crate) struct Reader {
    frames: StreamReader<OwnedReadHalf>,
    first_within: Option<Duration>,
}

impl FrameRead for Reader {
    async fn read_frame(&mut self) -> io::Result<Option<Vec<u8>>> {
        match self.first_within.take() {
            Some(within) => timeout(within, self.frames.read_frame())
                .await
                .unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into())),
            None => self.frames.read_frame().await,
        }
    }
}

pub(crate) type Writer = StreamWriter<OwnedWriteHalf>;
/// A session over TCP.
pub(crate) type Link = Session<Reader, Writer>;

/// Listens on `port` of `host`, or on any free port when another program holds it.
pub(crate) async fn listen(host: Ipv4Addr, port: u16) -> io::Result<TcpListener> {
    match TcpListener::bind((host, port)).await {
        Err(error) if port != 0 && error.kind() == io::ErrorKind::AddrInUse => {
            eprintln!("caldr sync: port {port} is taken, so caldr listens on another one");
            TcpListener::bind((host, 0)).await
        }
        bound => bound,
    }
}

/// The frame halves of a connection this device dialed, tuned first.
pub(crate) fn frames(stream: TcpStream) -> (Reader, Writer) {
    halves(stream, None)
}

/// The frame halves of a connection this device answers, tuned first.
pub(crate) fn incoming_frames(stream: TcpStream) -> (Reader, Writer) {
    halves(stream, Some(FIRST_FRAME))
}

fn halves(stream: TcpStream, first_within: Option<Duration>) -> (Reader, Writer) {
    tune(&stream);
    let (read, write) = stream.into_split();
    let (frames, writer) = caldr_sync::stream(read, write);
    (
        Reader {
            frames,
            first_within,
        },
        writer,
    )
}

/// Keepalive, so a half-open link ends; no delay, as sync's frames are small and answered at once.
/// A system that refuses an option still syncs, so a refusal is only logged.
fn tune(stream: &TcpStream) {
    let socket = SockRef::from(stream);
    let keepalive = TcpKeepalive::new()
        .with_time(KEEPALIVE_IDLE)
        .with_interval(KEEPALIVE_INTERVAL);
    #[cfg(any(
        target_os = "linux",
        target_os = "android",
        target_os = "macos",
        target_os = "ios"
    ))]
    let keepalive = keepalive.with_retries(KEEPALIVE_PROBES);
    let mut tuned = socket.set_tcp_keepalive(&keepalive);
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        tuned = tuned.and_then(|()| socket.set_tcp_user_timeout(Some(UNACKNOWLEDGED)));
    }
    tuned = tuned.and_then(|()| stream.set_nodelay(true));
    if let Err(error) = tuned {
        eprintln!("caldr sync: couldn't tune a connection: {error}");
    }
}

/// Dials every address at once and keeps the first that answers; the others are dropped. For a
/// typed code, where each connection to the showing device spends one of its attempts.
pub(crate) async fn connect_any(addresses: &[SocketAddr]) -> io::Result<TcpStream> {
    let mut attempts = dial_all(addresses);
    let mut failed = io::Error::new(io::ErrorKind::NotFound, "no address to try");
    while let Some(attempt) = attempts.join_next().await {
        match attempt {
            Ok(Ok(stream)) => return Ok(stream),
            Ok(Err(error)) => failed = error,
            Err(error) => failed = io::Error::other(error),
        }
    }
    Err(failed)
}

/// Dials every address at once and runs `handshake` on each connection as it opens, one at a time,
/// until one succeeds: the first device that proves its key wins, not the first that answers TCP
/// (anyone on the network can announce an address). Connections not tried yet are dropped unused.
pub(crate) async fn connect_each<T, F, Fut>(
    addresses: &[SocketAddr],
    mut handshake: F,
) -> Result<T, SyncError>
where
    F: FnMut(TcpStream) -> Fut,
    Fut: Future<Output = Result<T, SyncError>>,
{
    let mut attempts = dial_all(addresses);
    let mut failed = SyncError::Io(io::Error::new(io::ErrorKind::NotFound, "no address to try"));
    while let Some(attempt) = attempts.join_next().await {
        let stream = match attempt {
            Ok(Ok(stream)) => stream,
            Ok(Err(error)) => {
                failed = error.into();
                continue;
            }
            Err(error) => {
                failed = io::Error::other(error).into();
                continue;
            }
        };
        match handshake(stream).await {
            Ok(done) => return Ok(done),
            Err(error) => failed = error,
        }
    }
    Err(failed)
}

fn dial_all(addresses: &[SocketAddr]) -> JoinSet<io::Result<TcpStream>> {
    let mut attempts = JoinSet::new();
    for &address in addresses {
        attempts.spawn(async move {
            timeout(CONNECT_TIMEOUT, TcpStream::connect(address))
                .await
                .unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into()))
        });
    }
    attempts
}

/// This device's IPv4 addresses on its networks, with `port`, as [`dialable`] keeps them.
pub(crate) fn lan_addresses(port: u16) -> Vec<String> {
    let interfaces = if_addrs::get_if_addrs().unwrap_or_else(|error| {
        eprintln!("caldr sync: couldn't list the network addresses: {error}");
        Vec::new()
    });
    let mut addresses: Vec<SocketAddr> = interfaces
        .into_iter()
        .map(|interface| SocketAddr::new(interface.ip(), port))
        .collect();
    addresses.sort_unstable();
    dialable(addresses, false)
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// Socket addresses as told, those that read; anything else is passed over.
pub(crate) fn parse_addresses<'a>(
    told: impl IntoIterator<Item = &'a String>,
) -> impl Iterator<Item = SocketAddr> {
    told.into_iter().filter_map(|address| address.parse().ok())
}

/// The addresses worth dialing among those discovery, a hello or a QR code told, which anyone on
/// the network can make up: IPv4 on a network (loopback only for a node on loopback itself, as the
/// tests are), never unspecified, broadcast, multicast, link-local or port 0; each once, at most
/// [`MAX_ADDRESSES`].
pub(crate) fn dialable(
    told: impl IntoIterator<Item = SocketAddr>,
    loopback: bool,
) -> Vec<SocketAddr> {
    let mut kept: Vec<SocketAddr> = Vec::new();
    for address in told {
        let SocketAddr::V4(v4) = address else {
            continue;
        };
        let ip = v4.ip();
        let unusable = ip.is_unspecified()
            || ip.is_broadcast()
            || ip.is_multicast()
            || ip.is_link_local()
            || ip.is_loopback() != loopback
            || v4.port() == 0;
        if !unusable && !kept.contains(&address) {
            kept.push(address);
            if kept.len() == MAX_ADDRESSES {
                break;
            }
        }
    }
    kept
}

/// Counts incoming connections per address until they reach hello.
#[derive(Clone, Default)]
pub(crate) struct Connecting(Arc<Mutex<BTreeMap<IpAddr, usize>>>);

/// One counted connection; dropping it lets the next one from its address in.
pub(crate) struct Counted {
    connecting: Connecting,
    ip: IpAddr,
}

impl Connecting {
    /// A place for a connection from `ip`, or `None` while [`CONNECTING_PER_ADDRESS`] others from it
    /// are still connecting.
    pub(crate) fn admit(&self, ip: IpAddr) -> Option<Counted> {
        let mut counts = lock(&self.0);
        let count = counts.entry(ip).or_default();
        if *count >= CONNECTING_PER_ADDRESS {
            return None;
        }
        *count += 1;
        Some(Counted {
            connecting: self.clone(),
            ip,
        })
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        let mut counts = lock(&self.connecting.0);
        if let Some(count) = counts.get_mut(&self.ip) {
            *count -= 1;
            if *count == 0 {
                counts.remove(&self.ip);
            }
        }
    }
}
