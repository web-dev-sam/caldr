import { Option } from 'effect'

import { type BackupStatus } from '../../backend'
import { ago } from '../../domain/ago'

/** `count` things in words: "1 event", "14 events". */
export const counted = (count: number, thing: string): string =>
  `${count} ${thing}${count === 1 ? '' : 's'}`

/** A phone has no folder picker, and makes no backups yet. */
export const isPhone = (status: BackupStatus): boolean =>
  !status.canChooseFolder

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
  if (isPhone(status)) {
    return Option.some(
      chosen !== null && !chosen.thisDevice && chosen.canBackUp
        ? `This phone doesn't make backups. ${chosen.name} makes them.`
        : "This phone doesn't make backups; choose a computer as the backup device in its Settings.",
    )
  }
  if (chosen === null) {
    return Option.some('No device makes backups: choose one below.')
  }
  if (!chosen.thisDevice) {
    return Option.some(
      chosen.canBackUp
        ? `Backing up on ${chosen.name}.`
        : `${chosen.name} is the backup device, but a phone doesn't make backups yet, so none are made: choose this computer below.`,
    )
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
