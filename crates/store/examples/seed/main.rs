//! `just seed <scenario> <data folder>`: a calendar to look at, written into a data folder laid out
//! like the app's own (`<data folder>/com.webry.caldr/caldr.automerge`), so the app started with
//! `XDG_DATA_HOME=<data folder>` opens it. Dates are relative to today on the home (system) clock;
//! `week` and `busy` place their events on this week's days, so a screenshot of `/` or
//! `/week/<this Monday>` looks the same, but for today's mark, whatever day it is taken.
//!
//! Two overrides, for checks that must not depend on the day they run: `CALDR_SEED_WEEK=<a Monday>`
//! puts `week` and `busy` in that week instead (the phone's steps files use a fixed week, so their
//! routes and expected dates hold on any day), and `CALDR_SEED_NOW=<instant>` seeds as if at that
//! instant (today, this week, and the reminders ahead of it), to rehearse a run on another day.
//!
//! Scenarios:
//!
//! - `empty`: nothing; the app's first start.
//! - `week`: a varied week: overlaps, all-day and multi-day, a timed event across midnight, places,
//!   descriptions with links, a weekday series (Standup); the week before, three cafés as past places.
//! - `series`: the four repeats of the M2 done-when (every 5 days, Mon + Thu until March, a `YYN`
//!   cycle, 3 days after the last watering), checked off in the past with some missed.
//! - `busy`: 50 events over this week and the next, for `just nav-timing`.
//! - `import`: the synthetic Google export (`crates/ics/tests/data`) imported.
//! - `reminder`: one event two to three minutes ahead with a reminder a minute before, for
//!   `just reminder-check`.
//! - `reminder-later`: the same five to six minutes ahead, for `just emulator-reboot-check` (room for
//!   a reboot before the reminder).
//! - `backup-key-changed`: `week` on the backup device, whose remembered backup key differs from the
//!   calendar's: as after a key made on another device.
//! - `keeping-copies`: `week` on a device keeping copies of the backups of "Desk", the backup
//!   device, in `<data folder>/Documents/caldr`; the newest copy came two hours ago.

mod scenarios;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use caldr_core::{EventId, EventInput, GridView, TimeZoneName, TypeId, TypeName, WhenInput, Zones};
use caldr_store::Store;
use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};

/// The app's bundle identifier: its data folder's name under `XDG_DATA_HOME`.
const APP_FOLDER: &str = "com.webry.caldr";
const SCENARIOS: &str = "empty, week, series, busy, import, reminder, reminder-later, \
                         backup-key-changed, keeping-copies";

type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

pub struct SystemZones;

