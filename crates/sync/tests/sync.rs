//! Devices pairing and syncing over in-memory connections.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use caldr_core::{EventInput, EventPatch, TypeId, WhenInput};
use caldr_store::Store;
use caldr_sync::{FrameWrite, SyncError, SyncEvent};
use common::{
    Peer, Running, TestZones, Writer, connect, connection, converged, pair, row, try_connect,
};

/// Pairing by code: the joining device adopts the shown document with its own data copied in; a
/// type both had by name is one type.
#[tokio::test]
async fn pairing_keeps_both_devices_data_once() {
    let desk = Peer::new("desk");
    let personal = desk.change(|store| store.add_first_type().unwrap().unwrap().id);
    let work = desk.add_type("Work");
    desk.add_event(personal, "Dentist", 4);
    desk.add_event(work, "Review", 5);
    let laptop = Peer::new("laptop");
    let own = laptop.change(|store| store.add_first_type().unwrap().unwrap().id);
    let gym = laptop.add_type("Gym");
    laptop.add_event(own, "Run", 6);
    laptop.add_event(gym, "Climb", 7);

    let mut events = desk.engine.subscribe();
    let running = pair(&desk, &laptop).await;
    let calendar = converged(&[&desk, &laptop]).await;
    assert_eq!(
        calendar,
        [
            row("Climb", "Gym"),
            row("Dentist", "Personal"),
            row("Review", "Work"),
            row("Run", "Personal"),
        ]
    );
    assert_eq!(desk.type_names(), ["Gym", "Personal", "Work"]);
    assert_eq!(laptop.type_names(), ["Gym", "Personal", "Work"]);
    assert_eq!(desk.paired_names(), ["laptop"]);
    assert_eq!(laptop.paired_names(), ["desk"]);
    // The desk merged what the laptop brought (its own data, copied in when it adopted).
    loop {
        match events.recv().await.unwrap() {
            SyncEvent::Merged { peer } => break assert_eq!(peer, laptop.key()),
            SyncEvent::InSync { .. } => {}
        }
    }
    running.stop().await;
}

/// Both devices change the same event while connected; each keeps the other's field, and the title
/// both changed ends the same on both.
#[tokio::test]
async fn concurrent_edits_of_one_event_converge() {
    let (desk, laptop) = (Peer::new("desk"), Peer::new("laptop"));
    let personal = desk.change(|store| store.add_first_type().unwrap().unwrap().id);
    let dentist = desk.add_event(personal, "Dentist", 4);
    let running = pair(&desk, &laptop).await;
    converged(&[&desk, &laptop]).await;

    desk.retitle(dentist, "Dentist at 9");
    laptop.retitle(dentist, "Dentist, bring the card");
    laptop.edit(
        dentist,
        EventPatch {
            description: Some("Bring the card".to_owned()),
            ..EventPatch::default()
        },
    );
    let calendar = converged(&[&desk, &laptop]).await;
    assert_eq!(calendar.len(), 1);
    let (title, _, description) = &calendar[0];
    assert!(
        ["Dentist at 9", "Dentist, bring the card"].contains(&title.as_str()),
        "{title}"
    );
    assert_eq!(description, "Bring the card");
    running.stop().await;
}

/// A day apart: both edit, then reconnect; whatever each did arrives.
#[tokio::test]
async fn a_reconnect_after_offline_edits_converges() {
    let (desk, laptop) = (Peer::new("desk"), Peer::new("laptop"));
    let personal = desk.change(|store| store.add_first_type().unwrap().unwrap().id);
    let dentist = desk.add_event(personal, "Dentist", 4);
    pair(&desk, &laptop).await.stop().await;

    desk.add_event(personal, "Haircut", 10);
    desk.retitle(dentist, "Dentist at 9");
    let gym = laptop.add_type("Gym");
    laptop.add_event(gym, "Climb", 11);
    laptop.edit(
        dentist,
        EventPatch {
            description: Some("Bring the card".to_owned()),
            ..EventPatch::default()
        },
    );
    let running = connect(&laptop, &desk).await;
    let calendar = converged(&[&desk, &laptop]).await;
    assert_eq!(
        calendar,
        [
            row("Climb", "Gym"),
            (
                "Dentist at 9".to_owned(),
                "Personal".to_owned(),
                "Bring the card".to_owned()
            ),
            row("Haircut", "Personal"),
        ]
    );
    running.stop().await;
}

