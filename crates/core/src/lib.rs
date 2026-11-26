//! Calendar domain: values and the rules they keep. No I/O, no clock, no randomness, no Tauri.
#![forbid(unsafe_code)]

mod event;
mod event_type;
mod grid;

pub use event::{
    Days, Event, EventChange, EventError, EventId, EventInput, EventPatch, MAX_DAYS, Minutes,
    NewEvent, Place, TimeZoneName, Timing, Title, When, WhenInput, Zones,
};
pub use event_type::{Color, NameError, Type, TypeId, TypeName, sort_for_display};
pub use grid::{AllDayBar, DayRange, GridView, Occurrence, TimeGrid, TimedBlock, Window};
