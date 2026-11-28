/** Encrypted backups: the backup key, the backup device and folder, and restoring a backup. */
import { Effect, Option, Schema, Stream } from 'effect'

import { commands } from '../generated/bindings'
import {
  BackupPreviewSchema,
  BackupStatusSchema,
  NewBackupKeySchema,
  RestoreModeSchema,
  RestoredSchema,
} from '../generated/schemas'
import { call, heard } from './call'

/** The backups as the page shows them: the key's state (`none`, `notSaved`, `saved`), the device
 *  that makes them (`null` before the first key), the `devices` that can be chosen (this one first),
 *  a `notice` this device waits on the person for, this device's `folder` (none chosen yet, chosen,
 *  or gone: chosen on a phone that can no longer reach it),
 *  `lastBackup`, an instant, when this device makes the backups and made one, whether it
 *  `keepsCopies` of the backup device's backups, and `lastCopy`, when the newest of those was
 *  made. */
export const BackupStatus = BackupStatusSchema
export type BackupStatus = typeof BackupStatus.Type
export type BackupDevice = BackupStatus['devices'][number]

/** A new key's private half, shown once: the 24 `words` in order and the key file's text. */
export const NewBackupKey = NewBackupKeySchema
export type NewBackupKey = typeof NewBackupKey.Type

/** What a backup holds: `madeAt` (an instant, `null` when its file name does not say), the types and
 *  events, and whether this calendar is empty, so it can start from it. */
export const BackupPreview = BackupPreviewSchema
export type BackupPreview = typeof BackupPreview.Type

export const RestoreMode = RestoreModeSchema
export type RestoreMode = typeof RestoreMode.Type

/** What a restore did: the types and events brought back, or those the calendar now holds. */
export const Restored = RestoredSchema
export type Restored = typeof Restored.Type

export const loadBackupStatus = call(BackupStatus, () =>
  commands.backupStatus(),
)

/** Makes a new backup key; it replaces the calendar's on every device. */
export const makeBackupKey = call(NewBackupKey, () => commands.makeBackupKey())

/** Notes that the person saved the key with this public half; a key replaced meanwhile is not. */
export const confirmBackupKeySaved = (publicKey: string) =>
  call(BackupStatus, () => commands.confirmBackupKeySaved(publicKey))

/** This device backs up to the key made on another device. */
export const useNewBackupKey = call(BackupStatus, () =>
  commands.useNewBackupKey(),
)

/** This device takes note that another device makes the backups now. */
export const keepBackupDevice = call(BackupStatus, () =>
  commands.keepBackupDevice(),
)

/** Makes the device with this `BackupDevice.id` the one that makes the backups. */
export const setBackupDevice = (id: string) =>
  call(BackupStatus, () => commands.setBackupDevice(id))

/** The system's folder picker (a phone keeps the folder granted); the status after (unchanged
 *  when cancelled). */
export const chooseBackupFolder = call(BackupStatus, () =>
  commands.chooseBackupFolder(),
)

/** This device keeps copies of the backup device's backups, or stops; the status after. */
export const setKeepCopies = (on: boolean) =>
  call(BackupStatus, () => commands.setKeepCopies(on))

/** Each time a copy of the backup device's backup was kept on this device. */
export const backupsChanges: Stream.Stream<void> = heard(
  'backups-changed',
  () => Option.some(undefined),
)

/** The save dialog for a new key's file text; the name of the file written, or `null` when
 *  cancelled. */
export const saveBackupKey = (text: string) =>
  call(Schema.NullOr(Schema.String), () => commands.saveBackupKey(text))

/** The file picker for a backup; its path, or `null` when nothing was picked. */
export const chooseBackupFile = call(Schema.NullOr(Schema.String), () =>
  commands.chooseBackupFile(),
)

/** The file picker for a key file; its text, or `null` when nothing was picked. */
export const readKeyFile = call(Schema.NullOr(Schema.String), () =>
  commands.readKeyFile(),
)

/** Opens the backup at `path` with `key` (the words or a key file's text). */
export const openBackup = (path: string, key: string) =>
  call(BackupPreview, () => commands.openBackup(path, key))

export const restoreBackup = (path: string, key: string, mode: RestoreMode) =>
  call(Restored, () => commands.restoreBackup(path, key, mode))

/** Puts `text` on the clipboard. */
export const copyText = (text: string): Effect.Effect<void, string> =>
  Effect.tryPromise({
    try: () => navigator.clipboard.writeText(text),
    catch: () => "Couldn't copy: select the words and copy them instead.",
  })
