//! The import and export page's commands: calendar files in (picked, or dropped on the desktop
//! window), types out. The system's dialogs are opened from Rust, so the webview holds no file
//! permissions; the fs plugin reads and writes what they return, Android's `content://` URIs too.

use std::io::Write as _;

use caldr_core::{Type, TypeId};
use caldr_store::{
    CalendarFile, FileError, ImportSummary, Store, TypeExport, UnreadableCalendar,
    read_calendar_file,
};
use jiff::Timestamp;
use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime, State};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder};
use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

use crate::Shared;
use crate::commands::on_worker;
use crate::error::AppError;
use crate::zones::{self, SystemZones};

/// The event the desktop window sends when a calendar file is dropped on it: its path.
#[cfg(desktop)]
pub(crate) const DROPPED: &str = "import-dropped";

/// The file "Export everything" suggests.
const EVERYTHING: &str = "caldr.zip";

/// What importing one file did.
#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportReport {
    /// The file's name, when the system says it.
    file_name: Option<String>,
    /// One per calendar in the file, in its order.
    calendars: Vec<CalendarReport>,
    /// Calendars in a zip that could not be read; the others were imported.
    unreadable: Vec<UnreadableFile>,
}

/// What importing one calendar did.
#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CalendarReport {
    /// The type its events are in.
    kind: Type,
    added: u32,
    updated: u32,
    unchanged: u32,
    /// What was not kept as written.
    notes: Vec<ImportNote>,
}

/// Something not kept as written: `what` (an iCalendar property, or the event) and why, about the
/// event titled `event` (none: the calendar itself), at `line` of its file.
#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportNote {
    event: Option<String>,
    line: Option<u32>,
    what: String,
    why: String,
}

#[derive(Debug, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UnreadableFile {
    name: String,
    reason: String,
}

impl From<ImportSummary> for CalendarReport {
    fn from(summary: ImportSummary) -> Self {
        Self {
            kind: summary.kind,
            added: summary.added,
            updated: summary.updated,
            unchanged: summary.unchanged,
            notes: summary
                .report
                .into_iter()
                .map(|line| ImportNote {
                    event: line.summary,
                    line: line.line.and_then(|line| u32::try_from(line).ok()),
                    what: line.what,
                    why: line.why,
                })
                .collect(),
        }
    }
}

impl From<UnreadableCalendar> for UnreadableFile {
    fn from(calendar: UnreadableCalendar) -> Self {
        Self {
            name: calendar.name,
            reason: calendar.reason,
        }
    }
}

impl From<FileError> for AppError {
    fn from(error: FileError) -> Self {
        match error {
            FileError::NotACalendar => Self::NotACalendarFile,
            FileError::Unreadable(reason) => Self::UnreadableCalendarFile { reason },
        }
    }
}

/// Opens the system's file picker for a `.ics` file or Google's export `.zip`; answers its path
/// (on Android a `content://` URI, readable for a while only), or `None` when nothing was picked.
#[tauri::command]
#[specta::specta]
pub(crate) async fn choose_import_file(app: AppHandle) -> Result<Option<String>, AppError> {
    on_worker(move || {
        let dialog = app.dialog().file().set_title("Import a calendar");
        // Android filters by media type, and `.ics` files in Downloads or Drive are often typed as
        // any file: the picker would grey them out.
        #[cfg(desktop)]
        let dialog = dialog.add_filter("Calendar files", &["ics", "zip"]);
        Ok(dialog.blocking_pick_file().map(|path| path.to_string()))
    })
    .await
}

/// Imports the calendar file at `path` (a path, or a URI the picker answered): a `.ics` file or a
/// zip of them, told apart by what they hold.
#[tauri::command]
#[specta::specta]
pub(crate) async fn import_file(
    app: AppHandle,
    shared: State<'_, Shared>,
    path: String,
) -> Result<ImportReport, AppError> {
    let shared = shared.inner().clone();
    on_worker(move || {
        let Ok(file) = path.parse::<FilePath>();
        let bytes = app.fs().read(file).map_err(|error| {
            eprintln!("caldr import: cannot read {path}: {error}");
            AppError::CouldNotReadFile
        })?;
        let file_name = app.path().file_name(&path);
        let (home, _) = zones::home();
        let read = read_calendar_file(&bytes, file_name.as_deref(), &home, &SystemZones)?;
        shared.change(|store| import(store, file_name, read))
    })
    .await
}

/// Writes one type (`target`) as a `.ics` file, or every type as a zip of one `.ics` each (what
/// Google's import takes, one calendar at a time), where the system's save dialog says. Answers
/// the name of the file written, or `None` when the dialog was cancelled.
#[tauri::command]
#[specta::specta]
pub(crate) async fn export_to(
    app: AppHandle,
    shared: State<'_, Shared>,
    target: Option<TypeId>,
) -> Result<Option<String>, AppError> {
    let shared = shared.inner().clone();
    on_worker(move || {
        let (home, _) = zones::home();
        let exports = shared.lock().export(target, &home, Timestamp::now())?;
        let (suggested, bytes) = export_file(target, exports)?;
        let Some(path) = save_dialog(&app, &suggested, target.is_some()).blocking_save_file()
        else {
            return Ok(None);
        };
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        app.fs()
            .open(path.clone(), options)
            .and_then(|mut file| file.write_all(&bytes))
            .map_err(|error| {
                eprintln!("caldr export: cannot write {path}: {error}");
                AppError::CouldNotWriteFile
            })?;
        Ok(Some(
            app.path().file_name(&path.to_string()).unwrap_or(suggested),
        ))
    })
    .await
}

