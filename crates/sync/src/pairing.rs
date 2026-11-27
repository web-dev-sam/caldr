//! What pairing starts from. The device showing the pairing page opens a [`PairingWindow`]: a one-time
//! 32-byte secret and an 8-digit code, both good for a few minutes and a few attempts. A phone scans the
//! secret, with the device's key and addresses, as an [`Invitation`] in a QR code; a desktop types the
//! code, which carries no key: it goes through a PAKE so that each connection tests one guess only.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::SyncError;
use crate::identity::{Identity, PublicKey, hex, unhex};

/// How long a pairing window stays open.
pub const PAIRING_LIFETIME: Duration = Duration::from_mins(5);
/// Typed codes a pairing window answers; the first device to pair closes it.
pub const PAIRING_ATTEMPTS: u32 = 3;
const DIGITS: usize = 8;
/// The digits discovery advertises, so a device typing the code connects to the device showing it
/// and spends no attempt elsewhere. They leave six digits secret.
const NAMEPLATE: usize = 2;

/// An 8-digit pairing code, shown as `1234 5678`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PairingCode([u8; DIGITS]);

impl PairingCode {
    /// A code as typed: eight digits, spaces and dashes ignored.
    pub fn parse(text: &str) -> Result<Self, SyncError> {
        let digits: Vec<u8> = text
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .map(|c| c.to_digit(10).and_then(|digit| u8::try_from(digit).ok()))
            .collect::<Option<_>>()
            .ok_or(SyncError::BadCode)?;
        <[u8; DIGITS]>::try_from(digits)
            .map(Self)
            .map_err(|_| SyncError::BadCode)
    }

    fn random() -> Result<Self, SyncError> {
        let mut bytes = [0; 8];
        getrandom::fill(&mut bytes).map_err(SyncError::Random)?;
        // 2⁶⁴ is no multiple of 10⁸; the bias that leaves is below one in a hundred million.
        let mut number = u64::from_le_bytes(bytes) % 100_000_000;
        let mut digits = [0; DIGITS];
        for digit in digits.iter_mut().rev() {
            *digit = u8::try_from(number % 10).unwrap_or(0);
            number /= 10;
        }
        Ok(Self(digits))
    }

    /// The first two digits, which discovery advertises while the window is open.
    #[must_use]
    pub fn nameplate(self) -> String {
        self.text()[..NAMEPLATE].to_owned()
    }

    fn text(self) -> String {
        self.0
            .iter()
            .map(|digit| char::from(b'0' + digit))
            .collect()
    }

    pub(crate) fn password(self) -> Vec<u8> {
        self.text().into_bytes()
    }
}

impl fmt::Display for PairingCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = self.text();
        write!(formatter, "{} {}", &text[..4], &text[4..])
    }
}

impl fmt::Debug for PairingCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PairingCode(..)")
    }
}

/// What a QR code carries: the showing device's key, the window's secret and where to reach it.
#[derive(Clone, PartialEq, Eq)]
pub struct Invitation {
    pub key: PublicKey,
    pub secret: [u8; 32],
    /// Socket addresses (`192.168.1.20:47100`), for where discovery is blocked.
    pub addresses: Vec<String>,
}

impl fmt::Debug for Invitation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Invitation")
            .field("key", &self.key)
            .field("addresses", &self.addresses)
            .finish_non_exhaustive()
    }
}

const SCHEME: &str = "caldr://pair?";

impl Invitation {
    /// `caldr://pair?key=<hex>&secret=<hex>&addr=192.168.1.20:47100,[fe80::1]:47100`, for the QR code.
    #[must_use]
    pub fn to_uri(&self) -> String {
        format!(
            "{SCHEME}key={}&secret={}&addr={}",
            self.key,
            hex(&self.secret),
            self.addresses.join(",")
        )
    }

