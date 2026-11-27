//! Places: the text an event's location shows and, when location search found it, where it is. Also the
//! rule that merges the places already used with a search's answers.

use std::cmp::Reverse;
use std::collections::HashSet;

use jiff::Timestamp;
use serde::{Deserialize, Deserializer, Serialize};

/// The most suggestions a location field shows.
const MAX_SUGGESTIONS: usize = 8;

/// A query shorter than this (in characters, trimmed) is answered from past places only: too short to
/// be worth a request.
const MIN_SEARCH_CHARS: usize = 3;

/// Coordinates in degrees (WGS 84), each within its range; they cross IPC as two numbers.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, specta::Type)]
pub struct LatLon {
    lat: f64,
    lon: f64,
}

/// Comparing two finite numbers is an equivalence, and a `LatLon` holds no NaN: [`LatLon::new`] and
/// decoding both refuse one.
impl Eq for LatLon {}

impl LatLon {
    /// `None` unless `lat` is within ±90 and `lon` within ±180.
    #[must_use]
    pub fn new(lat: f64, lon: f64) -> Option<Self> {
        ((-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon))
            .then_some(Self { lat, lon })
    }

    #[must_use]
    pub fn lat(self) -> f64 {
        self.lat
    }

    #[must_use]
    pub fn lon(self) -> f64 {
        self.lon
    }
}

impl<'de> Deserialize<'de> for LatLon {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Wire {
            lat: f64,
            lon: f64,
        }
        let Wire { lat, lon } = Wire::deserialize(deserializer)?;
        Self::new(lat, lon).ok_or_else(|| serde::de::Error::custom("coordinates out of range"))
    }
}

/// A place: the text it was typed or picked as, and where it is when location search found it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub label: String,
    /// Absent for a place typed by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lat_lon: Option<LatLon>,
}

impl Place {
    /// The place typed into a field: trimmed, and no place at all when blank. `lat_lon` is where search
    /// found it, if it was picked from the suggestions.
    #[must_use]
    pub fn parse(text: &str, lat_lon: Option<LatLon>) -> Option<Self> {
        let label = text.trim();
        (!label.is_empty()).then(|| Self {
            label: label.to_owned(),
            lat_lon,
        })
    }
}

/// A place events already use: how many, and the latest start among them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PastPlace {
    pub place: Place,
    pub uses: u32,
    pub last_used: Timestamp,
}

/// Where a suggestion comes from: the user's own events, or location search.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum PlaceSource {
    Past,
    Search,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, specta::Type)]
pub struct PlaceSuggestion {
    pub place: Place,
    pub source: PlaceSource,
}

/// Whether `query` is long enough to ask location search.
#[must_use]
pub fn wants_search(query: &str) -> bool {
    query.trim().chars().count() >= MIN_SEARCH_CHARS
}

/// The suggestions for `query`: past places whose label contains it (ignoring case and accents), most
/// used first and then most recent, followed by search results whose label no suggestion above already
/// has, at most 8. A blank query suggests the past places alone.
#[must_use]
pub fn merge_places(query: &str, past: &[PastPlace], remote: Vec<Place>) -> Vec<PlaceSuggestion> {
    let query = fold(query.trim());
    let mut matching: Vec<&PastPlace> = past
        .iter()
        .filter(|past| fold(&past.place.label).contains(&query))
        .collect();
    matching.sort_by(|a, b| {
        (Reverse(a.uses), Reverse(a.last_used), &a.place.label).cmp(&(
            Reverse(b.uses),
            Reverse(b.last_used),
            &b.place.label,
        ))
    });
    let mut shown = HashSet::new();
    let past = matching.into_iter().map(|past| PlaceSuggestion {
        place: past.place.clone(),
        source: PlaceSource::Past,
    });
    let remote = remote.into_iter().map(|place| PlaceSuggestion {
        place,
        source: PlaceSource::Search,
    });
    past.chain(remote)
        .filter(|suggestion| shown.insert(fold(&suggestion.place.label)))
        .take(MAX_SUGGESTIONS)
        .collect()
}

/// `text` lower-cased with accents dropped, for matching: "Café Zürich" and "cafe zurich" fold alike.
/// Covers Latin letters (precomposed or followed by combining marks); other scripts are only
/// lower-cased.
fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for letter in text.chars().flat_map(char::to_lowercase) {
        match letter {
            '\u{300}'..='\u{36f}' => {}
            'ß' => folded.push_str("ss"),
            'æ' => folded.push_str("ae"),
            'œ' => folded.push_str("oe"),
            _ => folded.push(base_letter(letter)),
        }
    }
    folded
}

fn base_letter(letter: char) -> char {
    match letter {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ŧ' | 'ț' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    }
}

#[cfg(test)]
mod tests {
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
}
