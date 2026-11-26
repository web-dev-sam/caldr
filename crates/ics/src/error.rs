/// Why a file could not be read as a calendar at all.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ParseError {
    #[error("line {line} is not UTF-8 text")]
    NotUtf8 { line: usize },
    #[error("line {line}: {problem}")]
    Malformed { line: usize, problem: Problem },
}

/// What is wrong with a malformed line.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Problem {
    #[error("the file is empty")]
    Empty,
    #[error("this is not an iCalendar file: it does not start with BEGIN:VCALENDAR")]
    NotACalendar,
    #[error("a folded line continues nothing")]
    StrayContinuation,
    #[error("the line has no ':' between the property name and its value")]
    MissingColon,
    #[error("the name is empty or has characters other than letters, digits and '-'")]
    BadName,
    #[error("a parameter is not written as NAME=value")]
    BadParameter,
    #[error("a quoted parameter value has no closing quote")]
    UnclosedQuote,
    #[error("END:{found} where END:{expected} was expected")]
    Mismatched { expected: String, found: String },
    #[error("BEGIN:{0} is never closed")]
    Unclosed(String),
    #[error("components are nested more than {limit} deep")]
    TooDeep { limit: usize },
    #[error("the file has more than {limit} events and other components")]
    TooManyComponents { limit: usize },
    #[error("the file has more than {limit} lines")]
    TooManyLines { limit: usize },
    #[error("there is more text after END:VCALENDAR")]
    TrailingText,
}

impl Problem {
    pub(crate) fn at(self, line: usize) -> ParseError {
        ParseError::Malformed {
            line,
            problem: self,
        }
    }
}
