use super::*;

fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

fn now() -> Timestamp {
    at("2026-11-28T12:00:00Z")
}

#[test]
fn the_newest_edit_wins_wherever_it_stands() {
    let earlier = Some(at("2026-11-28T09:00:00Z"));
    let later = Some(at("2026-11-28T10:00:00Z"));
    assert_eq!(latest_edit(&[later, earlier], now()), Some(0));
    assert_eq!(latest_edit(&[earlier, later], now()), Some(1));
}

#[test]
fn equal_times_go_to_the_documents_own_winner() {
    let same = Some(at("2026-11-28T10:00:00Z"));
    assert_eq!(latest_edit(&[same, same], now()), Some(1));
    let earlier = Some(at("2026-11-28T09:00:00Z"));
    assert_eq!(latest_edit(&[same, same, earlier], now()), Some(1));
}

#[test]
fn an_edit_without_a_time_loses_to_one_with_a_time() {
    let dated = Some(at("2020-01-01T00:00:00Z"));
    assert_eq!(latest_edit(&[dated, None], now()), Some(0));
    assert_eq!(latest_edit(&[None, dated], now()), Some(1));
    assert_eq!(latest_edit(&[None, None], now()), Some(1));
}

#[test]
fn an_edit_dated_far_ahead_of_the_reader_counts_as_undated() {
    let ahead = Some(at("2027-11-28T09:00:00Z"));
    let earlier = Some(at("2026-11-28T09:00:00Z"));
    assert_eq!(latest_edit(&[ahead, earlier], now()), Some(1));
    // Once the reader's clock is within the margin, the edit counts with its time.
    assert_eq!(
        latest_edit(&[ahead, earlier], at("2027-11-28T08:00:00Z")),
        Some(0)
    );
    // A skew inside the margin still counts.
    let slightly = now().checked_add(EDIT_CLOCK_MARGIN).ok();
    assert_eq!(latest_edit(&[slightly, earlier], now()), Some(0));
}

#[test]
fn no_values_pick_nothing() {
    assert_eq!(latest_edit(&[], now()), None);
}
