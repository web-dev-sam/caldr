//! What sync needs of the document: the Automerge sync protocol on it, the id it is shared under,
//! and adopting another device's document when pairing ([`adopt`]).
//!
//! Two devices can only merge documents that grew from one: `events` maps created apart sit under
//! the same root key, and a merge keeps one of them. A document is named by the id of its `events`
//! map ([`Store::document_id`]).
//!
//! What a peer sends is checked after it applies: a merge that replaces a root map, or leaves a
//! type or a shown event unreadable, is undone before anything is saved or passed on. A paired
//! device's key could be stolen; its holder must not be able to stop every device from opening.

mod adopt;

pub(crate) use adopt::copy_entry;

use std::collections::BTreeSet;

use automerge::sync::{Message, State, SyncDoc};
use automerge::{
    AutoCommit, ChangeHash, ObjId, ObjType, Patch, PatchAction, Prop, ROOT, ReadDoc, Value,
};
use caldr_core::EventId;

use crate::events::{EVENTS, build_index, events_map, read_event};
use crate::{Store, StoreError, TYPES};

impl Store {
    /// The document's heads: the latest changes it holds.
    pub fn heads(&mut self) -> Vec<ChangeHash> {
        self.commit();
        self.doc.get_heads()
    }

    /// The id the document is shared under, the id of its `events` map, once it holds both `types`
    /// and `events`; `None` before. Two devices sync only when theirs are equal.
    pub fn document_id(&self) -> Result<Option<String>, StoreError> {
        shared_id(&self.doc)
    }

    /// Readies the document to be adopted by a joining device and returns its id: creates the root
    /// maps it is shared under when missing, so no two devices of one document ever create them
    /// apart, and saves when that changed it.
    pub fn prepare_to_share(&mut self) -> Result<String, StoreError> {
        self.map_at_root(TYPES)?;
        let events = self.map_at_root(EVENTS)?;
        self.save_if_changed()?;
        Ok(events.to_string())
    }

    /// The next sync message for the peer `peer` tracks; `None` when it has everything or an
    /// answer to the last message is still due.
    pub fn sync_message(&mut self, peer: &mut State) -> Option<Message> {
        self.commit();
        self.doc.sync().generate_sync_message(peer)
    }

    /// Applies a peer's sync message; returns whether the document changed. The events the changes
    /// touched are indexed again (only those) and the document is saved, also when the message
    /// applied only in part before failing. A merge whose result fails the checks above is undone
    /// whole and refused.
    pub fn receive_sync_message(
        &mut self,
        peer: &mut State,
        message: Message,
    ) -> Result<bool, StoreError> {
        self.commit();
        let before = self.doc.get_heads();
        let roots = roots(&self.doc)?;
        // Records patches while the message applies, so the diff below names what it touched
        // without scanning the document.
        self.doc.update_diff_cursor();
        let received = self.doc.sync().receive_sync_message(peer, message);
        let changed = self.doc.get_heads() != before;
        let patches = if changed {
            self.doc.diff_incremental()
        } else {
            Vec::new()
        };
        self.doc.reset_diff_cursor();
        if changed {
            self.times.add_since(&mut self.doc, &before);
            if let Err(error) = self.accept_merge(&roots, &patches) {
                self.doc = self.document_at(&before)?;
                self.index = build_index(&self.doc, self.latest(), self.zones.as_ref())?;
                return Err(error);
            }
            self.save()?;
        }
        received?;
        Ok(changed)
    }

    /// The document as it was at `heads`. When that is what the file holds, the file is read again:
    /// at 10 000 events that takes a third of the time rebuilding it from its changes does.
    pub(crate) fn document_at(&mut self, heads: &[ChangeHash]) -> Result<AutoCommit, StoreError> {
        if heads == self.saved_heads.as_slice()
            && let Ok(bytes) = std::fs::read(&self.path)
            && let Ok(mut doc) = AutoCommit::load(&bytes)
            && doc.get_heads() == heads
        {
            return Ok(doc);
        }
        Ok(self.doc.fork_at(heads)?)
    }

    /// Whether the peer `peer` tracks holds exactly the changes this document holds.
    pub fn is_in_sync_with(&mut self, peer: &State) -> bool {
        self.commit();
        let mut ours = self.doc.get_heads();
        ours.sort_unstable();
        peer.their_heads.as_ref().is_some_and(|theirs| {
            let mut theirs = theirs.clone();
            theirs.sort_unstable();
            theirs == ours
        })
    }

