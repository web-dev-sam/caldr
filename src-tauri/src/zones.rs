use caldr_core::{TimeZoneName, Zones};
use jiff::tz::{TimeZone, TimeZoneDatabase};

#[cfg(target_os = "android")]
mod android;

#[cfg(target_os = "android")]
pub(crate) use android::plugin;

/// The device's time-zone database (on Android, the system's `tzdata`; see [`db`]).
pub(crate) struct SystemZones;

impl Zones for SystemZones {
    fn get(&self, name: &TimeZoneName) -> Option<TimeZone> {
        db().get(name.as_str()).ok()
    }
}

/// The zone database rules are read from. On Android the copy in the time-zone APEX, which system
/// updates keep current, when it opens; jiff reads only the system image's copy, frozen when the
/// image was built. jiff's own choice elsewhere.
fn db() -> &'static TimeZoneDatabase {
    #[cfg(target_os = "android")]
    if let Some(apex) = android::apex() {
        return apex;
    }
    jiff::tz::db()
}

/// The home zone, by name and with its rules: the system's zone, or UTC when the system's has no
/// IANA name (a bare `TZ` rule), which new events could not carry. One answer for the clock and the
/// grid, so a new event lands where the grid shows it.
pub(crate) fn home() -> (TimeZoneName, TimeZone) {
    let system = TimeZone::system();
    match system.iana_name() {
        Some(name) => (
            TimeZoneName::new(name),
            db().get(name).unwrap_or_else(|_| system.clone()),
        ),
        None => (TimeZoneName::new("UTC"), TimeZone::UTC),
    }
}
