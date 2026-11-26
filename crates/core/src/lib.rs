//! Calendar domain: values and the rules they keep. No I/O, no clock, no randomness, no Tauri.
#![forbid(unsafe_code)]

mod calendar;

pub use calendar::{Calendar, CalendarId, CalendarName, NameError, sort_for_display};
