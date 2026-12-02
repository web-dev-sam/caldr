//! An event's weather: which forecast hours it covers and what they add up to, and how warm those
//! hours feel. The forecast comes from the caller; this is the arithmetic.

use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use jiff::{RoundMode, SignedDuration, Timestamp, TimestampRound, Unit};
use serde::{Deserialize, Serialize};

use crate::{Occurrence, When};

/// How far ahead the forecast reaches; an occurrence starting later has no weather.
pub const FORECAST_DAYS: i64 = 10;

/// An all-day event's weather is that of its daytime, these hours of each of its days on the home
/// zone's clock (both included).
const DAYTIME: (i8, i8) = (8, 20);

/// The sky in an hour, as the forecast pictures it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum Sky {
    ClearDay,
    ClearNight,
    PartlyCloudyDay,
    PartlyCloudyNight,
    Cloudy,
    Fog,
    Wind,
    Rain,
    Sleet,
    Snow,
    Hail,
    Thunderstorm,
}

impl Sky {
    /// How much this sky matters to someone going out: over several hours the worst one is shown.
    fn severity(self) -> u8 {
        match self {
            Self::ClearDay | Self::ClearNight => 0,
            Self::PartlyCloudyDay | Self::PartlyCloudyNight => 1,
            Self::Cloudy => 2,
            Self::Wind => 3,
            Self::Fog => 4,
            Self::Rain => 5,
            Self::Sleet => 6,
            Self::Snow => 7,
            Self::Hail => 8,
            Self::Thunderstorm => 9,
        }
    }
}

/// One hour of a forecast, at `at`; what the forecast leaves out is `None`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hour {
    pub at: Timestamp,
    pub sky: Option<Sky>,
    /// °C.
    pub temperature: f64,
    /// km/h.
    pub wind_speed: Option<f64>,
    /// °C.
    pub dew_point: Option<f64>,
    /// mm in the hour.
    pub precipitation: Option<f64>,
    /// Percent.
    pub precipitation_chance: Option<f64>,
}

/// Whole °C over an occurrence's hours: the lowest and highest (rounded), and the average rounded
/// down; all three the same for a single hour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, specta::Type)]
pub struct Degrees {
    pub low: i32,
    pub high: i32,
    pub average: i32,
}

/// How a device shows precipitation: the chance of it, or how much falls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum PrecipitationShown {
    #[default]
    Chance,
    Amount,
}

/// Precipitation over an occurrence's hours: the highest chance, or the total in tenths of a
/// millimetre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Precipitation {
    Chance { percent: u32 },
    Amount { tenths_of_mm: u32 },
}

/// The weather over an occurrence's hours: the worst sky, the range of temperatures and of what they
/// feel like, and precipitation as the device shows it (`None` when the forecast gives none).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Weather {
    pub sky: Option<Sky>,
    pub temperature: Degrees,
    pub feels_like: Degrees,
    pub precipitation: Option<Precipitation>,
}

/// The instants an occurrence's weather is read over: a timed one from the hour it starts in to its
/// end, an all-day one over its days' daytime.
#[derive(Clone, Debug, PartialEq)]
pub struct WeatherSpan {
    from: Timestamp,
    to: Timestamp,
    /// The home zone, for an all-day occurrence's daytime.
    daytime_in: Option<TimeZone>,
}

impl WeatherSpan {
    /// The span of `occurrence` on the home zone's clock, or `None` when it is over by `now` or
    /// starts beyond the forecast's reach.
    #[must_use]
    pub fn of(occurrence: &Occurrence, home: &TimeZone, now: Timestamp) -> Option<Self> {
        let all_day = matches!(occurrence.when, When::AllDay { .. });
        Self::new(occurrence.start, occurrence.end, all_day, home, now)
    }

    /// The span of an occurrence from `start` to `end` on the home zone's clock, as [`Self::of`].
    #[must_use]
    pub fn new(
        start: DateTime,
        end: DateTime,
        all_day: bool,
        home: &TimeZone,
        now: Timestamp,
    ) -> Option<Self> {
        let from = home.to_ambiguous_timestamp(start).compatible().ok()?;
        let to = home.to_ambiguous_timestamp(end).compatible().ok()?;
        let reach = now
            .checked_add(SignedDuration::from_hours(24 * FORECAST_DAYS))
            .ok()?;
        if to <= now || from > reach {
            return None;
        }
        Some(Self {
            from: if all_day {
                from
            } else {
                from.round(
                    TimestampRound::new()
                        .smallest(Unit::Hour)
                        .mode(RoundMode::Floor),
                )
                .ok()?
            },
            to,
            daytime_in: all_day.then(|| home.clone()),
        })
    }

