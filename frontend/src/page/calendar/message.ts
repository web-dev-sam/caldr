import { Schema } from 'effect'
import { Command } from 'foldkit'
import { defineMessageUnion } from 'foldkit/message'

import {
  Clock,
  Color,
  GridView,
  Occurrence,
  TimeGrid,
  Types,
} from '../../backend'
import * as Editor from './editor'
import { Place } from './model'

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

  /** Escape anywhere in the sidebar: puts away the rename field or the palette, else the drawer. */
  PressedSidebarEscape: {},
  ClickedOpenDrawer: {},
  ClickedCloseDrawer: {},
  ClickedDrawerBackdrop: {},
  CompletedFocusDrawerControl: {},

  SettledLoadClock: { result: Schema.Result(Clock, Schema.String) },
  CompletedWaitForNextMinute: {},
  CompletedMeasureScreen: { isNarrow: Schema.Boolean },
  /** `generation`: the save count when it was asked for (see `Model.generation`). */
  SettledLoadGrid: {
    place: Place,
    generation: Schema.Number,
    result: Schema.Result(TimeGrid, Schema.String),
  },
  ClickedRetryLoadGrid: {},
  CompletedScrollToMorning: {},

  ClickedPrevious: {},
  ClickedNext: {},
  ClickedToday: {},
  ClickedView: { view: GridView },
  /** A day's number or its "+N more" in the month view: opens that day. */
  ClickedDay: { date: Schema.String },
  /** A key from the keyboard's shortcuts, pressed at `pressedAt` (`performance.now`). */
  PressedShortcut: { shortcut: Shortcut, pressedAt: Schema.Number },
  CompletedLogNavTiming: {},

  ClickedNewEvent: {},
  PressedSlot: { date: Schema.String, clientY: Schema.Number },
  /** An empty part of a day in the month view. */
  PressedDay: { date: Schema.String },
  CompletedLocateSlot: {
    date: Schema.String,
    maybeMinute: Schema.Option(Schema.Number),
  },
  /** `elementId`: the event's block or bar, where focus returns when the panel closes. */
  ClickedEvent: { occurrence: Occurrence, elementId: Schema.String },
  GotEditorMessage: { message: Editor.Message },
})
export type Message = typeof Message.Type

// OUT MESSAGE

export const OutMessage = defineMessageUnion({
  /** At `/`: the place to open, today in the week or (narrow screens) day view. */
  ChoseHome: { place: Place },
  /** A place to go to: the arrows, Today, and the Day | Week | Month switch. */
  RequestedPlace: { place: Place },
  /** The place on screen, at another date in the same days (Today on a week that holds today): the
   *  address follows without a step in the history. */
  ReplacedPlace: { place: Place },
})
export type OutMessage = typeof OutMessage.Type
