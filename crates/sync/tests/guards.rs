//! What keeps a paired device, a former one, or a stranger on the network within bounds: unpairing
//! ends a session and is never undone by one, a device switches groups only after leaving its own,
//! and connections that stall or crowd in are let go.

mod common;

use std::time::Duration;

use caldr_sync::{
    HANDSHAKE_TIMEOUT, Join, MAX_CONNECTING, PAIRING_LIFETIME, PairingWindow, SyncError,
};
use common::{Gate, Peer, connection, converged, pair, pair_with, row};

/// Unpairing ends a running session at once, on the side that unpaired; the other side sees the
/// connection close, or break if it was writing just then.
#[tokio::test]
async fn unpairing_ends_a_running_session() {
    let (desk, laptop) = (Peer::new("desk"), Peer::new("laptop"));
    desk.change(|store| store.add_first_type().unwrap());
    let running = pair(&desk, &laptop).await;
    converged(&[&desk, &laptop]).await;
    desk.engine.unpair(laptop.key()).await.unwrap();
    let ended = running.ended().await;
    assert!(
        matches!(&ended[0], Err(SyncError::UnknownDevice(key)) if *key == laptop.key()),
        "{:?}",
        ended[0]
    );
    assert!(
        matches!(&ended[1], Ok(()) | Err(SyncError::Io(_))),
        "{:?}",
        ended[1]
    );
    assert_eq!(desk.paired_names(), Vec::<String>::new());
}

/// A device whose key was stolen finishes the handshake, holds back its hello until it is
/// unpaired, then says hello: it stays unpaired.
#[tokio::test]
async fn a_device_unpaired_during_its_handshake_is_not_paired_again() {
    let (desk, laptop) = (Peer::new("desk"), Peer::new("laptop"));
    desk.change(|store| store.add_first_type().unwrap());
    pair(&desk, &laptop).await.stop().await;

    let ((call_read, call_write), (answer_read, answer_write)) = connection();
    // The calling side's third frame is its hello: prelude, handshake, hello.
    let (gate, reached, release) = Gate::new(call_write, 3);
    let answering = desk.engine.clone();
    let answered = tokio::spawn(async move {
        answering
            .accept(answer_read, answer_write, None)
            .await
            .err()
    });
    let calling = laptop.engine.clone();
    let desk_key = desk.key();
    let called =
        tokio::spawn(async move { calling.connect(call_read, gate, desk_key).await.err() });
    reached.await.unwrap();
    desk.engine.unpair(laptop.key()).await.unwrap();
    release.send(()).unwrap();
    let answered = answered.await.unwrap();
    assert!(
        matches!(answered, Some(SyncError::UnknownDevice(key)) if key == laptop.key()),
        "{answered:?}"
    );
    let _ = called.await;
    assert_eq!(desk.paired_names(), Vec::<String>::new());
    assert_eq!(
        desk.device.lock().unwrap().paired_devices(),
        Vec::<caldr_store::PairedDevice>::new()
    );
}

/// A device whose `device.json` was refused cannot tell whether it is in a group, so it joins none.
#[tokio::test]
async fn a_device_that_cannot_read_its_paired_devices_joins_no_group() {
    let laptop = Peer::new("laptop");
    let path = laptop.folder().join("device.json");
    std::fs::write(&path, "{ not json").unwrap();
    let refused = std::sync::Arc::new(std::sync::Mutex::new(caldr_store::Device::open(&path)));
    assert!(refused.lock().unwrap().refusal().is_some());
    let identity = laptop.engine.identity().clone();
    let engine = caldr_sync::Engine::new(laptop.store.clone(), refused, identity, "laptop");

    let window = PairingWindow::open(PAIRING_LIFETIME).unwrap();
    let ((_, _), (join_read, join_write)) = connection();
    let joined = engine
        .join(join_read, join_write, Join::Code(window.code()))
        .await
        .err();
    assert!(
        matches!(joined, Some(SyncError::AlreadyPaired)),
        "{joined:?}"
    );
    assert_eq!(laptop.store().document_id().unwrap(), None);
}

/// A device in a group cannot join another before leaving its own: its partners would otherwise
/// meet a document they never shared. Once it has unpaired them, it can.
#[tokio::test]
async fn a_device_leaves_its_group_before_joining_another() {
    let (desk, laptop, phone) = (Peer::new("desk"), Peer::new("laptop"), Peer::new("phone"));
    let personal = desk.change(|store| store.add_first_type().unwrap().unwrap().id);
    desk.add_event(personal, "Dentist", 4);
    let gym = phone.add_type("Gym");
    phone.add_event(gym, "Climb", 7);
    let running = pair(&desk, &laptop).await;
    converged(&[&desk, &laptop]).await;

    let window = PairingWindow::open(PAIRING_LIFETIME).unwrap();
    let ((_, _), (join_read, join_write)) = connection();
    let refused = laptop
        .engine
        .join(join_read, join_write, Join::Code(window.code()))
        .await
        .err();
    assert!(
        matches!(refused, Some(SyncError::AlreadyPaired)),
        "{refused:?}"
    );
    assert_eq!(laptop.calendar(), [row("Dentist", "Personal")]);

    laptop.engine.unpair(desk.key()).await.unwrap();
    running.ended().await;
    let joined = pair_with(&phone, &laptop, &window, Join::Code(window.code()))
        .await
        .unwrap();
    assert_eq!(
        converged(&[&phone, &laptop]).await,
        [row("Climb", "Gym"), row("Dentist", "Personal")]
    );
    assert_eq!(phone.calendar().len(), 2);
    assert_eq!(
        desk.calendar(),
        [row("Dentist", "Personal")],
        "the old group is untouched"
    );
    joined.stop().await;
}

/// Connections that never say anything hold a place for [`HANDSHAKE_TIMEOUT`] at most, and no more
/// than [`MAX_CONNECTING`] are answered at once.
#[tokio::test(start_paused = true)]
async fn stalled_connections_time_out_and_crowds_are_refused() {
    let desk = Peer::new("desk");
    let mut silent = Vec::new();
    let mut stalled = Vec::new();
    for _ in 0..MAX_CONNECTING {
        let ((read, write), other_end) = connection();
        silent.push(other_end);
        let engine = desk.engine.clone();
        stalled.push(tokio::spawn(async move {
            engine.accept(read, write, None).await.err()
        }));
    }
    tokio::task::yield_now().await;
    let ((read, write), _other_end) = connection();
    let crowded = desk.engine.accept(read, write, None).await.err();
    assert!(matches!(crowded, Some(SyncError::Busy)), "{crowded:?}");

    tokio::time::sleep(HANDSHAKE_TIMEOUT + Duration::from_secs(1)).await;
    for task in stalled {
        let ended = task.await.unwrap();
        assert!(matches!(ended, Some(SyncError::TimedOut)), "{ended:?}");
    }
    let ((read, write), _other_end) = connection();
    let freed = tokio::spawn({
        let engine = desk.engine.clone();
        async move { engine.accept(read, write, None).await.err() }
    });
    tokio::time::sleep(HANDSHAKE_TIMEOUT + Duration::from_secs(1)).await;
    let freed = freed.await.unwrap();
    assert!(
        matches!(freed, Some(SyncError::TimedOut)),
        "a place again: {freed:?}"
    );
    drop(silent);
}
