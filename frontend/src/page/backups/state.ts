import { Option } from 'effect'

import { type BackupStatus } from '../../backend'
import { newestLine } from '../../domain/ago'
import { deviceNoun } from '../../domain/backupDevice'
import { missingFolderLine } from '../../domain/backupFolder'
import { Asked, Change } from './model'

/** `count` things in words: "1 event", "14 events". */
export const counted = (count: number, thing: string): string =>
  `${count} ${thing}${count === 1 ? '' : 's'}`

/** Whether this device makes the backups. */
export const isBackupDevice = (status: BackupStatus): boolean =>
  status.backupDevice?.thisDevice === true

/** Where the backups are made, in a sentence or two: on this device (and when it last made one), on
 *  another, or nowhere and why. Nothing before the first key: the key's own line says so. */
export const deviceLine = (
  status: BackupStatus,
  maybeNow: Option.Option<number>,
): Option.Option<string> => {
  const chosen = status.backupDevice
  if (status.key === 'none') {
    return Option.none()
  }
  if (chosen === null) {
    return Option.some('No device makes backups: choose one below.')
  }
  if (!chosen.thisDevice) {
    if (chosen.name === null) {
      return Option.some(
        'The backup device is no longer paired with this one: choose another below.',
      )
    }
    return Option.some(
      chosen.canBackUp
        ? `Backing up on ${chosen.name}.`
        : `${chosen.name} is the backup device but has no backup folder yet, so no backups are made: choose a folder there, or this device below.`,
    )
  }
  const maybeMissing = missingFolderLine(status.folder, 'full')
  if (Option.isSome(maybeMissing)) {
    return maybeMissing
  }
  if (status.notice?.kind === 'keyChanged') {
    return Option.some('Backups on this device wait until you choose a key.')
  }
  return Option.some(
    joined(
      `Backing up on this device (${deviceNoun(chosen)}).`,
      newestLine('backup', Option.fromNullishOr(status.lastBackup), maybeNow),
    ),
  )
}

/** A sentence and, when there is one, the next. */
const joined = (first: string, maybeNext: Option.Option<string>): string =>
  Option.match(maybeNext, {
    onNone: () => first,
    onSome: next => `${first} ${next}`,
  })

/** What becomes of the copies on a device that keeps them: where they come from and the newest,
 *  or the folder they still need. Nothing while it keeps none. */
export const copiesLine = (
  status: BackupStatus,
  maybeNow: Option.Option<number>,
): Option.Option<string> => {
  const backupDevice = status.backupDevice
  if (!status.keepsCopies || backupDevice === null) {
    return Option.none()
  }
  return Option.orElse(missingFolderLine(status.folder, 'copies'), () =>
    Option.some(
      joined(
        backupDevice.name === null
          ? 'No copies arrive: the backup device is no longer paired with this one.'
          : `Keeping copies of ${backupDevice.name}'s backups.`,
        newestLine('copy', Option.fromNullishOr(status.lastCopy), maybeNow),
      ),
    ),
  )
}

/** The device shown as chosen to make the backups: one being saved (or chosen meanwhile, to go
 *  next), else the calendar's. */
export const chosenDeviceId = (
  status: BackupStatus,
  change: Change,
): string => {
  const kept = status.backupDevice?.id ?? ''
  if (!Change.guards.Saving(change) || !Asked.guards.Device(change.asked)) {
    return kept
  }
  const asked = change.asked
  return Option.getOrElse(asked.maybeNextId, () => asked.id)
}

/** Whether the copies switch shows on: as asked while that is saved, else as Rust keeps it. */
export const isKeepingCopiesShown = (
  status: BackupStatus,
  change: Change,
): boolean =>
  Change.guards.Saving(change) && Asked.guards.KeepCopies(change.asked)
    ? change.asked.isOn
    : status.keepsCopies

/** When a backup was made, as its file name says: "28 November 2026, 09:15". */
export const madeAtText = (at: string): string =>
  new Intl.DateTimeFormat('en-GB', {
    day: 'numeric',
    month: 'long',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
    hourCycle: 'h23',
  }).format(new Date(at))
