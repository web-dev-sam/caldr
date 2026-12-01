//! Moving a type up or down the list. A move writes the moved type's place alone (see
//! [`places_for_move`]), so moves of other types on other devices merge.

use automerge::transaction::Transactable;
use automerge::{ObjType, ReadDoc, Value};
use caldr_core::{MoveStep, TypeId, places_for_move};

use crate::{PLACE, Store, StoreError};

impl Store {
    /// Moves type `id` one step up or down the list and saves the document. A type already at that
    /// end stays, and nothing is written.
    pub fn move_type(&mut self, id: TypeId, step: MoveStep) -> Result<(), StoreError> {
        let (types, _) = self.type_map(id, &id.to_string())?;
        let listed = self.placed_types()?;
        let index = listed
            .iter()
            .position(|(_, kind)| kind.id == id)
            .ok_or(StoreError::NoSuchType { id })?;
        let places: Vec<_> = listed.iter().map(|(place, _)| *place).collect();
        for (at, place) in places_for_move(&places, index, step) {
            if places[at] == Some(place) {
                continue;
            }
            let key = listed[at].1.id.to_string();
            if let Some((Value::Object(ObjType::Map), kind)) = self.doc.get(&types, key.as_str())? {
                self.doc.put(&kind, PLACE, place.get())?;
            }
        }
        self.save_if_changed()
    }
}

#[cfg(test)]
mod tests;