/// A delete on one device against an edit on the other: the event stays deleted on both, and its
/// undo brings it back with the edit.
#[tokio::test]
async fn a_delete_wins_over_a_concurrent_edit_which_an_undo_brings_back() {
    let (desk, laptop) = (Peer::new("desk"), Peer::new("laptop"));
    let personal = desk.change(|store| store.add_first_type().unwrap().unwrap().id);
    let dentist = desk.add_event(personal, "Dentist", 4);
    pair(&desk, &laptop).await.stop().await;

    let now = "2026-11-03T12:00:00Z".parse().unwrap();
    desk.change(|store| store.delete_event(dentist, now).unwrap());
    laptop.retitle(dentist, "Dentist at 9");
    let running = connect(&desk, &laptop).await;
    assert_eq!(converged(&[&desk, &laptop]).await, []);

    laptop.change(|store| store.restore_event(dentist).unwrap());
    assert_eq!(
        converged(&[&desk, &laptop]).await,
        [row("Dentist at 9", "Personal")]
    );
    running.stop().await;
}

/// A chain: the laptop paired with the desk, the phone with the laptop. A change on either end
/// reaches the other through the middle.
#[tokio::test]
async fn three_devices_in_a_chain_converge() {
    let (desk, laptop, phone) = (Peer::new("desk"), Peer::new("laptop"), Peer::new("phone"));
    let personal = desk.change(|store| store.add_first_type().unwrap().unwrap().id);
    desk.add_event(personal, "Dentist", 4);
    let phone_type = phone.change(|store| store.add_first_type().unwrap().unwrap().id);
    phone.add_event(phone_type, "Run", 6);
    let first = pair(&desk, &laptop).await;
    converged(&[&desk, &laptop]).await;
    let second = pair(&laptop, &phone).await;
    converged(&[&desk, &laptop, &phone]).await;

    desk.add_event(personal, "Haircut", 10);
    phone.add_event(personal, "Climb", 11);
    let calendar = converged(&[&desk, &laptop, &phone]).await;
    assert_eq!(
        calendar,
        [
            row("Climb", "Personal"),
            row("Dentist", "Personal"),
            row("Haircut", "Personal"),
            row("Run", "Personal"),
        ]
    );
    assert_eq!(phone.type_names(), ["Personal"]);
    first.stop().await;
    second.stop().await;
}

/// A device the answering one is not paired with is refused before any document is touched.
#[tokio::test]
async fn a_session_from_an_unknown_device_is_refused() {
    let (desk, mut stranger) = (Peer::new("desk"), Peer::new("stranger"));
    desk.change(|store| store.add_first_type().unwrap());
    let before = desk.store().heads();
    // Not even paired on its own side: refused before connecting.
    let Err((calling, _)) = try_connect(&stranger, &desk).await else {
        panic!("connected");
    };
    assert!(matches!(calling, SyncError::UnknownDevice(key) if key == desk.key()));

    stranger.trust(&desk);
    let Err((calling, answering)) = try_connect(&stranger, &desk).await else {
        panic!("connected");
    };
    assert!(
        matches!(answering, SyncError::UnknownDevice(key) if key == stranger.key()),
        "{answering}"
    );
    assert!(
        matches!(calling, SyncError::Closed | SyncError::Io(_)),
        "{calling}"
    );
    assert_eq!(desk.store().heads(), before);
    assert_eq!(desk.paired_names(), Vec::<String>::new());
}