    /// Indexes again what `patches` touched, then checks the merged document: the root maps it
    /// had are still the same maps, the types still list, and every event the merge touched that
    /// a week could show still reads.
    fn accept_merge(&mut self, roots: &Roots, patches: &[Patch]) -> Result<(), StoreError> {
        let after = roots_after(&self.doc, roots)?;
        let touched = self.reindex_patched(patches)?;
        self.list_types()?;
        let Some(events) = after.events else {
            return Ok(());
        };
        let check: Vec<EventId> = match touched {
            Some(touched) => touched
                .into_iter()
                .filter(|id| self.index.contains_key(id))
                .collect(),
            None => self.index.keys().copied().collect(),
        };
        for id in check {
            read_event(&self.doc, self.latest(), &events, id)?;
        }
        Ok(())
    }

    /// Indexes again each event `patches` touched, and each holding concurrent values (see
    /// [`crate::events::Indexed::conflicted`]), and returns them; everything, and `None`, when the
    /// `events` map itself was created.
    fn reindex_patched(&mut self, patches: &[Patch]) -> Result<Option<Vec<EventId>>, StoreError> {
        let mut touched = BTreeSet::new();
        for patch in patches {
            match patch.path.as_slice() {
                [] if map_key(&patch.action) == Some(EVENTS) => {
                    self.index = build_index(&self.doc, self.latest(), self.zones.as_ref())?;
                    return Ok(None);
                }
                [(_, Prop::Map(root))] if root == EVENTS => {
                    touched.extend(map_key(&patch.action).map(str::to_owned));
                }
                [(_, Prop::Map(root)), (_, Prop::Map(event)), ..] if root == EVENTS => {
                    touched.insert(event.clone());
                }
                _ => {}
            }
        }
        let Some(events) = events_map(&self.doc)? else {
            return Ok(Some(Vec::new()));
        };
        let mut touched: BTreeSet<EventId> = touched
            .iter()
            .filter_map(|key| EventId::parse(key).ok())
            .collect();
        touched.extend(
            self.index
                .iter()
                .filter(|(_, indexed)| indexed.conflicted)
                .map(|(id, _)| *id),
        );
        let touched: Vec<EventId> = touched.into_iter().collect();
        for id in &touched {
            self.reindex(&events, *id)?;
        }
        Ok(Some(touched))
    }
}

/// The key of a map a patch changed, if it changed one.
fn map_key(action: &PatchAction) -> Option<&str> {
    match action {
        PatchAction::PutMap { key, .. }
        | PatchAction::DeleteMap { key }
        | PatchAction::Conflict {
            prop: Prop::Map(key),
        }
        | PatchAction::Increment {
            prop: Prop::Map(key),
            ..
        } => Some(key),
        _ => None,
    }
}

/// The document's root maps, where it has them.
struct Roots {
    types: Option<ObjId>,
    events: Option<ObjId>,
}

fn roots(doc: &AutoCommit) -> Result<Roots, StoreError> {
    Ok(Roots {
        types: root_map(doc, TYPES)?,
        events: root_map(doc, EVENTS)?,
    })
}

/// The root maps after a merge; refused when a map the document had was replaced (by another
/// document's map, or by a value that is no map).
fn roots_after(doc: &AutoCommit, before: &Roots) -> Result<Roots, StoreError> {
    let refused = |key: &str| StoreError::BadMerge {
        reason: format!("it replaces the calendar's {key}"),
    };
    let after = roots(doc).map_err(|_| refused("root"))?;
    if before.types.is_some() && after.types != before.types {
        return Err(refused(TYPES));
    }
    if before.events.is_some() && after.events != before.events {
        return Err(refused(EVENTS));
    }
    Ok(after)
}

fn shared_id(doc: &AutoCommit) -> Result<Option<String>, StoreError> {
    let has_types = root_map(doc, TYPES)?.is_some();
    Ok(events_map(doc)?
        .filter(|_| has_types)
        .map(|events| events.to_string()))
}

fn root_map(doc: &AutoCommit, key: &'static str) -> Result<Option<ObjId>, StoreError> {
    match doc.get(ROOT, key)? {
        Some((Value::Object(ObjType::Map), map)) => Ok(Some(map)),
        Some(_) => Err(StoreError::NotAMap { key }),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests;
