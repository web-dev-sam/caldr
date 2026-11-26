use serde::{Deserialize, Serialize};
use specta::Type;
use uuid::Uuid;

/// Identity of a calendar on every device; minted once by whoever creates it.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Type,
)]
#[serde(transparent)]
pub struct CalendarId(Uuid);

impl CalendarId {
    #[must_use]
    pub fn new(uuid: Uuid) -> Self {
        Self(uuid)
    }

    pub fn parse(text: &str) -> Result<Self, uuid::Error> {
        Uuid::parse_str(text).map(Self)
    }
}

impl std::fmt::Display for CalendarId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.hyphenated().fmt(formatter)
    }
}

/// A calendar's name: trimmed, not empty, at most [`CalendarName::MAX_CHARS`] characters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
#[serde(transparent)]
pub struct CalendarName(String);

impl CalendarName {
    pub const MAX_CHARS: u32 = 80;

    pub fn parse(text: &str) -> Result<Self, NameError> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(NameError::Empty);
        }
        if trimmed.chars().count() > Self::MAX_CHARS as usize {
            return Err(NameError::TooLong {
                max: Self::MAX_CHARS,
            });
        }
        Ok(Self(trimmed.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NameError {
    #[error("a calendar needs a name")]
    Empty,
    #[error("a calendar name has at most {max} characters")]
    TooLong { max: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Type)]
pub struct Calendar {
    pub id: CalendarId,
    pub name: CalendarName,
}

/// The order calendars are listed in: by name ignoring case, then by id so equal names stay put.
pub fn sort_for_display(calendars: &mut [Calendar]) {
    calendars.sort_by_cached_key(|calendar| (calendar.name.as_str().to_lowercase(), calendar.id));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_stored_trimmed() {
        let name = CalendarName::parse("  Work \n").unwrap();
        assert_eq!(name.as_str(), "Work");
    }

    #[test]
    fn a_blank_name_is_refused() {
        assert_eq!(CalendarName::parse(" \t "), Err(NameError::Empty));
    }

    #[test]
    fn the_length_limit_counts_characters_not_bytes() {
        let at_limit = "ü".repeat(80);
        assert!(CalendarName::parse(&at_limit).is_ok());
        assert_eq!(
            CalendarName::parse(&format!("{at_limit}ü")),
            Err(NameError::TooLong { max: 80 })
        );
    }

    #[test]
    fn calendars_list_by_name_ignoring_case_then_by_id() {
        let calendar = |id: u128, name: &str| Calendar {
            id: CalendarId::new(Uuid::from_u128(id)),
            name: CalendarName::parse(name).unwrap(),
        };
        let mut calendars = vec![
            calendar(3, "work"),
            calendar(2, "Home"),
            calendar(1, "Work"),
        ];
        sort_for_display(&mut calendars);
        let order: Vec<_> = calendars
            .iter()
            .map(|calendar| (calendar.name.as_str(), calendar.id))
            .collect();
        assert_eq!(
            order,
            [
                ("Home", CalendarId::new(Uuid::from_u128(2))),
                ("Work", CalendarId::new(Uuid::from_u128(1))),
                ("work", CalendarId::new(Uuid::from_u128(3))),
            ]
        );
    }
}
