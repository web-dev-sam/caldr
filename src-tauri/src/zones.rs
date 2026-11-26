use caldr_core::{TimeZoneName, Zones};
use jiff::tz::TimeZone;

/// The device's time-zone database (on Android, the system's `tzdata`).
pub(crate) struct SystemZones;

impl Zones for SystemZones {
    fn get(&self, name: &TimeZoneName) -> Option<TimeZone> {
        jiff::tz::db().get(name.as_str()).ok()
    }
}

/// The home zone, by name and with its rules: the system's zone, or UTC when the system's has no
/// IANA name (a bare `TZ` rule), which new events could not carry. One answer for the clock and the
/// grid, so a new event lands where the grid shows it.
pub(crate) fn home() -> (TimeZoneName, TimeZone) {
    let system = TimeZone::system();
    match system.iana_name() {
        Some(name) => (TimeZoneName::new(name), system.clone()),
        None => (TimeZoneName::new("UTC"), TimeZone::UTC),
    }
}
