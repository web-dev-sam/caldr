import { Schema } from 'effect'
import { Command } from 'foldkit'
import { defineMessageUnion } from 'foldkit/message'

import {
  Clock,
  Color,
  FoundOccurrence,
  GridView,
  HiddenTypes,
  MoveStep,
  Occurrence,
  OccurrenceWeather,
  Scope,
  TimeGrid,
  Types,
} from '../../backend'
import * as Editor from './editor'
import {
  EventPart,
  GridPoint,
  Place,
  PointerKind,
  Screen,
  WeatherAsk,
} from './model'
import { Deleted, Undo } from './series'

// MESSAGE

/** What the keyboard can ask for: ←/K and →/J step, T is today, D, W and M switch the view, N is a new
 *  event. */
export const Shortcut = Schema.Literals([
  'previous',
  'next',
  'today',
  'day',
  'week',
  'month',
  'newEvent',
])
export type Shortcut = typeof Shortcut.Type

/** A pointer pressed on the grid: which one, when (its time stamp names the press) and where. */
export const Press = Schema.Struct({
  pointerId: Schema.Number,
  kind: PointerKind,
  pressedAt: Schema.Number,
  clientX: Schema.Number,
  clientY: Schema.Number,
})
export type Press = typeof Press.Type

export const Message = defineMessageUnion({
  ClickedRetryListTypes: {},
  SettledListTypes: { result: Schema.Result(Types, Schema.String) },
  CompletedCancelListTypes: { outcome: Command.Interruptible.Outcome },

  UpdatedNewName: { value: Schema.String },
  SubmittedNewType: {},
  SucceededAddType: {},
  FailedAddType: { reason: Schema.String },

  ClickedTypeName: { id: Schema.String, name: Schema.String },
  CompletedFocusRenameInput: {},
  UpdatedRename: { value: Schema.String },
  SubmittedRename: {},
  LeftRenameField: {},
  CompletedCheckWindowFocus: { hasFocus: Schema.Boolean },
  ClickedCancelRename: {},
  SucceededRenameType: { id: Schema.String },
  FailedRenameType: { id: Schema.String, reason: Schema.String },

  ClickedTypeColor: { id: Schema.String },
  ClickedSwatch: { id: Schema.String, color: Color },
  CompletedFocusTypeControl: {},
  SucceededRecolorType: {},
  FailedRecolorType: { id: Schema.String, reason: Schema.String },
  /** The default picked: `None` for no reminder, else minutes before the start. */
  SelectedTypeReminder: {
    id: Schema.String,
    maybeMinutesBefore: Schema.Option(Schema.Number),
  },
  SucceededSetTypeReminder: { id: Schema.String, request: Schema.Number },
  FailedSetTypeReminder: {
    id: Schema.String,
    request: Schema.Number,
    reason: Schema.String,
  },
  /** "Delete type…" under the type's colours: Rust counts what the delete would take along. */
  ClickedDeleteType: { id: Schema.String },
  SucceededCountTypeEvents: { id: Schema.String, events: Schema.Number },
  FailedCountTypeEvents: { id: Schema.String, reason: Schema.String },
  ClickedCancelDeleteType: {},
  ClickedConfirmDeleteType: {},
  SucceededDeleteType: { id: Schema.String, name: Schema.String },
  FailedDeleteType: { id: Schema.String, reason: Schema.String },
  /** "Move up" or "Move down" under the type's colours: one step along the list. */
  ClickedMoveType: { id: Schema.String, step: MoveStep },
  SucceededMoveType: { id: Schema.String, step: MoveStep },
  FailedMoveType: { id: Schema.String, reason: Schema.String },
  /** The eye beside a type: hides it from this device's views, or shows it again. */
  ClickedTypeVisibility: { id: Schema.String },
  /** `request` numbers the hidden types' reads and changes (`Model.hiddenRequest`). */
  SucceededSetTypeHidden: { request: Schema.Number, hidden: HiddenTypes },
  FailedSetTypeHidden: {
    id: Schema.String,
    request: Schema.Number,
    reason: Schema.String,
  },
  SettledLoadHiddenTypes: {
    request: Schema.Number,
    result: Schema.Result(HiddenTypes, Schema.String),
  },

  /** Escape anywhere in the sidebar: puts away the rename field or the palette, else the drawer. */
  PressedSidebarEscape: {},
  ClickedOpenDrawer: {},
  ClickedCloseDrawer: {},
  ClickedDrawerBackdrop: {},
  CompletedFocusDrawerControl: {},
  /** Android's Back, heard while the drawer, the panel or the grid's "which occurrences?" question is
   *  open: puts away what is on top. */
  PressedBack: {},

  /** `request`: the read's number (see `Model.clockRequest`). */
  SettledLoadClock: {
    request: Schema.Number,
    result: Schema.Result(Clock, Schema.String),
  },
  CompletedWaitForNextMinute: {},
  /** Android: the phone's zone changed while caldr runs; `clock` is on the new zone. */
  ChangedZone: { clock: Clock },
  /** The window's width (narrow, medium or wide), as the calendar starts listening and whenever a
   *  resize crosses a line. */
  ChangedScreen: { screen: Screen },
  /** `generation`: the save count when it was asked for (see `Model.generation`). */
  SettledLoadGrid: {
    place: Place,
    generation: Schema.Number,
    result: Schema.Result(TimeGrid, Schema.String),
  },
  ClickedRetryLoadGrid: {},
  CompletedScrollToActiveHours: {},
  /** Rust's layout of the open draft among the events on screen, for the request numbered
   *  `request`. */
  SettledLayOutDraft: {
    request: Schema.Number,
    result: Schema.Result(TimeGrid, Schema.String),
  },
  /** Rust's weather for the grid on screen, as `asked` (asked again every half hour). */
  SettledLoadWeather: {
    asked: WeatherAsk,
    result: Schema.Result(Schema.Array(OccurrenceWeather), Schema.String),
  },

  ClickedPrevious: {},
  ClickedNext: {},
  ClickedToday: {},
  SelectedView: { view: GridView },
  /** A day's number or its "+N more" in the month view: opens that day. */
  ClickedDayNumber: { date: Schema.String },
  /** A key from the keyboard's shortcuts, pressed at `pressedAt` (`performance.now`). */
  PressedShortcut: { shortcut: Shortcut, pressedAt: Schema.Number },
  CompletedLogNavTiming: {},

  ClickedNewEvent: {},
  /** The on-screen keyboard now hides `keyboardInset` pixels of the window's bottom under the open
   *  panel (0 when it is down, or the panel closed). */
  ChangedKeyboardInset: { keyboardInset: Schema.Number },
  /** An empty part of a day in the month view. */
  ClickedEmptyDay: { date: Schema.String },
  /** An empty part of day column `day` in the day or week view. */
  PressedSlot: { press: Press, day: Schema.Number },
  /** An event's block in the day or week view, or its bottom edge. */
  PressedEvent: { press: Press, occurrence: Occurrence, part: EventPart },
  /** A finger on a week of the month grid, starting on Monday `week`: a hold opens that week, a
   *  swipe the month beside. */
  PressedMonth: { press: Press, week: Schema.String },
  /** A finger on the header of day column `day` in the week view: a hold opens that day. */
  PressedDayHeader: { press: Press, day: Schema.Number },
  CompletedLocatePress: {
    pressedAt: Schema.Number,
    maybePoint: Schema.Option(GridPoint),
  },
  /** A finger has rested on the press made at `pressedAt` for the long-press time. */
  ReachedLongPress: { pressedAt: Schema.Number },
  /** The hold started by the press made at `pressedAt` has run its time, the finger still. */
  ReachedHoldOpen: { pressedAt: Schema.Number },
  /** A day in the month has room for `lines` lines of events, as measured on a phone-narrow
   *  window. */
  MeasuredMonthLines: { lines: Schema.Number },
  MovedPointer: {
    pointerId: Schema.Number,
    clientX: Schema.Number,
    clientY: Schema.Number,
    maybePoint: Schema.Option(GridPoint),
  },
  /** The grid scrolled under a dragging pointer that stood near its edge. */
  AutoScrolledGrid: { maybePoint: Schema.Option(GridPoint) },
  ReleasedPointer: {
    pointerId: Schema.Number,
    clientX: Schema.Number,
    clientY: Schema.Number,
  },
  /** The browser took the pointer over, to scroll. */
  CancelledPointer: { pointerId: Schema.Number },
  /** Escape was pressed, or the window lost focus, while a gesture was under way. */
  CancelledGesture: {},
  CompletedTickHaptic: {},
  SucceededSaveDrop: { request: Schema.Number },
  FailedSaveDrop: { request: Schema.Number, reason: Schema.String },
  /** `elementId`: the event's block or bar, where focus returns when the panel closes. */
  ClickedEvent: { occurrence: Occurrence, elementId: Schema.String },
  /** An occurrence's checkbox: checks it off, or unchecks it. */
  ToggledCheckOff: { occurrence: Occurrence },
  SucceededSaveCheckOff: { request: Schema.Number },
  FailedSaveCheckOff: { request: Schema.Number, reason: Schema.String },
  /** Backspace or Delete on an event's block, bar or chip (`elementId`). */
  PressedEventDelete: { occurrence: Occurrence, elementId: Schema.String },
  SelectedScope: { scope: Scope },
  ClickedCancelScope: {},
  PressedScopeEscape: {},
  SucceededDeleteOnGrid: { deleted: Deleted },
  FailedDeleteOnGrid: { reason: Schema.String },
  /** The time to undo the delete toast `toast` names has run out. */
  CompletedWaitForToastTimeout: { toast: Schema.Number },
  ClickedUndo: {},
  /** Ctrl+Z, or Cmd+Z on a Mac, while a delete can be undone. */
  PressedUndoShortcut: {},
  /** `undo`: the delete taken back; a type taken back is listed again. */
  SucceededUndoDelete: { undo: Undo },
  FailedUndoDelete: { reason: Schema.String },
  CompletedFocusGridControl: {},
  GotEditorMessage: { message: Editor.Message },
  /** Another device's changes reached the calendar (or this device joined another's). */
  ChangedCalendarElsewhere: {},
  /** What became of `occurrence`, the panel's, once it was no longer on the days it was shown on. */
  SettledFindOccurrence: {
    occurrence: Occurrence,
    result: Schema.Result(FoundOccurrence, Schema.String),
  },
})
export type Message = typeof Message.Type

// OUT MESSAGE

export const OutMessage = defineMessageUnion({
  /** At `/`: the place to open, today in the week view. */
  ChoseHome: { place: Place },
  /** A place to go to: the arrows, Today, and the Day | Week | Month switch. */
  RequestedPlace: { place: Place },
  /** The place on screen, at another date in the same days (Today on a week that holds today): the
   *  address follows without a step in the history. */
  ReplacedPlace: { place: Place },
})
export type OutMessage = typeof OutMessage.Type
