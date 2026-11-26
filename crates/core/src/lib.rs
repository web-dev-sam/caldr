//! Calendar domain: values and the rules they keep. No I/O, no clock, no randomness, no Tauri.
#![forbid(unsafe_code)]

mod event_type;

// Times are jiff values (civil time plus zone); no type uses one before events, but the dependency is
// already linked so `android-check` builds it for the phone.
use jiff as _;

pub use event_type::{Color, NameError, Type, TypeId, TypeName, sort_for_display};
