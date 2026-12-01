use uuid::Uuid;

use super::*;
use crate::event_type::{Color, TypeId, TypeName};

fn kind(id: u128, name: &str) -> Type {
    Type {
        id: TypeId::new(Uuid::from_u128(id)),
        name: TypeName::parse(name).unwrap(),
        color: Color::Blue,
        default_reminder: None,
    }
}

fn place(value: f64) -> Option<ListPlace> {
    ListPlace::new(value)
}

fn names(types: &[(Option<ListPlace>, Type)]) -> Vec<&str> {
    types.iter().map(|(_, kind)| kind.name.as_str()).collect()
}

/// `places` after `writes`, in the order they then list in, each by its index in `places`.
fn moved(places: &[Option<ListPlace>], writes: &[(usize, ListPlace)]) -> Vec<usize> {
    let mut after = places.to_vec();
    for &(at, place) in writes {
        after[at] = Some(place);
    }
    let mut order: Vec<usize> = (0..places.len()).collect();
    order.sort_by_key(|&at| after[at]);
    order
}

#[test]
fn types_without_a_place_list_first_by_name_ignoring_case_then_by_id() {
    let mut types = vec![
        (place(1.0), kind(4, "Alpha")),
        (None, kind(3, "work")),
        (None, kind(2, "Home")),
        (None, kind(1, "Work")),
    ];
    sort_for_display(&mut types);
    assert_eq!(names(&types), ["Home", "Work", "work", "Alpha"]);
}

#[test]
fn placed_types_list_by_place_and_a_tie_by_name() {
    let mut types = vec![
        (place(2.0), kind(1, "Birthdays")),
        (place(1.5), kind(2, "Work")),
        (place(1.5), kind(3, "Home")),
        (place(-1.0), kind(4, "Personal")),
    ];
    sort_for_display(&mut types);
    assert_eq!(names(&types), ["Personal", "Home", "Work", "Birthdays"]);
}

#[test]
fn a_new_type_goes_after_every_other() {
    assert_eq!(ListPlace::after([]), ListPlace(1.0));
    assert_eq!(
        ListPlace::after([ListPlace(-3.0), ListPlace(2.5)]),
        ListPlace(3.5)
    );
    assert_eq!(ListPlace::after([ListPlace(-3.0)]), ListPlace(1.0));
}

#[test]
fn a_move_writes_only_the_moved_types_place() {
    let places = [place(1.0), place(2.0), place(3.0), place(4.0)];
    let up = places_for_move(&places, 2, MoveStep::Up);
    assert_eq!(up, [(2, ListPlace(1.5))]);
    assert_eq!(moved(&places, &up), [0, 2, 1, 3]);
    let down = places_for_move(&places, 1, MoveStep::Down);
    assert_eq!(down, [(1, ListPlace(3.5))]);
    assert_eq!(moved(&places, &down), [0, 2, 1, 3]);
    let to_top = places_for_move(&places, 1, MoveStep::Up);
    assert_eq!(to_top, [(1, ListPlace(0.0))]);
    let to_bottom = places_for_move(&places, 2, MoveStep::Down);
    assert_eq!(to_bottom, [(2, ListPlace(5.0))]);
}

#[test]
fn nothing_moves_past_an_end() {
    let places = [place(1.0), place(2.0)];
    assert_eq!(places_for_move(&places, 0, MoveStep::Up), []);
    assert_eq!(places_for_move(&places, 1, MoveStep::Down), []);
    assert_eq!(places_for_move(&places, 2, MoveStep::Up), []);
    assert_eq!(places_for_move(&[place(1.0)], 0, MoveStep::Down), []);
}

#[test]
fn the_first_move_among_types_without_a_place_places_them_all() {
    let places = [None, None, place(1.0)];
    let writes = places_for_move(&places, 1, MoveStep::Up);
    assert_eq!(
        writes,
        [
            (1, ListPlace(1.0)),
            (0, ListPlace(2.0)),
            (2, ListPlace(3.0))
        ]
    );
    assert_eq!(moved(&places, &writes), [1, 0, 2]);
}

#[test]
fn equal_places_or_no_number_left_between_renumber_the_list() {
    let tied = [place(1.0), place(1.5), place(1.5), place(2.0)];
    let writes = places_for_move(&tied, 3, MoveStep::Up);
    assert_eq!(writes.len(), 4);
    assert_eq!(moved(&tied, &writes), [0, 1, 3, 2]);

    let close = [place(1.0), place(1.0 + f64::EPSILON), place(2.0)];
    let writes = places_for_move(&close, 2, MoveStep::Up);
    assert_eq!(writes.len(), 3);
    assert_eq!(moved(&close, &writes), [0, 2, 1]);
}

#[test]
fn a_place_is_a_finite_number() {
    assert_eq!(ListPlace::new(f64::NAN), None);
    assert_eq!(ListPlace::new(f64::INFINITY), None);
    assert_eq!(ListPlace::new(-0.5).map(ListPlace::get), Some(-0.5));
}

#[test]
fn a_step_is_sent_as_a_lowercase_word() {
    assert_eq!(
        serde_json::from_str::<MoveStep>(r#""up""#).unwrap(),
        MoveStep::Up
    );
    assert_eq!(
        serde_json::from_str::<MoveStep>(r#""down""#).unwrap(),
        MoveStep::Down
    );
}
