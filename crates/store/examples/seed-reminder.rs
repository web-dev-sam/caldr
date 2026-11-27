//! Seeds a calendar for `just reminder-check`: one event, "Dentist" at "Dentist street 1", starting
//! two to three minutes from now (the next whole minute after two), with its own reminder a minute
//! before. `cargo run -p caldr-store --example seed-reminder -- <document path>`

use std::error::Error;

use caldr_core::{
    EventInput, ReminderSettingInput, TimeZoneName, TypeName, WhenInput, Zones, next_reminders,
};
use caldr_store::Store;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

/// The event is set in UTC, so the seed reads no zone database.
struct Utc;

impl Zones for Utc {
    fn get(&self, name: &TimeZoneName) -> Option<TimeZone> {
        (name.as_str() == "UTC").then_some(TimeZone::UTC)
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let path = std::env::args()
        .nth(1)
        .ok_or("usage: seed-reminder <document path>")?;
    let now = Timestamp::now();
    let mut store = Store::open(&path, Utc, now)?;
    let kind = store.add_type(TypeName::parse("Health")?)?;
    // Minutes are whole on the clock: three minutes on, cut to the minute, is two to three away.
    let start = now
        .checked_add(SignedDuration::from_mins(3))?
        .to_zoned(TimeZone::UTC);
    let new = EventInput {
        type_id: Some(kind.id),
        title: "Dentist".to_owned(),
        when: WhenInput::Timed {
            date: start.strftime("%Y-%m-%d").to_string(),
            time: start.strftime("%H:%M").to_string(),
            zone: "UTC".to_owned(),
            duration: 30,
        },
        repeat: None,
        end: None,
        completable: None,
        location: "Dentist street 1".to_owned(),
        location_lat_lon: None,
        description: String::new(),
        reminder: Some(ReminderSettingInput::At { minutes_before: 1 }),
    }
    .check(&Utc)?;
    store.add_event(new)?;
    let until = now.checked_add(SignedDuration::from_mins(10))?;
    let due = next_reminders(
        store.reminder_occurrences(now, until, &TimeZone::UTC, now)?,
        now,
        until,
    );
    for reminder in due {
        println!(
            "seeded: {} starts {}, reminder at {}",
            reminder.title.as_str(),
            reminder.start,
            reminder.fire_at
        );
    }
    Ok(())
}
