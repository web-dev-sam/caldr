use super::*;

fn hours(start: &str, end: &str) -> Result<ActiveHours, ActiveHoursError> {
    ActiveHours::parse(start, end)
}

#[test]
fn the_default_is_eight_to_nine_in_the_evening() {
    let default = ActiveHours::default();
    assert_eq!((default.start_minute(), default.end_minute()), (480, 1260));
    assert_eq!(default.to_string(), "08:00-21:00");
}

#[test]
fn quarter_hours_on_the_24_hour_clock_are_taken() {
    let taken = hours("7:45", "23:45").unwrap();
    assert_eq!((taken.start_minute(), taken.end_minute()), (465, 1425));
    let night = hours("00:00", "00:15").unwrap();
    assert_eq!((night.start_minute(), night.end_minute()), (0, 15));
}

#[test]
fn the_end_comes_after_the_start() {
    assert_eq!(
        hours("21:00", "08:00"),
        Err(ActiveHoursError::EndNotAfterStart)
    );
    assert_eq!(
        hours("08:00", "08:00"),
        Err(ActiveHoursError::EndNotAfterStart)
    );
    // Midnight is the day's start, never its end.
    assert_eq!(
        hours("08:00", "00:00"),
        Err(ActiveHoursError::EndNotAfterStart)
    );
}

#[test]
fn times_off_a_quarter_hour_are_refused() {
    assert_eq!(hours("08:10", "21:00"), Err(ActiveHoursError::OffQuarter));
    assert_eq!(hours("08:00", "23:59"), Err(ActiveHoursError::OffQuarter));
}

#[test]
fn what_is_not_a_time_is_refused() {
    for (start, end) in [
        ("", "21:00"),
        ("8", "21:00"),
        ("08:00", "24:00"),
        ("8am", "21:00"),
        ("08:00", "21:0"),
    ] {
        assert_eq!(
            hours(start, end),
            Err(ActiveHoursError::BadTime),
            "{start}-{end}"
        );
    }
}

#[test]
fn the_stored_text_reads_back() {
    let taken = hours("06:30", "22:15").unwrap();
    assert_eq!(taken.to_string(), "06:30-22:15");
    assert_eq!("06:30-22:15".parse::<ActiveHours>(), Ok(taken));
    assert_eq!(
        "06:30".parse::<ActiveHours>(),
        Err(ActiveHoursError::BadTime)
    );
}

#[test]
fn the_page_gets_minutes_since_midnight() {
    let json = serde_json::to_value(hours("06:30", "22:15").unwrap()).unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "startMinute": 390, "endMinute": 1335 })
    );
}
