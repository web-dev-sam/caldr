//! The order types are listed in, which a person sets: the first type a device shows is where its new
//! events go. Each type holds its own place, so moving one writes only that type and merges with moves
//! of other types on other devices.

use std::cmp::Ordering;

use serde::Deserialize;

use crate::event_type::Type;

/// Where a type sits in the list, lowest first: any finite number. A move writes one between its new
/// neighbours' places.
#[derive(Clone, Copy, Debug)]
pub struct ListPlace(f64);

impl ListPlace {
    /// `None` for a number that is no place (infinite or not a number).
    #[must_use]
    pub fn new(value: f64) -> Option<Self> {
        value.is_finite().then_some(Self(value))
    }

    #[must_use]
    pub fn get(self) -> f64 {
        self.0
    }

    /// The place after every one of `places`: where a new type goes.
    #[must_use]
    pub fn after(places: impl IntoIterator<Item = Self>) -> Self {
        Self(places.into_iter().map(Self::get).fold(0.0, f64::max) + 1.0)
    }
}

impl PartialEq for ListPlace {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for ListPlace {}

impl PartialOrd for ListPlace {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for ListPlace {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// One step up or down the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum MoveStep {
    Up,
    Down,
}

/// The order types are listed in. Types without a place (written before types had one) come first, by
/// name ignoring case, the order they had then; then the others by place. Equal places (two devices
/// moving types into one gap) fall back to the name, then the id, so every device lists them alike.
pub fn sort_for_display(types: &mut [(Option<ListPlace>, Type)]) {
    types.sort_by_cached_key(|(place, kind)| (*place, kind.name.as_str().to_lowercase(), kind.id));
}

/// The places to write for the type at `index` of `places` (in the order listed) to move one `step`.
/// Only its own, halfway between its new neighbours; every type's, 1, 2, 3… in the new order, when
/// one has no place yet or no number is left between the two. Nothing when it is at that end
/// already.
#[must_use]
pub fn places_for_move(
    places: &[Option<ListPlace>],
    index: usize,
    step: MoveStep,
) -> Vec<(usize, ListPlace)> {
    let target = match step {
        MoveStep::Up => index.checked_sub(1),
        MoveStep::Down => Some(index + 1).filter(|after| *after < places.len()),
    };
    let Some(target) = target.filter(|_| index < places.len()) else {
        return Vec::new();
    };
    let mut order: Vec<usize> = (0..places.len()).collect();
    order.swap(index, target);
    let numbers: Option<Vec<f64>> = places
        .iter()
        .map(|place| place.map(ListPlace::get))
        .collect();
    if let Some(numbers) = numbers {
        let below = target.checked_sub(1).map(|at| numbers[order[at]]);
        let above = order.get(target + 1).map(|&at| numbers[at]);
        let between = match (below, above) {
            (Some(below), Some(above)) => Some(below + (above - below) / 2.0),
            (Some(below), None) => Some(below + 1.0),
            (None, Some(above)) => Some(above - 1.0),
            (None, None) => None,
        };
        if let Some(place) = between.and_then(ListPlace::new).filter(|place| {
            below.is_none_or(|below| below < place.0) && above.is_none_or(|above| place.0 < above)
        }) {
            return vec![(index, place)];
        }
    }
    order
        .into_iter()
        .zip(1_u32..)
        .map(|(at, rank)| (at, ListPlace(f64::from(rank))))
        .collect()
}

#[cfg(test)]
mod tests;
