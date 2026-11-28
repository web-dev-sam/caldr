//! Opening and asking for a week stay fast on a large document.

use super::*;

/// 10 000 events over four years, about 50 a week: open and index the file, then ask for a week.
#[test]
fn ten_thousand_events_open_and_answer_a_week_quickly() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let events = store.map_at_root(EVENTS).unwrap();
    let first = date(2024, 1, 1).at(8, 0, 0, 0);
    for number in 0..10_000_u32 {
        let start = first
            .checked_add(jiff::Span::new().hours(i64::from(number) * 7 / 2))
            .unwrap();
        let mut new = input(
            work.id,
            &format!("Event {number}"),
            at(start, 30 + number % 90),
        );
        new.location = Place::parse(&format!("Room {}", number % 200), None);
        new.description = format!("Notes for event {number}");
        write_new_event(
            &mut store.doc,
            &events,
            EventId::new(Uuid::from_u128(u128::from(number) + 1)),
            &new,
        )
        .unwrap();
    }
    store.save().unwrap();
    let size = fs::metadata(&path).unwrap().len();

    let opening = Instant::now();
    let reopened = open(&path);
    let opened = opening.elapsed();
    let indexing = Instant::now();
    let index = build_index(&reopened.doc, reopened.latest(), &TestZones).unwrap();
    let indexed = indexing.elapsed();
    let week = week_of(date(2025, 6, 12));
    let asking = Instant::now();
    let found = reopened.occurrences(week, &home(), NOW).unwrap();
    let asked = asking.elapsed();
    let tallying = Instant::now();
    let past = reopened.past_places().unwrap();
    let tallied = tallying.elapsed();
    println!(
        "10k events ({} KiB): open {opened:?} (of which index {indexed:?}), week query {asked:?} ({} events), past places {tallied:?}",
        size / 1024,
        found.len()
    );
    assert_eq!(index.len(), 10_000);
    assert_eq!(reopened.index.len(), 10_000);
    assert!(
        (40..=60).contains(&found.len()),
        "{} events in the week",
        found.len()
    );
    assert_eq!(past.len(), 200);
    // Generous for a debug build on a busy machine (about 0.5 s, 3 ms and 140 ms here); a release
    // build opens in about 0.2 s, answers in about 1.5 ms and tallies past places in about 60 ms.
    assert!(opened < Duration::from_secs(10), "open took {opened:?}");
    assert!(
        asked < Duration::from_millis(100),
        "week query took {asked:?}"
    );
    assert!(
        tallied < Duration::from_secs(2),
        "past places took {tallied:?}"
    );
}

/// 10 000 events added each in a change of its own, as the app adds them, and every event of one
/// week renamed on two devices apart: open the merged file (reading every change's time) and ask
/// for that week, each title of which reads its latest edit.
#[test]
fn ten_thousand_dated_changes_open_and_answer_a_conflicted_week_quickly() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let events = store.map_at_root(EVENTS).unwrap();
    let first = date(2024, 1, 1).at(8, 0, 0, 0);
    for number in 0..10_000_u32 {
        let start = first
            .checked_add(jiff::Span::new().hours(i64::from(number) * 7 / 2))
            .unwrap();
        let new = input(work.id, &format!("Event {number}"), at(start, 30));
        let id = EventId::new(Uuid::from_u128(u128::from(number) + 1));
        write_new_event(&mut store.doc, &events, id, &new).unwrap();
        store.commit();
    }
    store.save().unwrap();
    let mut store = open(&path);
    let week = week_of(date(2025, 6, 12));
    let in_week: Vec<EventId> = store
        .occurrences(week, &home(), NOW)
        .unwrap()
        .into_iter()
        .map(|found| found.event_id)
        .collect();
    let mut other = crate::tests::elsewhere(&mut store, folder.path().join("other.automerge"));
    other.clock = || "2026-11-28T12:05:00Z".parse().unwrap();
    for (device, title) in [(&mut store, "Here"), (&mut other, "There")] {
        for id in &in_week {
            let (_, event) = device.event_map(*id).unwrap();
            device.doc.put(&event, TITLE, title).unwrap();
        }
        device.commit();
    }
    store.doc.merge(&mut other.doc).unwrap();
    store.save().unwrap();

    let opening = Instant::now();
    let reopened = open(&path);
    let opened = opening.elapsed();
    let asking = Instant::now();
    let found = reopened.occurrences(week, &home(), NOW).unwrap();
    let asked = asking.elapsed();
    println!(
        "10k dated changes, {} conflicted in the week: open {opened:?}, week query {asked:?}",
        found.len()
    );
    assert_eq!(reopened.index.len(), 10_000);
    assert!(
        (40..=60).contains(&found.len()),
        "{} events in the week",
        found.len()
    );
    assert!(
        found
            .iter()
            .all(|occurrence| occurrence.title.as_str() == "There")
    );
    // Generous for a debug build on a busy machine.
    assert!(opened < Duration::from_secs(10), "open took {opened:?}");
    assert!(
        asked < Duration::from_millis(200),
        "week query took {asked:?}"
    );
}

