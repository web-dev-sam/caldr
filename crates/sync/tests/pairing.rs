//! Pairing: codes, invitations, attempts, and the identity it pairs.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use caldr_store::Device;
use caldr_sync::{
    Identity, Invitation, Join, PAIRING_ATTEMPTS, PAIRING_LIFETIME, PairingCode, PairingWindow,
    PublicKey, SyncError,
};
use common::{Gate, Peer, connection, converged, pair_with, row};

#[expect(clippy::unwrap_used, reason = "test helper")]
fn wrong(code: PairingCode) -> PairingCode {
    let text = code.to_string();
    let last = text.chars().last().unwrap().to_digit(10).unwrap();
    PairingCode::parse(&format!("{}{}", &text[..text.len() - 1], (last + 1) % 10)).unwrap()
}

#[tokio::test]
async fn a_wrong_code_fails_and_spends_an_attempt_until_none_are_left() {
    let (desk, laptop) = (Peer::new("desk"), Peer::new("laptop"));
    desk.change(|store| store.add_first_type().unwrap());
    let window = PairingWindow::open(PAIRING_LIFETIME).unwrap();
    let code = window.code();
    for _ in 0..PAIRING_ATTEMPTS {
        let Err((showing, joining)) =
            pair_with(&desk, &laptop, &window, Join::Code(wrong(code))).await
        else {
            panic!("paired with a wrong code");
        };
        assert!(matches!(showing, SyncError::WrongCode), "{showing}");
        assert!(matches!(joining, SyncError::PairingRefused), "{joining}");
    }
    assert!(!window.accepts_code());
    // Out of attempts, even the right code is refused.
    let Err((showing, joining)) = pair_with(&desk, &laptop, &window, Join::Code(code)).await else {
        panic!("paired after the code ran out of attempts");
    };
    assert!(matches!(showing, SyncError::PairingClosed), "{showing}");
    assert!(matches!(joining, SyncError::PairingRefused), "{joining}");
    assert!(desk.paired_names().is_empty() && laptop.paired_names().is_empty());
    assert_eq!(laptop.store().document_id().unwrap(), None);

    // Guessing spent the code, not the QR: its secret cannot be guessed, so a stranger trying codes
    // cannot keep a phone from pairing.
    assert!(window.is_open());
    let invitation = window.invitation(desk.engine.identity(), Vec::new());
    let running = pair_with(&desk, &laptop, &window, Join::Invitation(invitation))
        .await
        .unwrap();
    assert_eq!(laptop.paired_names(), ["desk"]);
    running.stop().await;
}

/// A QR pairing started while the window was open, then held back until it closed (another device
/// paired, or it expired), does not pair when it goes on: its secret may have leaked since.
#[tokio::test]
async fn a_pairing_held_open_past_its_window_is_refused() {
    let (desk, phone) = (Peer::new("desk"), Peer::new("phone"));
    desk.change(|store| store.add_first_type().unwrap());
    let window = PairingWindow::open(PAIRING_LIFETIME).unwrap();
    let invitation = window.invitation(desk.engine.identity(), Vec::new());
    let ((show_read, show_write), (join_read, join_write)) = connection();
    // The joining side's third frame is the handshake's last message, which proves the secret.
    let (gate, reached, release) = Gate::new(join_write, 3);
    let engine = desk.engine.clone();
    let shown_window = window.clone();
    let shown = tokio::spawn(async move {
        engine
            .accept(show_read, show_write, Some(&shown_window))
            .await
            .err()
    });
    let joining = phone.engine.clone();
    let joined = tokio::spawn(async move {
        joining
            .join(join_read, gate, Join::Invitation(invitation))
            .await
            .err()
    });
    reached.await.unwrap();
    window.close();
    release.send(()).unwrap();
    let showing = shown.await.unwrap();
    let joining = joined.await.unwrap();
    assert!(
        matches!(showing, Some(SyncError::PairingClosed)),
        "{showing:?}"
    );
    assert!(
        matches!(joining, Some(SyncError::PairingRefused)),
        "{joining:?}"
    );
    assert!(desk.paired_names().is_empty() && phone.paired_names().is_empty());
}

#[tokio::test]
async fn an_expired_window_refuses_the_right_code() {
    let (desk, laptop) = (Peer::new("desk"), Peer::new("laptop"));
    let window = PairingWindow::open(Duration::ZERO).unwrap();
    let Err((showing, joining)) =
        pair_with(&desk, &laptop, &window, Join::Code(window.code())).await
    else {
        panic!("paired after the window expired");
    };
    assert!(matches!(showing, SyncError::PairingClosed), "{showing}");
    assert!(matches!(joining, SyncError::PairingRefused), "{joining}");
}

