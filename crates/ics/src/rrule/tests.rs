use jiff::civil::date;
use jiff::tz::Offset;

use super::*;

fn day(ordinal: Option<i8>, weekday: Weekday) -> WeekdayNum {
    WeekdayNum { ordinal, weekday }
}

#[test]
fn reads_googles_weekly_rule() {
    let rule = parse_rrule("FREQ=WEEKLY;WKST=SU;UNTIL=20260630T215959Z;BYDAY=MO,WE").unwrap();
    assert_eq!(rule.freq, Freq::Weekly);
    assert_eq!(rule.week_start, Some(Weekday::Sunday));
    let until = Offset::UTC
        .to_timestamp(date(2026, 6, 30).at(21, 59, 59, 0))
        .unwrap();
    assert_eq!(rule.end, Some(RuleEnd::Until(Until::Utc(until))));
    assert_eq!(
        rule.by_day,
        [day(None, Weekday::Monday), day(None, Weekday::Wednesday)]
    );
    assert_eq!(
        rule.to_string(),
        "FREQ=WEEKLY;UNTIL=20260630T215959Z;BYDAY=MO,WE;WKST=SU"
    );
}

#[test]
fn reads_ordinals_negative_month_days_and_set_positions() {
    let rule =
        parse_rrule("FREQ=YEARLY;INTERVAL=2;BYMONTH=2;BYMONTHDAY=28,29,-1;BYSETPOS=-2;BYDAY=2TU,-1FR,+3SA;COUNT=4")
            .unwrap();
    assert_eq!(rule.interval, 2);
    assert_eq!(rule.by_month, [2]);
    assert_eq!(rule.by_month_day, [28, 29, -1]);
    assert_eq!(rule.by_set_pos, [-2]);
    assert_eq!(
        rule.by_day,
        [
            day(Some(2), Weekday::Tuesday),
            day(Some(-1), Weekday::Friday),
            day(Some(3), Weekday::Saturday)
        ]
    );
    assert_eq!(rule.end, Some(RuleEnd::Count(4)));
    assert_eq!(parse_rrule(&rule.to_string()), Ok(rule));
}

#[test]
fn reads_every_frequency_and_both_until_forms() {
    for (code, freq) in FREQS {
        assert_eq!(parse_rrule(&format!("freq={code}")).unwrap().freq, freq);
    }
    let rule = parse_rrule("FREQ=DAILY;UNTIL=20261231").unwrap();
    assert_eq!(
        rule.end,
        Some(RuleEnd::Until(Until::Date(date(2026, 12, 31))))
    );
    let rule = parse_rrule("FREQ=DAILY;UNTIL=20261231T120000").unwrap();
    assert_eq!(
        rule.end,
        Some(RuleEnd::Until(Until::Floating(
            date(2026, 12, 31).at(12, 0, 0, 0)
        )))
    );
}

#[test]
fn keeps_parts_it_does_not_interpret() {
    let rule = parse_rrule("FREQ=YEARLY;BYWEEKNO=20;BYHOUR=9,17;X-NAME=1").unwrap();
    let names: Vec<_> = rule.unsupported.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["BYWEEKNO", "BYHOUR", "X-NAME"]);
    assert_eq!(
        rule.to_string(),
        "FREQ=YEARLY;BYWEEKNO=20;BYHOUR=9,17;X-NAME=1"
    );
}

#[test]
fn unknown_parts_may_repeat_but_the_number_of_parts_is_capped() {
    let rule = parse_rrule("FREQ=DAILY;X-A=1;X-A=2").unwrap();
    assert_eq!(rule.unsupported.len(), 2);
    let at_cap = format!("FREQ=DAILY{}", ";X-A=1".repeat(MAX_PARTS - 1));
    assert!(parse_rrule(&at_cap).is_ok());
    let past_cap = format!("FREQ=DAILY{}", ";X-A=1".repeat(MAX_PARTS));
    assert_eq!(
        parse_rrule(&past_cap),
        Err(format!("the rule has more than {MAX_PARTS} parts"))
    );
    // Long rules stay linear: refused at the cap, not compared pairwise.
    assert!(parse_rrule(&format!("FREQ=DAILY{}", ";X-A=1".repeat(200_000))).is_err());
}

#[test]
fn refuses_rules_it_cannot_read() {
    for bad in [
        "BYDAY=MO",
        "FREQ=FORTNIGHTLY",
        "FREQ=DAILY;INTERVAL=0",
        "FREQ=DAILY;COUNT=2;UNTIL=20260101",
        "FREQ=DAILY;FREQ=WEEKLY",
        "FREQ=MONTHLY;BYMONTHDAY=0",
        "FREQ=MONTHLY;BYMONTHDAY=32",
        "FREQ=YEARLY;BYMONTH=13",
        "FREQ=YEARLY;BYMONTH=-1",
        "FREQ=MONTHLY;BYDAY=0MO",
        "FREQ=MONTHLY;BYDAY=2XX",
        "FREQ=MONTHLY;BYDAY=",
        "FREQ=DAILY;UNTIL=tomorrow",
        "FREQ=DAILY;WKST=XX",
        "FREQ",
    ] {
        assert!(parse_rrule(bad).is_err(), "{bad}");
    }
}
