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

/** What the address shows: a view and a date in it (`/week/2026-11-26`). The month view's address
 *  names only the month (`/month/2026-11`); its date is the day it was opened from, or the 1st. */
export const Place = Schema.Struct({ view: GridView, date: Schema.String })
export type Place = typeof Place.Type

export const ClockData = AsyncData.Schema(Clock, Schema.String)

/** The grid of the place on screen. While a new place loads, the grid before it stays on screen. */
export const GridData = AsyncData.Schema(TimeGrid, Schema.String)

/** Dev builds only: a key press on its way to the screen, timed from `pressedAt` (`performance.now`)
 *  until the grid of `place` has painted. */
export const NavTiming = Schema.Struct({
  pressedAt: Schema.Number,
  place: Place,
  isCacheHit: Schema.Boolean,
})
export type NavTiming = typeof NavTiming.Type

/** Whether the window is phone-narrow: `/` opens the day view there and the week view elsewhere. */
export const Screen = defineTaggedUnion({
  Unmeasured: {},
  Narrow: {},
  Wide: {},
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
  /** Grids already read: the place on screen and the ones on either side of it, so the arrows show
   *  the next one at once. Newest last, a few kept. */
  cache: Schema.Array(TimeGrid),
  /** Places asked for and not answered yet, so none is asked for twice. */
  pendingGrids: Schema.Array(Place),
  /** Counts saves: an answer asked for before the latest save is dropped, since it may be stale. */
  generation: Schema.Number,
  maybeNavTiming: Schema.Option(NavTiming),
  drawer: Drawer,
  editor: Editor.Model,
})
export type Model = typeof Model.Type