fn save_dialog<R: Runtime>(
    app: &AppHandle<R>,
    suggested: &str,
    one_type: bool,
) -> FileDialogBuilder<R> {
    let dialog = app
        .dialog()
        .file()
        .set_title("Export")
        .set_file_name(suggested);
    if one_type {
        dialog.add_filter("Calendar file", &["ics"])
    } else {
        dialog.add_filter("Zip archive", &["zip"])
    }
}

/// Imports what `file` holds into `store`.
pub(crate) fn import(
    store: &mut Store,
    file_name: Option<String>,
    file: CalendarFile,
) -> Result<ImportReport, AppError> {
    let summaries = store.import(file.calendars)?;
    Ok(ImportReport {
        file_name,
        calendars: summaries.into_iter().map(CalendarReport::from).collect(),
        unreadable: file
            .unreadable
            .into_iter()
            .map(UnreadableFile::from)
            .collect(),
    })
}

/// The file to write: one type's text as `<name>.ics`, or every type's in `caldr.zip`.
fn export_file(
    target: Option<TypeId>,
    mut exports: Vec<TypeExport>,
) -> Result<(String, Vec<u8>), AppError> {
    if target.is_some()
        && exports.len() == 1
        && let Some(export) = exports.pop()
    {
        return Ok((
            format!("{}.ics", safe_name(export.name.as_str())),
            export.text.into_bytes(),
        ));
    }
    let mut names: Vec<String> = Vec::with_capacity(exports.len());
    for export in &exports {
        let base = safe_name(export.name.as_str());
        let mut name = format!("{base}.ics");
        let mut n = 2;
        while names
            .iter()
            .any(|taken| taken.to_lowercase() == name.to_lowercase())
        {
            name = format!("{base} ({n}).ics");
            n += 1;
        }
        names.push(name);
    }
    let files: Vec<(&str, &str)> = names
        .iter()
        .zip(&exports)
        .map(|(name, export)| (name.as_str(), export.text.as_str()))
        .collect();
    let bytes = caldr_ics::write_zip(&files).map_err(|error| {
        eprintln!("caldr export: cannot pack the zip: {error}");
        AppError::CouldNotWriteFile
    })?;
    Ok((EVERYTHING.to_owned(), bytes))
}

/// A type name as a file name every system takes: characters file systems refuse become `-`,
/// trailing dots and spaces go (Windows drops them), and a name Windows reserves for a device
/// (`CON`, `COM1`, …) gets a `-` after it.
fn safe_name(name: &str) -> String {
    let replaced: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    let trimmed = replaced.trim_end_matches(['.', ' ']).trim_start();
    if trimmed.is_empty() {
        return "calendar".to_owned();
    }
    let upper = trimmed.to_uppercase();
    let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.len() == 4
            && upper[3..].chars().all(|c| matches!(c, '1'..='9')));
    if reserved {
        format!("{trimmed}-")
    } else {
        trimmed.to_owned()
    }
}

/// Desktop: a `.ics` or `.zip` file dropped on the window goes to the import page, which imports it
/// and shows what it did. The first such file of a drop is taken.
#[cfg(desktop)]
pub(crate) fn dropped<R: Runtime>(window: &tauri::Window<R>, paths: &[std::path::PathBuf]) {
    let calendar = paths.iter().find(|path| {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("ics") || extension.eq_ignore_ascii_case("zip")
            })
    });
    if let Some(path) = calendar
        && let Err(error) =
            tauri::Emitter::emit(window, DROPPED, path.to_string_lossy().into_owned())
    {
        eprintln!("caldr: cannot pass on the dropped file: {error}");
    }
}

/// Dev builds: `CALDR_DEV_DROP=<file>` drops that file on the window a few seconds after start, as
/// a person dragging it there would, so the import page can be shown on a virtual display without
/// driving a file dialog.
#[cfg(all(desktop, debug_assertions))]
pub(crate) fn drop_from_env<R: Runtime>(app: &AppHandle<R>) {
    let Some(path) = std::env::var_os("CALDR_DEV_DROP") else {
        return;
    };
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        if let Err(error) = tauri::Emitter::emit(&app, DROPPED, path.to_string_lossy()) {
            eprintln!("caldr: cannot pass on {}: {error}", path.display());
        }
    });
}

#[cfg(test)]
mod tests {
    use caldr_core::{TimeZoneName, TypeName};
    use caldr_ics::{read_zip, write_zip};

    use super::*;

