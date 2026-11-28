import { Clock, Effect, Option, Redacted, Schema } from 'effect'
import { Command, Dom } from 'foldkit'

import {
  type BackupStatus,
  RestoreMode,
  chooseBackupFile,
  chooseBackupFolder,
  confirmBackupKeySaved,
  copyText,
  keepBackupDevice,
  loadBackupStatus,
  makeBackupKey,
  openBackup,
  readKeyFile,
  restoreBackup,
  saveBackupKey,
  setBackupDevice,
  setKeepCopies,
  useNewBackupKey,
} from '../../backend'
import { Message } from './message'
import { Secret, SecretWords } from './model'

// COMMAND

export const headingId = 'backups-heading'
export const wordsHeadingId = 'backup-words-heading'
export const makeKeyButtonId = 'make-backup-key'
export const confirmMakeKeyId = 'confirm-new-backup-key'
export const keyInputId = 'restore-key'
export const previewHeadingId = 'restore-preview'
export const chooseBackupFileButtonId = 'choose-backup-file'

const request = { request: Schema.Number }

export const LoadBackupStatus = Command.define('LoadBackupStatus', {
  args: request,
  messages: [Message.SettledLoadBackupStatus],
  execute: ({ request }) =>
    Effect.gen(function* () {
      const result = yield* Effect.result(loadBackupStatus)
      const now = yield* Clock.currentTimeMillis
      return Message.SettledLoadBackupStatus({ request, result, now })
    }),
})

export const MakeBackupKey = Command.define('MakeBackupKey', {
  args: request,
  messages: [Message.SucceededMakeBackupKey, Message.FailedMakeBackupKey],
  execute: ({ request }) =>
    Effect.gen(function* () {
      const key = yield* makeBackupKey
      const now = yield* Clock.currentTimeMillis
      return Message.SucceededMakeBackupKey({
        request,
        status: key.status,
        now,
        words: Redacted.make(key.words),
        fileText: Redacted.make(key.fileText),
        publicKey: key.publicKey,
      })
    }).pipe(
      Effect.catch(reason =>
        Effect.succeed(Message.FailedMakeBackupKey({ request, reason })),
      ),
    ),
})

export const CopyWords = Command.define('CopyWords', {
  args: { words: SecretWords },
  messages: [Message.SucceededCopyWords, Message.FailedCopyWords],
  execute: ({ words }) =>
    copyText(Redacted.value(words).join(' ')).pipe(
      Effect.as(Message.SucceededCopyWords()),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedCopyWords({ reason })),
      ),
    ),
})

export const SaveBackupKey = Command.define('SaveBackupKey', {
  args: { fileText: Secret },
  messages: [Message.SucceededSaveBackupKey, Message.FailedSaveBackupKey],
  execute: ({ fileText }) =>
    saveBackupKey(Redacted.value(fileText)).pipe(
      Effect.map(fileName =>
        Message.SucceededSaveBackupKey({
          maybeFileName: Option.fromNullishOr(fileName),
        }),
      ),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSaveBackupKey({ reason })),
      ),
    ),
})

/** Runs a change to the backups and answers the status after it, with its number and the time. */
const change = <S, F>(
  request: number,
  run: Effect.Effect<BackupStatus, string>,
  succeeded: (fields: {
    request: number
    status: BackupStatus
    now: number
  }) => S,
  failed: (fields: { request: number; reason: string }) => F,
) =>
  Effect.gen(function* () {
    const status = yield* run
    const now = yield* Clock.currentTimeMillis
    return succeeded({ request, status, now })
  }).pipe(
    Effect.catch((reason: string) =>
      Effect.succeed(failed({ request, reason })),
    ),
  )

export const ConfirmBackupKeySaved = Command.define('ConfirmBackupKeySaved', {
  args: { ...request, publicKey: Schema.String },
  messages: [
    Message.SucceededConfirmBackupKeySaved,
    Message.FailedConfirmBackupKeySaved,
  ],
  execute: ({ request, publicKey }) =>
    change(
      request,
      confirmBackupKeySaved(publicKey),
      Message.SucceededConfirmBackupKeySaved,
      Message.FailedConfirmBackupKeySaved,
    ),
})

