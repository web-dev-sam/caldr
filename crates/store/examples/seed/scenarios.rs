//! The scenarios `seed` writes; see the list in `main.rs`.

use caldr_core::{
    ByWeekday, DayRange, EndInput, EventId, EventInput, Freq, LatLon, ReminderSettingInput, Repeat,
    Rule, Weekday, WhenInput, next_reminders,
};
use std::fmt::Write as _;

use caldr_store::{Device, DeviceKeys, KEY_LEN, PairedDevice, read_calendar_file};
use jiff::SignedDuration;
use jiff::civil::{Date, Time, date};

use super::{Result, Seed, SystemZones};

/// This week, Monday to Sunday: what a week view shows, with a bit of everything a real one has.
pub fn week(seed: &mut Seed) -> Result<()> {
    let work = seed.kind("Work")?;
    let personal = seed.kind("Personal")?;
    let health = seed.kind("Health")?;
    let family = seed.kind("Family")?;
    let day = |n| seed.week_day(n);
    let events = [
        // Every weekday, for a series in the week (its prompt, its panel).
        EventInput {
            repeat: Some(Repeat::Rule(Rule {
                by_weekday: [
                    Weekday::Monday,
                    Weekday::Tuesday,
                    Weekday::Wednesday,
                    Weekday::Thursday,
                    Weekday::Friday,
                ]
                .map(|weekday| ByWeekday {
                    ordinal: None,
                    weekday,
                })
                .to_vec(),
                ..Rule::every(Freq::Week, 1)
            })),
            ..seed.timed(work, "Standup", day(-21), "09:00", 15)
        },
        seed.timed(personal, "Lunch with Sam", day(0), "12:30", 60),
        EventInput {
            description: "Slides: https://example.com/design/q4-review\nBring the printed \
                          mock-ups."
                .to_owned(),
            ..seed.timed(work, "Design review", day(0), "14:00", 90)
        },
        // Three overlapping on Tuesday morning.
        EventInput {
            description: "Agenda: https://example.com/planning/q1\nDial in: \
                          https://meet.example.com/abc-defg-hij"
                .to_owned(),
            location: "Room 4.12".to_owned(),
            ..seed.timed(
                work,
                "Quarterly planning with the whole product team",
                day(1),
                "10:00",
                90,
            )
        },
        seed.timed(personal, "Call with the bank", day(1), "10:30", 30),
        seed.timed(work, "Interview: frontend developer", day(1), "11:00", 60),
        // A conference over Wednesday to Friday, the gym beside it.
        EventInput {
            location: "Messe Berlin, Messedamm 22".to_owned(),
            location_lat_lon: LatLon::new(52.5065, 13.2846),
            description: "Programme: https://example.com/conf/2026".to_owned(),
            ..seed.all_day(work, "Product conference", day(2), 3)
        },
        seed.timed(health, "Gym", day(2), "07:30", 60),
        EventInput {
            location: "Dentist street 1".to_owned(),
            reminder: Some(ReminderSettingInput::At { minutes_before: 60 }),
            ..seed.timed(health, "Dentist", day(3), "09:00", 45)
        },
        seed.timed(personal, "Choir rehearsal", day(3), "18:30", 90),
        seed.all_day(family, "Mum's birthday", day(4), 1),
        seed.timed(family, "Pick up the kids", day(4), "16:00", 30),
        // Saturday night into Sunday.
        EventInput {
            location: "Columbiahalle, Columbiadamm 13".to_owned(),
            location_lat_lon: LatLon::new(52.4839, 13.3925),
            description: "Tickets: https://example.com/tickets/8841".to_owned(),
            ..seed.timed(personal, "Concert and late dinner", day(5), "20:00", 300)
        },
        EventInput {
            location: "Anna's, Weserstraße 50".to_owned(),
            ..seed.timed(family, "Brunch at Anna's", day(6), "10:30", 120)
        },
        // Last week, out of this week's view: three past places that "Ca" finds without a search on
        // the network, enough suggestions to reach the foot of the phone's bottom sheet.
        EventInput {
            location: "Café Einstein, Kurfürstenstraße 58".to_owned(),
            ..seed.timed(personal, "Coffee with Lena", day(-7), "10:00", 60)
        },
        EventInput {
            location: "Café am Neuen See, Lichtensteinallee 2".to_owned(),
            ..seed.timed(family, "Breakfast by the lake", day(-5), "09:30", 90)
        },
        EventInput {
            location: "Café Anna Blume, Kollwitzstraße 83".to_owned(),
            ..seed.timed(personal, "Book club", day(-3), "19:00", 120)
        },
    ];
    for event in events {
        seed.add(event)?;
    }
    Ok(())
}

