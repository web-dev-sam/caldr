use std::future::ready;

use caldr_core::{Degrees, Precipitation};
use jiff::civil::{DateTime, date};

use super::*;

/// Forecasts the same hours everywhere, or fails, and remembers where it was asked.
struct FakeForecasts {
    answer: Result<Arc<[Hour]>, String>,
    asked: Mutex<Vec<LatLon>>,
}

impl FakeForecasts {
    fn answering(answer: Result<Vec<Hour>, String>) -> Self {
        Self {
            answer: answer.map(Arc::from),
            asked: Mutex::new(Vec::new()),
        }
    }

    fn asked(&self) -> Vec<LatLon> {
        self.asked.lock().unwrap().clone()
    }
}

impl Forecasts for FakeForecasts {
    fn hours(
        &self,
        at: LatLon,
        _from: Timestamp,
        _to: Timestamp,
    ) -> impl Future<Output = Result<Arc<[Hour]>, String>> + Send {
        self.asked.lock().unwrap().push(at);
        ready(self.answer.clone())
    }
}

fn run<T>(future: impl Future<Output = T>) -> T {
    tauri::async_runtime::block_on(future)
}

fn utc(time: DateTime) -> Timestamp {
    time.to_zoned(TimeZone::UTC).unwrap().timestamp()
}

fn now() -> Timestamp {
    utc(date(2026, 12, 2).at(10, 0, 0, 0))
}

/// 2026-12-04's hours in UTC, 5 °C, raining.
fn rainy_day() -> Vec<Hour> {
    (0..24)
        .map(|h| Hour {
            at: utc(date(2026, 12, 4).at(h, 0, 0, 0)),
            sky: Some(Sky::Rain),
            temperature: 5.0,
            wind_speed: None,
            dew_point: None,
            precipitation: Some(0.4),
            precipitation_chance: Some(80.0),
        })
        .collect()
}

fn berlin() -> LatLon {
    LatLon::new(52.52, 13.405).unwrap()
}

fn munich() -> LatLon {
    LatLon::new(48.137, 11.575).unwrap()
}

/// A one-hour event at 13:00 UTC on 2026-12-04, its place at `at`.
fn ask(id: u8, at: Option<LatLon>) -> Ask {
    let start = date(2026, 12, 4).at(13, 0, 0, 0);
    Ask {
        event_id: EventId::parse(&format!("00000000-0000-0000-0000-0000000000{id:02}")).unwrap(),
        key: OccurrenceKey::new(start),
        span: WeatherSpan::new(
            start,
            start + SignedDuration::from_hours(1),
            false,
            &TimeZone::UTC,
            now(),
        )
        .unwrap(),
        at,
    }
}

fn home() -> Place {
    Place::parse("Home", Some(munich())).unwrap()
}

#[test]
fn an_event_s_own_place_comes_first_and_the_default_place_stands_in_for_one_without() {
    let forecasts = FakeForecasts::answering(Ok(rainy_day()));
    let answer = run(occurrence_weather(
        &forecasts,
        vec![ask(1, Some(berlin())), ask(2, None)],
        Some(&home()),
        PrecipitationShown::Chance,
        now(),
    ));
    assert_eq!(forecasts.asked(), vec![munich(), berlin()]);
    assert_eq!(answer.len(), 2);
    assert_eq!(answer[0].default_place, None);
    assert_eq!(answer[1].default_place.as_deref(), Some("Home"));
    assert_eq!(
        answer[0].weather,
        Weather {
            sky: Some(Sky::Rain),
            temperature: Degrees {
                low: 5,
                high: 5,
                average: 5
            },
            feels_like: Degrees {
                low: 5,
                high: 5,
                average: 5
            },
            precipitation: Some(Precipitation::Chance { percent: 80 }),
        }
    );
}

#[test]
fn without_a_default_place_an_event_without_coordinates_has_no_weather() {
    let forecasts = FakeForecasts::answering(Ok(rainy_day()));
    let answer = run(occurrence_weather(
        &forecasts,
        vec![ask(1, None)],
        None,
        PrecipitationShown::Amount,
        now(),
    ));
    assert_eq!(answer, Vec::new());
    assert_eq!(forecasts.asked(), Vec::new());
}

#[test]
fn places_a_kilometre_apart_share_one_forecast_and_a_failed_one_leaves_no_weather() {
    let near_berlin = LatLon::new(52.521, 13.408).unwrap();
    let forecasts = FakeForecasts::answering(Err("offline".to_owned()));
    let answer = run(occurrence_weather(
        &forecasts,
        vec![ask(1, Some(berlin())), ask(2, Some(near_berlin))],
        None,
        PrecipitationShown::Chance,
        now(),
    ));
    assert_eq!(forecasts.asked().len(), 1);
    assert_eq!(answer, Vec::new());
}

#[test]
fn a_kept_forecast_answers_for_an_hour() {
    let kept = Kept::new(FakeForecasts::answering(Ok(rainy_day())));
    let later = |minutes| now() + SignedDuration::from_mins(minutes);
    run(kept.hours(berlin(), now(), later(60))).unwrap();
    run(kept.hours(berlin(), later(59), later(60))).unwrap();
    assert_eq!(kept.forecasts.asked().len(), 1);
    run(kept.hours(berlin(), later(60), later(60))).unwrap();
    assert_eq!(kept.forecasts.asked().len(), 2);
}

#[test]
fn the_url_asks_bright_sky_for_the_place_and_the_hours() {
    let to = now() + SignedDuration::from_hours(240);
    assert_eq!(
        bright_sky_url(berlin(), now(), to),
        "https://api.brightsky.dev/weather?lat=52.5200&lon=13.4050&date=2026-12-02T10:00:00Z&last_date=2026-12-12T10:00:00Z"
    );
}

#[test]
fn a_bright_sky_answer_reads_as_hours_skipping_those_without_a_temperature() {
    let body = r#"{"weather":[
        {"timestamp":"2026-12-04T10:00:00+01:00","temperature":0.6,"wind_speed":7.4,"dew_point":0.4,
         "precipitation":0.0,"precipitation_probability":1,"icon":"partly-cloudy-day","condition":"dry"},
        {"timestamp":"2026-12-04T11:00:00+01:00","temperature":null,"icon":"cloudy"},
        {"timestamp":"2026-12-04T12:00:00+01:00","temperature":1.2,"wind_speed":null,"dew_point":null,
         "precipitation":null,"precipitation_probability":null,"icon":"aurora"}
    ],"sources":[]}"#;
    let hours = parse_bright_sky(body).unwrap();
    assert_eq!(
        hours,
        vec![
            Hour {
                at: utc(date(2026, 12, 4).at(9, 0, 0, 0)),
                sky: Some(Sky::PartlyCloudyDay),
                temperature: 0.6,
                wind_speed: Some(7.4),
                dew_point: Some(0.4),
                precipitation: Some(0.0),
                precipitation_chance: Some(1.0),
            },
            Hour {
                at: utc(date(2026, 12, 4).at(11, 0, 0, 0)),
                sky: None,
                temperature: 1.2,
                wind_speed: None,
                dew_point: None,
                precipitation: None,
                precipitation_chance: None,
            },
        ]
    );
    assert!(parse_bright_sky("<html>").is_err());
}
