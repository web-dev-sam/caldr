//! Calendar domain: values and the rules they keep. No I/O, no clock, no randomness, no Tauri.
#![forbid(unsafe_code)]

mod active_hours;
mod event;
mod event_type;
mod grid;
mod latest;
mod place;
mod reminder;
mod repeat;
mod series;
mod type_order;
mod weather;

pub use active_hours::{ActiveHours, ActiveHoursError};
pub use event::{
    Days, EndInput, Event, EventChange, EventError, EventId, EventInput, EventPatch, MAX_DAYS,
    Minutes, NewEvent, TimeZoneName, Timing, Title, When, WhenInput, Zones, parse_start,
};
pub use event_type::{Color, DefaultReminderInput, NameError, Type, TypeId, TypeName};
pub use grid::{
    AllDayBar, DayRange, Draft, DraftBlock, FoundOccurrence, GridView, Occurrence, TimeGrid,
    TimedBlock, Window,
};
pub use latest::{EDIT_CLOCK_MARGIN, counted_edit_time, latest_edit};
pub use place::{
    LatLon, MapsChoice, PastPlace, Place, PlaceSource, PlaceSuggestion, merge_places, wants_search,
};
pub use reminder::{
    DueReminder, LeadUnit, NotificationId, Reminder, ReminderError, ReminderOccurrence,
    ReminderSetting, ReminderSettingInput, next_reminders, occurrence_range, reminder_start,
};
pub use repeat::{
    ByWeekday, End, Freq, OccurrenceKey, Repeat, RepeatError, Rule, SeriesSplit, Weekday,
    is_missed, last_start, next_after_completed, next_starts, rekey, split_until, starts,
};
pub use series::{
    Override, PREVIEW_COUNT, Schedule, Scope, SeriesEdit, Slot, delete_scope, edit_scope,
    edit_series, expand, preview_starts, settle_series,
};
pub use type_order::{ListPlace, MoveStep, places_for_move, sort_for_display};
pub use weather::{
    Degrees, FORECAST_DAYS, Hour, Precipitation, PrecipitationShown, Sky, Weather, WeatherSpan,
    feels_like, weather,
};
