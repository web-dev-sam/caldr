//! Location search through Photon (OpenStreetMap data), merged with the places events already use, and
//! opening a place in the system's maps. Only the running app talks to Photon: tests use a fake
//! [`PlaceSearch`].

use std::sync::Arc;
use std::time::Duration;

use caldr_core::{LatLon, PastPlace, Place, PlaceSuggestion, merge_places, wants_search};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::{Deserialize, Serialize};

const PHOTON: &str = "https://photon.komoot.io/api/";
/// How many results Photon is asked for.
const RESULTS: usize = 6;
/// A search slower than this is given up, and the past places answer alone.
const TIMEOUT: Duration = Duration::from_secs(3);
/// The languages Photon names places in; for any other it uses each place's local name.
const LANGUAGES: [&str; 4] = ["en", "de", "fr", "it"];
/// Everything but RFC 3986's unreserved characters is percent-encoded.
const ENCODED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// The location field's suggestions. `offline` when search could not be reached, so only past places
/// answered.
#[derive(Debug, PartialEq, Eq, Serialize, specta::Type)]
pub(crate) struct PlaceSuggestions {
    suggestions: Vec<PlaceSuggestion>,
    offline: bool,
}

/// What location search is asked: the text, the language to name places in, and a place to prefer
/// results near.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SearchQuery<'a> {
    pub(crate) text: &'a str,
    pub(crate) lang: Option<&'static str>,
    pub(crate) near: Option<LatLon>,
}

/// A place search service. The error is a message for the log: any failure reads as "offline".
pub(crate) trait PlaceSearch {
    fn search(
        &self,
        query: &SearchQuery<'_>,
    ) -> impl Future<Output = Result<Vec<Place>, String>> + Send;
}

/// The suggestions for `query`: past places alone for a short query, without a request; otherwise
/// past places and search results merged, or past places and `offline` when search fails.
pub(crate) async fn suggest(
    search: &impl PlaceSearch,
    query: &str,
    lang: Option<&'static str>,
    past: &[PastPlace],
) -> PlaceSuggestions {
    let only_past = |offline| PlaceSuggestions {
        suggestions: merge_places(query, past, Vec::new()),
        offline,
    };
    if !wants_search(query) {
        return only_past(false);
    }
    let request = SearchQuery {
        text: query.trim(),
        lang,
        near: most_used_located(past),
    };
    match search.search(&request).await {
        Ok(found) => PlaceSuggestions {
            suggestions: merge_places(query, past, found),
            offline: false,
        },
        Err(error) => {
            eprintln!("caldr place search: {error}");
            only_past(true)
        }
    }
}

/// Where the most used past place with coordinates is: results near it rank higher.
fn most_used_located(past: &[PastPlace]) -> Option<LatLon> {
    past.iter()
        .filter_map(|past| Some((past.uses, past.last_used, past.place.lat_lon?)))
        .max_by_key(|(uses, last_used, _)| (*uses, *last_used))
        .map(|(_, _, lat_lon)| lat_lon)
}

/// The language Photon should name places in for a system locale such as `de-CH` or `fr_FR.UTF-8`;
/// `None` for one it does not offer.
pub(crate) fn photon_language(locale: &str) -> Option<&'static str> {
    let primary = locale
        .split(['-', '_', '.'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    LANGUAGES.into_iter().find(|lang| *lang == primary)
}

/// The system's language for Photon, read when asked so a change in the settings applies at once.
pub(crate) fn system_language() -> Option<&'static str> {
    sys_locale::get_locale().and_then(|locale| photon_language(&locale))
}

pub(crate) fn photon_url(query: &SearchQuery<'_>) -> String {
    let lang = query
        .lang
        .map_or_else(String::new, |lang| format!("&lang={lang}"));
    let near = query.near.map_or_else(String::new, |near| {
        format!("&lat={}&lon={}", near.lat(), near.lon())
    });
    format!(
        "{PHOTON}?q={}&limit={RESULTS}{lang}{near}",
        utf8_percent_encode(query.text, ENCODED)
    )
}

