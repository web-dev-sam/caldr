use super::*;

fn line(text: &str) -> Line<'_> {
    Line {
        no: 7,
        text: Cow::Borrowed(text),
    }
}

fn unfold(bytes: &[u8]) -> Result<Vec<Line<'_>>, ParseError> {
    super::unfold(bytes, MAX_LINES)
}

#[test]
fn more_lines_than_allowed_are_refused() {
    assert_eq!(super::unfold(b"A:1\nB:2\n C\n", 2).map(|l| l.len()), Ok(2));
    assert_eq!(
        super::unfold(b"A:1\n\nB:2\nC:3\n", 2).err(),
        Some(Problem::TooManyLines { limit: 2 }.at(4))
    );
}

#[test]
fn unfolds_crlf_and_lf_continuations_and_keeps_start_line_numbers() {
    let lines = unfold(b"A:one\r\n two\r\n\r\nB:x\n\tyz\n").unwrap();
    let got: Vec<_> = lines.iter().map(|l| (l.no, l.text.as_ref())).collect();
    assert_eq!(got, [(1, "A:onetwo"), (4, "B:xyz")]);
}

#[test]
fn a_continuation_first_is_refused() {
    assert_eq!(
        unfold(b" A:b").err(),
        Some(Problem::StrayContinuation.at(1))
    );
}

#[test]
fn a_fold_inside_a_utf8_character_is_joined() {
    let euro = "€".as_bytes();
    let mut bytes = b"A:1\r\nS:".to_vec();
    bytes.extend_from_slice(&euro[..1]);
    bytes.extend_from_slice(b"\r\n ");
    bytes.extend_from_slice(&euro[1..]);
    let lines = unfold(&bytes).unwrap();
    assert_eq!(lines[1].text, "S:€");
    assert_eq!(lines[1].no, 2);
}

#[test]
fn text_that_is_not_utf8_reports_its_line() {
    assert_eq!(
        unfold(b"A:1\nB:\xff\n").err(),
        Some(ParseError::NotUtf8 { line: 2 })
    );
    assert_eq!(
        unfold(b"A:1\nB:\xe2\n \x28\n").err(),
        Some(ParseError::NotUtf8 { line: 2 })
    );
}

#[test]
fn splits_parameters_with_quoted_and_listed_values() {
    let l = line(r#"dtstart;tzid="Europe/Berlin";X-LIST=a,"b;c:d",e:20260105T183000"#);
    let prop = parse_prop(&l).unwrap();
    assert_eq!(prop.name, "DTSTART");
    assert_eq!(prop.param("TZID"), Some("Europe/Berlin"));
    assert_eq!(prop.params[1].values, ["a", "b;c:d", "e"]);
    assert_eq!(prop.value, "20260105T183000");
}

#[test]
fn the_value_may_hold_colons_and_semicolons() {
    let l = line("DESCRIPTION:a: b; c");
    assert_eq!(parse_prop(&l).unwrap().value, "a: b; c");
}

#[test]
fn malformed_lines_report_their_line() {
    let cases = [
        ("SUMMARY", Problem::MissingColon),
        ("SUM MARY:x", Problem::BadName),
        (":x", Problem::BadName),
        ("DTSTART;TZID:x", Problem::BadParameter),
        ("DTSTART;TZID=\"x:y", Problem::UnclosedQuote),
    ];
    for (text, problem) in cases {
        assert_eq!(parse_prop(&line(text)).err(), Some(problem.at(7)), "{text}");
    }
}

fn tree_of(text: &str) -> Result<(), ParseError> {
    let lines = unfold(text.as_bytes())?;
    tree(&lines).map(|_| ())
}

#[test]
fn nesting_errors_point_at_the_line() {
    assert_eq!(tree_of(""), Err(Problem::Empty.at(1)));
    assert_eq!(
        tree_of("\nBEGIN:VEVENT\nEND:VEVENT\n"),
        Err(Problem::NotACalendar.at(2))
    );
    assert_eq!(
        tree_of("BEGIN:VCALENDAR\nBEGIN:VEVENT\nEND:VCALENDAR\n"),
        Err(Problem::Mismatched {
            expected: "VEVENT".into(),
            found: "VCALENDAR".into()
        }
        .at(3))
    );
    assert_eq!(
        tree_of("BEGIN:VCALENDAR\nBEGIN:VEVENT\nEND:VEVENT\n"),
        Err(Problem::Unclosed("VCALENDAR".into()).at(1))
    );
    assert_eq!(
        tree_of("BEGIN:VCALENDAR\nEND:VCALENDAR\nX:y\n"),
        Err(Problem::TrailingText.at(3))
    );
}

#[test]
fn deep_nesting_is_refused_at_the_cap() {
    let deep = |levels: usize| {
        let mut text = String::from("BEGIN:VCALENDAR\n");
        text.push_str(&"BEGIN:X\n".repeat(levels));
        text.push_str(&"END:X\n".repeat(levels));
        text + "END:VCALENDAR\n"
    };
    assert_eq!(tree_of(&deep(MAX_DEPTH - 1)), Ok(()));
    assert_eq!(
        tree_of(&deep(MAX_DEPTH)),
        Err(Problem::TooDeep { limit: MAX_DEPTH }.at(MAX_DEPTH + 1))
    );
    // Far past the cap: refused before anything is built, so nothing deep is dropped.
    assert!(tree_of(&deep(50_000)).is_err());
}

#[test]
fn more_components_than_allowed_are_refused() {
    let many = |count: usize| {
        format!(
            "BEGIN:VCALENDAR\n{}END:VCALENDAR\n",
            "BEGIN:VEVENT\nEND:VEVENT\n".repeat(count)
        )
    };
    assert_eq!(tree_of(&many(MAX_COMPONENTS - 1)), Ok(()));
    assert_eq!(
        tree_of(&many(MAX_COMPONENTS)),
        Err(Problem::TooManyComponents {
            limit: MAX_COMPONENTS
        }
        .at(2 * MAX_COMPONENTS))
    );
}

#[test]
fn begin_and_end_names_ignore_surrounding_spaces_everywhere() {
    assert_eq!(
        tree_of("BEGIN:VCALENDAR \nBEGIN: VEVENT\nEND:VEVENT \nEND: vcalendar\n"),
        Ok(())
    );
    assert_eq!(tree_of("BEGIN;X=1:VCALENDAR\nEND:VCALENDAR\n"), Ok(()));
    assert_eq!(
        tree_of("BEGIN:VCALENDAR2\nEND:VCALENDAR2\n"),
        Err(Problem::NotACalendar.at(1))
    );
}

#[test]
fn components_keep_their_body_range() {
    let lines = unfold(b"BEGIN:VCALENDAR\nBEGIN:X\nA:1\nB:2\nEND:X\nEND:VCALENDAR").unwrap();
    let calendar = tree(&lines).unwrap();
    assert_eq!(calendar.body, 1..5);
    assert_eq!(calendar.children[0].body, 2..4);
    assert_eq!(calendar.children[0].props.len(), 2);
}
