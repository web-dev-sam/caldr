import { Match, Option } from 'effect'

import { type BackupStatus } from '../backend'

/** Why this device, being the backup device, makes no backups for want of a folder: none chosen
 *  yet, or one caldr can no longer reach; none when its folder is chosen. In full for the backups
 *  page, `short` for the line under Settings' link to it. */
export const missingFolderLine = (
  folder: BackupStatus['folder'],
  length: 'full' | 'short',
): Option.Option<string> =>
  Match.value(folder).pipe(
    Match.discriminatorsExhaustive('kind')({
      none: () =>
        Option.some(
          length === 'full'
            ? 'Choose a folder for the backups: none are made until then.'
            : 'No backups: choose a backup folder',
        ),
      gone: () =>
        Option.some(
          length === 'full'
            ? "caldr can't reach the backup folder any more. Choose the folder again: no backups are made until then."
            : 'No backups: choose the backup folder again',
        ),
      chosen: () => Option.none(),
    }),
  )
