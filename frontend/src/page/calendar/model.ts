import { Array, Option, Schema } from 'effect'
import { AsyncData } from 'foldkit'
import { defineTaggedUnion } from 'foldkit/schema'

import {
  Clock,
  GridView,
  HiddenTypes,
  MoveStep,
  Occurrence,
  OccurrenceWeather,
  Scope,
  TimeGrid,
  Types,
  WhenInput,
} from '../../backend'
import * as LatestRequest from '../../domain/latestRequest'
import * as Editor from './editor'
import { Deleted } from './series'

// MODEL

export const TypesData = AsyncData.Schema(Types, Schema.String)

export const Adding = defineTaggedUnion({
  Idle: {},
  Saving: {},
  Failed: { reason: Schema.String },
})

/** What is open for editing: one type's name in a field, or its colour and default reminder under
 *  it (`Color`). */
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

/** A type's default reminder on its way to Rust (`None` for no reminder). The picker shows the pick
 *  until a fresh list carries it (`Saved`); only the answer to the latest pick lands. */
export const Reminding = defineTaggedUnion({
  Idle: {},
  Saving: {
    id: Schema.String,
    maybeMinutesBefore: Schema.Option(Schema.Number),
  },
  Saved: {
    id: Schema.String,
    maybeMinutesBefore: Schema.Option(Schema.Number),
  },
  Failed: { id: Schema.String, reason: Schema.String },
})

/** Deleting a type with its events, which the sidebar asks about first: Rust counts the events
 *  (`Counting`), the question names them (`Asking`), then the delete goes out (`Deleting`). */
export const TypeDeleting = defineTaggedUnion({
  Idle: {},
  Counting: { id: Schema.String },
  Asking: { id: Schema.String, events: Schema.Number },
  Deleting: { id: Schema.String },
  Failed: { id: Schema.String, reason: Schema.String },
})

/** A move up or down the list. Moving a row can take focus from the button pressed, so once a
 *  fresh list carries the move (`Moved`), focus goes back to it. */
export const TypeMoving = defineTaggedUnion({
  Idle: {},
  Moved: { id: Schema.String, step: MoveStep },
  Failed: { id: Schema.String, reason: Schema.String },
})

/** What the address shows: a view and a date in it (`/week/2026-11-26`). The month view's address
 *  names only the month (`/month/2026-11`); its date is the day it was opened from, or the 1st. */
export const Place = Schema.Struct({ view: GridView, date: Schema.String })
export type Place = typeof Place.Type

export const ClockData = AsyncData.Schema(Clock, Schema.String)

/** The grid of the place on screen. While a new place loads, the grid before it stays on screen. */
export const GridData = AsyncData.Schema(TimeGrid, Schema.String)

/** Where the day and week grids' scroll stands. `Due`: the time grid opens scrolled to the active
 *  hours when it shows next (at first, from the month). `Kept`: the scroll is the person's. `Away`:
 *  the calendar's page was left; back on it, its days are read again (the active hours may have
 *  changed meanwhile) and the grid opens at the active hours again. */
export const GridScroll = defineTaggedUnion({
  Due: {},
  Kept: {},
  Away: {},
})
export type GridScroll = typeof GridScroll.Type

/** Dev builds only: a key press on its way to the screen, timed from `pressedAt` (`performance.now`)
 *  until the grid of `place` has painted. */
export const NavTiming = Schema.Struct({
  pressedAt: Schema.Number,
  place: Place,
  isCacheHit: Schema.Boolean,
})
export type NavTiming = typeof NavTiming.Type

/** The window's width, as the layout reads it: phone-narrow (below 640 px: the panel is a bottom
 *  sheet, the month lists as many titles as its days have room for), medium (up to 1099 px: the
 *  sidebar fits beside the grid, but not beside the grid and the open panel), or wide. Unmeasured
 *  until the first reading. */
export const Screen = defineTaggedUnion({
  Unmeasured: {},
  Narrow: {},
  Medium: {},
  Wide: {},
})

/** The types sidebar where it does not fit beside the grid: a drawer opened from the top bar, lying
 *  over the page, inert under it. It is open only while the sidebar does not fit
 *  (`isSidebarBeside`); a wider window or a panel closing puts it away. */
export const Drawer = defineTaggedUnion({
  Closed: {},
  Open: {},
})

/** A spot on the time grid where a pointer is: its day column (the nearest, beside the grid) and the
 *  minutes since that day's midnight, unsnapped; above or below the grid they run past 0 or 1440. */