/// The right code closes the window: a code is good for one pairing.
#[tokio::test]
async fn a_code_pairs_once() {
    let (desk, laptop, phone) = (Peer::new("desk"), Peer::new("laptop"), Peer::new("phone"));
    let personal = desk.change(|store| store.add_first_type().unwrap().unwrap().id);
    desk.add_event(personal, "Dentist", 4);
    let window = PairingWindow::open(PAIRING_LIFETIME).unwrap();
    let running = pair_with(&desk, &laptop, &window, Join::Code(window.code()))
        .await
        .unwrap();
    assert_eq!(
        converged(&[&desk, &laptop]).await,
        [row("Dentist", "Personal")]
    );
    assert!(!window.is_open());
    let Err((showing, _)) = pair_with(&desk, &phone, &window, Join::Code(window.code())).await
    else {
        panic!("a code paired twice");
    };
    assert!(matches!(showing, SyncError::PairingClosed), "{showing}");
    running.stop().await;
}

/// The QR code's invitation pairs, and is read back from its link; one naming another key is
/// refused by the scanning device.
#[tokio::test]
async fn an_invitation_pairs_with_the_device_it_names_only() {
    let (desk, phone) = (Peer::new("desk"), Peer::new("phone"));
    let personal = desk.change(|store| store.add_first_type().unwrap().unwrap().id);
    desk.add_event(personal, "Dentist", 4);
    let window = PairingWindow::open(PAIRING_LIFETIME).unwrap();
    let addresses = vec![
        "192.168.1.20:47100".to_owned(),
        "[fe80::1]:47100".to_owned(),
    ];
    let invitation = window.invitation(desk.engine.identity(), addresses.clone());
    let link = invitation.to_uri();
    assert!(link.starts_with("caldr://pair?key="), "{link}");
    let read = Invitation::parse(&link).unwrap();
    assert_eq!(read, invitation);
    assert_eq!(read.addresses, addresses);

    let forged = Invitation {
        key: Peer::new("elsewhere").key(),
        ..read.clone()
    };
    let Err((_, joining)) = pair_with(&desk, &phone, &window, Join::Invitation(forged)).await
    else {
        panic!("paired with the wrong device");
    };
    assert!(
        matches!(joining, SyncError::WrongDevice { expected } if expected != desk.key()),
        "{joining}"
    );

    let running = pair_with(&desk, &phone, &window, Join::Invitation(read))
        .await
        .unwrap();
    assert_eq!(
        converged(&[&desk, &phone]).await,
        [row("Dentist", "Personal")]
    );
    assert_eq!(phone.paired_names(), ["desk"]);
    running.stop().await;
}

#[test]
fn codes_read_as_typed() {
    let code = PairingCode::parse("1234 5678").unwrap();
    assert_eq!(code.to_string(), "1234 5678");
    assert_eq!(PairingCode::parse("1234-5678").unwrap(), code);
    assert_eq!(PairingCode::parse(" 12345678 ").unwrap(), code);
    assert_eq!(code.nameplate(), "12");
    for bad in ["1234 567", "1234 56789", "1234 567a", ""] {
        assert!(
            matches!(PairingCode::parse(bad), Err(SyncError::BadCode)),
            "{bad}"
        );
    }
    let window = PairingWindow::open(PAIRING_LIFETIME).unwrap();
    assert_eq!(window.code().to_string().len(), 9);
    assert!(Invitation::parse("https://example.com").is_err());
}

#[test]
fn a_device_keeps_its_identity_and_never_makes_one_over_an_unreadable_file() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("device.json");
    let made = Identity::load_or_create(&mut Device::open(&path)).unwrap();
    let again = Identity::load_or_create(&mut Device::open(&path)).unwrap();
    assert_eq!(made.public_key(), again.public_key());
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(written.contains(&made.public_key().to_string()));
    assert_eq!(
        made.public_key().to_string().parse::<PublicKey>().unwrap(),
        made.public_key()
    );
    assert_eq!(made.public_key().device_id().len(), 32);

    std::fs::write(&path, "{ not json").unwrap();
    let refused = Identity::load_or_create(&mut Device::open(&path));
    assert!(matches!(refused, Err(SyncError::Device(_))));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ not json");
}

/// The backup device's snapshot runs right before a pairing changes a calendar, on both sides,
/// and not for a pairing refused for its code.
#[tokio::test]
async fn the_hook_before_pairing_runs_once_a_pairing_goes_ahead() {
    let (desk, laptop) = (Peer::new("desk"), Peer::new("laptop"));
    desk.change(|store| store.add_first_type().unwrap());
    let counts = [Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0))];
    for (peer, count) in [&desk, &laptop].into_iter().zip(&counts) {
        let count = Arc::clone(count);
        peer.engine.before_pairing(move |store| {
            store.list_types().unwrap();
            count.fetch_add(1, Ordering::SeqCst);
        });
    }
    let window = PairingWindow::open(PAIRING_LIFETIME).unwrap();
    let code = window.code();
    assert!(
        pair_with(&desk, &laptop, &window, Join::Code(wrong(code)))
            .await
            .is_err()
    );
    assert_eq!(
        counts.each_ref().map(|count| count.load(Ordering::SeqCst)),
        [0, 0]
    );
    let running = pair_with(&desk, &laptop, &window, Join::Code(code))
        .await
        .unwrap();
    assert_eq!(
        counts.each_ref().map(|count| count.load(Ordering::SeqCst)),
        [1, 1]
    );
    running.stop().await;
}
