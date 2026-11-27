import { Schema } from 'effect'
import { defineTaggedUnion } from 'foldkit/schema'

import { Occurrence, Scope } from '../../../backend'

// MODEL

export const Kind = Schema.Literals(['timed', 'allDay'])
export type Kind = typeof Kind.Type

/** The panel's fields as typed. They go to Rust as they are on save; Rust's refusal is shown. */
export const Fields = Schema.Struct({
  title: Schema.String,
  maybeTypeId: Schema.Option(Schema.String),
  kind: Kind,
  /** `YYYY-MM-DD` as typed; the first day for an all-day event. */
  date: Schema.String,
  /** `HH:MM` on the event's own zone's 24-hour clock, as typed. */
  time: Schema.String,
  /** Minutes, as typed. */
  duration: Schema.String,
  /** Days of an all-day event, as typed. */
  days: Schema.String,
  /** The zone a timed event is set in: the home zone for new ones. */
  zone: Schema.String,
  location: Schema.String,
  description: Schema.String,
  /** "Can be checked off". */
  completable: Schema.Boolean,
})
export type Fields = typeof Fields.Type

/** What the panel edits: a draft not saved yet, or a saved event's occurrence with the fields it
 *  opened with. */
export const Target = defineTaggedUnion({
  New: {},
  Existing: { occurrence: Occurrence, original: Fields },
})

/** What a series asks "which occurrences?" about: saving the changes, or deleting. */
export const Action = Schema.Literals(['save', 'delete'])
export type Action = typeof Action.Type

/** A save or delete on its way carries its request number, so only its own answer settles this
 *  panel. An occurrence of a series first asks which occurrences it is for (`Choosing`), offering
 *  the `scopes` Rust takes. */
export const Saving = defineTaggedUnion({
  Idle: {},
  Choosing: { action: Action, scopes: Schema.Array(Scope) },
  Saving: { request: Schema.Number },
  Failed: { reason: Schema.String },
})

export const Panel = defineTaggedUnion({
  Closed: {},
  /** `opener` is the id of the control that opened the panel; focus goes back to it on close. */
  Open: {
    target: Target,
    fields: Fields,
    saving: Saving,
    opener: Schema.String,
  },
})
export type Panel = typeof Panel.Type
export type Open = typeof Panel.Open.Type

export const Model = Schema.Struct({
  panel: Panel,
  /** Numbers the saves, across panels: an answer that arrives after its panel closed still reloads
   *  the grid but leaves any panel opened since alone. */
  lastSaveRequest: Schema.Number,
})
export type Model = typeof Model.Type
