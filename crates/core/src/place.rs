//! Places: the text an event's location shows and, when location search found it, where it is. Also the
//! rule that merges the places already used with a search's answers.

use std::cmp::Reverse;
use std::collections::BTreeSet;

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

/// Where "Open in maps" shows a place: the platform's own maps, or Google Maps on every platform.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum MapsChoice {
    #[default]
    System,
    Google,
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
    let mut shown = BTreeSet::new();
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
mod tests;