    const PERSONAL: &str = include_str!("../../crates/ics/tests/data/you@gmail.com.ics");
    const KIDS: &str =
        include_str!("../../crates/ics/tests/data/c_8f3a0e1b2c@group.calendar.google.com.ics");

    fn google_export() -> Vec<u8> {
        write_zip(&[
            ("you@gmail.com.ics", PERSONAL),
            ("c_8f3a0e1b2c@group.calendar.google.com.ics", KIDS),
            ("broken.ics", "BEGIN:VCALENDAR\nVERSION:2.0\n"),
        ])
        .unwrap()
    }

    /// What `import_file` does once the fs plugin has read the file.
    fn import_bytes(
        store: &mut Store,
        bytes: &[u8],
        file_name: &str,
    ) -> Result<ImportReport, AppError> {
        let home = TimeZoneName::new("Europe/Berlin");
        let read = read_calendar_file(bytes, Some(file_name), &home, &SystemZones)?;
        import(store, Some(file_name.to_owned()), read)
    }

    fn counts(report: &ImportReport) -> Vec<(String, u32, u32, u32)> {
        report
            .calendars
            .iter()
            .map(|c| {
                (
                    c.kind.name.as_str().to_owned(),
                    c.added,
                    c.updated,
                    c.unchanged,
                )
            })
            .collect()
    }

    #[test]
    fn googles_export_zip_imports_once_and_reports_what_it_could_not() {
        let folder = tempfile::tempdir().unwrap();
        let zip = google_export();
        let mut store = Store::open(
            folder.path().join("caldr.automerge"),
            SystemZones,
            Timestamp::UNIX_EPOCH,
        )
        .unwrap();

        let first = import_bytes(&mut store, &zip, "you@gmail.com.zip").unwrap();
        assert_eq!(first.file_name.as_deref(), Some("you@gmail.com.zip"));
        assert_eq!(
            counts(&first),
            [
                ("Personal".to_owned(), 5, 0, 0),
                ("Kids".to_owned(), 4, 0, 0)
            ]
        );
        assert_eq!(first.unreadable.len(), 1);
        assert_eq!(first.unreadable[0].name, "broken");
        assert!(
            first.calendars[1]
                .notes
                .iter()
                .any(|note| note.what == "VTODO"),
            "the to-do is reported: {:?}",
            first.calendars[1].notes
        );

        let again = import_bytes(&mut store, &zip, "you@gmail.com.zip").unwrap();
        assert_eq!(
            counts(&again),
            [
                ("Personal".to_owned(), 0, 0, 5),
                ("Kids".to_owned(), 0, 0, 4)
            ]
        );
    }

    #[test]
    fn a_file_that_is_no_calendar_is_refused_in_plain_words() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(
            folder.path().join("caldr.automerge"),
            SystemZones,
            Timestamp::UNIX_EPOCH,
        )
        .unwrap();
        let refused = import_bytes(&mut store, b"shopping: milk", "notes.ics");
        assert!(matches!(refused, Err(AppError::NotACalendarFile)));
        let broken = import_bytes(&mut store, b"BEGIN:VCALENDAR\nBEGIN:VEVENT\n", "x.ics");
        assert!(matches!(
            broken,
            Err(AppError::UnreadableCalendarFile { .. })
        ));
        let all_broken = write_zip(&[
            ("a.ics", "BEGIN:VCALENDAR\nVERSION:2.0\n"),
            ("b.ics", "BEGIN:VCALENDAR\nBEGIN:VEVENT\n"),
        ])
        .unwrap();
        let refused = import_bytes(&mut store, &all_broken, "export.zip");
        assert!(
            matches!(&refused, Err(AppError::UnreadableCalendarFile { reason }) if reason.ends_with("(in a)")),
            "{refused:?}"
        );
        assert_eq!(store.list_types().unwrap(), []);
    }

    #[test]
    fn everything_exports_as_a_zip_of_one_calendar_per_type() {
        let name = |text: &str| TypeName::parse(text).unwrap();
        let export = |text: &str| TypeExport {
            name: name(text),
            text: format!("BEGIN:VCALENDAR\nX-WR-CALNAME:{text}\nEND:VCALENDAR\n"),
        };
        let (file, bytes) =
            export_file(None, vec![export("Work"), export("work"), export("A/B")]).unwrap();
        assert_eq!(file, "caldr.zip");
        let names: Vec<_> = read_zip(&bytes)
            .unwrap()
            .into_iter()
            .map(|member| member.name)
            .collect();
        assert_eq!(names, ["Work.ics", "work (2).ics", "A-B.ics"]);
        assert_eq!(safe_name("Notes. "), "Notes");
        assert_eq!(safe_name("con"), "con-");
        assert_eq!(safe_name("COM3"), "COM3-");
        assert_eq!(safe_name("Common"), "Common");
        assert_eq!(safe_name(" ..."), "calendar");

        let work = TypeId::parse("00000000-0000-0000-0000-000000000000").unwrap();
        let (file, bytes) = export_file(Some(work), vec![export("Work")]).unwrap();
        assert_eq!(file, "Work.ics");
        assert!(bytes.starts_with(b"BEGIN:VCALENDAR"));
    }
}