    pub fn parse(uri: &str) -> Result<Self, SyncError> {
        let bad = |why: &str| SyncError::BadInvitation(why.to_owned());
        let query = uri
            .strip_prefix(SCHEME)
            .ok_or_else(|| bad("not a caldr pairing link"))?;
        let (mut key, mut secret, mut addresses) = (None, None, Vec::new());
        for pair in query.split('&') {
            match pair.split_once('=') {
                Some(("key", value)) => key = Some(value.parse()?),
                Some(("secret", value)) => {
                    secret = Some(unhex(value).ok_or_else(|| bad("the secret does not read"))?);
                }
                Some(("addr", value)) => {
                    addresses = value
                        .split(',')
                        .filter(|address| !address.is_empty())
                        .map(str::to_owned)
                        .collect();
                }
                // Fields a newer build adds are passed over.
                _ => {}
            }
        }
        Ok(Self {
            key: key.ok_or_else(|| bad("no key"))?,
            secret: secret.ok_or_else(|| bad("no secret"))?,
            addresses,
        })
    }
}

/// A device's open invitation to pair: shared by every connection that arrives while it is shown.
#[derive(Clone)]
pub struct PairingWindow {
    state: Arc<Mutex<WindowState>>,
}

struct WindowState {
    code: PairingCode,
    secret: [u8; 32],
    closes_at: Instant,
    /// Typed-code connections still answered; the QR's secret cannot be guessed and spends none.
    code_attempts_left: u32,
    closed: bool,
}

impl WindowState {
    fn open(&self) -> bool {
        !self.closed && Instant::now() < self.closes_at
    }
}

impl fmt::Debug for PairingWindow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PairingWindow(..)")
    }
}

impl PairingWindow {
    /// A fresh code and secret from the system's random source, good for `lifetime`, one pairing
    /// and [`PAIRING_ATTEMPTS`] typed codes.
    pub fn open(lifetime: Duration) -> Result<Self, SyncError> {
        let mut secret = [0; 32];
        getrandom::fill(&mut secret).map_err(SyncError::Random)?;
        Ok(Self {
            state: Arc::new(Mutex::new(WindowState {
                code: PairingCode::random()?,
                secret,
                closes_at: Instant::now() + lifetime,
                code_attempts_left: PAIRING_ATTEMPTS,
                closed: false,
            })),
        })
    }

    #[must_use]
    pub fn code(&self) -> PairingCode {
        self.lock().code
    }

    /// The QR code's content for this window.
    #[must_use]
    pub fn invitation(&self, identity: &Identity, addresses: Vec<String>) -> Invitation {
        Invitation {
            key: identity.public_key(),
            secret: self.lock().secret,
            addresses,
        }
    }

    /// Whether a device can still pair: not yet paired through it, closed or expired.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.lock().open()
    }

    /// Whether a typed code is still answered (discovery advertises the nameplate only then);
    /// the QR code may outlast it.
    #[must_use]
    pub fn accepts_code(&self) -> bool {
        let state = self.lock();
        state.open() && state.code_attempts_left > 0
    }

    pub fn close(&self) {
        self.lock().closed = true;
    }

    /// The code and secret to pair with, for a connection that has just said how it pairs; a
    /// typed code spends one attempt. Refused once the window is closed or expired, or for a code
    /// when none are left.
    pub(crate) fn begin_attempt(&self, code: bool) -> Result<(PairingCode, [u8; 32]), SyncError> {
        let mut state = self.lock();
        if !state.open() {
            return Err(SyncError::PairingClosed);
        }
        if code {
            if state.code_attempts_left == 0 {
                return Err(SyncError::PairingClosed);
            }
            state.code_attempts_left -= 1;
        }
        Ok((state.code, state.secret))
    }

    /// Ends a pairing whose handshake succeeded: refused when the window closed or expired while
    /// it ran (a connection held open must not pair later), and closes it otherwise.
    pub(crate) fn finish(&self) -> Result<(), SyncError> {
        let mut state = self.lock();
        if !state.open() {
            return Err(SyncError::PairingClosed);
        }
        state.closed = true;
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, WindowState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
