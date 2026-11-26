//! Content lines (RFC 5545 §3.1): unfolding, `NAME;PARAM=value:value`, and BEGIN/END nesting.

use std::borrow::Cow;
use std::ops::Range;

use crate::error::{ParseError, Problem};

/// One unfolded content line and the file line it starts on.
pub(crate) struct Line<'a> {
    pub no: usize,
    pub text: Cow<'a, str>,
}

/// A parsed content line.
pub(crate) struct Prop<'a> {
    pub line: usize,
    /// Upper case.
    pub name: String,
    pub params: Vec<Param>,
    pub value: &'a str,
}

pub(crate) struct Param {
    /// Upper case.
    pub name: String,
    pub values: Vec<String>,
}

impl Prop<'_> {
    /// The first value of a parameter.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|p| p.name == name)
            .and_then(|p| p.values.first())
            .map(String::as_str)
    }
}

/// A `BEGIN:X` … `END:X` block.
pub(crate) struct Component<'a> {
    /// Upper case.
    pub name: String,
    pub line: usize,
    pub props: Vec<Prop<'a>>,
    pub children: Vec<Component<'a>>,
    /// Indices of the lines between BEGIN and END.
    pub body: Range<usize>,
}

/// Components nest this deep at most: VCALENDAR, VEVENT, VALARM is three.
pub(crate) const MAX_DEPTH: usize = 8;
/// Components per file at most: room for 100 000 events, which bounds the memory a file can take.
pub(crate) const MAX_COMPONENTS: usize = 100_000;
/// Content lines per file at most: about 20 per event for [`MAX_COMPONENTS`] events.
pub(crate) const MAX_LINES: usize = 2_000_000;

/// Joins folded lines: a line starting with a space or tab continues the one before it.
/// Blank lines are dropped. Works on bytes, since a careless writer may fold inside a UTF-8
/// character; each joined line must then be UTF-8. More than `max_lines` content lines are refused.
pub(crate) fn unfold(bytes: &[u8], max_lines: usize) -> Result<Vec<Line<'_>>, ParseError> {
    let mut joined: Vec<(usize, Cow<'_, [u8]>)> = Vec::new();
    for (index, raw) in bytes.split(|&b| b == b'\n').enumerate() {
        let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
        match raw.split_first() {
            Some((b' ' | b'\t', rest)) => {
                let Some((_, last)) = joined.last_mut() else {
                    return Err(Problem::StrayContinuation.at(index + 1));
                };
                last.to_mut().extend_from_slice(rest);
            }
            Some(_) if joined.len() == max_lines => {
                return Err(Problem::TooManyLines { limit: max_lines }.at(index + 1));
            }
            Some(_) => joined.push((index + 1, Cow::Borrowed(raw))),
            None => {}
        }
    }
    joined
        .into_iter()
        .map(|(no, raw)| {
            let not_utf8 = |_| ParseError::NotUtf8 { line: no };
            let text = match raw {
                Cow::Borrowed(raw) => Cow::Borrowed(std::str::from_utf8(raw).map_err(not_utf8)?),
                Cow::Owned(raw) => {
                    Cow::Owned(String::from_utf8(raw).map_err(|e| not_utf8(e.utf8_error()))?)
                }
            };
            Ok(Line { no, text })
        })
        .collect()
}

fn is_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Splits `NAME;PARAM=a,"b;c":value`.
pub(crate) fn parse_prop<'a>(line: &'a Line<'_>) -> Result<Prop<'a>, ParseError> {
    let fail = |problem: Problem| problem.at(line.no);
    let text: &str = &line.text;
    let name_end = text.find([';', ':']).ok_or(fail(Problem::MissingColon))?;
    let name = &text[..name_end];
    if !is_name(name) {
        return Err(fail(Problem::BadName));
    }
    let mut params = Vec::new();
    let mut rest = &text[name_end..];
    while let Some(after) = rest.strip_prefix(';') {
        let eq = after.find('=').ok_or(fail(Problem::BadParameter))?;
        let param_name = &after[..eq];
        if !is_name(param_name) {
            return Err(fail(Problem::BadParameter));
        }
        rest = &after[eq + 1..];
        let mut values = Vec::new();
        loop {
            if let Some(quoted) = rest.strip_prefix('"') {
                let close = quoted.find('"').ok_or(fail(Problem::UnclosedQuote))?;
                values.push(quoted[..close].to_owned());
                rest = &quoted[close + 1..];
            } else {
                let end = rest.find([',', ';', ':']).unwrap_or(rest.len());
                values.push(rest[..end].to_owned());
                rest = &rest[end..];
            }
            match rest.strip_prefix(',') {
                Some(more) => rest = more,
                None => break,
            }
        }
        params.push(Param {
            name: param_name.to_ascii_uppercase(),
            values,
        });
    }
    let value = rest.strip_prefix(':').ok_or(fail(Problem::MissingColon))?;
    Ok(Prop {
        line: line.no,
        name: name.to_ascii_uppercase(),
        params,
        value,
    })
}

/// Nests the lines into components; the first line must open a `VCALENDAR` and its END must be
/// the last line.
pub(crate) fn tree<'a>(lines: &'a [Line<'_>]) -> Result<Component<'a>, ParseError> {
    let first = lines.first().ok_or(Problem::Empty.at(1))?;
    let opens_calendar = parse_prop(first)
        .is_ok_and(|p| p.name == "BEGIN" && p.value.trim().eq_ignore_ascii_case("VCALENDAR"));
    if !opens_calendar {
        return Err(Problem::NotACalendar.at(first.no));
    }
    let mut stack: Vec<Component<'a>> = Vec::new();
    let mut components = 0;
    let mut done = None;
    for (index, line) in lines.iter().enumerate() {
        if done.is_some() {
            return Err(Problem::TrailingText.at(line.no));
        }
        let prop = parse_prop(line)?;
        match prop.name.as_str() {
            "BEGIN" => {
                let name = prop.value.trim();
                if !is_name(name) {
                    return Err(Problem::BadName.at(line.no));
                }
                if stack.len() == MAX_DEPTH {
                    return Err(Problem::TooDeep { limit: MAX_DEPTH }.at(line.no));
                }
                components += 1;
                if components > MAX_COMPONENTS {
                    let limit = MAX_COMPONENTS;
                    return Err(Problem::TooManyComponents { limit }.at(line.no));
                }
                stack.push(Component {
                    name: name.to_ascii_uppercase(),
                    line: line.no,
                    props: Vec::new(),
                    children: Vec::new(),
                    body: index + 1..index + 1,
                });
            }
            "END" => {
                // The first line opened a component, and the stack only empties at the END of it.
                let Some(mut component) = stack.pop() else {
                    return Err(Problem::TrailingText.at(line.no));
                };
                let name = prop.value.trim();
                if !component.name.eq_ignore_ascii_case(name) {
                    return Err(Problem::Mismatched {
                        expected: component.name,
                        found: name.to_owned(),
                    }
                    .at(line.no));
                }
                component.body.end = index;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(component),
                    None => done = Some(component),
                }
            }
            _ => {
                if let Some(open) = stack.last_mut() {
                    open.props.push(prop);
                }
            }
        }
    }
    match (done, stack.pop()) {
        (Some(calendar), _) => Ok(calendar),
        (None, Some(open)) => Err(Problem::Unclosed(open.name).at(open.line)),
        (None, None) => Err(Problem::Empty.at(1)),
    }
}

#[cfg(test)]
mod tests {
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
}
