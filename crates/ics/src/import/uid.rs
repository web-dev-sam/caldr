//! A uid for an event written without one, made from its title and start.

use caldr_core::Zones;

use super::{Importer, Who};
use crate::value::{format_date, format_date_time, format_utc};
use crate::{Event as IcsEvent, TimeValue};

impl<Z: Zones + ?Sized> Importer<'_, Z> {
    /// The event's `UID`, or one made from its title and start, so a re-import makes the same.
    pub(super) fn uid(&mut self, event: &IcsEvent) -> String {
        if let Some(uid) = event
            .uid
            .as_deref()
            .map(str::trim)
            .filter(|uid| !uid.is_empty())
        {
            return uid.to_owned();
        }
        let mut hash = Fnv1a::default();
        hash.add(event.summary.as_deref().unwrap_or_default());
        for value in [&event.start, &event.recurrence_id].into_iter().flatten() {
            hash.add(&value_text(value));
        }
        let uid = format!("{:016x}@caldr-import", hash.0);
        let who = Who {
            uid: None,
            summary: event.summary.clone(),
        };
        self.note(
            &who,
            "UID",
            "it has none; one was made from its title and start, so importing the file again finds it",
        );
        uid
    }
}

/// A value as written in the file, for a uid.
pub(super) fn value_text(value: &TimeValue) -> String {
    match value {
        TimeValue::Date(date) => format_date(*date),
        TimeValue::Floating(time) => format_date_time(*time),
        TimeValue::Utc(instant) => format_utc(*instant),
        TimeValue::Zoned { tzid, time } => format!("{tzid}:{}", format_date_time(*time)),
    }
}

/// 64-bit FNV-1a: its output is fixed by its definition, so a made-up uid stays the same.
struct Fnv1a(u64);

impl Default for Fnv1a {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Fnv1a {
    fn add(&mut self, text: &str) {
        for byte in text.bytes().chain([0xff]) {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
}
