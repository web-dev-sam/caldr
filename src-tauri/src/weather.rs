//! The weather for the events on screen, from the forecasts of the DWD (Germany's weather service)
//! through Bright Sky: at each event's own place, or this device's default place for an event whose
//! place has no coordinates. Only the running app talks to Bright Sky: tests use a fake
//! [`Forecasts`].

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use caldr_core::{
    EventId, FORECAST_DAYS, GridView, Hour, LatLon, Occurrence, OccurrenceKey, Place,
    PrecipitationShown, Sky, Weather, WeatherSpan, weather,
};
use futures_util::future::join_all;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{RoundMode, SignedDuration, Timestamp, TimestampRound, Unit};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::Shared;
use crate::commands::{WEEK_START, on_worker};
use crate::error::AppError;
use crate::places::{self, Photon, PlaceSuggestions};
use crate::settings::DeviceState;
use crate::zones;

const BRIGHT_SKY: &str = "https://api.brightsky.dev/weather";
/// A forecast slower than this is given up: the events show without weather.
const TIMEOUT: Duration = Duration::from_secs(5);
/// A place's forecast is asked again once it is this old; the DWD updates it every few hours.
const KEPT_FOR: SignedDuration = SignedDuration::from_hours(1);

/// One occurrence's weather. `default_place` is this device's default place's label when the
/// forecast is for it, the event having no place with coordinates.
#[derive(Debug, PartialEq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OccurrenceWeather {
    event_id: EventId,
    key: OccurrenceKey,
    weather: Weather,
    default_place: Option<String>,
}

/// A forecast service: the hours it forecasts at `at` from `from` to `to`, none for a place it does
/// not cover. The error is a message for the log: the events then show without weather.
pub(crate) trait Forecasts {
    fn hours(
        &self,
        at: LatLon,
        from: Timestamp,
        to: Timestamp,
    ) -> impl Future<Output = Result<Arc<[Hour]>, String>> + Send;
}

/// An occurrence whose weather is wanted: its span, and its place's coordinates if it has them.
#[derive(Debug, PartialEq)]
pub(crate) struct Ask {
    pub(crate) event_id: EventId,
    pub(crate) key: OccurrenceKey,
    pub(crate) span: WeatherSpan,
    pub(crate) at: Option<LatLon>,
}

impl Ask {
    /// `None` for an occurrence over by `now` or starting beyond the forecast's reach.
    pub(crate) fn of(occurrence: &Occurrence, home: &TimeZone, now: Timestamp) -> Option<Self> {
        Some(Self {
            event_id: occurrence.event_id,
            key: occurrence.key,
            span: WeatherSpan::of(occurrence, home, now)?,
            at: occurrence.location.as_ref().and_then(|place| place.lat_lon),
        })
    }
}

/// The weather for each of `asks` that has some, at its own place or, failing that,
/// `default_place`; precipitation as `shown`. Each place's forecast is asked once, all of them at the
/// same time, from the hour of `now` on.
pub(crate) async fn occurrence_weather(
    forecasts: &impl Forecasts,
    asks: Vec<Ask>,
    default_place: Option<&Place>,
    shown: PrecipitationShown,
    now: Timestamp,
) -> Vec<OccurrenceWeather> {
    let default = default_place.and_then(|place| Some((place.lat_lon?, place.label.as_str())));
    let placed: Vec<(Ask, LatLon, Option<&str>)> = asks
        .into_iter()
        .filter_map(|ask| match ask.at {
            Some(at) => Some((ask, at, None)),
            None => default.map(|(at, label)| (ask, at, Some(label))),
        })
        .collect();
    let spots: BTreeMap<Spot, LatLon> = placed
        .iter()
        .map(|(_, at, _)| (Spot::of(*at), *at))
        .collect();
    let Ok(from) = now.round(
        TimestampRound::new()
            .smallest(Unit::Hour)
            .mode(RoundMode::Floor),
    ) else {
        return Vec::new();
    };
    let to = from + SignedDuration::from_hours(24 * FORECAST_DAYS);
    let answers = join_all(spots.iter().map(|(spot, at)| async move {
        match forecasts.hours(*at, from, to).await {
            Ok(hours) => Some((*spot, hours)),
            Err(error) => {
                eprintln!("caldr weather: {error}");
                None
            }
        }
    }))
    .await;
    let forecast: BTreeMap<Spot, Arc<[Hour]>> = answers.into_iter().flatten().collect();
    placed
        .into_iter()
        .filter_map(|(ask, at, default_place)| {
            let hours = forecast.get(&Spot::of(at))?;
            Some(OccurrenceWeather {
                event_id: ask.event_id,
                key: ask.key,
                weather: weather(hours, &ask.span, shown)?,
                default_place: default_place.map(str::to_owned),
            })
        })
        .collect()
}

/// Where a forecast is kept and asked for: coordinates to a hundredth of a degree, about a
/// kilometre. The DWD's stations are further apart, so places this close share a forecast.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Spot(i32, i32);

impl Spot {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "degrees times 100 are within ±18 000"
    )]
    fn of(at: LatLon) -> Self {
        Self(
            (at.lat() * 100.0).round() as i32,
            (at.lon() * 100.0).round() as i32,
        )
    }
}

/// A place's forecast and when it was asked for.
type Asked = (Timestamp, Arc<[Hour]>);

/// Forecasts asked lately, kept an hour each so moving between weeks asks again only for new places.
/// A failed ask is not kept.
pub(crate) struct Kept<F> {
    forecasts: F,
    kept: Mutex<BTreeMap<Spot, Asked>>,
}

