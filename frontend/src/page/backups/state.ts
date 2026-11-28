import { Option } from 'effect'

import { type BackupStatus } from '../../backend'
import { ago } from '../../domain/ago'
import { missingFolderLine } from '../../domain/backupFolder'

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
  const last = Option.match(Option.fromNullishOr(status.lastBackup), {
    onNone: () => 'No backup yet.',
    onSome: at =>
      Option.match(maybeNow, {
        onNone: () => '',
        onSome: now => `Last backup ${ago(at, now)}.`,
      }),
  })
  return Option.some(
    `Backing up on this device (${chosen.name}). ${last}`.trim(),
  )
}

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
