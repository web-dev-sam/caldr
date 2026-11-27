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
