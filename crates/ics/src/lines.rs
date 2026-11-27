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
mod tests;