export const GridPoint = Schema.Struct({
  day: Schema.Number,
  minute: Schema.Number,
})
export type GridPoint = typeof GridPoint.Type

/** A pointer's place in the window, in CSS pixels. */
export const ClientPoint = Schema.Struct({ x: Schema.Number, y: Schema.Number })
export type ClientPoint = typeof ClientPoint.Type

/** A mouse or pen drags after a few pixels; a finger taps, scrolls, and holds to drag or open. */
export const PointerKind = Schema.Literals(['mouse', 'touch'])
export type PointerKind = typeof PointerKind.Type

/** An event picked up from the grid: `start` and `end` in minutes from the first shown day's
 *  midnight on the home clock, where it sits now. */
export const Grabbed = Schema.Struct({
  occurrence: Occurrence,
  start: Schema.Number,
  end: Schema.Number,
})
export type Grabbed = typeof Grabbed.Type

/** The part of an event a press took: the block moves it, its bottom edge changes its length. */
export const EventPart = Schema.Literals(['body', 'edge'])
export type EventPart = typeof EventPart.Type

/** What a press landed on: an empty slot in day column `day`, an event, the header of day column
 *  `day` (the week view's, by a finger), or the month's week starting on Monday `week`. */
export const PressTarget = defineTaggedUnion({
  Slot: { day: Schema.Number },
  Event: { grabbed: Grabbed, part: EventPart },
  Header: { day: Schema.Number },
  Month: { week: Schema.String },
})
export type PressTarget = typeof PressTarget.Type

/** A press on the grid, from pointer down to pointer up. `pressedAt` (the pointer-down time stamp)
 *  names the press, so a late answer about an earlier one is dropped; `maybePoint` is where on the
 *  grid it landed, once read. `pointer` is the pointer's last place, for scrolling near an edge. */
export const Gesture = defineTaggedUnion({
  Idle: {},
  /** A mouse or pen down, not moved past the drag threshold yet; or a finger on a lifted event. */
  Pressing: {
    pointerId: Schema.Number,
    kind: PointerKind,
    pressedAt: Schema.Number,
    origin: ClientPoint,
    target: PressTarget,
    maybePoint: Schema.Option(GridPoint),
  },
  /** A finger down, waiting for the long press; moving it lets the grid scroll, or swipes; lifting
   *  it is a tap. */
  Holding: {
    pointerId: Schema.Number,
    pressedAt: Schema.Number,
    origin: ClientPoint,
    target: PressTarget,
    maybePoint: Schema.Option(GridPoint),
  },
  /** A finger moving sideways: on release, far enough, the next or previous day, week or month. */
  Swiping: { pointerId: Schema.Number, origin: ClientPoint },
  /** Dragging over empty slots in day column `day`: a new event from `start` to `end` minutes,
   *  always holding the slot pressed (`anchor`). A finger starts it by a long press in the day view,
   *  held at the default length (`isHeld`) until it first moves past the slop from `origin`. */
  Creating: {
    pointerId: Schema.Number,
    kind: PointerKind,
    day: Schema.Number,
    anchor: Schema.Number,
    start: Schema.Number,
    end: Schema.Number,
    isHeld: Schema.Boolean,
    origin: ClientPoint,
    pointer: ClientPoint,
  },
  /** Dragging an event, or its bottom edge, from `grabPoint`: it would land at `start`–`end`. */
  Dragging: {
    pointerId: Schema.Number,
    kind: PointerKind,
    grabbed: Grabbed,
    part: EventPart,
    grabPoint: GridPoint,
    start: Schema.Number,
    end: Schema.Number,
    /** Where the pointer was when the drag began, and where it is now. */
    origin: ClientPoint,
    pointer: ClientPoint,
  },
  /** Touch: an event lifted by a long press, the finger up. It shows its resize handle and drags at
   *  once; a tap elsewhere puts it down. */
  Lifted: { grabbed: Grabbed },
  /** Touch: a long press on a day in the week view or a week in the month view, held still while
   *  its animation runs; at its end `place` opens. Moving or lifting the finger stops it. */
  Opening: {
    pointerId: Schema.Number,
    pressedAt: Schema.Number,
    origin: ClientPoint,
    place: Place,
  },
})
export type Gesture = typeof Gesture.Type

/** A move or resize let go of, at most one per occurrence: drawn where it was dropped (`start`–`end`,
 *  home clock date-times) while Rust saves it (`when`, as sent, for the occurrences `maybeScope`
 *  names of a series) and until a grid read after the save (`generation`) shows it there. */
