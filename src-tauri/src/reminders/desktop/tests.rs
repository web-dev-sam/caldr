use caldr_core::{EventId, NotificationId, OccurrenceKey, Title};
use jiff::civil::date;

use super::*;

fn at(hour: i8, minute: i8) -> Timestamp {
    date(2026, 11, 27)
        .at(hour, minute, 0, 0)
        .to_zoned(TimeZone::UTC)
        .unwrap()
        .timestamp()
}

/// Event `n`'s reminder firing at `fire` for an occurrence starting at `start`.
fn due(n: u8, fire: Timestamp, start: Timestamp) -> DueReminder {
    let event_id = event(n);
    let key = OccurrenceKey::new(start.to_zoned(TimeZone::UTC).datetime());
    DueReminder {
        id: NotificationId::for_occurrence(event_id, key),
        event_id,
        key,
        fire_at: fire,
        start,
        all_day: false,
        title: Title::parse("Dentist").unwrap(),
        location: None,
        reminder: Reminder::new(10).unwrap(),
    }
}

fn event(n: u8) -> EventId {
    EventId::parse(&format!("00000000-0000-4000-8000-{n:012}")).unwrap()
}

fn ids(show: &[DueReminder]) -> Vec<EventId> {
    show.iter().map(|due| due.event_id).collect()
}

/// A pass at `now` as `pass` makes it: `all` cut to the real window, as core would, then the step.
fn pass_at(
    now: Timestamp,
    wake: Wake,
    shown_up_to: Option<Timestamp>,
    all: Vec<DueReminder>,
) -> Step {
    let (from, until) = window(now, wake.since(now, shown_up_to));
    let due = all
        .into_iter()
        .filter(|due| from <= due.fire_at && due.fire_at < until)
        .collect();
    step(now, shown_up_to, due, &TimeZone::UTC)
}

#[test]
fn the_window_starts_where_reminders_were_shown_up_to_and_looks_a_week_ahead() {
    let now = at(10, 0);
    let week = now.checked_add(LOOKAHEAD).unwrap();
    assert_eq!(
        window(now, None),
        (now, week),
        "the first run looks from now"
    );
    assert_eq!(window(now, Some(at(9, 0))), (at(9, 0), week));
    assert_eq!(
        window(now, Some(at(11, 0))),
        (
            now.checked_add(SignedDuration::from_nanos(1)).unwrap(),
            week
        ),
        "after the clock was set back, from now on"
    );
    let long_ago = Timestamp::UNIX_EPOCH;
    let (from, _) = window(now, Some(long_ago));
    assert_eq!(
        now.duration_since(from),
        SignedDuration::from_hours(28 * 24),
        "never further back than a reminder can lead"
    );
}

#[test]
fn a_due_reminder_shows_and_the_next_one_sets_the_wake_up() {
    let now = at(9, 50);
    let step = pass_at(
        now,
        Wake::Timer,
        Some(at(9, 0)),
        vec![due(1, at(9, 50), at(10, 0)), due(2, at(10, 20), at(10, 30))],
    );
    assert_eq!(ids(&step.show), [event(1)]);
    assert!(
        step.shown_up_to > now,
        "the one at exactly now is not shown again"
    );
    assert_eq!(step.wake_at, at(10, 20));
    let again = pass_at(
        now,
        Wake::Timer,
        Some(step.shown_up_to),
        vec![due(1, at(9, 50), at(10, 0))],
    );
    assert_eq!(again.show, []);
}

#[test]
fn a_reminder_missed_while_caldr_was_closed_shows_unless_its_event_started() {
    let now = at(12, 0);
    let step = pass_at(
        now,
        Wake::Timer,
        Some(at(8, 0)),
        vec![
            // Fired at 9:50 for 10:00: over, skipped.
            due(1, at(9, 50), at(10, 0)),
            // Fired at 11:00 for 13:00: still ahead, shown late.
            due(2, at(11, 0), at(13, 0)),
            // Fired at 11:58 for 11:59, a minute ago: shown, the timer may wake a slice late.
            due(3, at(11, 58), at(11, 59)),
            // Fired at 11:55 for 11:57, three minutes ago: skipped.
            due(4, at(11, 55), at(11, 57)),
        ],
    );
    assert_eq!(ids(&step.show), [event(2), event(3)]);
    assert!(step.shown_up_to > now);
}

#[test]
fn an_all_day_reminder_at_its_start_shows_all_that_day() {
    let midnight = at(0, 0);
    let all_day = DueReminder {
        all_day: true,
        ..due(1, midnight, midnight)
    };
    let step = pass_at(at(9, 0), Wake::Timer, Some(at(0, 0)), vec![all_day.clone()]);
    assert_eq!(ids(&step.show), [event(1)]);
    let next_day = midnight
        .checked_add(SignedDuration::from_hours(25))
        .unwrap();
    let late = pass_at(next_day, Wake::Timer, Some(at(0, 0)), vec![all_day]);
    assert_eq!(late.show, []);
}

#[test]
fn shown_up_to_moves_to_now_on_every_pass_and_the_timer_rechecks_within_the_hour() {
    let now = at(10, 0);
    let quiet = pass_at(
        now,
        Wake::Timer,
        Some(at(9, 0)),
        vec![due(1, at(18, 0), at(18, 10))],
    );
    assert_eq!(quiet.show, []);
    assert!(quiet.shown_up_to > now, "moves even with nothing shown");
    assert_eq!(quiet.wake_at, now.checked_add(RECHECK).unwrap());
    let first_run = pass_at(now, Wake::Timer, None, Vec::new());
    assert!(
        first_run.shown_up_to > now,
        "the first run records where it started"
    );
}

#[test]
fn a_change_shows_no_reminder_whose_time_had_already_passed() {
    // The timer last looked at 9:00 and sleeps until 11:00; at 10:00 a type's new default puts a
    // reminder at 9:35 for an event at 10:05.
    let now = at(10, 0);
    let new = vec![due(1, at(9, 35), at(10, 5))];
    assert_eq!(
        pass_at(now, Wake::Change, Some(at(9, 0)), new.clone()).show,
        []
    );
    assert_eq!(
        ids(&pass_at(now, Wake::Timer, Some(at(9, 0)), new).show),
        [event(1)],
        "a restart or the timer's own wake-up catches up"
    );
}

#[test]
fn shown_up_to_never_moves_back_when_the_clock_does() {
    let ahead = at(11, 0);
    let step = pass_at(
        at(10, 0),
        Wake::Timer,
        Some(ahead),
        vec![due(1, at(10, 0), at(10, 5))],
    );
    assert_eq!(step.shown_up_to, ahead);
}
