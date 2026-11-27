use jiff::ToSpan;
use jiff::civil::date;

use super::*;

#[test]
fn dates_and_times_read_and_write() {
    assert_eq!(parse_date("20260314"), Some(date(2026, 3, 14)));
    for bad in ["2026031", "20261314", "2026-3-14", "+2026031"] {
        assert_eq!(parse_date(bad), None, "{bad}");
    }
    let parsed = parse_date_time("20260630T215959Z").unwrap();
    assert!(parsed.utc);
    assert_eq!(parsed.time, date(2026, 6, 30).at(21, 59, 59, 0));
    assert_eq!(format_date_time(parsed.time), "20260630T215959");
    assert!(!parse_date_time("20260105T183000").unwrap().utc);
    // Multi-byte characters must not reach the byte slicing.
    for bad in [
        "20260105 183000",
        "20260105T1830",
        "20260105T246000",
        "1234567é123456",
        "1234567é123456Z",
        "2026010éT183000",
    ] {
        assert!(parse_date_time(bad).is_none(), "{bad}");
    }
    let ts = utc_timestamp(parsed.time).unwrap();
    assert_eq!(format_utc(ts), "20260630T215959Z");
}

#[test]
fn durations_read_in_google_and_short_form() {
    let cases = [
        ("-P0DT0H30M0S", (-30).minutes(), "-PT30M"),
        ("-PT30M", (-30).minutes(), "-PT30M"),
        ("P1D", 1.day(), "P1D"),
        ("-P1DT0H0M0S", (-1).day(), "-P1D"),
        ("P2W", 2.weeks(), "P2W"),
        ("PT1H30M", 1.hour().minutes(30), "PT1H30M"),
        ("P1DT12H", 1.day().hours(12), "P1DT12H"),
        ("PT0S", Span::new(), "PT0S"),
        ("+PT15M", 15.minutes(), "PT15M"),
        ("-pt30m", (-30).minutes(), "-PT30M"),
        ("p1dt2h", 1.day().hours(2), "P1DT2H"),
    ];
    for (text, span, written) in cases {
        let parsed = parse_duration(text).unwrap();
        assert_eq!(parsed, span.fieldwise(), "{text}");
        assert_eq!(format_duration(parsed), written, "{text}");
        assert_eq!(parse_duration(written), Some(parsed), "{written}");
    }
    for bad in [
        "P1Y",
        "P1M",
        "PT0.5S",
        "PT1.000S",
        "PT1.5H",
        "PT1,5H",
        "P1.5D",
        "30M",
        "30 minutes",
        "Pé",
        "",
    ] {
        assert_eq!(parse_duration(bad), None, "{bad}");
    }
}

#[test]
fn text_escaping_is_undone_exactly() {
    let raw = r"Bring a mat\, water\; ring twice\nRoom 2 \\ first floor\N.";
    let text = unescape(raw);
    assert_eq!(
        text,
        "Bring a mat, water; ring twice\nRoom 2 \\ first floor\n."
    );
    assert_eq!(unescape(&escape(&text)), text);
    assert_eq!(escape("a\r\nb\rc"), r"a\nb\nc");
}
