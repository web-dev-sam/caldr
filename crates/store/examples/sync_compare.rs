//! `cargo run -p caldr-store --example sync_compare -- <data folder> [<data folder> [weeks]]`: whether
//! two devices hold the same calendar, for `just sync-check`. Reads each folder's document as the app
//! lays it out (`<data folder>/com.webry.caldr/caldr.automerge`), prints its heads as the file holds
//! them, and the occurrences of `weeks` weeks (default 2) from this Monday on the home (system)
//! clock. Exits 0 when the heads and the occurrences are the same, 1 when they differ or a document
//! does not read. With one folder, prints that document alone (`just phone-sync-check` watches the
//! desktop's this way). Reading while the app runs is safe: the app writes beside the file and renames.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use automerge::AutoCommit;
use caldr_core::{DayRange, GridView, Occurrence, TimeZoneName, Zones};
use caldr_store::Store;
use jiff::Timestamp;
use jiff::civil::Weekday;
use jiff::tz::TimeZone;

/// The app's bundle identifier: its data folder's name under `XDG_DATA_HOME`.
const APP_FOLDER: &str = "com.webry.caldr";

type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

struct SystemZones;

impl Zones for SystemZones {
    fn get(&self, name: &TimeZoneName) -> Option<TimeZone> {
        jiff::tz::db().get(name.as_str()).ok()
    }
}

/// One device's document: its heads as saved, and its occurrences as lines to compare and print.
struct Seen {
    heads: Vec<String>,
    occurrences: Vec<String>,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let weeks = match args.get(2).map(|weeks| weeks.parse::<u32>()) {
        None => Ok(2),
        Some(Ok(weeks)) if weeks > 0 => Ok(weeks),
        Some(_) => Err(()),
    };
    let (Some(a), Ok(weeks)) = (args.first(), weeks) else {
        eprintln!("usage: sync_compare <data folder> [<data folder> [weeks]]");
        return ExitCode::FAILURE;
    };
    let range = weeks_from_monday(weeks);
    let compared = match args.get(1) {
        Some(b) => compare(Path::new(a), Path::new(b), range),
        None => list(Path::new(a), range).map(|()| true),
    };
    match compared {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("sync_compare: {error}");
            ExitCode::FAILURE
        }
    }
}

/// `weeks` weeks from this Monday on the home clock.
fn weeks_from_monday(weeks: u32) -> DayRange {
    let today = Timestamp::now().to_zoned(TimeZone::system()).date();
    DayRange {
        first: GridView::Week.range(today, Weekday::Monday).first,
        days: 7 * weeks,
    }
}

fn list(data: &Path, range: DayRange) -> Result<()> {
    let seen = read(data, range, &TimeZone::system(), Timestamp::now())?;
    println!("heads: {}", seen.heads.join(" "));
    println!(
        "occurrences {} to {}: {}",
        range.first,
        last_day(range),
        seen.occurrences.len()
    );
    print_summaries(&seen.occurrences);
    Ok(())
}

fn compare(a: &Path, b: &Path, range: DayRange) -> Result<bool> {
    let home = TimeZone::system();
    let now = Timestamp::now();
    let seen_a = read(a, range, &home, now)?;
    let seen_b = read(b, range, &home, now)?;
    let same_heads = seen_a.heads == seen_b.heads;
    let same_occurrences = seen_a.occurrences == seen_b.occurrences;
    println!("heads a: {}", seen_a.heads.join(" "));
    println!("heads b: {}", seen_b.heads.join(" "));
    println!("heads: {}", if same_heads { "equal" } else { "different" });
    println!(
        "occurrences {} to {} (a: {}, b: {}): {}",
        range.first,
        last_day(range),
        seen_a.occurrences.len(),
        seen_b.occurrences.len(),
        if same_occurrences {
            "the same"
        } else {
            "different"
        }
    );
    if same_occurrences {
        print_summaries(&seen_a.occurrences);
    } else {
        print_missing("only a", &seen_a.occurrences, &seen_b.occurrences);
        print_missing("only b", &seen_b.occurrences, &seen_a.occurrences);
    }
    Ok(same_heads && same_occurrences)
}

fn last_day(range: DayRange) -> jiff::civil::Date {
    range
        .first
        .saturating_add(jiff::Span::new().days(range.days.saturating_sub(1)))
}

fn read(data: &Path, range: DayRange, home: &TimeZone, now: Timestamp) -> Result<Seen> {
    let document: PathBuf = data.join(APP_FOLDER).join("caldr.automerge");
    let bytes = std::fs::read(&document)
        .map_err(|error| format!("couldn't read {}: {error}", document.display()))?;
    // The heads the file holds: opening a store may purge long-deleted events in memory.
    let mut heads: Vec<String> = AutoCommit::load(&bytes)?
        .get_heads()
        .iter()
        .map(ToString::to_string)
        .collect();
    heads.sort_unstable();
    let store = Store::open(&document, SystemZones, now)?;
    let mut occurrences: Vec<Occurrence> = store.occurrences(range, home, now)?;
    occurrences.sort_by(|x, y| (x.start, x.title.as_str()).cmp(&(y.start, y.title.as_str())));
    Ok(Seen {
        heads,
        occurrences: occurrences.iter().map(line).collect(),
    })
}

/// An occurrence as one line: when, what, and its check-off; the rest of it in `Debug` form, so
/// two lines are equal only when the occurrences are.
fn line(occurrence: &Occurrence) -> String {
    let done = match (occurrence.completable, occurrence.completed) {
        (false, _) => "",
        (true, false) => "  [ ]",
        (true, true) => "  [x]",
    };
    format!(
        "{} – {}  {}{done}\n      {occurrence:?}",
        occurrence.start.strftime("%a %d %b %H:%M"),
        occurrence.end.strftime("%a %d %b %H:%M"),
        occurrence.title.as_str()
    )
}

/// Each line's first part: when, what, and its check-off.
fn print_summaries(lines: &[String]) {
    for line in lines {
        println!("  {}", line.lines().next().unwrap_or_default());
    }
}

/// The lines of `ours` that `theirs` lacks, whole.
fn print_missing(label: &str, ours: &[String], theirs: &[String]) {
    for line in ours.iter().filter(|line| !theirs.contains(line)) {
        println!("  {label}: {line}");
    }
}
