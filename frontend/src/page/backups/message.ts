import { Schema } from 'effect'
import { defineMessageUnion } from 'foldkit/message'

import {
  BackupPreview,
  BackupStatus,
  RestoreMode,
  Restored,
} from '../../backend'
import { Secret, SecretWords } from './model'

// MESSAGE

/** What every status-changing Command answers: its request number, the status after it, and when. */
const changed = {
  request: Schema.Number,
  status: BackupStatus,
  now: Schema.Number,
}
const refused = { request: Schema.Number, reason: Schema.String }

export const Message = defineMessageUnion({
  SettledLoadBackupStatus: {
    request: Schema.Number,
    result: Schema.Result(BackupStatus, Schema.String),
    now: Schema.Number,
  },
  ClickedRetryLoadBackupStatus: {},

  ClickedMakeKey: {},
  ConfirmedMakeKey: {},
  ClickedCancelMakeKey: {},
  SucceededMakeBackupKey: {
    ...changed,
    words: SecretWords,
    fileText: Secret,
    publicKey: Schema.String,
  },
  FailedMakeBackupKey: refused,
  ClickedCopyWords: {},
  SucceededCopyWords: {},
  FailedCopyWords: { reason: Schema.String },
  ClickedSaveKeyFile: {},
  SucceededSaveBackupKey: { maybeFileName: Schema.Option(Schema.String) },
  FailedSaveBackupKey: { reason: Schema.String },

  ClickedKeySaved: {},
  SucceededConfirmBackupKeySaved: changed,
  FailedConfirmBackupKeySaved: refused,
  ClickedUseNewKey: {},
  SucceededUseNewBackupKey: changed,
  FailedUseNewBackupKey: refused,
  ClickedKeepBackupDevice: {},
  SucceededKeepBackupDevice: changed,
  FailedKeepBackupDevice: refused,
  SelectedBackupDevice: { id: Schema.String },
  SucceededSetBackupDevice: changed,
  FailedSetBackupDevice: refused,
  ClickedChooseFolder: {},
  SucceededChooseBackupFolder: changed,
  FailedChooseBackupFolder: refused,
  ToggledKeepCopies: { isOn: Schema.Boolean },
  SucceededSetKeepCopies: changed,
  FailedSetKeepCopies: refused,
  /** A copy of a backup was kept here: the status is asked for again. */
  ChangedBackups: {},

  ClickedChooseBackupFile: {},
  SucceededChooseBackupFile: {
    request: Schema.Number,
    maybePath: Schema.Option(Schema.String),
  },
  FailedChooseBackupFile: refused,
  UpdatedKeyText: { value: Secret },
  ClickedLoadKeyFile: {},
  SucceededReadKeyFile: {
    request: Schema.Number,
    maybeText: Schema.Option(Secret),
  },
  FailedReadKeyFile: refused,
  SubmittedKey: {},
  SucceededOpenBackup: { request: Schema.Number, preview: BackupPreview },
  FailedOpenBackup: refused,
  ClickedRestore: { mode: RestoreMode },
  SucceededRestoreBackup: {
    request: Schema.Number,
    mode: RestoreMode,
    restored: Restored,
  },
  FailedRestoreBackup: refused,
  ClickedCancelRestore: {},

  CompletedFocus: {},
  CompletedOpenRow: {},
})
export type Message = typeof Message.Type

// OUT MESSAGE

export const OutMessage = defineMessageUnion({
  /** A restore changed the calendar: types and events shown elsewhere are out of date. */
  Restored: {},
})
export type OutMessage = typeof OutMessage.Type
