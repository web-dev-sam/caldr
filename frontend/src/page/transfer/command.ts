import { Effect, Option, Schema } from 'effect'
import { Command } from 'foldkit'

import {
  chooseImportFile,
  exportTo,
  importFile,
  listTypes,
} from '../../backend'
import { Message } from './message'

// COMMAND

export const ListExportTypes = Command.define('ListExportTypes', {
  messages: [Message.SettledListExportTypes],
  execute: listTypes.pipe(
    Effect.result,
    Effect.map(result => Message.SettledListExportTypes({ result })),
  ),
})

export const ChooseImportFile = Command.define('ChooseImportFile', {
  messages: [Message.SucceededChooseImportFile, Message.FailedChooseImportFile],
  execute: chooseImportFile.pipe(
    Effect.map(path =>
      Message.SucceededChooseImportFile({
        maybePath: Option.fromNullishOr(path),
      }),
    ),
    Effect.catch(reason =>
      Effect.succeed(Message.FailedChooseImportFile({ reason })),
    ),
  ),
})

export const ImportFile = Command.define('ImportFile', {
  args: { path: Schema.String },
  messages: [Message.SucceededImportFile, Message.FailedImportFile],
  execute: ({ path }) =>
    importFile(path).pipe(
      Effect.map(report => Message.SucceededImportFile({ report })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedImportFile({ reason })),
      ),
    ),
})

export const ExportTo = Command.define('ExportTo', {
  args: { maybeTypeId: Schema.Option(Schema.String) },
  messages: [Message.SucceededExportTo, Message.FailedExportTo],
  execute: ({ maybeTypeId }) =>
    exportTo(Option.getOrNull(maybeTypeId)).pipe(
      Effect.map(fileName =>
        Message.SucceededExportTo({
          maybeTypeId,
          maybeFileName: Option.fromNullishOr(fileName),
        }),
      ),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedExportTo({ maybeTypeId, reason })),
      ),
    ),
})
