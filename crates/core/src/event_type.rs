use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::reminder::{Reminder, ReminderError};

/// Identity of a type on every device; minted once by whoever creates it.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, specta::Type,
)]
#[serde(transparent)]
pub struct TypeId(Uuid);

impl TypeId {
    #[must_use]
    pub fn new(uuid: Uuid) -> Self {
        Self(uuid)
    }

    pub fn parse(text: &str) -> Result<Self, uuid::Error> {
        Uuid::parse_str(text).map(Self)
    }
}

impl std::fmt::Display for TypeId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.hyphenated().fmt(formatter)
    }
}

/// A type's name: trimmed, not empty, at most [`TypeName::MAX_CHARS`] characters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(transparent)]
pub struct TypeName(String);

impl TypeName {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error, Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NameError {
    #[error("a type needs a name")]
    Empty,
    #[error("a type name has at most {max} characters")]
    TooLong { max: u32 },
}

/// A type's colour: a closed palette, so the theme can give each one a light and a dark shade.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, specta::Type,
)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    Slate,
    Red,
    Orange,
    Amber,
    Green,
    Teal,
    Blue,
    Indigo,
    Purple,
    Pink,
}

impl Color {
    /// The palette in the order it is offered.
    pub const ALL: [Self; 10] = [
        Self::Slate,
        Self::Red,
        Self::Orange,
        Self::Amber,
        Self::Green,
        Self::Teal,
        Self::Blue,
        Self::Indigo,
        Self::Purple,
        Self::Pink,
    ];

    /// The name it is stored and sent under.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Slate => "slate",
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Amber => "amber",
            Self::Green => "green",
            Self::Teal => "teal",
            Self::Blue => "blue",
            Self::Indigo => "indigo",
            Self::Purple => "purple",
            Self::Pink => "pink",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|color| color.name() == name)
    }

    /// The colour a new type gets: the one fewest existing types use, earliest in the palette on a tie,
    /// so the first ten types all look different without anyone choosing.
    #[must_use]
    pub fn least_used(in_use: impl IntoIterator<Item = Self>) -> Self {
        let mut counts = [0_usize; Self::ALL.len()];
        for color in in_use {
            counts[color as usize] += 1;
        }
        Self::ALL
            .into_iter()
            .min_by_key(|color| counts[*color as usize])
            .unwrap_or(Self::Slate)
    }
}

/// A type is a calendar: every event belongs to one and takes its colour from it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Type {
    pub id: TypeId,
    pub name: TypeName,
    pub color: Color,
    /// The reminder its events get unless they say otherwise; left out when there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_reminder: Option<Reminder>,
}

/// A type's default reminder as the frontend sends it, before its rules are checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum DefaultReminderInput {
    /// Its events have no reminder unless they set one.
    None,
    At {
        minutes_before: u32,
    },
}

impl DefaultReminderInput {
    pub fn check(self) -> Result<Option<Reminder>, ReminderError> {
        match self {
            Self::None => Ok(None),
            Self::At { minutes_before } => Reminder::new(minutes_before).map(Some),
        }
    }
}

/// The order types are listed in: by name ignoring case, then by id so equal names stay put.
pub fn sort_for_display(types: &mut [Type]) {
    types.sort_by_cached_key(|kind| (kind.name.as_str().to_lowercase(), kind.id));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_stored_trimmed() {
        let name = TypeName::parse("  Work \n").unwrap();
        assert_eq!(name.as_str(), "Work");
    }

    #[test]
    fn a_blank_name_is_refused() {
        assert_eq!(TypeName::parse(" \t "), Err(NameError::Empty));
    }

    #[test]
    fn the_length_limit_counts_characters_not_bytes() {
        let at_limit = "ü".repeat(80);
        assert!(TypeName::parse(&at_limit).is_ok());
        assert_eq!(
            TypeName::parse(&format!("{at_limit}ü")),
            Err(NameError::TooLong { max: 80 })
        );
    }

    #[test]
    fn types_list_by_name_ignoring_case_then_by_id() {
        let kind = |id: u128, name: &str| Type {
            id: TypeId::new(Uuid::from_u128(id)),
            name: TypeName::parse(name).unwrap(),
            color: Color::Blue,
            default_reminder: None,
        };
        let mut types = vec![kind(3, "work"), kind(2, "Home"), kind(1, "Work")];
        sort_for_display(&mut types);
        let order: Vec<_> = types
            .iter()
            .map(|kind| (kind.name.as_str(), kind.id))
            .collect();
        assert_eq!(
            order,
            [
                ("Home", TypeId::new(Uuid::from_u128(2))),
                ("Work", TypeId::new(Uuid::from_u128(1))),
                ("work", TypeId::new(Uuid::from_u128(3))),
            ]
        );
    }

    #[test]
    fn a_default_reminder_is_checked_and_left_out_when_there_is_none() {
        let input: DefaultReminderInput =
            serde_json::from_str(r#"{"kind":"at","minutesBefore":15}"#).unwrap();
        let reminder = input.check().unwrap();
        assert_eq!(reminder, Some(Reminder::new(15).unwrap()));
        assert_eq!(DefaultReminderInput::None.check(), Ok(None));
        assert_eq!(
            DefaultReminderInput::At {
                minutes_before: u32::MAX
            }
            .check(),
            Err(ReminderError::TooEarly { days: 28 })
        );
        let kind = Type {
            id: TypeId::new(Uuid::from_u128(1)),
            name: TypeName::parse("Work").unwrap(),
            color: Color::Blue,
            default_reminder: None,
        };
        let sent = serde_json::to_value(&kind).unwrap();
        assert_eq!(sent.get("defaultReminder"), None);
        let sent = serde_json::to_value(Type {
            default_reminder: reminder,
            ..kind
        })
        .unwrap();
        assert_eq!(sent["defaultReminder"]["minutesBefore"], 15);
    }

    #[test]
    fn a_colour_is_stored_and_sent_under_its_lowercase_name() {
        for color in Color::ALL {
            assert_eq!(Color::from_name(color.name()), Some(color));
            assert_eq!(
                serde_json::to_string(&color).unwrap(),
                format!("\"{}\"", color.name())
            );
        }
        assert_eq!(Color::from_name("magenta"), None);
    }

    #[test]
    fn a_new_type_gets_the_least_used_colour_earliest_first() {
        assert_eq!(Color::least_used([]), Color::Slate);
        assert_eq!(Color::least_used([Color::Slate]), Color::Red);
        assert_eq!(
            Color::least_used(Color::ALL.into_iter().chain([Color::Slate, Color::Red])),
            Color::Orange
        );
    }
}