    fn covers(&self, at: Timestamp) -> bool {
        match &self.daytime_in {
            None => self.from <= at && at <= self.to,
            Some(home) => {
                let hour = home.to_datetime(at).hour();
                self.from <= at && at < self.to && (DAYTIME.0..=DAYTIME.1).contains(&hour)
            }
        }
    }
}

/// The weather over the `hours` within `span`, precipitation as `shown`; `None` when the forecast
/// has no hour there.
#[must_use]
pub fn weather(hours: &[Hour], span: &WeatherSpan, shown: PrecipitationShown) -> Option<Weather> {
    let covered: Vec<&Hour> = hours.iter().filter(|hour| span.covers(hour.at)).collect();
    if covered.is_empty() {
        return None;
    }
    let sky = covered
        .iter()
        .filter_map(|hour| hour.sky)
        .reduce(|worst, sky| {
            if sky.severity() > worst.severity() {
                sky
            } else {
                worst
            }
        });
    let temperature = degrees(covered.iter().map(|hour| hour.temperature));
    let feels_like = degrees(covered.iter().map(|hour| feels_like(hour)));
    let precipitation = match shown {
        PrecipitationShown::Chance => covered
            .iter()
            .filter_map(|hour| hour.precipitation_chance)
            .reduce(f64::max)
            .map(|percent| Precipitation::Chance {
                percent: whole_non_negative(percent.min(100.0)),
            }),
        PrecipitationShown::Amount => covered
            .iter()
            .filter_map(|hour| hour.precipitation)
            .reduce(|total, mm| total + mm)
            .map(|mm| Precipitation::Amount {
                tenths_of_mm: whole_non_negative(mm * 10.0),
            }),
    };
    Some(Weather {
        sky,
        temperature,
        feels_like,
        precipitation,
    })
}

/// How warm an hour feels: the wind chill in cold wind (at most 10 °C, wind over 4.8 km/h), the heat
/// index in humid heat (from 27 °C, the humidity read from the dew point), else the air temperature.
/// Both are the formulas the US and Canadian weather services publish.
#[must_use]
pub fn feels_like(hour: &Hour) -> f64 {
    let t = hour.temperature;
    match (hour.wind_speed, hour.dew_point) {
        (Some(wind), _) if t <= 10.0 && wind > 4.8 => {
            let v = wind.powf(0.16);
            13.12 + 0.6215 * t - 11.37 * v + 0.3965 * t * v
        }
        (_, Some(dew_point)) if t >= 27.0 => heat_index(t, relative_humidity(t, dew_point)),
        _ => t,
    }
}

/// Relative humidity in percent from the air temperature and the dew point (Magnus' formula).
fn relative_humidity(temperature: f64, dew_point: f64) -> f64 {
    let saturation = |celsius: f64| (17.625 * celsius / (243.04 + celsius)).exp();
    (100.0 * saturation(dew_point) / saturation(temperature)).min(100.0)
}

/// The heat index in °C (Rothfusz' regression, which works in °F).
fn heat_index(celsius: f64, humidity: f64) -> f64 {
    let f = celsius * 9.0 / 5.0 + 32.0;
    let r = humidity;
    let index = -42.379 + 2.049_015_23 * f + 10.143_331_27 * r
        - 0.224_755_41 * f * r
        - 0.006_837_83 * f * f
        - 0.054_817_17 * r * r
        + 0.001_228_74 * f * f * r
        + 0.000_852_82 * f * r * r
        - 0.000_001_99 * f * f * r * r;
    // Below 80 °F the regression does not hold; there the air temperature stands.
    if index < 80.0 {
        celsius
    } else {
        (index - 32.0) * 5.0 / 9.0
    }
}

fn degrees(values: impl Iterator<Item = f64>) -> Degrees {
    let (low, high, sum, count) = values.fold(
        (f64::INFINITY, f64::NEG_INFINITY, 0.0, 0.0),
        |(low, high, sum, count), value| {
            (low.min(value), high.max(value), sum + value, count + 1.0)
        },
    );
    Degrees {
        low: whole(low),
        high: whole(high),
        average: floored(sum / count),
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "temperatures are far within i32; rounded first"
)]
fn whole(value: f64) -> i32 {
    value.round() as i32
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "temperatures are far within i32; rounded down first"
)]
fn floored(value: f64) -> i32 {
    value.floor() as i32
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to zero and rounded first; percentages and rainfall are far within u32"
)]
fn whole_non_negative(value: f64) -> u32 {
    value.max(0.0).round() as u32
}

#[cfg(test)]
mod tests;
