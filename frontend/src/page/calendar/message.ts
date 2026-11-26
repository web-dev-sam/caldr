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
  SettledLoadGrid: {
    request: Schema.Number,
    result: Schema.Result(TimeGrid, Schema.String),
  },
  ClickedRetryLoadGrid: {},
  CompletedScrollToMorning: {},

  ClickedPrevious: {},
  ClickedNext: {},
  ClickedToday: {},
  ClickedView: { view: GridView },

  ClickedNewEvent: {},
  PressedSlot: { date: Schema.String, clientY: Schema.Number },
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
  /** A place to go to: the arrows, Today, and the Day | Week switch. */
  RequestedPlace: { place: Place },
})
export type OutMessage = typeof OutMessage.Type