/// What Photon answers, the parts a place needs.
#[derive(Deserialize)]
struct Answer {
    features: Vec<Feature>,
}

#[derive(Deserialize)]
struct Feature {
    geometry: Option<Geometry>,
    #[serde(default)]
    properties: Properties,
}

/// A point's `[lon, lat]`.
#[derive(Deserialize)]
struct Geometry {
    coordinates: Vec<f64>,
}

#[derive(Default, Deserialize)]
struct Properties {
    name: Option<String>,
    street: Option<String>,
    housenumber: Option<String>,
    city: Option<String>,
    country: Option<String>,
}

/// The places in a Photon answer, in its order; a feature whose label would be blank is skipped.
pub(crate) fn parse_photon(body: &str) -> Result<Vec<Place>, String> {
    let answer: Answer =
        serde_json::from_str(body).map_err(|error| format!("unexpected answer: {error}"))?;
    Ok(answer
        .features
        .into_iter()
        .filter_map(|feature| {
            let lat_lon = feature
                .geometry
                .and_then(|geometry| match geometry.coordinates[..] {
                    [lon, lat] => LatLon::new(lat, lon),
                    _ => None,
                });
            Place::parse(&photon_label(&feature.properties), lat_lon)
        })
        .collect())
}

/// "Name, Street 12, City, Country", leaving out what is missing and what repeats an earlier part
/// (a city's name is its city).
fn photon_label(properties: &Properties) -> String {
    let street = properties.street.as_deref().map(|street| {
        match properties.housenumber.as_deref().map(str::trim) {
            Some(number) if !number.is_empty() => format!("{} {number}", street.trim()),
            _ => street.trim().to_owned(),
        }
    });
    let mut parts: Vec<&str> = Vec::new();
    let candidates = [
        properties.name.as_deref(),
        street.as_deref(),
        properties.city.as_deref(),
        properties.country.as_deref(),
    ];
    for part in candidates.into_iter().flatten().map(str::trim) {
        let repeats = parts
            .iter()
            .any(|seen| seen.to_lowercase() == part.to_lowercase());
        if !part.is_empty() && !repeats {
            parts.push(part);
        }
    }
    parts.join(", ")
}

/// Photon over HTTPS: rustls with the bundled Mozilla roots, the same on every platform.
pub(crate) struct Photon {
    client: reqwest::Client,
}

impl Photon {
    pub(crate) fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let roots =
            rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let tls = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
        let client = reqwest::Client::builder()
            .tls_backend_preconfigured(tls)
            .timeout(TIMEOUT)
            .user_agent(concat!("caldr/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self { client })
    }
}

impl PlaceSearch for Photon {
    async fn search(&self, query: &SearchQuery<'_>) -> Result<Vec<Place>, String> {
        let body = self
            .client
            .get(photon_url(query))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| error.to_string())?
            .text()
            .await
            .map_err(|error| error.to_string())?;
        parse_photon(&body)
    }
}

/// The maps app a platform opens a place in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Maps {
    /// Android: a `geo:` link, which the phone's maps app answers.
    Geo,
    /// macOS and iOS: Apple Maps.
    Apple,
    /// Elsewhere: OpenStreetMap in the browser.
    OpenStreetMap,
}

impl Maps {
    pub(crate) const SYSTEM: Self = if cfg!(target_os = "android") {
        Self::Geo
    } else if cfg!(any(target_os = "macos", target_os = "ios")) {
        Self::Apple
    } else {
        Self::OpenStreetMap
    };

