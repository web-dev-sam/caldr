//! `just import-check <file> [data folder]`: imports a Google Calendar export (or any `.ics`) into a
//! scratch data folder, as the app's import does, and prints what it did and this week's
//! occurrences, to compare with Google. The folder is laid out like the app's own data folder, so
//! `just screenshot <png> <data folder>` shows the result; importing again into the same folder
//! shows that nothing is added twice.

use std::path::PathBuf;
use std::process::ExitCode;

use caldr_core::{GridView, TimeZoneName, Zones};
use caldr_store::{Store, read_calendar_file};
use jiff::Timestamp;
use jiff::civil::Weekday;
use jiff::tz::TimeZone;

/// The app's bundle identifier: its data folder's name under `XDG_DATA_HOME`.
const APP_FOLDER: &str = "com.webry.caldr";

struct SystemZones;

impl Zones for SystemZones {
    fn get(&self, name: &TimeZoneName) -> Option<TimeZone> {
        jiff::tz::db().get(name.as_str()).ok()
    }
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let Some(file) = args.next().map(PathBuf::from) else {
        eprintln!("usage: import_check <.ics or .zip file> [data folder]");
        return ExitCode::FAILURE;
    };
    let data = args.next().filter(|data| !data.is_empty()).map_or_else(
        || std::env::temp_dir().join(format!("caldr-import-check-{}", std::process::id())),
        PathBuf::from,
    );
    match run(&file, &data) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("import-check: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(file: &std::path::Path, data: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let system = TimeZone::system();
    let (home_name, home) = match system.iana_name() {
        Some(name) => (TimeZoneName::new(name), system.clone()),
        None => (TimeZoneName::new("UTC"), TimeZone::UTC),
    };
    let now = Timestamp::now();
    let folder = data.join(APP_FOLDER);
    std::fs::create_dir_all(&folder)?;
    let document = folder.join("caldr.automerge");

    let bytes = std::fs::read(file)?;
    let name = file.file_name().map(|name| name.to_string_lossy());
    let read = read_calendar_file(&bytes, name.as_deref(), &home_name, &SystemZones)?;
    let mut store = Store::open(&document, SystemZones, now)?;
    let summaries = store.import(read.calendars)?;

    println!("Imported {} into {}", file.display(), document.display());
    println!("Home zone: {}", home_name.as_str());
    for summary in &summaries {
        println!(
            "\n{} ({}): {} added, {} updated, {} unchanged",
            summary.kind.name.as_str(),
            summary.kind.color.name(),
            summary.added,
            summary.updated,
            summary.unchanged
        );
        for line in &summary.report {
            let at = line.line.map_or_default(|n| format!(" line {n}"));
            println!(
                "  - {}{at}: {}, {}",
                line.summary.as_deref().unwrap_or("(calendar)"),
                line.what,
                line.why
            );
        }
    }
    for unreadable in &read.unreadable {
        println!(
            "\nNot imported: {}, because {}",
            unreadable.name, unreadable.reason
        );
    }

    let today = now.to_zoned(home.clone()).date();
    let week = GridView::Week.range(today, Weekday::Monday);
    let names: std::collections::HashMap<_, _> = store
        .list_types()?
        .into_iter()
        .map(|kind| (kind.id, kind.name))
        .collect();
    let mut occurrences = store.occurrences(week, &home, now)?;
    occurrences.sort_by(|a, b| (a.start, a.title.as_str()).cmp(&(b.start, b.title.as_str())));
    let last = week.end().yesterday()?;
    println!(
        "\nThis week ({} to {last}), on the {} clock:",
        week.first,
        home_name.as_str()
    );
    for occurrence in &occurrences {
        let kind = names
            .get(&occurrence.type_id)
            .map_or("?", caldr_core::TypeName::as_str);
        println!(
            "  {} – {}  {}  [{kind}]",
            occurrence.start.strftime("%a %d %b %H:%M"),
            occurrence.end.strftime("%a %d %b %H:%M"),
            occurrence.title.as_str()
        );
    }
    if occurrences.is_empty() {
        println!("  nothing");
    }
    println!(
        "\nSee it in the app: just screenshot /tmp/import-check.png {}",
        data.display()
    );
    Ok(())
}
