//! How a connection starts. The connecting side's first frame names the protocol version and what it
//! wants, and that prelude is the Noise prologue, so changing it in transit breaks the handshake:
//!
//! - a session with a paired device: Noise IK. The connecting side knows the key it expects; the
//!   answering side learns the caller's key from the first message and refuses one it is not paired
//!   with before answering.
//! - pairing with an invitation's secret (QR): Noise `XXpsk3` keyed by the 32-byte secret; the
//!   scanning side also checks the key it meets is the one the QR showed.
//! - pairing with a typed code: SPAKE2 on the code first, its key then keys `XXpsk3`. A code as a Noise
//!   key directly could be tested offline by whoever plays the other side; through SPAKE2 each
//!   connection tests one guess, and the window allows few.

use spake2::{Ed25519Group, Identity as SpakeIdentity, Password, Spake2};

use crate::SyncError;
use crate::channel::{Opener, Sealer, handshake, remote_key, split};
use crate::identity::{Identity, PublicKey};
use crate::pairing::{Invitation, PairingCode, PairingWindow};
use crate::transport::{FrameRead, FrameWrite};

pub(crate) const SESSION: &str = "Noise_IK_25519_ChaChaPoly_BLAKE2s";
const PAIRING: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";
/// The version of everything after the prelude; a device refuses another it does not speak.
pub(crate) const PROTOCOL: u8 = 1;
/// The SPAKE2 sides: the device typing the code, the device showing it.
const JOINING: &[u8] = b"caldr joining";
const SHOWING: &[u8] = b"caldr showing";

/// What a connection is for, the prelude's second byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Purpose {
    Session = 1,
    Invitation = 2,
    Code = 3,
}

/// How a device joins another.
#[derive(Clone, Debug)]
pub enum Join {
    /// Scanned from the other device's QR code.
    Invitation(Invitation),
    /// Typed from the other device's screen.
    Code(PairingCode),
}

/// An encrypted channel and the key of the device at its other end.
pub(crate) struct Opened<R, W> {
    pub(crate) opener: Opener<R>,
    pub(crate) sealer: Sealer<W>,
    pub(crate) peer: PublicKey,
}

/// Opens a session with the paired device `peer`.
pub(crate) async fn open_session<R: FrameRead, W: FrameWrite>(
    identity: &Identity,
    peer: PublicKey,
    mut read: R,
    mut write: W,
) -> Result<Opened<R, W>, SyncError> {
    let prelude = [PROTOCOL, Purpose::Session as u8];
    write.write_frame(&prelude).await?;
    let state = snow::Builder::new(SESSION.parse()?)
        .local_private_key(identity.secret())?
        .remote_public_key(&peer.0)?
        .prologue(&prelude)?
        .build_initiator()?;
    let (state, peer) = handshake(state, &mut read, &mut write, |_| Ok(())).await?;
    let (opener, sealer) = split(state, read, write)?;
    Ok(Opened {
        opener,
        sealer,
        peer,
    })
}

/// The prelude of an incoming connection: what it is for, and what else its frame carries.
pub(crate) async fn read_prelude<R: FrameRead>(
    read: &mut R,
) -> Result<(Purpose, Vec<u8>), SyncError> {
    let frame = read.read_frame().await?.ok_or(SyncError::Closed)?;
    let (&version, rest) = frame
        .split_first()
        .ok_or_else(|| SyncError::Protocol("an empty prelude".to_owned()))?;
    if version != PROTOCOL {
        return Err(SyncError::Incompatible(version));
    }
    let purpose = match rest.first() {
        Some(1) => Purpose::Session,
        Some(2) => Purpose::Invitation,
        Some(3) => Purpose::Code,
        other => return Err(SyncError::Protocol(format!("connection purpose {other:?}"))),
    };
    Ok((purpose, rest[1..].to_vec()))
}

/// Answers a session; refused, before anything is sent, unless the caller's key is in `paired`.
pub(crate) async fn accept_session<R: FrameRead, W: FrameWrite>(
    identity: &Identity,
    paired: &[PublicKey],
    mut read: R,
    mut write: W,
) -> Result<Opened<R, W>, SyncError> {
    let state = snow::Builder::new(SESSION.parse()?)
        .local_private_key(identity.secret())?
        .prologue(&[PROTOCOL, Purpose::Session as u8])?
        .build_responder()?;
    let (state, peer) = handshake(state, &mut read, &mut write, |state| {
        let key = remote_key(state)?;
        if paired.contains(&key) {
            Ok(())
        } else {
            Err(SyncError::UnknownDevice(key))
        }
    })
    .await?;
    let (opener, sealer) = split(state, read, write)?;
    Ok(Opened {
        opener,
        sealer,
        peer,
    })
}