export const Dropped = defineTaggedUnion({
  Saving: {
    request: Schema.Number,
    occurrence: Occurrence,
    start: Schema.String,
    end: Schema.String,
    when: WhenInput,
    maybeScope: Schema.Option(Scope),
  },
  Saved: {
    generation: Schema.Number,
    occurrence: Occurrence,
    start: Schema.String,
    end: Schema.String,
  },
})
export type Dropped = typeof Dropped.Type

/** What the last drop left to say, until the next press: where it landed, or why Rust refused it
 *  (the event is back where it was). */
export const DropNote = defineTaggedUnion({
  None: {},
  Landed: {
    occurrence: Occurrence,
    start: Schema.String,
    end: Schema.String,
  },
  Refused: { reason: Schema.String },
})
export type DropNote = typeof DropNote.Type

/** An occurrence of a series moved or deleted on the grid asks which occurrences it is for, offering
 *  the `scopes` Rust takes. A move waits drawn where it was dropped; `elementId` is the block focus
 *  goes back to if the delete is cancelled. */
export const ScopePrompt = defineTaggedUnion({
  None: {},
  Moving: {
    grabbed: Grabbed,
    start: Schema.Number,
    end: Schema.Number,
    scopes: Schema.Array(Scope),
  },
  Deleting: {
    occurrence: Occurrence,
    elementId: Schema.String,
    scopes: Schema.Array(Scope),
  },
})
export type ScopePrompt = typeof ScopePrompt.Type

/** The toast at the foot of the grid: a delete that can be undone for a while (`id` names it, for
 *  its timer). */
export const Toast = defineTaggedUnion({
  None: {},
  Deleted: { id: Schema.Number, deleted: Deleted },
})
export type Toast = typeof Toast.Type

/** An occurrence checked off or unchecked (`completed`), drawn so while Rust saves it and until a
 *  grid read after the save (`generation`) shows it. */
export const CheckOff = defineTaggedUnion({
  Saving: {
    request: Schema.Number,
    occurrence: Occurrence,
    completed: Schema.Boolean,
  },
  Saved: {
    generation: Schema.Number,
    occurrence: Occurrence,
    completed: Schema.Boolean,
  },
})
export type CheckOff = typeof CheckOff.Type

/** Whether `checkOff` is about `occurrence`. */
export const isCheckOffOf =
  (occurrence: Occurrence) =>
  (checkOff: CheckOff): boolean =>
    checkOff.occurrence.eventId === occurrence.eventId &&
    checkOff.occurrence.key === occurrence.key

/** Whether `occurrence` shows checked off: as a check-off on its way or just saved has it, else as
 *  Rust last said. */
export const isShownCompleted = (
  checkOffs: ReadonlyArray<CheckOff>,
  occurrence: Occurrence,
): boolean =>
  Option.match(Array.findLast(checkOffs, isCheckOffOf(occurrence)), {
    onNone: () => occurrence.completed,
    onSome: checkOff => checkOff.completed,
  })

/** What the open draft was laid out for: the time grid on screen (its view and first day, as read
 *  after the `generation`th save) and the draft's time as typed. */
export const DraftAsk = Schema.Struct({
  view: GridView,
  date: Schema.String,
  generation: Schema.Number,
  when: WhenInput,
})
export type DraftAsk = typeof DraftAsk.Type

export const isSameDraftAsk = Schema.toEquivalence(Schema.Option(DraftAsk))

/** The open draft laid out by Rust among the events on screen, never cached with the grids: asked
 *  for again whenever what it was laid out for changes (`maybeAsked`, numbered `request`). The last
 *  answer (`maybeLaid`) stays until the next one lands. */
export const DraftLayout = Schema.Struct({
  maybeAsked: Schema.Option(DraftAsk),
  request: Schema.Number,
  maybeLaid: Schema.Option(TimeGrid),
})
export type DraftLayout = typeof DraftLayout.Type

export const noDraftLayout: DraftLayout = {
  maybeAsked: Option.none(),
  request: LatestRequest.none,
  maybeLaid: Option.none(),
}

/** What the weather on screen was asked for: the place shown, as read after the `generation`th
 *  save. */
export const WeatherAsk = Schema.Struct({
  view: GridView,
  date: Schema.String,
  generation: Schema.Number,
})
export type WeatherAsk = typeof WeatherAsk.Type

