use super::*;

fn place(label: &str) -> Place {
    Place {
        label: label.to_owned(),
        lat_lon: None,
    }
}

fn past(label: &str, uses: u32, last_used: &str) -> PastPlace {
    PastPlace {
        place: place(label),
        uses,
        last_used: last_used.parse().unwrap(),
    }
}

fn labels(suggestions: &[PlaceSuggestion]) -> Vec<(&str, PlaceSource)> {
    suggestions
        .iter()
        .map(|suggestion| (suggestion.place.label.as_str(), suggestion.source))
        .collect()
}

#[test]
fn a_place_is_trimmed_and_blank_is_none() {
    assert_eq!(
        Place::parse("  Café de Jaren ", None),
        Some(place("Café de Jaren"))
    );
    assert_eq!(Place::parse("   ", LatLon::new(1.0, 2.0)), None);
}

#[test]
fn coordinates_out_of_range_are_refused() {
    assert!(LatLon::new(52.37, 4.89).is_some());
    assert!(LatLon::new(90.5, 0.0).is_none());
    assert!(LatLon::new(0.0, -180.5).is_none());
    assert!(LatLon::new(f64::NAN, 0.0).is_none());
    assert!(serde_json::from_str::<LatLon>(r#"{"lat":91,"lon":0}"#).is_err());
}

#[test]
fn a_place_without_coordinates_sends_and_takes_only_its_label() {
    assert_eq!(
        serde_json::to_string(&place("Home")).unwrap(),
        r#"{"label":"Home"}"#
    );
    let decoded: Place = serde_json::from_str(r#"{"label":"Home"}"#).unwrap();
    assert_eq!(decoded, place("Home"));
    let located = Place::parse("Dam", LatLon::new(52.373, 4.893)).unwrap();
    let json = serde_json::to_string(&located).unwrap();
    assert_eq!(
        json,
        r#"{"label":"Dam","latLon":{"lat":52.373,"lon":4.893}}"#
    );
    assert_eq!(serde_json::from_str::<Place>(&json).unwrap(), located);
}

#[test]
fn only_three_characters_or_more_are_searched() {
    assert!(!wants_search(" ab  "));
    assert!(wants_search("abc"));
    assert!(wants_search("Zür"));
}

#[test]
fn past_places_rank_by_uses_then_recency() {
    let past = [
        past("Gym", 2, "2026-11-01T08:00:00Z"),
        past("Garden", 5, "2026-01-01T08:00:00Z"),
        past("Gallery", 2, "2026-11-20T08:00:00Z"),
        past("Office", 9, "2026-11-25T08:00:00Z"),
    ];
    let suggestions = merge_places("g", &past, Vec::new());
    assert_eq!(
        labels(&suggestions),
        [
            ("Garden", PlaceSource::Past),
            ("Gallery", PlaceSource::Past),
            ("Gym", PlaceSource::Past)
        ]
    );
}

#[test]
fn matching_ignores_case_and_accents_and_finds_inner_words() {
    let past = [
        past("Café Zürich", 1, "2026-11-01T08:00:00Z"),
        past("Straße 5", 1, "2026-11-01T08:00:00Z"),
    ];
    assert_eq!(
        labels(&merge_places("CAFE zur", &past, Vec::new())).len(),
        1
    );
    assert_eq!(labels(&merge_places("zurich", &past, Vec::new())).len(), 1);
    assert_eq!(labels(&merge_places("strasse", &past, Vec::new())).len(), 1);
    // "e" followed by a combining acute accent, as some keyboards send it.
    assert_eq!(
        labels(&merge_places("cafe\u{301}", &past, Vec::new())).len(),
        1
    );
    assert_eq!(
        labels(&merge_places("bakery", &past, Vec::new())),
        Vec::<(&str, PlaceSource)>::new()
    );
}

#[test]
fn a_blank_query_suggests_every_past_place() {
    let past = [
        past("Home", 3, "2026-11-01T08:00:00Z"),
        past("Work", 4, "2026-11-01T08:00:00Z"),
    ];
    assert_eq!(
        labels(&merge_places("  ", &past, Vec::new())),
        [("Work", PlaceSource::Past), ("Home", PlaceSource::Past)]
    );
}

#[test]
fn search_results_follow_past_places_without_repeating_a_label() {
    let past = [past("Café de Jaren", 2, "2026-11-01T08:00:00Z")];
    let remote = vec![
        place("cafe de jaren"),
        place("Café de Paris"),
        place("Café de Paris"),
        place("Café de Flore"),
    ];
    assert_eq!(
        labels(&merge_places("café de", &past, remote)),
        [
            ("Café de Jaren", PlaceSource::Past),
            ("Café de Paris", PlaceSource::Search),
            ("Café de Flore", PlaceSource::Search)
        ]
    );
}

#[test]
fn suggestions_are_capped() {
    let past: Vec<_> = (0..6)
        .map(|n| past(&format!("Room {n}"), n, "2026-11-01T08:00:00Z"))
        .collect();
    let remote = (0..6).map(|n| place(&format!("Roma {n}"))).collect();
    let suggestions = merge_places("ro", &past, remote);
    assert_eq!(suggestions.len(), MAX_SUGGESTIONS);
    assert_eq!(suggestions[0].place.label, "Room 5");
    assert_eq!(suggestions[6].place.label, "Roma 0");
}
