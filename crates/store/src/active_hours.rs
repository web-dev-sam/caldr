//! The person's active hours: one string at the document's root, `HH:MM-HH:MM`, a key of its own, so
//! it syncs like any field (the latest edit wins) and a build that does not know it leaves it alone.
//! The pair is one value, so two devices that each change one end never merge into a pair neither
//! chose.

use automerge::ROOT;
use caldr_core::ActiveHours;

use crate::events::read_string;
use crate::{Store, StoreError};

/// The root key holding the active hours.
const ACTIVE_HOURS: &str = "active_hours";

impl Store {
    /// The active hours; the default (08:00 to 21:00) until set, and while the key holds what this
    /// build cannot read (a shape a newer build wrote, which stays until the next change).
    pub fn active_hours(&self) -> Result<ActiveHours, StoreError> {
        Ok(read_string(&self.doc, self.latest(), &ROOT, ACTIVE_HOURS)?
            .and_then(|text| text.parse().ok())
            .unwrap_or_default())
    }

    /// Stores `hours` in place of the active hours before, and saves when they changed.
    pub fn set_active_hours(&mut self, hours: ActiveHours) -> Result<(), StoreError> {
        self.put_root(ACTIVE_HOURS, &hours.to_string())
    }
}

#[cfg(test)]
mod tests;