impl<F> Kept<F> {
    pub(crate) fn new(forecasts: F) -> Self {
        Self {
            forecasts,
            kept: Mutex::new(BTreeMap::new()),
        }
    }
}

impl<F: Forecasts + Sync> Forecasts for Kept<F> {
    async fn hours(
        &self,
        at: LatLon,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Arc<[Hour]>, String> {
        let spot = Spot::of(at);
        let fresh = self
            .kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&spot)
            .filter(|(asked, _)| from.duration_since(*asked) < KEPT_FOR)
            .map(|(_, hours)| Arc::clone(hours));
        if let Some(hours) = fresh {
            return Ok(hours);
        }
        let hours = self.forecasts.hours(at, from, to).await?;
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(spot, (from, Arc::clone(&hours)));
        Ok(hours)
    }
}

pub(crate) fn bright_sky_url(at: LatLon, from: Timestamp, to: Timestamp) -> String {
    format!(
        "{BRIGHT_SKY}?lat={:.4}&lon={:.4}&date={from}&last_date={to}",
        at.lat(),
        at.lon()
    )
}

/// What Bright Sky answers, the parts an hour needs.
#[derive(Deserialize)]
struct Answer {
    weather: Vec<Record>,
}

#[derive(Deserialize)]
struct Record {
    timestamp: String,
    temperature: Option<f64>,
    wind_speed: Option<f64>,
    dew_point: Option<f64>,
    precipitation: Option<f64>,
    precipitation_probability: Option<f64>,
    icon: Option<String>,
}

/// The hours in a Bright Sky answer, in its order; one without a temperature or a readable time is
/// skipped.
pub(crate) fn parse_bright_sky(body: &str) -> Result<Vec<Hour>, String> {
    let answer: Answer = serde_json::from_str(body).map_err(|error| error.to_string())?;
    Ok(answer
        .weather
        .into_iter()
        .filter_map(|record| {
            Some(Hour {
                at: record.timestamp.parse().ok()?,
                sky: record.icon.as_deref().and_then(sky),
                temperature: record.temperature?,
                wind_speed: record.wind_speed,
                dew_point: record.dew_point,
                precipitation: record.precipitation,
                precipitation_chance: record.precipitation_probability,
            })
        })
        .collect())
}

/// Bright Sky's icon name as a sky; `None` for one this build does not know.
fn sky(icon: &str) -> Option<Sky> {
    Some(match icon {
        "clear-day" => Sky::ClearDay,
        "clear-night" => Sky::ClearNight,
        "partly-cloudy-day" => Sky::PartlyCloudyDay,
        "partly-cloudy-night" => Sky::PartlyCloudyNight,
        "cloudy" => Sky::Cloudy,
        "fog" => Sky::Fog,
        "wind" => Sky::Wind,
        "rain" => Sky::Rain,
        "sleet" => Sky::Sleet,
        "snow" => Sky::Snow,
        "hail" => Sky::Hail,
        "thunderstorm" => Sky::Thunderstorm,
        _ => return None,
    })
}

/// Bright Sky over HTTPS.
pub(crate) struct BrightSky {
    client: reqwest::Client,
}

impl BrightSky {
    pub(crate) fn new() -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            client: crate::http::client(TIMEOUT)?,
        })
    }
}

impl Forecasts for BrightSky {
    async fn hours(
        &self,
        at: LatLon,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<Arc<[Hour]>, String> {
        let response = self
            .client
            .get(bright_sky_url(at, from, to))
            .send()
            .await
            .map_err(|error| error.to_string())?;
        // Bright Sky answers 404 for a place no station's forecast covers.
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(Arc::from([]));
        }
        let body = response
            .error_for_status()
            .map_err(|error| error.to_string())?
            .text()
            .await
            .map_err(|error| error.to_string())?;
        parse_bright_sky(&body).map(Arc::from)
    }
}

/// The weather of the occurrences the day, week or month view around `date` shows (without the
/// calendars this device hides) that have any. Asks the forecast over the network; the grid itself
/// never waits for it.
#[tauri::command]
#[specta::specta]
pub(crate) async fn grid_weather(
    shared: State<'_, Shared>,
    device: State<'_, DeviceState>,
    forecasts: State<'_, Kept<BrightSky>>,
    view: GridView,
    date: Date,
) -> Result<Vec<OccurrenceWeather>, AppError> {
    let shared = shared.inner().clone();
    let device = device.inner().clone();
    let now = Timestamp::now();
    let (asks, settings) = on_worker(move || {
        let (_, home) = zones::home();
        let range = view.range(date, WEEK_START);
        let occurrences = shared.lock().occurrences(range, &home, now)?;
        let device = device.lock();
        let asks = occurrences
            .iter()
            .filter(|occurrence| !device.hidden_types().contains(&occurrence.type_id))
            .filter_map(|occurrence| Ask::of(occurrence, &home, now))
            .collect();
        Ok((asks, device.settings()))
    })
    .await?;
    Ok(occurrence_weather(
        forecasts.inner(),
        asks,
        settings.weather_place.as_ref(),
        settings.precipitation,
        now,
    )
    .await)
}

/// Suggestions for the weather's default place: as the location field's, but only places with
/// coordinates.
#[tauri::command]
#[specta::specta]
pub(crate) async fn search_weather_places(
    shared: State<'_, Shared>,
    photon: State<'_, Photon>,
    query: String,
) -> Result<PlaceSuggestions, AppError> {
    let shared = shared.inner().clone();
    let past = on_worker(move || Ok(shared.lock().past_places()?)).await?;
    let lang = places::system_language();
    Ok(places::suggest(photon.inner(), &query, lang, &past)
        .await
        .located())
}

#[cfg(test)]
mod tests;
