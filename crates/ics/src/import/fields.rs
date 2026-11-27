//! An event's title, place and reminder, kept within caldr's limits.

use caldr_core::{Place, Reminder, Title, When, Zones};

use super::time::seconds;
use super::{Importer, Who};
use crate::{Related, Trigger};

impl<Z: Zones + ?Sized> Importer<'_, Z> {
    pub(super) fn reminder(
        &mut self,
        who: &Who,
        trigger: Trigger,
        when: &When,
    ) -> Option<Reminder> {
        let offset = seconds(trigger.offset);
        let length = match when {
            When::Timed { duration, .. } => i64::from(duration.get()) * 60,
            When::AllDay { days, .. } => i64::from(days.get()) * 86_400,
        };
        let before = match trigger.related {
            Related::Start => -offset,
            Related::End => -(length + offset),
        };
        if before < 0 {
            self.note(who, "VALARM", "it reminds after the event starts; caldr reminds only before, so the type's default applies");
            return None;
        }
        let minutes = u32::try_from((before + 59) / 60).unwrap_or(u32::MAX);
        match Reminder::new(minutes) {
            Ok(reminder) => Some(reminder),
            Err(refused) => {
                self.note(
                    who,
                    "VALARM",
                    format!("{refused}; the type's default applies"),
                );
                None
            }
        }
    }

    pub(super) fn title(&mut self, who: &Who, summary: Option<&str>) -> Title {
        let text = summary.map_or("", str::trim);
        if text.is_empty() {
            self.note(who, "SUMMARY", "it has no title; it was named \"Untitled\"");
            return untitled();
        }
        let max = Title::MAX_CHARS as usize;
        if text.chars().count() > max {
            self.note(
                who,
                "SUMMARY",
                format!("its title is longer than {max} characters; it was shortened"),
            );
            let short: String = text.chars().take(max).collect();
            return Title::parse(&short).unwrap_or_else(|_| untitled());
        }
        Title::parse(text).unwrap_or_else(|_| untitled())
    }
}

pub(super) fn place(text: Option<&str>) -> Option<Place> {
    text.and_then(|text| Place::parse(text, None))
}

#[expect(
    clippy::expect_used,
    reason = "a constant title, not empty and short enough"
)]
fn untitled() -> Title {
    Title::parse("Untitled").expect("a valid title")
}