/// 1 000 series of every kind, begun over four years, some with overrides and check-offs: open
/// and index the file, then ask for a week.
#[test]
fn a_thousand_series_open_and_answer_a_week_quickly() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("caldr.automerge");
    let mut store = open(&path);
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let events = store.map_at_root(EVENTS).unwrap();
    let first = date(2022, 1, 3).at(7, 0, 0, 0);
    for number in 0..1_000_u32 {
        let start = first
            .checked_add(jiff::Span::new().days(i64::from(number) * 3 / 2))
            .unwrap()
            .checked_add(jiff::Span::new().hours(i64::from(number % 12)))
            .unwrap();
        let repeat = match number % 5 {
            0 => every(Freq::Day, 1 + number % 3),
            1 => Repeat::Rule(Rule {
                by_weekday: vec![
                    ByWeekday {
                        ordinal: None,
                        weekday: RuleWeekday::Monday,
                    },
                    ByWeekday {
                        ordinal: None,
                        weekday: RuleWeekday::Thursday,
                    },
                ],
                ..Rule::every(Freq::Week, 1)
            }),
            2 => every(Freq::Day, 5),
            3 => Repeat::Cycle {
                pattern: vec![true, true, false],
            },
            _ => every(Freq::Month, 1),
        };
        let end = match number % 3 {
            0 => End::Count { count: 400 },
            1 => End::Until {
                date: date(2027, 6, 30),
            },
            _ => End::Never,
        };
        let mut new = series(work.id, &format!("Series {number}"), start, repeat, end);
        new.completable = number % 2 == 0;
        if number % 10 == 0 {
            let own = key(start);
            new.completions.insert(own, NOW);
            new.overrides.insert(
                own,
                Override {
                    title: Some(Title::parse("Changed").unwrap()),
                    ..Override::default()
                },
            );
        }
        write_new_event(
            &mut store.doc,
            &events,
            EventId::new(Uuid::from_u128(u128::from(number) + 1)),
            &new,
        )
        .unwrap();
    }
    store.save().unwrap();

    let opening = Instant::now();
    let reopened = open(&path);
    let opened = opening.elapsed();
    let asking = Instant::now();
    let found = reopened
        .occurrences(week_of(date(2026, 3, 12)), &home(), NOW)
        .unwrap();
    let asked = asking.elapsed();
    println!(
        "1k series: open {opened:?}, week query {asked:?} ({} occurrences)",
        found.len()
    );
    assert_eq!(reopened.index.len(), 1_000);
    assert!(
        found.len() > 1_000,
        "{} occurrences in the week",
        found.len()
    );
    // Generous for a debug build on a busy machine.
    assert!(opened < Duration::from_secs(10), "open took {opened:?}");
    assert!(
        asked < Duration::from_millis(500),
        "week query took {asked:?}"
    );
}
