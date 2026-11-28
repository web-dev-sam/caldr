//! Copies of the backups between two paired devices: each new backup reaches a device keeping
//! copies, one that was away gets those it lacks when it connects, and a calendar change does not
//! wait behind a large copy.

mod common;

use std::sync::atomic::Ordering;
use std::time::Duration;

use caldr_sync::SyncEvent;
use common::copies::{arrives, connect_slowly, days_ago, sealed};
use common::{Peer, connect, converged, pair};
use jiff::{SignedDuration, Timestamp};
use tokio::sync::broadcast;

/// How long a copy may take here: a debug build on a busy machine is slow, never stuck.
const WITHIN: Duration = Duration::from_secs(30);

/// The names of the copies `events` told were kept, until none came for a moment.
async fn kept(events: &mut broadcast::Receiver<SyncEvent>) -> Vec<String> {
    let mut names = Vec::new();
    while let Ok(Ok(event)) = tokio::time::timeout(Duration::from_millis(500), events.recv()).await
    {
        match event {
            SyncEvent::CopyKept { name, .. } => names.push(name),
            SyncEvent::CopyRefused { name, why, .. } => panic!("{name} refused: {why}"),
            SyncEvent::CopyFailed { why, .. } => panic!("{why}"),
            _ => {}
        }
    }
    names
}

#[tokio::test]
async fn each_new_backup_reaches_a_device_keeping_copies_byte_for_byte() {
    let (desk, laptop) = (Peer::new("desk"), Peer::new("laptop"));
    desk.change(|store| store.add_first_type().unwrap());
    let running = pair(&desk, &laptop).await;
    desk.make_backups();
    converged(&[&desk, &laptop]).await;
    let desk_folder = desk.backup_folder(false);
    let laptop_folder = laptop.backup_folder(true);

    let backup = sealed(200_000, 1);
    let name = desk_folder
        .folder
        .write_backup(&backup, "desk", Timestamp::now())
        .unwrap();
    desk.engine.copies_changed();
    assert_eq!(arrives(&laptop_folder.path, &name, WITHIN).await, backup);

    let next = sealed(300, 2);
    let later = Timestamp::now()
        .checked_add(SignedDuration::from_mins(1))
        .unwrap();
    let second = desk_folder
        .folder
        .write_backup(&next, "desk", later)
        .unwrap();
    desk.engine.copies_changed();
    assert_eq!(arrives(&laptop_folder.path, &second, WITHIN).await, next);
    running.stop().await;
}

/// A device that was away gets the backups it lacks, oldest first, and none it holds again.
#[tokio::test]
async fn on_connecting_a_device_gets_the_backups_it_lacks() {
    let (desk, laptop) = (Peer::new("desk"), Peer::new("laptop"));
    desk.change(|store| store.add_first_type().unwrap());
    let running = pair(&desk, &laptop).await;
    desk.make_backups();
    converged(&[&desk, &laptop]).await;
    running.stop().await;

    let desk_folder = desk.backup_folder(false);
    let laptop_folder = laptop.backup_folder(true);
    let names: Vec<String> = (1..=3)
        .rev()
        .map(|days| {
            desk_folder
                .folder
                .write_backup(&sealed(1_000, 3), "desk", days_ago(days))
                .unwrap()
        })
        .collect();
    let held = laptop_folder
        .folder
        .keep_copy(&names[0], &sealed(1_000, 3), Timestamp::now());
    held.unwrap();

    let mut events = laptop.engine.subscribe();
    let running = connect(&laptop, &desk).await;
    assert_eq!(kept(&mut events).await, names[1..]);
    for name in &names {
        assert_eq!(
            std::fs::read(laptop_folder.path.join(name)).unwrap(),
            sealed(1_000, 3)
        );
    }
    running.stop().await;
}

/// The backup device sends its parts one frame apart, each late; a change made while a copy of
/// several megabytes is on its way arrives before the copy is whole.
#[tokio::test]
async fn a_calendar_change_overtakes_a_large_copy() {
    let (desk, laptop) = (Peer::new("desk"), Peer::new("laptop"));
    let personal = desk.change(|store| store.add_first_type().unwrap().unwrap().id);
    let running = pair(&desk, &laptop).await;
    desk.make_backups();
    converged(&[&desk, &laptop]).await;
    running.stop().await;

    let desk_folder = desk.backup_folder(false);
    let laptop_folder = laptop.backup_folder(true);
    let large = sealed(8 << 20, 4);
    let name = desk_folder
        .folder
        .write_backup(&large, "desk", Timestamp::now())
        .unwrap();

    let (running, written) = connect_slowly(&desk, &laptop, Duration::from_millis(5)).await;
    // The copy is some 130 frames: once 40 went, it is well under way.
    while written.load(Ordering::SeqCst) < 40 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    desk.add_event(personal, "Made during the copy", 9);
    converged(&[&desk, &laptop]).await;
    assert!(
        !laptop_folder.path.join(&name).exists(),
        "the copy was whole before the change arrived"
    );
    assert_eq!(arrives(&laptop_folder.path, &name, WITHIN).await, large);
    running.stop().await;
}