/// Answers a pairing on the device showing `window`; `rest` is what the prelude frame carried after
/// the purpose (the joining side's SPAKE2 message, for a code). A code spends one of the window's
/// attempts; the pairing closes the window, or is refused if it closed meanwhile.
pub(crate) async fn accept_pairing<R: FrameRead, W: FrameWrite>(
    identity: &Identity,
    window: &PairingWindow,
    purpose: Purpose,
    rest: &[u8],
    mut read: R,
    mut write: W,
) -> Result<Opened<R, W>, SyncError> {
    let (code, secret) = window.begin_attempt(purpose == Purpose::Code)?;
    let psk = match purpose {
        Purpose::Code => {
            let (spake, ours) = Spake2::<Ed25519Group>::start_b(
                &Password::new(code.password()),
                &SpakeIdentity::new(JOINING),
                &SpakeIdentity::new(SHOWING),
            );
            write.write_frame(&ours).await?;
            psk(spake.finish(rest))?
        }
        Purpose::Invitation | Purpose::Session => secret,
    };
    let state = snow::Builder::new(PAIRING.parse()?)
        .local_private_key(identity.secret())?
        .psk(3, &psk)?
        .prologue(&[PROTOCOL, purpose as u8])?
        .build_responder()?;
    // The joining side proves the key in the last message: a failure there is a wrong code.
    let (state, peer) = match handshake(state, &mut read, &mut write, |_| Ok(())).await {
        Err(SyncError::Noise(_)) => return Err(SyncError::WrongCode),
        other => other?,
    };
    window.finish()?;
    let (opener, sealer) = split(state, read, write)?;
    Ok(Opened {
        opener,
        sealer,
        peer,
    })
}

/// Pairs with the device that showed the invitation or code.
pub(crate) async fn join_pairing<R: FrameRead, W: FrameWrite>(
    identity: &Identity,
    join: &Join,
    mut read: R,
    mut write: W,
) -> Result<Opened<R, W>, SyncError> {
    let (purpose, psk, expected) = match join {
        Join::Invitation(invitation) => {
            write
                .write_frame(&[PROTOCOL, Purpose::Invitation as u8])
                .await?;
            (Purpose::Invitation, invitation.secret, Some(invitation.key))
        }
        Join::Code(code) => {
            let (spake, ours) = Spake2::<Ed25519Group>::start_a(
                &Password::new(code.password()),
                &SpakeIdentity::new(JOINING),
                &SpakeIdentity::new(SHOWING),
            );
            let mut prelude = vec![PROTOCOL, Purpose::Code as u8];
            prelude.extend_from_slice(&ours);
            write.write_frame(&prelude).await?;
            let theirs = read.read_frame().await?.ok_or(SyncError::PairingRefused)?;
            (Purpose::Code, psk(spake.finish(&theirs))?, None)
        }
    };
    let state = snow::Builder::new(PAIRING.parse()?)
        .local_private_key(identity.secret())?
        .psk(3, &psk)?
        .prologue(&[PROTOCOL, purpose as u8])?
        .build_initiator()?;
    let checked = handshake(state, &mut read, &mut write, |state| {
        match (expected, remote_key(state)) {
            (Some(expected), Ok(met)) if met != expected => {
                Err(SyncError::WrongDevice { expected })
            }
            _ => Ok(()),
        }
    })
    .await;
    let (state, peer) = match checked {
        Err(SyncError::Closed) => return Err(SyncError::PairingRefused),
        other => other?,
    };
    let (opener, sealer) = split(state, read, write)?;
    Ok(Opened {
        opener,
        sealer,
        peer,
    })
}

fn psk(key: Result<Vec<u8>, spake2::Error>) -> Result<[u8; 32], SyncError> {
    key.ok()
        .and_then(|key| <[u8; 32]>::try_from(key).ok())
        .ok_or_else(|| SyncError::Protocol("an unreadable pairing message".to_owned()))
}
