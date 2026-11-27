//! Google Calendar's export: a zip holding one `.ics` file per calendar.

use std::io::{Cursor, Read, Write};

use crate::Calendar;
use crate::error::{ParseError, Problem};
use crate::lines::MAX_LINES;
use crate::parse::parse_limited;

/// Calendar text unpacked from one zip at most, all files together, whatever the headers claim.
const MAX_UNPACKED_BYTES: u64 = 64 * 1024 * 1024;

/// One `.ics` file found in a zip.
#[derive(Debug)]
pub struct ZipMember {
    /// The member's name inside the zip, folders included.
    pub name: String,
    pub calendar: Result<Calendar, MemberError>,
}

/// Why a zip could not be read at all.
#[derive(Debug, thiserror::Error)]
pub enum ZipError {
    #[error("the file is not a readable zip archive")]
    Unreadable(#[source] zip::result::ZipError),
    #[error("the zip archive stores the same data under several names, as zip bombs do")]
    Overlapping,
    #[error(
        "the zip archive holds more calendar data than can be read at once ({limit_bytes} bytes or {limit_lines} lines)"
    )]
    TooLarge {
        limit_bytes: u64,
        limit_lines: usize,
    },
    #[error("the zip archive holds no .ics calendar files")]
    NoCalendars,
}

/// Why one calendar file in a zip could not be read; the others may still be fine.
#[derive(Debug, thiserror::Error)]
pub enum MemberError {
    #[error("the file could not be unpacked")]
    Unpack(#[source] zip::result::ZipError),
    #[error(transparent)]
    Parse(#[from] ParseError),
}

/// Reads every `.ics` file in a zip, in archive order. Folders, macOS metadata (`__MACOSX/`) and
/// other files are passed over. All files together share one budget of unpacked bytes and of
/// lines, so a small archive cannot take unbounded memory.
pub fn read_zip(bytes: &[u8]) -> Result<Vec<ZipMember>, ZipError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(ZipError::Unreadable)?;
    if archive
        .has_overlapping_entries()
        .map_err(ZipError::Unreadable)?
    {
        return Err(ZipError::Overlapping);
    }
    let names: Vec<String> = archive
        .file_names_raw()
        .map(|raw| String::from_utf8_lossy(raw).into_owned())
        .collect();
    let mut budget = Budget {
        bytes: MAX_UNPACKED_BYTES,
        lines: MAX_LINES,
    };
    let mut members = Vec::new();
    for (index, name) in names.into_iter().enumerate() {
        let is_calendar = name
            .rsplit_once('.')
            .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("ics"));
        if !is_calendar || name.ends_with('/') || name.starts_with("__MACOSX/") {
            continue;
        }
        let calendar = read_member(&mut archive, index, &mut budget)?;
        members.push(ZipMember { name, calendar });
    }
    if members.is_empty() {
        return Err(ZipError::NoCalendars);
    }
    Ok(members)
}

/// A zip holding each `(name, text)` as a compressed file, in order: caldr's export of every type,
/// one `.ics` each, as Google's own export is.
pub fn write_zip(files: &[(&str, &str)]) -> zip::result::ZipResult<Vec<u8>> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, text) in files {
        writer.start_file(*name, options)?;
        writer.write_all(text.as_bytes())?;
    }
    Ok(writer.finish()?.into_inner())
}

/// What is left to unpack and parse.
struct Budget {
    bytes: u64,
    lines: usize,
}

fn too_large() -> ZipError {
    ZipError::TooLarge {
        limit_bytes: MAX_UNPACKED_BYTES,
        limit_lines: MAX_LINES,
    }
}

fn read_member(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    index: usize,
    budget: &mut Budget,
) -> Result<Result<Calendar, MemberError>, ZipError> {
    let file = match archive.by_index(index) {
        Ok(file) => file,
        Err(e) => return Ok(Err(MemberError::Unpack(e))),
    };
    if file.size() > budget.bytes {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    // The header's size may lie: read one byte past what is left to know.
    if let Err(e) = file.take(budget.bytes + 1).read_to_end(&mut bytes) {
        return Ok(Err(MemberError::Unpack(zip::result::ZipError::Io(e))));
    }
    let read = bytes.len() as u64;
    if read > budget.bytes {
        return Err(too_large());
    }
    budget.bytes -= read;
    match parse_limited(&bytes, budget.lines) {
        Ok((calendar, lines)) => {
            budget.lines -= lines;
            Ok(Ok(calendar))
        }
        // Past what earlier files left, not past what one file may have.
        Err(ParseError::Malformed {
            problem: Problem::TooManyLines { .. },
            ..
        }) if budget.lines < MAX_LINES => Err(too_large()),
        Err(e) => Ok(Err(e.into())),
    }
}