/// The four repeats of the M2 done-when, started in the past and checked off there, with some
/// occurrences missed.
pub fn series(seed: &mut Seed) -> Result<()> {
    let health = seed.kind("Health")?;
    let sport = seed.kind("Sport")?;
    let home = seed.kind("Home")?;

    let run = seed.add(EventInput {
        repeat: Some(Repeat::Rule(Rule::every(Freq::Day, 5))),
        completable: Some(true),
        ..seed.timed(sport, "Run", seed.day(-20), "07:30", 45)
    })?;
    check_off(seed, run, seed.day(-20), &[2])?;

    let first_monday = seed.week_day(-14);
    let next_march = date(seed.today.year(), 3, 31);
    let until = if next_march > seed.today {
        next_march
    } else {
        date(seed.today.year() + 1, 3, 31)
    };
    seed.add(EventInput {
        repeat: Some(Repeat::Rule(Rule {
            by_weekday: [Weekday::Monday, Weekday::Thursday]
                .map(|weekday| ByWeekday {
                    ordinal: None,
                    weekday,
                })
                .to_vec(),
            ..Rule::every(Freq::Week, 1)
        })),
        end: Some(EndInput::Until {
            date: until.to_string(),
        }),
        location: "Physio Mitte, Torstraße 98".to_owned(),
        ..seed.timed(health, "Physio", first_monday, "18:00", 45)
    })?;

    let training = seed.add(EventInput {
        repeat: Some(Repeat::Cycle {
            pattern: vec![true, true, false],
        }),
        completable: Some(true),
        ..seed.timed(sport, "Training", seed.day(-12), "17:00", 60)
    })?;
    check_off(seed, training, seed.day(-12), &[1, 5])?;

    let plants = seed.add(EventInput {
        repeat: Some(Repeat::AfterCompleted { days: 3 }),
        description: "The big ones on the balcony get two cans.".to_owned(),
        ..seed.all_day(home, "Water the plants", seed.day(-11), 1)
    })?;
    water_until_missed(seed, plants, seed.day(-11))?;
    Ok(())
}

/// Checks off the occurrences of `id` from `from` that are over, but the ones at the positions in
/// `missed` (0 is the first), each a few minutes after it ended.
fn check_off(seed: &mut Seed, id: EventId, from: Date, missed: &[usize]) -> Result<()> {
    let range = DayRange {
        first: from,
        days: u32::try_from(seed.today.since(from)?.get_days())?,
    };
    let mut occurrences: Vec<_> = seed
        .store
        .occurrences(range, &seed.home, seed.now)?
        .into_iter()
        .filter(|occurrence| occurrence.event_id == id)
        .collect();
    occurrences.sort_by_key(|occurrence| occurrence.start);
    for (position, occurrence) in occurrences.into_iter().enumerate() {
        if missed.contains(&position) {
            continue;
        }
        let at = seed.instant(occurrence.end.date(), occurrence.end.time())?;
        let at = at.checked_add(SignedDuration::from_mins(5))?;
        seed.store
            .complete_occurrence(id, occurrence.key, at, &seed.home)?;
    }
    Ok(())
}

/// Waters on the day each pending occurrence of `id` falls due, until one falls due in the last four
/// days: that one, two to four days ago, is missed; the one before it shows as the last watering.
fn water_until_missed(seed: &mut Seed, id: EventId, from: Date) -> Result<()> {
    let range = DayRange {
        first: from,
        days: 60,
    };
    loop {
        let pending = seed
            .store
            .occurrences(range, &seed.home, seed.now)?
            .into_iter()
            .find(|occurrence| occurrence.event_id == id && !occurrence.completed)
            .ok_or("the plants have no pending watering")?;
        if pending.start.date() >= seed.day(-4) {
            return Ok(());
        }
        let at = seed.instant(pending.start.date(), Time::constant(19, 0, 0, 0))?;
        seed.store
            .complete_occurrence(id, pending.key, at, &seed.home)?;
    }
}

/// 50 events over this week and the next, three or four a day, for `just nav-timing`.
pub fn busy(seed: &mut Seed) -> Result<()> {
    let kinds = [
        seed.kind("Work")?,
        seed.kind("Personal")?,
        seed.kind("Health")?,
        seed.kind("Family")?,
    ];
    let titles = [
        "Standup",
        "Code review",
        "Lunch",
        "Groceries",
        "1:1 with Kim",
        "Gym",
        "School run",
        "Planning",
        "Dentist",
        "Call Mum",
        "Reading group",
        "Laundry",
        "Budget review",
    ];
    let times = [
        "08:30", "10:00", "11:30", "13:00", "14:30", "16:00", "17:30",
    ];
    let minutes = [30, 60, 45, 90, 20];
    for n in 0..50_usize {
        let day = i64::try_from(n % 14)?;
        let slot = n / 14 * 2 + n % 2;
        seed.add(seed.timed(
            kinds[n % kinds.len()],
            titles[n % titles.len()],
            seed.week_day(day),
            times[slot % times.len()],
            minutes[n % minutes.len()],
        ))?;
    }
    Ok(())
}

/// The synthetic Google export, both its calendars, imported as the app's import does.
pub fn import(seed: &mut Seed) -> Result<()> {
    let files: [(&str, &[u8]); 2] = [
        (
            "you@gmail.com.ics",
            include_bytes!("../../../ics/tests/data/you@gmail.com.ics"),
        ),
        (
            "c_8f3a0e1b2c@group.calendar.google.com.ics",
            include_bytes!("../../../ics/tests/data/c_8f3a0e1b2c@group.calendar.google.com.ics"),
        ),
    ];
    for (name, bytes) in files {
        let read = read_calendar_file(bytes, Some(name), &seed.home_name, &SystemZones)?;
        for summary in seed.store.import(read.calendars)? {
            println!(
                "imported {}: {} added",
                summary.kind.name.as_str(),
                summary.added
            );
            seed.added += usize::try_from(summary.added)?;
        }
    }
    Ok(())
}