export const isSameWeatherAsk = Schema.toEquivalence(WeatherAsk)

export const Model = Schema.Struct({
  types: TypesData.schema,
  newName: Schema.String,
  adding: Adding,
  editing: Editing,
  renaming: Renaming,
  recoloring: Recoloring,
  reminding: Reminding,
  /** The latest default reminder sent, numbered per type id: an answer overtaken by a later pick for
   *  the same type is dropped, one for another type is not. */
  reminderRequests: Schema.Record(Schema.String, Schema.Number),
  typeDeleting: TypeDeleting,
  typeMoving: TypeMoving,
  /** The types this device hides, by id: as last pressed, until Rust's answer to the latest read or
   *  change replaces it. Rust leaves their events out of the grids itself. */
  hiddenTypes: HiddenTypes,
  /** Numbers the hidden types' reads and changes: only the latest answer lands. */
  hiddenRequest: Schema.Number,
  /** Why hiding or showing a type failed, said under it until its eye is pressed again. */
  maybeHideRefusal: Schema.Option(
    Schema.Struct({ id: Schema.String, reason: Schema.String }),
  ),
  /** `None` at `/`, until the page has chosen the view and date to open. Prev, Next, Today and the
   *  view switch set it as they ask for the new address, so a second press steps from there. */
  maybePlace: Schema.Option(Place),
  clock: ClockData.schema,
  /** Numbers the clock's reads; a zone change heard since a read makes its answer stale. */
  clockRequest: Schema.Number,
  screen: Screen,
  grid: GridData.schema,
  gridScroll: GridScroll,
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
  gesture: Gesture,
  draftLayout: DraftLayout,
  drops: Schema.Array(Dropped),
  dropNote: DropNote,
  /** Numbers the saves of drops, so each answer finds its own drop. */
  lastDropRequest: Schema.Number,
  scopePrompt: ScopePrompt,
  toast: Toast,
  /** Numbers the toasts, so a timer started for one leaves a later one alone. */
  lastToastRequest: Schema.Number,
  /** Why a delete, its undo or a check-off failed, said beside a live Undo until the next press. */
  maybeFailure: Schema.Option(Schema.String),
  checkOffs: Schema.Array(CheckOff),
  /** Numbers the saves of check-offs, so each answer finds its own. */
  lastCheckOffRequest: Schema.Number,
  /** Another device changed the calendar while the panel showed `occurrence`, a saved event on the
   *  grid of `place`: that place's next grid says what became of it. */
  maybeElsewhereCheck: Schema.Option(
    Schema.Struct({ place: Place, occurrence: Occurrence }),
  ),
  /** How much of the window's bottom the on-screen keyboard hides while the panel is open: the
   *  WebView keeps the page its full height under the keyboard, so the bottom sheet rises by this. */
  keyboardInset: Schema.Number,
  /** Lines of events a day in the month has room for on a phone-narrow window, as measured; a wide
   *  one keeps three. */
  maybeMonthLines: Schema.Option(Schema.Number),
  /** The weather of the grid's occurrences, as Rust last answered for the grid on screen; it stays
   *  until the next answer replaces it. */
  weather: Schema.Array(OccurrenceWeather),
})
export type Model = typeof Model.Type

/** Whether the types sidebar fits beside the grid: on a wide window, or a medium one while the panel
 *  is closed. Elsewhere it is the drawer. */
export const isSidebarBeside = (model: Model): boolean =>
  Screen.guards.Wide(model.screen) ||
  (Screen.guards.Medium(model.screen) &&
    Editor.Panel.guards.Closed(model.editor.panel))

/** Whether this device hides type `id` from its views. */
export const isTypeHidden = (model: Model, id: string): boolean =>
  model.hiddenTypes.includes(id)

/** What the weather is asked for while a read grid is on screen; `None` while one loads. */
export const weatherAskOf = (model: Model): Option.Option<WeatherAsk> =>
  AsyncData.isSuccess(model.grid)
    ? Option.map(model.maybePlace, place => ({
        view: place.view,
        date: place.date,
        generation: model.generation,
      }))
    : Option.none()

/** The weather of `occurrence`, if Rust gave it some. */
export const weatherOf =
  (weather: Model['weather']) =>
  (occurrence: Occurrence): Option.Option<OccurrenceWeather> =>
    Array.findFirst(
      weather,
      item =>
        item.eventId === occurrence.eventId && item.key === occurrence.key,
    )