    /// The link that shows `place`: a pin when its coordinates are known, else a search for its label.
    pub(crate) fn url(self, place: &Place) -> String {
        let label = utf8_percent_encode(&place.label, ENCODED);
        let at = place.lat_lon.map(|at| (at.lat(), at.lon()));
        match (self, at) {
            (Self::Geo, Some((lat, lon))) => format!("geo:{lat},{lon}?q={lat},{lon}({label})"),
            (Self::Geo, None) => format!("geo:0,0?q={label}"),
            (Self::Apple, Some((lat, lon))) => {
                format!("https://maps.apple.com/?q={label}&ll={lat},{lon}")
            }
            (Self::Apple, None) => format!("https://maps.apple.com/?q={label}"),
            (Self::OpenStreetMap, Some((lat, lon))) => {
                format!("https://www.openstreetmap.org/?mlat={lat}&mlon={lon}#map=17/{lat}/{lon}")
            }
            (Self::OpenStreetMap, None) => {
                format!("https://www.openstreetmap.org/search?query={label}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::future::ready;
    use std::sync::Mutex;

    use caldr_core::PlaceSource;
    use jiff::Timestamp;

    use super::*;

    /// What a search was asked: the text, the language and the place to prefer results near.
    type Asked = (String, Option<&'static str>, Option<LatLon>);

    /// Answers every search the same way and remembers what it was asked.
    struct FakeSearch {
        answer: Result<Vec<Place>, String>,
        asked: Mutex<Vec<Asked>>,
    }

    impl FakeSearch {
        fn answering(answer: Result<Vec<Place>, String>) -> Self {
            Self {
                answer,
                asked: Mutex::new(Vec::new()),
            }
        }
    }

    impl PlaceSearch for FakeSearch {
        fn search(
            &self,
            query: &SearchQuery<'_>,
        ) -> impl Future<Output = Result<Vec<Place>, String>> + Send {
            self.asked
                .lock()
                .unwrap()
                .push((query.text.to_owned(), query.lang, query.near));
            ready(self.answer.clone())
        }
    }

    fn place(label: &str, lat_lon: Option<LatLon>) -> Place {
        Place::parse(label, lat_lon).unwrap()
    }

    fn past(label: &str, uses: u32, lat_lon: Option<LatLon>) -> PastPlace {
        PastPlace {
            place: place(label, lat_lon),
            uses,
            last_used: Timestamp::UNIX_EPOCH,
        }
    }

    fn sources(answer: &PlaceSuggestions) -> Vec<(&str, PlaceSource)> {
        answer
            .suggestions
            .iter()
            .map(|suggestion| (suggestion.place.label.as_str(), suggestion.source))
            .collect()
    }

    fn run<T>(future: impl Future<Output = T>) -> T {
        tauri::async_runtime::block_on(future)
    }

    #[test]
    fn a_short_query_answers_from_past_places_without_searching() {
        let search = FakeSearch::answering(Ok(vec![place("Damrak", None)]));
        let past = [past("Dam", 2, None), past("Office", 5, None)];
        let answer = run(suggest(&search, "da", Some("en"), &past));
        assert_eq!(sources(&answer), [("Dam", PlaceSource::Past)]);
        assert!(!answer.offline);
        assert!(search.asked.lock().unwrap().is_empty());
    }

    #[test]
    fn a_search_is_biased_to_the_most_used_located_place_and_merged() {
        let office = LatLon::new(52.37, 4.89);
        let search = FakeSearch::answering(Ok(vec![
            place("Damrak, Amsterdam", None),
            place("Dam", None),
        ]));
        let past = [
            past("Dam", 9, None),
            past("Office", 5, office),
            past("Gym", 1, LatLon::new(1.0, 1.0)),
        ];
        let answer = run(suggest(&search, " Dam ", Some("de"), &past));
        assert_eq!(
            sources(&answer),
            [
                ("Dam", PlaceSource::Past),
                ("Damrak, Amsterdam", PlaceSource::Search)
            ]
        );
        assert!(!answer.offline);
        assert_eq!(
            *search.asked.lock().unwrap(),
            [("Dam".to_owned(), Some("de"), office)]
        );
    }

    #[test]
    fn a_failed_search_answers_from_past_places_and_says_offline() {
        let search = FakeSearch::answering(Err("timed out".to_owned()));
        let past = [past("Dam", 2, None)];
        let answer = run(suggest(&search, "dam", None, &past));
        assert_eq!(sources(&answer), [("Dam", PlaceSource::Past)]);
        assert!(answer.offline);
    }

    #[test]
    fn the_photon_url_carries_the_encoded_query_language_and_bias() {
        let query = SearchQuery {
            text: "Café & Bar",
            lang: None,
            near: None,
        };
        assert_eq!(
            photon_url(&query),
            "https://photon.komoot.io/api/?q=Caf%C3%A9%20%26%20Bar&limit=6"
        );
        let query = SearchQuery {
            text: "dam",
            lang: Some("fr"),
            near: LatLon::new(52.37, 4.89),
        };
        assert_eq!(
            photon_url(&query),
            "https://photon.komoot.io/api/?q=dam&limit=6&lang=fr&lat=52.37&lon=4.89"
        );
    }

    #[test]
    fn photon_names_places_in_the_system_language_when_it_offers_it() {
        assert_eq!(photon_language("de-CH"), Some("de"));
        assert_eq!(photon_language("fr_FR.UTF-8"), Some("fr"));
        assert_eq!(photon_language("EN"), Some("en"));
        assert_eq!(photon_language("nl-NL"), None);
        assert_eq!(photon_language(""), None);
    }

    #[test]
    fn photon_features_become_places_with_plain_labels() {
        let body = r#"{"type":"FeatureCollection","features":[
            {"geometry":{"type":"Point","coordinates":[4.8932,52.3731]},
             "properties":{"name":"De Bijenkorf","street":"Dam","housenumber":"1",
                           "city":"Amsterdam","country":"Netherlands","osm_key":"shop"}},
            {"geometry":{"type":"Point","coordinates":[4.9,52.37]},
             "properties":{"name":"Amsterdam","city":"Amsterdam","country":"Netherlands"}},
            {"geometry":{"type":"Point","coordinates":[8.54,47.37]},
             "properties":{"street":"Bahnhofstrasse","housenumber":" ","city":"Zürich"}},
            {"geometry":{"type":"Point","coordinates":[0,0]},"properties":{"country":"  "}},
            {"properties":{"name":"Somewhere"}}
        ]}"#;
        assert_eq!(
            parse_photon(body).unwrap(),
            [
                place(
                    "De Bijenkorf, Dam 1, Amsterdam, Netherlands",
                    LatLon::new(52.3731, 4.8932)
                ),
                place("Amsterdam, Netherlands", LatLon::new(52.37, 4.9)),
                place("Bahnhofstrasse, Zürich", LatLon::new(47.37, 8.54)),
                place("Somewhere", None),
            ]
        );
        assert!(parse_photon("<html>busy</html>").is_err());
    }

    #[test]
    fn each_platform_opens_a_pin_or_a_search() {
        let dam = place("Dam 1, Amsterdam", LatLon::new(52.373, 4.893));
        let typed = place("Café Zürich", None);
        assert_eq!(
            Maps::Geo.url(&dam),
            "geo:52.373,4.893?q=52.373,4.893(Dam%201%2C%20Amsterdam)"
        );
        assert_eq!(Maps::Geo.url(&typed), "geo:0,0?q=Caf%C3%A9%20Z%C3%BCrich");
        assert_eq!(
            Maps::Apple.url(&dam),
            "https://maps.apple.com/?q=Dam%201%2C%20Amsterdam&ll=52.373,4.893"
        );
        assert_eq!(
            Maps::Apple.url(&typed),
            "https://maps.apple.com/?q=Caf%C3%A9%20Z%C3%BCrich"
        );
        assert_eq!(
            Maps::OpenStreetMap.url(&dam),
            "https://www.openstreetmap.org/?mlat=52.373&mlon=4.893#map=17/52.373/4.893"
        );
        assert_eq!(
            Maps::OpenStreetMap.url(&typed),
            "https://www.openstreetmap.org/search?query=Caf%C3%A9%20Z%C3%BCrich"
        );
    }
}
