import { Schema } from 'effect'
import { defineMessageUnion } from 'foldkit/message'

import { ImportReport, Types } from '../../backend'

// MESSAGE

export const Message = defineMessageUnion({
  SettledListExportTypes: { result: Schema.Result(Types, Schema.String) },
  ClickedRetryListExportTypes: {},

  ClickedImportFile: {},
  SucceededChooseImportFile: { maybePath: Schema.Option(Schema.String) },
  FailedChooseImportFile: { reason: Schema.String },
  /** Desktop: a `.ics` or `.zip` file was dropped on the window, on any page. */
  DroppedFile: { path: Schema.String },
  SucceededImportFile: { report: ImportReport },
  FailedImportFile: { reason: Schema.String },

  /** `Some` type id exports that type, `None` every type. */
  ClickedExport: { maybeTypeId: Schema.Option(Schema.String) },
  SucceededExportTo: {
    maybeTypeId: Schema.Option(Schema.String),
    maybeFileName: Schema.Option(Schema.String),
  },
  FailedExportTo: {
    maybeTypeId: Schema.Option(Schema.String),
    reason: Schema.String,
  },
})
export type Message = typeof Message.Type

// OUT MESSAGE

export const OutMessage = defineMessageUnion({
  /** A file was dropped: the page should show, wherever the app is. */
  ReceivedDrop: {},
  /** The document changed: types and events shown elsewhere are out of date. */
  Imported: {},
})
export type OutMessage = typeof OutMessage.Type
