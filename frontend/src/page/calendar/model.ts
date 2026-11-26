import { Schema } from 'effect'
import { AsyncData } from 'foldkit'
import { defineTaggedUnion } from 'foldkit/schema'

import { Clock, GridView, TimeGrid, Types } from '../../backend'
import * as Editor from './editor'

// MODEL

export const TypesData = AsyncData.Schema(Types, Schema.String)

export const Adding = defineTaggedUnion({
  Idle: {},
  Saving: {},
  Failed: { reason: Schema.String },
})

/** What is open for editing: one type's name in a field, or its colour in the palette. */
export const Editing = defineTaggedUnion({
  Nothing: {},
  Name: { id: Schema.String, original: Schema.String, value: Schema.String },
  Color: { id: Schema.String },
})

/** How a rename was sent: Enter keeps the keyboard on that type, leaving the field does not. */
export const RenameTrigger = defineTaggedUnion({
  Submitted: {},
  Blurred: {},
})

/** A rename on its way to Rust. The field closes as it is sent, so other edits can start meanwhile; the
 *  typed name shows until a fresh list carries it (`Saved`). */
export const Renaming = defineTaggedUnion({
  Idle: {},
  Saving: {
    id: Schema.String,
    original: Schema.String,
    name: Schema.String,
    trigger: RenameTrigger,
  },
  Saved: { id: Schema.String, name: Schema.String },
  Failed: { id: Schema.String, reason: Schema.String },
})

export const Recoloring = defineTaggedUnion({
  Idle: {},
  Failed: { id: Schema.String, reason: Schema.String },
})

/** What the address shows: a view and a date in it (`/week/2026-11-26`). */
export const Place = Schema.Struct({ view: GridView, date: Schema.String })
export type Place = typeof Place.Type

export const ClockData = AsyncData.Schema(Clock, Schema.String)

/** The grid of the place it was asked for. */
export const GridData = AsyncData.Schema(TimeGrid, Schema.String)

/** Whether the window is phone-narrow: `/` opens the day view there and the week view elsewhere. */
export const Screen = defineTaggedUnion({
  Unmeasured: {},
  Narrow: {},
  Wide: {},
})

/** The grid opens scrolled to the morning, once; after that the scroll is the person's. */
export const MorningScroll = defineTaggedUnion({
  Pending: {},
  Done: {},
})

/** The types sidebar on a phone-narrow window: a drawer over the grid, opened from the top bar. A wide
 *  window always shows the sidebar. */
export const Drawer = defineTaggedUnion({
  Closed: {},
  Open: {},
})

export const Model = Schema.Struct({
  types: TypesData.schema,
  newName: Schema.String,
  adding: Adding,
  editing: Editing,
  renaming: Renaming,
  recoloring: Recoloring,
  /** `None` at `/`, until the page has chosen the view and date to open. Prev, Next, Today and the
   *  view switch set it as they ask for the new address, so a second press steps from there. */
  maybePlace: Schema.Option(Place),
  clock: ClockData.schema,
  screen: Screen,
  grid: GridData.schema,
  /** Numbers the grid requests, so only the latest answer is shown. */
  gridRequest: Schema.Number,
  morningScroll: MorningScroll,
  drawer: Drawer,
  editor: Editor.Model,
})
export type Model = typeof Model.Type