impl Zones for SystemZones {
    fn get(&self, name: &TimeZoneName) -> Option<TimeZone> {
        jiff::tz::db().get(name.as_str()).ok()
    }
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let (Some(scenario), Some(data)) = (args.next(), args.next()) else {
        eprintln!("usage: seed <scenario> <data folder>; scenarios: {SCENARIOS}");
        return ExitCode::FAILURE;
    };
    match run(&scenario, &PathBuf::from(data)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("seed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(scenario: &str, data: &Path) -> Result<()> {
    let fill: fn(&mut Seed) -> Result<()> = match scenario {
        "empty" => |_| Ok(()),
        "week" => scenarios::week,
        "series" => scenarios::series,
        "busy" => scenarios::busy,
        "import" => scenarios::import,
        "reminder" => scenarios::reminder,
        "reminder-later" => scenarios::reminder_later,
        "backup-key-changed" => scenarios::backup_key_changed,
        "keeping-copies" => scenarios::keeping_copies,
        other => return Err(format!("no scenario {other:?}; scenarios: {SCENARIOS}").into()),
    };
    let folder = data.join(APP_FOLDER);
    let document = folder.join("caldr.automerge");
    if document.exists() {
        return Err(format!(
            "{} exists; seed into a fresh data folder",
            document.display()
        )
        .into());
    }
    std::fs::create_dir_all(&folder)?;
    let mut seed = Seed::open(&document, &folder.join("device.json"))?;
    fill(&mut seed)?;
    println!(
        "seeded {scenario}: {} events into {} (home zone {}, this week starts {})",
        seed.added,
        data.display(),
        seed.home_name.as_str(),
        seed.monday
    );
    Ok(())
}

/// The document being seeded, and the days its events are placed on.
pub struct Seed {
    pub store: Store,
    pub home: TimeZone,
    pub home_name: TimeZoneName,
    pub now: Timestamp,
    pub today: Date,
    /// This week's Monday, or the week `CALDR_SEED_WEEK` names.
    pub monday: Date,
    added: usize,
    /// This device's own state, `device.json`, beside the document.
    pub device: PathBuf,
}

impl Seed {
    fn open(document: &Path, device: &Path) -> Result<Self> {
        let system = TimeZone::system();
        let (home_name, home) = match system.iana_name() {
            Some(name) => (TimeZoneName::new(name), system.clone()),
            None => (TimeZoneName::new("UTC"), TimeZone::UTC),
        };
        let now = match std::env::var("CALDR_SEED_NOW") {
            Ok(now) => now
                .parse::<Timestamp>()
                .map_err(|error| format!("CALDR_SEED_NOW={now} is no instant: {error}"))?,
            Err(_) => Timestamp::now(),
        };
        let today = now.to_zoned(home.clone()).date();
        let monday = match std::env::var("CALDR_SEED_WEEK") {
            Ok(week) => {
                let monday = week
                    .parse::<Date>()
                    .map_err(|error| format!("CALDR_SEED_WEEK={week} is no date: {error}"))?;
                if monday.weekday() != Weekday::Monday {
                    return Err(format!("CALDR_SEED_WEEK={week} is no Monday").into());
                }
                monday
            }
            Err(_) => GridView::Week.range(today, Weekday::Monday).first,
        };
        Ok(Self {
            store: Store::open(document, SystemZones, now)?,
            home,
            home_name,
            now,
            today,
            monday,
            added: 0,
            device: device.to_owned(),
        })
    }

    pub fn kind(&mut self, name: &str) -> Result<TypeId> {
        Ok(self.store.add_type(TypeName::parse(name)?)?.id)
    }

    /// `days` after this week's Monday (negative before it).
    #[must_use]
    pub fn week_day(&self, days: i64) -> Date {
        self.monday.saturating_add(Span::new().days(days))
    }

    /// `days` after today (negative before it).
    #[must_use]
    pub fn day(&self, days: i64) -> Date {
        self.today.saturating_add(Span::new().days(days))
    }

    /// A one-off event at `time` (`HH:MM`) on the home clock, with no place, description or reminder;
    /// change fields with struct update syntax.
    #[must_use]
    pub fn timed(
        &self,
        kind: TypeId,
        title: &str,
        date: Date,
        time: &str,
        minutes: u32,
    ) -> EventInput {
        EventInput {
            type_id: Some(kind),
            title: title.to_owned(),
            when: WhenInput::Timed {
                date: date.to_string(),
                time: time.to_owned(),
                zone: self.home_name.as_str().to_owned(),
                duration: minutes,
            },
            repeat: None,
            end: None,
            completable: None,
            location: String::new(),
            location_lat_lon: None,
            description: String::new(),
            reminder: None,
        }
    }

    /// An all-day event over `days` days from `date`.
    #[must_use]
    pub fn all_day(&self, kind: TypeId, title: &str, date: Date, days: u32) -> EventInput {
        EventInput {
            when: WhenInput::AllDay {
                date: date.to_string(),
                days,
            },
            ..self.timed(kind, title, date, "00:00", 1)
        }
    }

    pub fn add(&mut self, input: EventInput) -> Result<EventId> {
        let event = self.store.add_event(input.check(&SystemZones)?)?;
        self.added += 1;
        Ok(event.id)
    }

    /// `date` at `time` on the home clock.
    pub fn instant(&self, date: Date, time: jiff::civil::Time) -> Result<Timestamp> {
        Ok(self
            .home
            .to_ambiguous_timestamp(date.to_datetime(time))
            .compatible()?)
    }
}
