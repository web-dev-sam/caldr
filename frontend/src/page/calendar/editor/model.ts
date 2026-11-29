import { Schema } from 'effect'
import { AsyncData } from 'foldkit'
import { defineTaggedUnion } from 'foldkit/schema'

import * as TimePicker from '@/components/timePicker'

import { LatLon, Occurrence, PlaceSuggestions, Scope } from '../../../backend'
import { ReminderFields } from './reminder'
import { RepeatFields } from './repeat'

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
  /** Where `location` is, when it was picked from the suggestions; typing in the field drops it. */
  maybeLatLon: Schema.Option(LatLon),
  description: Schema.String,
  /** "Can be checked off". */
  completable: Schema.Boolean,
  repeat: RepeatFields,
  reminder: ReminderFields,
  /** The date a saved series starts on, `YYYY-MM-DD`: its repeat counts from there (the 2nd Tuesday,
   *  day 1 of a pattern), not from the occurrence open in the panel. `None` for a draft or a one-off,
   *  whose repeat counts from the date as typed. */
  maybeSeriesStart: Schema.Option(Schema.String),
})
export type Fields = typeof Fields.Type

/** What the panel edits: a draft not saved yet, or a saved event's occurrence; with the fields it
 *  opened with. */
export const Target = defineTaggedUnion({
  New: { original: Fields },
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

/** The repeat editor's preview: the next starts Rust gives, or its refusal (of a start or end date it
 *  cannot read, too). `Idle` without a repeat; while a changed repeat is asked about, the dates shown
 *  so far stay (`Refreshing`). */
export const PreviewData = AsyncData.Schema(
  Schema.Array(Schema.String),
  Schema.String,
)
export type PreviewData = typeof PreviewData.schema.Type

/** The location field's suggestions as Rust answered them for the text typed: past places first.
 *  `maybeHighlighted` is the one the arrow keys are on; `maybeNote` says quietly that search is
 *  offline (only past places answered) or why nothing could be asked. */
export const PlaceList = defineTaggedUnion({
  Hidden: {},
  Shown: {
    suggestions: PlaceSuggestions.fields.suggestions,
    maybeHighlighted: Schema.Option(Schema.Number),
    maybeNote: Schema.Option(Schema.String),
  },
})
export type PlaceList = typeof PlaceList.Type

/** What the system would not open, the place in maps or a link from the description, and why. */
export const OpenRefusal = Schema.Struct({
  of: Schema.Literals(['place', 'link']),
  reason: Schema.String,
})
export type OpenRefusal = typeof OpenRefusal.Type

/** What another device did to the saved event open in the panel while it was open: nothing seen,
 *  changed it (the fields not edited here follow), or deleted it (the event, or this occurrence). */
export const Elsewhere = Schema.Literals(['unchanged', 'changed', 'deleted'])
export type Elsewhere = typeof Elsewhere.Type

export const Panel = defineTaggedUnion({
  Closed: {},
  /** `opener` is the id of the control that opened the panel; focus goes back to it on close. */
  Open: {
    target: Target,
    fields: Fields,
    saving: Saving,
    preview: PreviewData.schema,
    places: PlaceList,
    maybeOpenRefusal: Schema.Option(OpenRefusal),
    elsewhere: Elsewhere,
    opener: Schema.String,
    /** The flick columns of a time or minutes field, on a touch screen. */
    timePicker: TimePicker.Model,
  },
})
export type Panel = typeof Panel.Type
export type Open = typeof Panel.Open.Type

export const Model = Schema.Struct({
  panel: Panel,
  /** Numbers the saves, across panels: an answer that arrives after its panel closed still reloads
   *  the grid but leaves any panel opened since alone. */
  lastSaveRequest: Schema.Number,
  /** Numbers the preview requests, so an answer for fields changed since is dropped. */
  lastPreviewRequest: Schema.Number,
  /** Numbers the place searches, so an answer for text typed over since is dropped. */
  lastPlaceRequest: Schema.Number,
})
export type Model = typeof Model.Type