/// Two paired devices that hold different documents (each paired into another group) refuse to
/// sync: merging them would lose one side's events.
#[tokio::test]
async fn devices_holding_different_calendars_do_not_sync() {
    let (mut desk, laptop) = (Peer::new("desk"), Peer::new("laptop"));
    let (phone, mut tablet) = (Peer::new("phone"), Peer::new("tablet"));
    for (showing, joining) in [(&desk, &laptop), (&phone, &tablet)] {
        let kind = showing.change(|store| store.add_first_type().unwrap().unwrap().id);
        showing.add_event(kind, "Something", 4);
        pair(showing, joining).await.stop().await;
    }
    desk.trust(&tablet);
    tablet.trust(&desk);
    let Err((calling, answering)) = try_connect(&desk, &tablet).await else {
        panic!("connected");
    };
    assert!(matches!(calling, SyncError::DifferentCalendar), "{calling}");
    assert!(
        matches!(answering, SyncError::DifferentCalendar),
        "{answering}"
    );
}

/// Each device adds an event with a 100 kB description after every frame its session writes, so
/// its writer always has another large message ready, on both sides at once, well past what the
/// connection buffers. Each keeps reading while it writes, so neither waits on the other for good.
#[tokio::test]
async fn both_devices_sending_while_changing_converge() {
    let (desk, laptop) = (Peer::new("desk"), Peer::new("laptop"));
    let personal = desk.change(|store| store.add_first_type().unwrap().unwrap().id);
    pair(&desk, &laptop).await.stop().await;
    let desk_notes = desk.add_event(personal, "Desk notes", 3);
    let laptop_notes = laptop.add_event(personal, "Laptop notes", 4);

    let (desk_left, laptop_left) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let ((call_read, call_write), (answer_read, answer_write)) = connection();
    let call_write = ChangingWriter {
        inner: call_write,
        store: Arc::clone(&desk.store),
        kind: personal,
        left: Arc::clone(&desk_left),
        round: 0,
    };
    let answer_write = ChangingWriter {
        inner: answer_write,
        store: Arc::clone(&laptop.store),
        kind: personal,
        left: Arc::clone(&laptop_left),
        round: 100,
    };
    let (called, answered) = tokio::join!(
        desk.engine.connect(call_read, call_write, laptop.key()),
        laptop.engine.accept(answer_read, answer_write, None),
    );
    let running = Running(vec![
        tokio::spawn(called.unwrap().run()),
        tokio::spawn(answered.unwrap().run()),
    ]);
    converged(&[&desk, &laptop]).await;
    desk_left.store(6, Ordering::SeqCst);
    laptop_left.store(6, Ordering::SeqCst);
    desk.retitle(desk_notes, "Desk notes, again");
    laptop.retitle(laptop_notes, "Laptop notes, again");
    // Converged only once every event added is on both sides.
    loop {
        let calendar = converged(&[&desk, &laptop]).await;
        if calendar.len() == 14 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    running.stop().await;
}

/// A connection's writing half that, after each frame, adds an event with a 100 kB description to
/// `store` while `left` allows.
struct ChangingWriter {
    inner: Writer,
    store: Arc<Mutex<Store>>,
    kind: TypeId,
    left: Arc<AtomicUsize>,
    round: u64,
}

impl FrameWrite for ChangingWriter {
    #[expect(clippy::unwrap_used, reason = "test helper")]
    async fn write_frame(&mut self, frame: &[u8]) -> std::io::Result<()> {
        self.inner.write_frame(frame).await?;
        if self
            .left
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                left.checked_sub(1)
            })
            .is_err()
        {
            return Ok(());
        }
        self.round += 1;
        // Varied text, so the change does not shrink when compressed.
        let letters = b"abcdefghijklmnopqrstuvwxyz";
        let mut x = 0x9E37_79B9_7F4A_7C15_u64 ^ self.round;
        let description = (0..100_000)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                char::from(letters[usize::from(x.to_le_bytes()[0] % 26)])
            })
            .collect();
        let new = EventInput {
            type_id: Some(self.kind),
            title: format!("Pushed {}", self.round),
            when: WhenInput::Timed {
                date: "2026-11-05".to_owned(),
                time: "09:00".to_owned(),
                zone: "UTC".to_owned(),
                duration: 30,
            },
            repeat: None,
            end: None,
            completable: None,
            location: String::new(),
            location_lat_lon: None,
            description,
            reminder: None,
        }
        .check(&TestZones)
        .unwrap();
        self.store.lock().unwrap().add_event(new).unwrap();
        Ok(())
    }
}
