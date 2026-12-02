use jiff::civil::{DateTime, date};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

use super::*;

fn berlin() -> TimeZone {
    TimeZone::get("Europe/Berlin").unwrap()
}

fn at(time: DateTime) -> Timestamp {
    berlin().to_ambiguous_timestamp(time).compatible().unwrap()
}

/// A dry, still hour at `time` on Berlin's clock.
fn hour(time: DateTime, temperature: f64) -> Hour {
    Hour {
        at: at(time),
        sky: Some(Sky::Cloudy),
        temperature,
        wind_speed: None,
        dew_point: None,
        precipitation: Some(0.0),
        precipitation_chance: Some(0.0),
    }
}

/// Every hour of 2026-12-04, 2 °C at midnight and a degree warmer each hour.
fn day() -> Vec<Hour> {
    (0..24)
        .map(|h| hour(date(2026, 12, 4).at(h, 0, 0, 0), 2.0 + f64::from(h)))
        .collect()
}

fn now() -> Timestamp {
    at(date(2026, 12, 2).at(10, 0, 0, 0))
}

fn timed(start: DateTime, end: DateTime) -> WeatherSpan {
    WeatherSpan::new(start, end, false, &berlin(), now()).unwrap()
}

#[test]
fn a_timed_event_reads_the_hours_from_the_one_it_starts_in_to_its_end() {
    let span = timed(
        date(2026, 12, 4).at(13, 30, 0, 0),
        date(2026, 12, 4).at(15, 0, 0, 0),
    );
    let weather = weather(&day(), &span, PrecipitationShown::Chance).unwrap();
    assert_eq!(
        weather.temperature,
        Degrees {
            low: 15,
            high: 17,
            average: 16
        }
    );
}

#[test]
fn a_short_event_reads_the_hour_it_starts_in() {
    let span = timed(
        date(2026, 12, 4).at(9, 10, 0, 0),
        date(2026, 12, 4).at(9, 40, 0, 0),
    );
    let weather = weather(&day(), &span, PrecipitationShown::Chance).unwrap();
    assert_eq!(
        weather.temperature,
        Degrees {
            low: 11,
            high: 11,
            average: 11
        }
    );
}

#[test]
fn the_average_is_rounded_down_below_zero_too() {
    let hours: Vec<Hour> = [(13, 15.0), (14, 16.0), (15, -3.0), (16, -2.0)]
        .into_iter()
        .map(|(h, temperature)| hour(date(2026, 12, 4).at(h, 0, 0, 0), temperature))
        .collect();
    let warm = timed(
        date(2026, 12, 4).at(13, 0, 0, 0),
        date(2026, 12, 4).at(14, 0, 0, 0),
    );
    let cold = timed(
        date(2026, 12, 4).at(15, 0, 0, 0),
        date(2026, 12, 4).at(16, 0, 0, 0),
    );
    let average = |span| {
        weather(&hours, &span, PrecipitationShown::Chance)
            .unwrap()
            .temperature
            .average
    };
    assert_eq!(average(warm), 15);
    assert_eq!(average(cold), -3);
}

#[test]
fn an_all_day_event_reads_its_daytime() {
    let span = WeatherSpan::new(
        date(2026, 12, 4).at(0, 0, 0, 0),
        date(2026, 12, 5).at(0, 0, 0, 0),
        true,
        &berlin(),
        now(),
    )
    .unwrap();
    let weather = weather(&day(), &span, PrecipitationShown::Chance).unwrap();
    assert_eq!(
        weather.temperature,
        Degrees {
            low: 10,
            high: 22,
            average: 16
        }
    );
}

#[test]
fn an_event_over_or_beyond_the_forecast_has_no_span() {
    let home = berlin();
    let over = date(2026, 12, 2).at(8, 0, 0, 0);
    assert_eq!(
        WeatherSpan::new(
            over,
            over + SignedDuration::from_hours(1),
            false,
            &home,
            now()
        ),
        None
    );
    let far = date(2026, 12, 13).at(12, 0, 0, 0);
    assert_eq!(
        WeatherSpan::new(
            far,
            far + SignedDuration::from_hours(1),
            false,
            &home,
            now()
        ),
        None
    );
    let underway = date(2026, 12, 2).at(9, 0, 0, 0);
    assert!(
        WeatherSpan::new(
            underway,
            underway + SignedDuration::from_hours(2),
            false,
            &home,
            now()
        )
        .is_some()
    );
}

#[test]
fn hours_the_forecast_lacks_leave_no_weather() {
    let span = timed(
        date(2026, 12, 6).at(9, 0, 0, 0),
        date(2026, 12, 6).at(10, 0, 0, 0),
    );
    assert_eq!(weather(&day(), &span, PrecipitationShown::Chance), None);
}

#[test]
fn the_worst_sky_and_the_highest_chance_show_and_amounts_add_up() {
    let mut hours = day();
    hours[14].sky = Some(Sky::Rain);
    hours[14].precipitation = Some(1.24);
    hours[14].precipitation_chance = Some(70.0);
    hours[15].sky = Some(Sky::ClearDay);
    hours[15].precipitation = Some(0.5);
    hours[15].precipitation_chance = Some(40.0);
    let span = timed(
        date(2026, 12, 4).at(13, 0, 0, 0),
        date(2026, 12, 4).at(15, 0, 0, 0),
    );
    let chance = weather(&hours, &span, PrecipitationShown::Chance).unwrap();
    assert_eq!(chance.sky, Some(Sky::Rain));
    assert_eq!(
        chance.precipitation,
        Some(Precipitation::Chance { percent: 70 })
    );
    let amount = weather(&hours, &span, PrecipitationShown::Amount).unwrap();
    assert_eq!(
        amount.precipitation,
        Some(Precipitation::Amount { tenths_of_mm: 17 })
    );
}

#[test]
fn cold_wind_feels_colder_and_humid_heat_hotter() {
    let mut cold = hour(date(2026, 12, 4).at(9, 0, 0, 0), 0.0);
    cold.wind_speed = Some(20.0);
    assert_eq!(whole(feels_like(&cold)), -5);
    cold.wind_speed = Some(3.0);
    assert_eq!(whole(feels_like(&cold)), 0);

    let mut hot = hour(date(2026, 7, 4).at(15, 0, 0, 0), 32.0);
    hot.dew_point = Some(25.0);
    assert_eq!(whole(feels_like(&hot)), 39);
    hot.dew_point = None;
    assert_eq!(whole(feels_like(&hot)), 32);
}