export const UseNewBackupKey = Command.define('UseNewBackupKey', {
  args: request,
  messages: [Message.SucceededUseNewBackupKey, Message.FailedUseNewBackupKey],
  execute: ({ request }) =>
    change(
      request,
      useNewBackupKey,
      Message.SucceededUseNewBackupKey,
      Message.FailedUseNewBackupKey,
    ),
})

export const KeepBackupDevice = Command.define('KeepBackupDevice', {
  args: request,
  messages: [Message.SucceededKeepBackupDevice, Message.FailedKeepBackupDevice],
  execute: ({ request }) =>
    change(
      request,
      keepBackupDevice,
      Message.SucceededKeepBackupDevice,
      Message.FailedKeepBackupDevice,
    ),
})

export const SetBackupDevice = Command.define('SetBackupDevice', {
  args: { ...request, id: Schema.String },
  messages: [Message.SucceededSetBackupDevice, Message.FailedSetBackupDevice],
  execute: ({ request, id }) =>
    change(
      request,
      setBackupDevice(id),
      Message.SucceededSetBackupDevice,
      Message.FailedSetBackupDevice,
    ),
})

export const ChooseBackupFolder = Command.define('ChooseBackupFolder', {
  args: request,
  messages: [
    Message.SucceededChooseBackupFolder,
    Message.FailedChooseBackupFolder,
  ],
  execute: ({ request }) =>
    change(
      request,
      chooseBackupFolder,
      Message.SucceededChooseBackupFolder,
      Message.FailedChooseBackupFolder,
    ),
})

export const SetKeepCopies = Command.define('SetKeepCopies', {
  args: { ...request, isOn: Schema.Boolean },
  messages: [Message.SucceededSetKeepCopies, Message.FailedSetKeepCopies],
  execute: ({ request, isOn }) =>
    change(
      request,
      setKeepCopies(isOn),
      Message.SucceededSetKeepCopies,
      Message.FailedSetKeepCopies,
    ),
})

export const ChooseBackupFile = Command.define('ChooseBackupFile', {
  args: request,
  messages: [Message.SucceededChooseBackupFile, Message.FailedChooseBackupFile],
  execute: ({ request }) =>
    chooseBackupFile.pipe(
      Effect.map(path =>
        Message.SucceededChooseBackupFile({
          request,
          maybePath: Option.fromNullishOr(path),
        }),
      ),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedChooseBackupFile({ request, reason })),
      ),
    ),
})

export const ReadKeyFile = Command.define('ReadKeyFile', {
  args: request,
  messages: [Message.SucceededReadKeyFile, Message.FailedReadKeyFile],
  execute: ({ request }) =>
    readKeyFile.pipe(
      Effect.map(text =>
        Message.SucceededReadKeyFile({
          request,
          maybeText: Option.map(Option.fromNullishOr(text), Redacted.make),
        }),
      ),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedReadKeyFile({ request, reason })),
      ),
    ),
})

export const OpenBackup = Command.define('OpenBackup', {
  args: { ...request, path: Schema.String, key: Secret },
  messages: [Message.SucceededOpenBackup, Message.FailedOpenBackup],
  execute: ({ request, path, key }) =>
    openBackup(path, Redacted.value(key)).pipe(
      Effect.map(preview => Message.SucceededOpenBackup({ request, preview })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedOpenBackup({ request, reason })),
      ),
    ),
})

export const RestoreBackup = Command.define('RestoreBackup', {
  args: { ...request, path: Schema.String, key: Secret, mode: RestoreMode },
  messages: [Message.SucceededRestoreBackup, Message.FailedRestoreBackup],
  execute: ({ request, path, key, mode }) =>
    restoreBackup(path, Redacted.value(key), mode).pipe(
      Effect.map(restored =>
        Message.SucceededRestoreBackup({ request, mode, restored }),
      ),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedRestoreBackup({ request, reason })),
      ),
    ),
})

/** Moves focus to what takes over from a control that went. */
export const Focus = Command.define('Focus', {
  args: { elementId: Schema.String },
  messages: [Message.CompletedFocus],
  execute: ({ elementId }) =>
    Dom.focus(`#${elementId}`).pipe(
      Effect.ignore,
      Effect.as(Message.CompletedFocus()),
    ),
})