/// "Dentist" at "Dentist street 1", starting two to three minutes from now (the next whole minute
/// after two) on the UTC clock, with its own reminder a minute before.
pub fn reminder(seed: &mut Seed) -> Result<()> {
    reminder_in(seed, 3)
}

/// As [`reminder`], starting five to six minutes from now: room for a reboot before the reminder.
pub fn reminder_later(seed: &mut Seed) -> Result<()> {
    reminder_in(seed, 6)
}

/// The backup key the calendar holds in `backup-key-changed`: age's own example recipient.
const NEW_BACKUP_KEY: &str = "age1ql3z7hjy54pw3hyww5ayyfg7zqgvc7w3j2elw8zmrj2kg5sfn9aqmcac8p";

/// `week` on the backup device, which remembers backing up to another key than the calendar's, as
/// after a key made on another device; the key was saved. This device's sync keys are made up: no
/// pairing in a screenshot.
pub fn backup_key_changed(seed: &mut Seed) -> Result<()> {
    week(seed)?;
    let mut device = Device::open(&seed.device);
    let keys = device.keys_or_insert(&DeviceKeys {
        secret: [1; KEY_LEN],
        public: [2; KEY_LEN],
    })?;
    let this_device = hex(&keys.public);
    device.set_backup_key_used("age1 key used before")?;
    device.set_backup_device_known(&this_device)?;
    seed.store.set_backup_key(NEW_BACKUP_KEY)?;
    seed.store.mark_backup_key_saved(NEW_BACKUP_KEY)?;
    seed.store.set_backup_device(&this_device)?;
    Ok(())
}

/// `week` on a device paired with "Desk", the backup device, keeping copies of its backups in
/// `<data folder>/Documents/caldr`; the newest copy came two hours ago. Made-up keys, as above:
/// Desk is never reached.
pub fn keeping_copies(seed: &mut Seed) -> Result<()> {
    week(seed)?;
    let mut device = Device::open(&seed.device);
    device.keys_or_insert(&DeviceKeys {
        secret: [1; KEY_LEN],
        public: [2; KEY_LEN],
    })?;
    let desk = [3; KEY_LEN];
    device.remember_paired(PairedDevice {
        key: desk,
        name: "Desk".to_owned(),
        addresses: Vec::new(),
    })?;
    let data = seed
        .device
        .parent()
        .and_then(std::path::Path::parent)
        .ok_or("the data folder has no parent")?;
    let folder = std::path::absolute(data.join("Documents").join("caldr"))?;
    std::fs::create_dir_all(&folder)?;
    for hours in [26, 2] {
        let at = seed
            .now
            .checked_sub(SignedDuration::from_hours(hours))?
            .to_zoned(jiff::tz::TimeZone::UTC);
        let name = format!("caldr-{}Z-Desk.age", at.strftime("%Y-%m-%d-%H%M"));
        std::fs::write(folder.join(name), b"age-encryption.org/v1\n")?;
    }
    device.set_backup_folder(Some(folder))?;
    device.set_keeps_copies(true)?;
    seed.store.set_backup_key(NEW_BACKUP_KEY)?;
    seed.store.mark_backup_key_saved(NEW_BACKUP_KEY)?;
    seed.store.set_backup_device(&hex(&desk))?;
    Ok(())
}

/// A sync public key as the calendar names a device: lower-case hex.
fn hex(key: &[u8; KEY_LEN]) -> String {
    key.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// "Dentist" `minutes` from now cut to the whole minute (`minutes - 1` to `minutes` away), with its
/// reminder a minute before.
fn reminder_in(seed: &mut Seed, minutes: i64) -> Result<()> {
    let kind = seed.kind("Health")?;
    let start = seed
        .now
        .checked_add(SignedDuration::from_mins(minutes))?
        .to_zoned(jiff::tz::TimeZone::UTC);
    seed.add(EventInput {
        when: WhenInput::Timed {
            date: start.strftime("%Y-%m-%d").to_string(),
            time: start.strftime("%H:%M").to_string(),
            zone: "UTC".to_owned(),
            duration: 30,
        },
        location: "Dentist street 1".to_owned(),
        reminder: Some(ReminderSettingInput::At { minutes_before: 1 }),
        ..seed.timed(kind, "Dentist", seed.today, "00:00", 30)
    })?;
    let until = seed.now.checked_add(SignedDuration::from_mins(10))?;
    let occurrences = seed
        .store
        .reminder_occurrences(seed.now, until, &seed.home, seed.now)?;
    for due in next_reminders(occurrences, seed.now, until) {
        println!(
            "reminder: {} starts {}, reminder at {}",
            due.title.as_str(),
            due.start,
            due.fire_at
        );
    }
    Ok(())
}
