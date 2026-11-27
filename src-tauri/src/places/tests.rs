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

#[test]
fn google_maps_opens_a_pin_or_a_search_on_every_platform() {
    let dam = place("Dam 1, Amsterdam", LatLon::new(52.373, 4.893));
    let typed = place("Café Zürich", None);
    assert_eq!(
        Maps::Google.url(&dam),
        "https://www.google.com/maps/search/?api=1&query=52.373%2C4.893"
    );
    assert_eq!(
        Maps::Google.url(&typed),
        "https://www.google.com/maps/search/?api=1&query=Caf%C3%A9%20Z%C3%BCrich"
    );
}

#[test]
fn the_maps_choice_picks_the_system_maps_or_google() {
    assert_eq!(Maps::chosen(MapsChoice::System), Maps::SYSTEM);
    assert_eq!(Maps::chosen(MapsChoice::Google), Maps::Google);
    assert_ne!(Maps::SYSTEM, Maps::Google);
}
